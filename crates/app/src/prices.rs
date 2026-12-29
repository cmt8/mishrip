//! What cards are worth today. Scryfall knows it from TCGplayer in dollars, and from Cardmarket
//! in euros.

use std::collections::HashMap;
use std::fmt;
use std::ops::AddAssign;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::Duration;

use eframe::egui::Context;
use mishrip_core::Finish;
use serde::{Deserialize, Serialize};
use web_time::{SystemTime, UNIX_EPOCH};

use crate::keep;
use crate::odds::thousands;

const COLLECTION: &str = "https://api.scryfall.com/cards/collection";
/// Scryfall takes two such questions per second at the most.
const PAUSE_SECONDS: f64 = 0.6;
/// Nor does it tell about more cards at once.
const MOST_CARDS: usize = 75;
/// It gets new prices once a day.
const FRESH_SECONDS: u64 = 24 * 60 * 60;

/// Where prices come from, and where they stay until they are a day old.
#[derive(Clone, Copy)]
pub struct Source {
    /// Asks Scryfall about the cards with these names, and reports back with its answer.
    pub ask: fn(Vec<String>, Done),
    pub read: fn() -> Option<String>,
    pub write: fn(&str),
}

pub type Done = Box<dyn FnOnce(Result<Vec<u8>, String>) + Send>;

pub const SCRYFALL: Source = Source {
    ask: from_scryfall,
    read: || keep::download("prices"),
    write: |prices| keep::keep_download("prices", prices),
};

/// An amount in cents.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Price {
    Dollars(u64),
    Euros(u64),
}

impl Price {
    /// To compare them with each other. The two currencies are worth about the same.
    pub fn cents(self) -> u64 {
        match self {
            Self::Dollars(cents) | Self::Euros(cents) => cents,
        }
    }
}

impl fmt::Display for Price {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let (sign, cents) = match self {
            Self::Dollars(cents) => ('$', cents),
            Self::Euros(cents) => ('€', cents),
        };
        // Nobody cares about the cents of a Black Lotus.
        if *cents < 100_000 {
            write!(f, "{sign}{}.{:02}", cents / 100, cents % 100)
        } else {
            write!(f, "{sign}{}", thousands((cents + 50) / 100))
        }
    }
}

/// What several cards are worth together. Some of them only have a price in euros.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Sum {
    dollars: u64,
    euros: u64,
}

impl AddAssign<Price> for Sum {
    fn add_assign(&mut self, price: Price) {
        match price {
            Price::Dollars(cents) => self.dollars += cents,
            Price::Euros(cents) => self.euros += cents,
        }
    }
}

impl fmt::Display for Sum {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Self { dollars, euros } = *self;
        match (dollars, euros) {
            (_, 0) => write!(f, "{}", Price::Dollars(dollars)),
            (0, _) => write!(f, "{}", Price::Euros(euros)),
            _ => write!(f, "{} and {}", Price::Dollars(dollars), Price::Euros(euros)),
        }
    }
}

/// What is known about the price of a card.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Worth {
    /// The question is still on its way.
    Asking,
    /// There was no answer.
    Unknown,
    /// Scryfall has the card, but no price for it in this finish.
    Unpriced,
    Price(Price),
}

/// All prices of a printing, in cents.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
struct Quote {
    /// When Scryfall was asked, in seconds since 1970.
    asked: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    usd: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    usd_foil: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    usd_etched: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    eur: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    eur_foil: Option<u64>,
}

impl Quote {
    /// The price of exactly this finish. The price of any other could be far off.
    fn price(&self, finish: Finish) -> Option<Price> {
        let (dollars, euros) = match finish {
            Finish::Nonfoil => (self.usd, self.eur),
            Finish::Etched => (self.usd_etched, None),
            // To Scryfall, an art card with a stamped signature is the foil of the plain one.
            _ => (self.usd_foil, self.eur_foil),
        };
        let euros = euros.map(Price::Euros);
        dollars.map(Price::Dollars).or(euros)
    }
}

/// The part of Scryfall's answer that matters here. It leaves out cards that it does not know.
#[derive(Deserialize)]
struct Answer {
    data: Vec<Listed>,
}

#[derive(Deserialize)]
struct Listed {
    id: String,
    prices: Listing,
}

/// Amounts are written like "12.34".
#[derive(Deserialize)]
struct Listing {
    usd: Option<String>,
    usd_foil: Option<String>,
    usd_etched: Option<String>,
    eur: Option<String>,
    eur_foil: Option<String>,
}

impl Listing {
    fn quote(&self, asked: u64) -> Quote {
        let cents = |amount: &Option<String>| {
            let amount: f64 = amount.as_ref()?.parse().ok()?;
            Some((amount * 100.0).round() as u64)
        };
        Quote {
            asked,
            usd: cents(&self.usd),
            usd_foil: cents(&self.usd_foil),
            usd_etched: cents(&self.usd_etched),
            eur: cents(&self.eur),
            eur_foil: cents(&self.eur_foil),
        }
    }
}

pub struct Prices {
    ctx: Context,
    source: Source,
    /// By Scryfall's name for the card.
    quotes: HashMap<String, Quote>,
    /// The cards of the latest pack whose prices are not known.
    wanted: Vec<String>,
    /// What Scryfall is being asked right now.
    asked: Option<Vec<String>>,
    /// There was no answer about the latest pack.
    failed: bool,
    /// When the next question may follow.
    pause_until: f64,
    sender: Sender<Result<Vec<u8>, String>>,
    receiver: Receiver<Result<Vec<u8>, String>>,
}

impl Prices {
    pub fn new(ctx: Context, source: Source) -> Self {
        let (sender, receiver) = channel();
        let kept = (source.read)().and_then(|kept| serde_json::from_str(&kept).ok());
        Self {
            ctx,
            source,
            quotes: kept.unwrap_or_default(),
            wanted: Vec::new(),
            asked: None,
            failed: false,
            pause_until: 0.0,
            sender,
            receiver,
        }
    }

    /// Gets the prices of all these cards. Those from before do not matter any more.
    pub fn request<'a>(&mut self, cards: impl Iterator<Item = &'a str>) {
        let now = now();
        self.wanted = cards
            .filter(|&card| {
                !self
                    .quotes
                    .get(card)
                    .is_some_and(|quote| quote.is_fresh(now))
            })
            .map(str::to_owned)
            .collect();
        self.wanted.sort();
        self.wanted.dedup();
        self.failed = false;
    }

    pub fn has_failed(&self) -> bool {
        self.failed
    }

    /// Asks again about everything that is not known.
    pub fn retry(&mut self) {
        self.failed = false;
    }

    pub fn get(&self, card: &str, finish: Finish) -> Worth {
        let waiting = self.wanted.iter().any(|wanted| wanted == card);
        // Yesterday's price is better than none.
        match self.quotes.get(card).filter(|_| !waiting || self.failed) {
            Some(quote) => quote.price(finish).map_or(Worth::Unpriced, Worth::Price),
            None if self.failed => Worth::Unknown,
            None => Worth::Asking,
        }
    }

    /// Call once per frame: takes in an answer and asks what is next.
    pub fn update(&mut self, time: f64) {
        if let Ok(answer) = self.receiver.try_recv()
            && let Some(asked) = self.asked.take()
        {
            match answer.and_then(|answer| read_answer(&asked, &answer, now())) {
                Ok(quotes) => {
                    self.quotes.extend(quotes);
                    self.wanted.retain(|card| !asked.contains(card));
                    self.keep();
                }
                Err(error) => {
                    log::warn!("no prices from Scryfall: {error}");
                    // Meanwhile it could be about another pack.
                    self.failed = asked.iter().any(|card| self.wanted.contains(card));
                }
            }
            self.ctx.request_repaint();
        }
        if self.asked.is_some() || self.wanted.is_empty() || self.failed {
            return;
        }
        if time < self.pause_until {
            let wait = Duration::from_secs_f64(self.pause_until - time);
            return self.ctx.request_repaint_after(wait);
        }
        self.pause_until = time + PAUSE_SECONDS;
        let asked: Vec<_> = self.wanted.iter().take(MOST_CARDS).cloned().collect();
        self.asked = Some(asked.clone());
        let (sender, ctx) = (self.sender.clone(), self.ctx.clone());
        let done: Done = Box::new(move |answer| {
            // Fails only when the app is closing.
            sender.send(answer).ok();
            ctx.request_repaint();
        });
        (self.source.ask)(asked, done);
    }

    /// Writes down all prices that are not too old.
    fn keep(&mut self) {
        let now = now();
        let wanted = &self.wanted;
        self.quotes
            .retain(|card, quote| quote.is_fresh(now) || wanted.contains(card));
        match serde_json::to_string(&self.quotes) {
            Ok(prices) => (self.source.write)(&prices),
            Err(error) => log::warn!("could not keep prices: {error}"),
        }
    }
}

impl Quote {
    fn is_fresh(&self, now: u64) -> bool {
        // A clock that was put back does not count.
        now.checked_sub(self.asked)
            .is_some_and(|age| age < FRESH_SECONDS)
    }
}

/// In seconds since 1970.
fn now() -> u64 {
    let since = SystemTime::now().duration_since(UNIX_EPOCH);
    since.map_or(0, |since| since.as_secs())
}

fn read_answer(
    asked: &[String],
    answer: &[u8],
    now: u64,
) -> Result<HashMap<String, Quote>, String> {
    let answer: Answer = serde_json::from_slice(answer).map_err(|error| error.to_string())?;
    let nothing = Quote {
        asked: now,
        ..Quote::default()
    };
    // Cards that Scryfall leaves out have no price, and there is no use in asking again.
    let mut quotes: HashMap<_, _> = asked.iter().map(|card| (card.clone(), nothing)).collect();
    for card in answer.data {
        quotes.insert(card.id, card.prices.quote(now));
    }
    Ok(quotes)
}

fn from_scryfall(cards: Vec<String>, done: Done) {
    let cards: Vec<_> = cards
        .into_iter()
        .map(|id| serde_json::json!({ "id": id }))
        .collect();
    let question = serde_json::json!({ "identifiers": cards });
    let mut request = ehttp::Request::post(COLLECTION, question.to_string().into_bytes());
    request.headers = ehttp::Headers::new(&[
        ("Accept", "application/json"),
        ("Content-Type", "application/json"),
    ]);
    #[cfg(not(target_arch = "wasm32"))]
    request
        .headers
        .insert("User-Agent", mishrip_core::USER_AGENT);
    ehttp::fetch(request, move |response| {
        done(match response {
            Ok(response) if response.ok => Ok(response.bytes),
            Ok(response) => Err(format!("{} {}", response.status, response.status_text)),
            Err(error) => Err(error),
        });
    });
}

/// Scryfall's answer if every card had the same price, and more as a foil.
#[cfg(test)]
pub fn price_list(cards: &[String]) -> String {
    let card = |id: &String| {
        let prices = r#"{"usd":"1.50","usd_foil":"2.25","usd_etched":"4.00","eur":"1.20","eur_foil":null,"tix":"0.02"}"#;
        format!(r#"{{"object":"card","id":"{id}","prices":{prices}}}"#)
    };
    let cards: Vec<String> = cards.iter().map(card).collect();
    let data = cards.join(",");
    format!(r#"{{"object":"list","not_found":[],"data":[{data}]}}"#)
}

#[cfg(test)]
mod tests {
    use std::cell::{Cell, RefCell};

    use super::*;

    const DAY: u64 = FRESH_SECONDS;

    thread_local! {
        /// Everything that Scryfall was asked in this test.
        static QUESTIONS: RefCell<Vec<Vec<String>>> = const { RefCell::new(Vec::new()) };
        static ONLINE: Cell<bool> = const { Cell::new(true) };
        /// What is on the disk.
        static KEPT: RefCell<Option<String>> = const { RefCell::new(None) };
    }

    const SHOP: Source = Source {
        ask: |cards, done| {
            let answer = price_list(&cards).into_bytes();
            QUESTIONS.with_borrow_mut(|questions| questions.push(cards));
            done(match ONLINE.get() {
                true => Ok(answer),
                false => Err("offline".to_owned()),
            });
        },
        read: || KEPT.with_borrow(Clone::clone),
        write: |prices| KEPT.set(Some(prices.to_owned())),
    };

    fn questions() -> usize {
        QUESTIONS.with_borrow(Vec::len)
    }

    fn dollars(cents: u64) -> Worth {
        Worth::Price(Price::Dollars(cents))
    }

    #[test]
    fn amounts_are_easy_to_read() {
        for (cents, text) in [
            (5, "$0.05"),
            (1234, "$12.34"),
            (99_999, "$999.99"),
            (100_000, "$1,000"),
            (1_234_567, "$12,346"),
        ] {
            assert_eq!(Price::Dollars(cents).to_string(), text);
        }
        assert_eq!(Price::Euros(80).to_string(), "€0.80");
        let mut sum = Sum::default();
        sum += Price::Dollars(110);
        sum += Price::Dollars(90);
        assert_eq!(sum.to_string(), "$2.00");
        sum += Price::Euros(123_400);
        assert_eq!(sum.to_string(), "$2.00 and €1,234");
    }

    #[test]
    fn every_finish_has_its_own_price() {
        let cards = ["plain", "odd", "gone"].map(str::to_owned);
        let answer = r#"{"data":[
            {"id":"plain","prices":{"usd":"0.07","usd_foil":"0.29","usd_etched":null,"eur":"0.05","eur_foil":"0.31"}},
            {"id":"odd","prices":{"usd":null,"usd_foil":null,"usd_etched":"3.10","eur":"1950.00","eur_foil":null}}
        ]}"#;
        let quotes = read_answer(&cards, answer.as_bytes(), 7).unwrap();
        let price = |card: &str, finish| quotes[card].price(finish);
        assert_eq!(price("plain", Finish::Nonfoil), Some(Price::Dollars(7)));
        assert_eq!(price("plain", Finish::Foil), Some(Price::Dollars(29)));
        assert_eq!(
            price("plain", Finish::GoldStamped),
            Some(Price::Dollars(29))
        );
        // Not the price of another finish.
        assert_eq!(price("plain", Finish::Etched), None);
        assert_eq!(price("odd", Finish::Etched), Some(Price::Dollars(310)));
        assert_eq!(price("odd", Finish::Nonfoil), Some(Price::Euros(195_000)));
        assert_eq!(price("odd", Finish::Foil), None);
        assert_eq!(
            quotes["gone"],
            Quote {
                asked: 7,
                ..Quote::default()
            }
        );
        assert!(read_answer(&cards, b"<html>", 7).is_err());
    }

    #[test]
    fn scryfall_is_asked_once_a_day_and_not_too_often() {
        let mut prices = Prices::new(Context::default(), SHOP);
        prices.request(["a", "b", "a"].into_iter());
        assert_eq!(prices.get("a", Finish::Nonfoil), Worth::Asking);
        prices.update(1.0);
        prices.update(1.1);
        assert_eq!(prices.get("a", Finish::Nonfoil), dollars(150));
        assert_eq!(prices.get("b", Finish::Foil), dollars(225));
        QUESTIONS.with_borrow(|questions| assert_eq!(questions[..], [["a", "b"]]));

        // Only what is new, and only after a pause.
        prices.request(["b", "c"].into_iter());
        assert_eq!(prices.get("b", Finish::Nonfoil), dollars(150));
        prices.update(1.2);
        assert_eq!(questions(), 1);
        prices.update(1.0 + PAUSE_SECONDS);
        QUESTIONS.with_borrow(|questions| assert_eq!(questions[1..], [["c"]]));
        prices.update(1.8);

        // The next time the game runs, it still knows them.
        let mut later = Prices::new(Context::default(), SHOP);
        later.request(["a", "c"].into_iter());
        later.update(9.0);
        assert_eq!(questions(), 2);
        assert_eq!(later.get("c", Finish::Nonfoil), dollars(150));
    }

    #[test]
    fn a_large_collection_takes_several_questions() {
        let cards: Vec<String> = (0..160).map(|i| format!("{i:03}")).collect();
        let mut prices = Prices::new(Context::default(), SHOP);
        prices.request(cards.iter().map(String::as_str));
        for i in 0..8 {
            prices.update(1.0 + i as f64 * 0.4);
        }
        let sizes: Vec<usize> = QUESTIONS.with_borrow(|asked| asked.iter().map(Vec::len).collect());
        assert_eq!(sizes, [MOST_CARDS, MOST_CARDS, 10]);
        for card in &cards {
            assert_eq!(prices.get(card, Finish::Nonfoil), dollars(150));
        }
    }

    #[test]
    fn old_prices_are_better_than_none() {
        let quote = |age: u64| Quote {
            asked: now() - age,
            usd: Some(100),
            ..Quote::default()
        };
        let kept = HashMap::from([("old", quote(DAY + 60)), ("new", quote(DAY - 60))]);
        KEPT.set(Some(serde_json::to_string(&kept).unwrap()));
        ONLINE.set(false);
        let mut prices = Prices::new(Context::default(), SHOP);
        prices.request(["old", "new", "other"].into_iter());
        assert_eq!(prices.get("old", Finish::Nonfoil), Worth::Asking);
        assert_eq!(prices.get("new", Finish::Nonfoil), dollars(100));
        prices.update(1.0);
        prices.update(1.1);
        assert!(prices.has_failed());
        assert_eq!(prices.get("old", Finish::Nonfoil), dollars(100));
        assert_eq!(prices.get("other", Finish::Nonfoil), Worth::Unknown);
        // Without being told to, it does not ask again.
        prices.update(9.0);
        assert_eq!(questions(), 1);

        ONLINE.set(true);
        prices.retry();
        prices.update(9.1);
        prices.update(9.2);
        assert!(!prices.has_failed());
        for card in ["old", "other"] {
            assert_eq!(prices.get(card, Finish::Nonfoil), dollars(150));
        }
        assert_eq!(prices.get("new", Finish::Nonfoil), dollars(100));
    }
}
