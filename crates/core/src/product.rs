use rand::{Rng, RngExt as _};
use serde::{Deserialize, Serialize};

use crate::{Collation, Omen};

/// One kind of booster pack.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Product {
    pub id: String,
    pub set: String,
    pub kind: String,
    pub released: String,
    pub price: String,
    pub contents: String,
    pub wrapper: Wrapper,
    pub notes: Vec<String>,
    pub sources: Vec<Source>,
    pub cards: Vec<Card>,
    pub sheets: Vec<Sheet>,
    /// In the order in which their cards lie in the pack, from the one on top to the last.
    pub slots: Vec<Slot>,
    /// For packs that are not all in the same order. Then one of these is used instead.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub orders: Vec<Order>,
    /// Some packs with good cards in them, for the oracle mode of the app.
    #[serde(default)]
    pub omens: Vec<Omen>,
}

/// The closed pack.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Wrapper {
    /// A file in `crates/app/assets/packs`.
    pub picture: String,
    /// Whose work it shows.
    pub credit: String,
}

/// Where a rate came from.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Source {
    pub label: String,
    pub url: String,
}

/// One printing of a card.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Card {
    pub image: ImageRef,
    pub name: String,
    pub set: String,
    pub number: String,
    pub rarity: Rarity,
    pub artist: String,
    /// "Borderless", "Mystical Archive" and so on. Empty for a regular card.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub treatment: String,
    /// "Japanese" and so on. Empty for a card in English.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub language: String,
    /// The other side has a picture of its own instead of the common back.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub double_faced: bool,
    /// Scryfall's `card_back_id` for that other side, where it keeps it apart from the front.
    /// It does so with cards that have half of a larger one on the back.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub back: Option<String>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub white_border: bool,
    /// It has a frame from before 2014, on which the artist is named further up.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub old_frame: bool,
}

/// Scryfall's `card_back_id` for the back that Magic cards have had since 1993.
pub const COMMON_BACK: &str = "0aeebaf5-8c7d-4636-9e82-8c27447861f7";

impl Card {
    /// Whether it is a token, and not one of the other extras such as an art card.
    pub fn is_token(&self) -> bool {
        self.rarity == Rarity::Extra && self.treatment == "Token"
    }

    /// The picture on the other side.
    ///
    /// Tokens and art cards get the common back, although real ones do not have it: tokens are
    /// printed back to back, and Scryfall has no pictures of the backs of newer art cards.
    pub fn back(&self) -> ImageRef {
        match &self.back {
            Some(id) => ImageRef::apart(id),
            None if self.double_faced => ImageRef {
                side: Side::Back,
                ..self.image.clone()
            },
            None => ImageRef::common_back(),
        }
    }
}

/// Scryfall's name for a picture, enough to rebuild its address.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct ImageRef {
    pub id: String,
    /// Changes when Scryfall replaces the scan, so stale copies are not reused. Scryfall gives
    /// none for backs that are kept apart, so it is 0 there.
    pub version: u64,
    /// Not in `data/`, which only names fronts. [`Card::back`] makes the others.
    #[serde(skip)]
    pub side: Side,
    /// What is missing on it, because Scryfall has no picture of a misprint.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub flaw: Option<Flaw>,
}

/// What went wrong when a card was printed.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Flaw {
    /// The light spot in the picture of some Deserts from Arabian Nights.
    Mirage,
}

/// Which side of a card a picture shows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Side {
    #[default]
    Front,
    /// The other side of a double-faced card.
    Back,
    /// A back that is not part of any one card, above all the one that nearly all share.
    Apart,
}

impl ImageRef {
    /// The back that nearly all cards share.
    pub fn common_back() -> Self {
        Self::apart(COMMON_BACK)
    }

    fn apart(back: &str) -> Self {
        Self {
            id: back.to_owned(),
            version: 0,
            side: Side::Apart,
            flaw: None,
        }
    }

    /// Where to download the picture, at 672 x 936.
    pub fn url(&self) -> String {
        self.scan_url("display", "webp")
    }

    /// The lossless scan of the same printing, usually 744 or 745 x 1040.
    /// Separate backs still use the shared JPEG.
    pub fn original_url(&self) -> String {
        self.scan_url("png", "png")
    }

    fn scan_url(&self, size: &str, extension: &str) -> String {
        let (id, version) = (&self.id, self.version);
        let (a, b) = (&id[..1], &id[1..2]);
        let side = match self.side {
            Side::Front => "front",
            Side::Back => "back",
            // There is no WebP of these, and the PNG is ten times as large.
            Side::Apart => return format!("https://backs.scryfall.io/large/{a}/{b}/{id}.jpg"),
        };
        format!("https://cards.scryfall.io/{size}/{side}/{a}/{b}/{id}.{extension}?{version}")
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Rarity {
    /// Tokens and art cards, which are not game cards.
    Extra,
    /// Basic lands, whichever sheet they were printed on.
    Land,
    Common,
    Uncommon,
    Rare,
    Mythic,
    /// Timeshifted cards, Inventions, and Invocations, which are none of the others.
    Special,
}

impl Rarity {
    pub fn label(self) -> &'static str {
        match self {
            Self::Extra => "Extra",
            Self::Land => "Basic land",
            Self::Common => "Common",
            Self::Uncommon => "Uncommon",
            Self::Rare => "Rare",
            Self::Mythic => "Mythic rare",
            Self::Special => "Special",
        }
    }
}

#[derive(
    Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize,
)]
#[serde(rename_all = "kebab-case")]
pub enum Finish {
    #[default]
    Nonfoil,
    Foil,
    Etched,
    /// Plain silver under the ink of the whole card.
    Silver,
    SilverScroll,
    DoubleRainbow,
    Fracture,
    Facet,
    Galaxy,
    Singularity,
    Halo,
    Dragonscale,
    Surge,
    Textured,
    Cosmic,
    NeonInk,
    /// Relief varnish, with the raised areas chosen for each treatment.
    Raised,
    /// Thick black lacquer on top of an ordinary foil.
    OilSlick,
    /// All of it in gold, like the golden chocobo.
    Gold,
    /// Gold leaf on the frame only.
    GleamingGold,
    /// An actor wrote on it.
    Signed,
    /// Nothing shines but the frame and the artist's signature, which are stamped in gold.
    StampedFoil,
    /// Art cards with the artist's signature stamped in gold.
    GoldStamped,
    /// A detective's notes, which only show where the light hits them.
    InvisibleInk,
    /// The five mana symbols are stamped all over it.
    Mana,
    /// The background glitters with tiny round discs.
    Confetti,
    /// Phyrexian symbols are laminated all over it.
    StepAndCompleat,
    /// With an emblem cut out of clear film that looks like broken glass.
    Embossed,
}

impl Finish {
    /// Whether the card counts as a foil, which it shows with a star in its last line. Art cards
    /// do not, not even with a stamped signature.
    pub fn is_foil(self) -> bool {
        !matches!(self, Self::Nonfoil | Self::GoldStamped)
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Nonfoil => "Non-foil",
            Self::Foil => "Traditional foil",
            Self::Etched => "Foil-etched",
            Self::Silver => "Silver foil",
            Self::SilverScroll => "Silver scroll foil",
            Self::DoubleRainbow => "Double rainbow foil",
            Self::Fracture => "Fracture foil",
            Self::Facet => "Facet foil",
            Self::Galaxy => "Galaxy foil",
            Self::Singularity => "Singularity foil",
            Self::Halo => "Halo foil",
            Self::Dragonscale => "Dragonscale foil",
            Self::Surge => "Surge foil",
            Self::Textured => "Textured foil",
            Self::Cosmic => "Cosmic foil",
            Self::NeonInk => "Neon ink foil",
            Self::Raised => "Raised foil",
            Self::OilSlick => "Oil slick raised foil",
            Self::Gold => "Gold foil",
            Self::GleamingGold => "Gleaming gold foil",
            Self::Signed => "Hand-signed foil",
            Self::StampedFoil => "Foil-stamped signature",
            Self::GoldStamped => "Gold-stamped signature",
            Self::InvisibleInk => "Invisible ink foil",
            Self::Mana => "Mana foil",
            Self::Confetti => "Confetti foil",
            Self::StepAndCompleat => "Step-and-compleat foil",
            Self::Embossed => "Embossed foil",
        }
    }
}

/// A print sheet: every position holds a card, and commoner cards hold more positions.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Sheet {
    pub name: String,
    pub collation: Collation,
    /// Indices into [`Product::cards`], row by row.
    pub positions: Vec<usize>,
}

/// Some number of cards in a pack that are filled the same way.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Slot {
    pub label: String,
    pub count: usize,
    /// Each card in the slot comes from one of these, picked by weight. There are none if the
    /// draws of another slot give it its cards.
    pub draws: Vec<Draw>,
    /// For slots that are not filled card by card. Each list stands for some of the cards, and
    /// one of its entries says where those come from. The weight of a draw is then how many
    /// cards it gives on average.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub splits: Vec<Vec<Split>>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Draw {
    /// Index into [`Product::sheets`].
    pub sheet: usize,
    pub weight: f64,
    pub finish: Finish,
    /// Print run, for individually numbered cards.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub numbered: Option<u32>,
    /// The weight is an educated guess rather than a published figure.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub estimate: bool,
    /// Its cards belong to this other slot. That is for cards that depend on those they are drawn
    /// together with, like a checklist that only comes with a certain card.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub slot: Option<usize>,
    /// Its cards do not lie with the others of their slot, but behind this one. If several draws
    /// name the same slot, their cards lie there in the order of the slots they belong to.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub behind: Option<usize>,
}

/// One of the ways to fill a slot, such as three cards from one run and two from another.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Split {
    pub weight: f64,
    /// An index into [`Slot::draws`] and a number of cards, in the order in which they lie.
    pub parts: Vec<(usize, usize)>,
}

/// One of the orders in which the slots can lie in a pack.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Order {
    pub weight: f64,
    /// Indices into [`Product::slots`], each of them once.
    pub slots: Vec<usize>,
}

/// One card as it came out of the pack.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Pull {
    /// Index into [`Product::cards`].
    pub card: usize,
    pub finish: Finish,
    /// Index into [`Product::slots`].
    pub slot: usize,
    /// It lies among the cards of other slots, like a foil that takes the place of a common.
    pub stray: bool,
    /// Serial number and print run.
    pub serial: Option<(u32, u32)>,
}

impl Slot {
    pub fn total_weight(&self) -> f64 {
        self.draws.iter().map(|draw| draw.weight).sum()
    }
}

/// Picks one of several things by weight.
fn pick(weights: impl Iterator<Item = f64>, rng: &mut impl Rng) -> usize {
    let weights: Vec<f64> = weights.collect();
    let mut roll = rng.random::<f64>() * weights.iter().sum::<f64>();
    for (i, weight) in weights.iter().enumerate() {
        if roll < *weight {
            return i;
        }
        roll -= weight;
    }
    weights.len() - 1
}

impl Product {
    /// The year in which it came out.
    pub fn year(&self) -> u32 {
        let (_, year) = self.released.split_once(' ').unwrap_or_default();
        year.parse().expect("released is a month and a year")
    }

    /// What the pack cost at the most, in cents. Its price is written for people, like "$3.99"
    /// or "$18 to $20".
    pub fn cost(&self) -> u64 {
        let amounts = self.price.split(|c: char| !c.is_ascii_digit() && c != '.');
        let dollars = amounts.filter_map(|amount| amount.parse::<f64>().ok());
        (100.0 * dollars.fold(0.0, f64::max)).round() as u64
    }

    /// Opens one pack. The first card is the one on top, whose front the player sees.
    pub fn open(&self, rng: &mut impl Rng) -> Vec<Pull> {
        self.deal(rng).into_iter().map(|(_, pull)| pull).collect()
    }

    /// The cards of one pack, and which draw each came from.
    pub(crate) fn deal(&self, rng: &mut impl Rng) -> Vec<(&Draw, Pull)> {
        let order = self.order(rng);
        let place = |slot| order.iter().position(|&other| other == slot);
        let mut pack = Vec::new();
        for &slot in &order {
            for (draw, card) in self.fill(&self.slots[slot], rng) {
                let slot = draw.slot.unwrap_or(slot);
                let behind = draw.behind.is_some();
                // Behind the slot in front of its own, a card is still with the others.
                let at_home = |behind| behind == slot || behind + 1 == slot;
                let pull = Pull {
                    card,
                    finish: draw.finish,
                    slot,
                    stray: draw.behind.is_some_and(|behind| !at_home(behind)),
                    serial: draw.numbered.map(|run| (rng.random_range(1..=run), run)),
                };
                pack.push((place(draw.behind.unwrap_or(slot)), behind, (draw, pull)));
            }
        }
        // Sorting keeps the order of equals: the cards of a slot, and then those behind it.
        pack.sort_by_key(|&(place, behind, _)| (place, behind));
        pack.into_iter().map(|(.., card)| card).collect()
    }

    /// The cards of one slot, and which of its draws each came from.
    fn fill<'a>(&self, slot: &'a Slot, rng: &mut impl Rng) -> Vec<(&'a Draw, usize)> {
        if slot.draws.is_empty() {
            return Vec::new();
        }
        if !slot.splits.is_empty() {
            let mut cards = Vec::new();
            for splits in &slot.splits {
                let split = pick(splits.iter().map(|split| split.weight), rng);
                for &(draw, count) in &splits[split].parts {
                    let draw = &slot.draws[draw];
                    let drawn = self.sheets[draw.sheet].draw(count, rng);
                    cards.extend(drawn.into_iter().map(|card| (draw, card)));
                }
            }
            return cards;
        }
        let weights = || slot.draws.iter().map(|draw| draw.weight);
        let picks: Vec<usize> = (0..slot.count).map(|_| pick(weights(), rng)).collect();
        // Cards off the same sheet have to be drawn together, because neighbours on it can
        // belong together.
        let mut drawn = Vec::new();
        for (i, draw) in slot.draws.iter().enumerate() {
            let count = picks.iter().filter(|&&pick| pick == i).count();
            drawn.push(self.sheets[draw.sheet].draw(count, rng).into_iter());
        }
        let next = |pick: usize| Some((&slot.draws[pick], drawn[pick].next()?));
        picks.into_iter().filter_map(next).collect()
    }

    /// In which order the slots lie in one pack.
    fn order(&self, rng: &mut impl Rng) -> Vec<usize> {
        if self.orders.is_empty() {
            return (0..self.slots.len()).collect();
        }
        self.orders[pick(self.orders.iter().map(|order| order.weight), rng)]
            .slots
            .clone()
    }
}

impl Sheet {
    /// Takes cards off the sheet, as indices into [`Product::cards`].
    fn draw(&self, count: usize, rng: &mut impl Rng) -> Vec<usize> {
        let mut cards = self.collation.draw(self.positions.len(), count, rng);
        for card in &mut cards {
            *card = self.positions[*card];
        }
        cards
    }
}

#[cfg(test)]
mod tests {
    use rand::{SeedableRng as _, rngs::StdRng};

    use super::*;
    use crate::catalog;

    /// Two runs of commons, a rare and a last card. In one pack of four, a foil takes the place
    /// of a common, and lies between the rare and the last card. What is at the very end depends
    /// on whether there is a foil.
    fn small_booster() -> Product {
        let card = |number: usize| Card {
            image: ImageRef::common_back(),
            name: String::new(),
            set: String::new(),
            number: number.to_string(),
            rarity: Rarity::Common,
            artist: String::new(),
            treatment: String::new(),
            language: String::new(),
            double_faced: false,
            back: None,
            white_border: false,
            old_frame: false,
        };
        let sheet = |positions: std::ops::Range<usize>| Sheet {
            name: String::new(),
            collation: Collation::Sequential,
            positions: positions.collect(),
        };
        let draw = |sheet, weight, finish, behind| Draw {
            sheet,
            weight,
            finish,
            numbered: None,
            estimate: false,
            slot: None,
            behind,
        };
        let commons = Slot {
            label: "Commons".to_owned(),
            count: 5,
            draws: vec![
                draw(0, 3.0, Finish::Nonfoil, None),
                draw(1, 1.75, Finish::Nonfoil, None),
                draw(2, 0.25, Finish::Foil, Some(1)),
                Draw {
                    slot: Some(2),
                    ..draw(5, 0.75, Finish::Nonfoil, None)
                },
                Draw {
                    slot: Some(2),
                    ..draw(6, 0.25, Finish::Nonfoil, None)
                },
            ],
            splits: vec![
                vec![
                    Split {
                        weight: 3.0,
                        parts: vec![(0, 3), (1, 1), (3, 1)],
                    },
                    Split {
                        weight: 1.0,
                        parts: vec![(2, 1), (0, 3), (4, 1)],
                    },
                ],
                vec![Split {
                    weight: 1.0,
                    parts: vec![(1, 1)],
                }],
            ],
        };
        let rare = Slot {
            label: "Rare and a last card".to_owned(),
            count: 2,
            draws: vec![
                draw(3, 1.0, Finish::Nonfoil, None),
                draw(4, 1.0, Finish::Nonfoil, Some(1)),
            ],
            splits: vec![vec![Split {
                weight: 1.0,
                parts: vec![(0, 1), (1, 1)],
            }]],
        };
        let end = Slot {
            label: "The very end".to_owned(),
            count: 1,
            draws: Vec::new(),
            splits: Vec::new(),
        };
        Product {
            id: String::new(),
            set: String::new(),
            kind: String::new(),
            released: String::new(),
            price: String::new(),
            contents: String::new(),
            wrapper: Wrapper {
                picture: String::new(),
                credit: String::new(),
            },
            notes: Vec::new(),
            sources: Vec::new(),
            cards: (0..70).map(card).collect(),
            sheets: (0..7).map(|i| sheet(i * 10..i * 10 + 10)).collect(),
            slots: vec![commons, rare, end],
            orders: Vec::new(),
            omens: Vec::new(),
        }
    }

    #[test]
    fn a_pack_costs_the_highest_amount_named() {
        for (price, cents) in [("$3.99", 399), ("$18 to $20", 2000), ("about $4", 400)] {
            let booster = Product {
                price: price.to_owned(),
                ..small_booster()
            };
            assert_eq!(booster.cost(), cents, "{price}");
        }
    }

    #[test]
    fn a_split_fills_a_slot_from_several_runs() {
        let booster = small_booster();
        let mut rng = StdRng::seed_from_u64(1);
        let packs = 20_000;
        let mut foils = 0;
        for _ in 0..packs {
            let pack = booster.open(&mut rng);
            // Which tens a card is in says which sheet it came from.
            let sheets: Vec<usize> = pack.iter().map(|pull| pull.card / 10).collect();
            let slots: Vec<usize> = pack.iter().map(|pull| pull.slot).collect();
            if sheets.contains(&2) {
                assert_eq!(sheets, [0, 0, 0, 1, 3, 2, 4, 6]);
                assert_eq!(
                    slots,
                    [0, 0, 0, 0, 1, 0, 1, 2],
                    "the foil still counts as a common"
                );
                foils += 1;
            } else {
                assert_eq!(sheets, [0, 0, 0, 1, 1, 3, 4, 5]);
                assert_eq!(slots, [0, 0, 0, 0, 0, 1, 1, 2]);
            }
        }
        let share = f64::from(foils) / f64::from(packs);
        assert!((share - 0.25).abs() < 0.015, "{share}");
        // A quarter of a foil per pack, and there are ten different ones.
        assert!((booster.copies_per_pack(25, Finish::Foil) - 0.025).abs() < 1e-12);
        assert!((booster.copies_per_pack(5, Finish::Nonfoil) - 0.3).abs() < 1e-12);
        assert!((booster.copies_per_pack(55, Finish::Nonfoil) - 0.075).abs() < 1e-12);
        // What a slot gives away does not count for its own odds, but for those of the other.
        for slot in 0..3 {
            let chances = booster.slot_odds(slot).into_iter().map(|kind| kind.chance);
            assert!((chances.sum::<f64>() - 1.0).abs() < 1e-12, "slot {slot}");
        }
    }

    fn cards() -> Vec<Card> {
        let products = catalog().into_iter();
        products.flat_map(|product| product.cards).collect()
    }

    #[test]
    fn every_card_has_a_picture_of_its_back() {
        // Scryfall lists this address nowhere. It was found by trying.
        let common = "https://backs.scryfall.io/large/0/a/0aeebaf5-8c7d-4636-9e82-8c27447861f7.jpg";
        for card in cards() {
            let (front, back) = (card.image.url(), card.back().url());
            let expected = match &card.back {
                Some(id) => common
                    .replace("0/a/", &format!("{}/{}/", &id[..1], &id[1..2]))
                    .replace(COMMON_BACK, id),
                None if card.double_faced => front.replace("/front/", "/back/"),
                None => common.to_owned(),
            };
            assert_eq!(back, expected, "{}", card.name);
            assert_ne!(card.back(), card.image, "{}", card.name);
        }
    }

    #[test]
    fn only_cards_with_two_pictures_have_their_own_back() {
        let known = [
            ("ECL", "7", "a card that transforms", Side::Back),
            ("ECL", "347", "a reversible card", Side::Back),
            ("TEOC", "15", "a double-faced token", Side::Back),
            ("LEA", "232", "a normal card", Side::Apart),
            ("TDM", "21", "an adventure, or omen", Side::Apart),
            ("SOS", "13", "a card with a prepare spell", Side::Apart),
            ("TTDM", "1", "a token", Side::Apart),
            ("AFRA", "1", "an art card", Side::Apart),
        ];
        let cards = cards();
        for (set, number, kind, side) in known {
            let mut cards = cards.iter();
            let card = cards.find(|card| (&*card.set, &*card.number) == (set, number));
            assert_eq!(card.unwrap().back().side, side, "{kind}");
        }
        let mut reversible = cards.iter().filter(|card| card.treatment == "Reversible");
        assert!(reversible.all(|card| card.double_faced));
    }
}
