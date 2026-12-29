//! Turns the hand-written `products/*.toml` into the `data/*.json` the app ships with.
//!
//! Run it from the workspace root after editing a product: `cargo run -p mishrip-fetch`.
//! Card lists come from Scryfall and are kept in `target/scryfall` for a day, which is how
//! often Scryfall updates them.
//!
//! `cargo run -p mishrip-fetch -- oracle` only looks for the packs of oracle mode again. It leaves
//! all else in `data` as it is, and needs no network.

use std::collections::{BTreeMap, HashMap};
use std::error::Error;
use std::fs;
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
use std::thread;
use std::time::Duration;

use mishrip_core::{
    COMMON_BACK, Card, Collation, Draw, Finish, Flaw, ImageRef, Omen, Order, Product, Rarity,
    Sheet, Side, Slot, Source, Split, USER_AGENT, Wrapper,
};
use serde::Deserialize;

type Result<T> = std::result::Result<T, Box<dyn Error>>;

const PICTURES: &str = "crates/app/assets/packs";
const CACHE: &str = "target/scryfall";
const CACHE_LIFETIME: Duration = Duration::from_secs(24 * 60 * 60);
/// Scryfall allows two searches a second.
const PAUSE: Duration = Duration::from_millis(600);

fn main() -> Result<()> {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let only_oracle = match &arguments[..] {
        [] => false,
        [what] if what == "oracle" => true,
        _ => return Err("usage: mishrip-fetch [oracle]".into()),
    };
    let mut library = Library::default();
    let mut files: Vec<_> = fs::read_dir("products")?.collect::<std::io::Result<_>>()?;
    files.sort_by_key(|file| file.file_name());
    fs::create_dir_all("data")?;
    for file in files {
        let path = file.path();
        let mut recipe: Recipe = toml::from_str(&fs::read_to_string(&path)?)
            .map_err(|error| format!("{}: {error}", path.display()))?;
        let (id, wishes) = (recipe.id.clone(), std::mem::take(&mut recipe.oracle));
        let file = format!("data/{id}.json");
        let mut product = match only_oracle {
            true => serde_json::from_str(&fs::read_to_string(&file)?)?,
            false => recipe
                .cook(&mut library)
                .map_err(|error| format!("{id}: {error}"))?,
        };
        product.omens = Vec::new();
        for wish in &wishes {
            let omen = wish.look_for(&product).map_err(|error| {
                let Wish { set, number, .. } = wish;
                format!("{id}: oracle, {set} {number}: {error}")
            })?;
            product.omens.push(omen);
        }
        let (cards, sheets) = (product.cards.len(), product.sheets.len());
        // One card per line keeps diffs readable.
        let json = serde_json::to_string(&product)?.replace("},{", "},\n{") + "\n";
        fs::write(file, json)?;
        println!("{id}: {cards} cards on {sheets} sheets");
    }
    Ok(())
}

// --- The TOML files -------------------------------------------------------------

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Recipe {
    id: String,
    set: String,
    kind: String,
    released: String,
    price: String,
    contents: String,
    notes: Vec<String>,
    wrapper: Wrapper,
    sources: Vec<Source>,
    /// What to call the special versions on the `run` or `striped` sheets.
    #[serde(default)]
    treatments: Vec<Treatment>,
    #[serde(default)]
    misprints: Vec<Misprint>,
    sheets: Vec<SheetRecipe>,
    slots: Vec<SlotRecipe>,
    #[serde(default)]
    orders: Vec<OrderRecipe>,
    /// The cards that oracle mode shows, each in a pack of its own.
    oracle: Vec<Wish>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Wish {
    set: String,
    number: String,
    #[serde(default)]
    finish: Finish,
    /// Like that of a [`Group`].
    #[serde(default)]
    language: String,
    flaw: Option<Flaw>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Treatment {
    set: String,
    /// See [`Group::numbers`].
    numbers: String,
    name: String,
}

/// A card that looks different where it is on the sheet for a second time. Scryfall lists it
/// only once.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Misprint {
    /// What stands for it on a `run` or `striped` sheet: "72m".
    cell: String,
    set: String,
    /// The collector number of the card as it should be.
    number: String,
    name: String,
    flaw: Flaw,
}

/// Either `groups` of cards in no particular order, or cards in the order in which they are
/// printed: a `run` that is cut row by row, or the grid of a `striped` sheet.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SheetRecipe {
    name: String,
    #[serde(default)]
    groups: Vec<Group>,
    /// Which cards of the groups are printed side by side: "196-227 197-260".
    pairs: Option<String>,
    /// The set that the numbers in `run` or `striped` belong to. For a card of another set,
    /// that goes in front: "takh/5".
    set: Option<String>,
    run: Option<String>,
    striped: Option<String>,
    /// The narrowest and the widest strip that come off a `striped` sheet.
    strips: Option<(usize, usize)>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Group {
    set: String,
    /// "Japanese", to get cards in that language that Scryfall also lists in English.
    #[serde(default)]
    language: String,
    /// Collector numbers: "306", "158a", "1-266", or several of these with commas.
    numbers: String,
    rarity: Option<Rarity>,
    /// Positions each card takes up on the sheet.
    #[serde(default = "one")]
    copies: usize,
    /// How many cards there should be, so a wrong range cannot slip through.
    expect: usize,
    #[serde(default)]
    treatment: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SlotRecipe {
    label: String,
    count: usize,
    /// None if the cards come with those of another slot.
    #[serde(default)]
    draws: Vec<DrawRecipe>,
    /// See [`Slot::splits`].
    #[serde(default)]
    splits: Vec<Vec<SplitRecipe>>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct DrawRecipe {
    sheet: String,
    /// 1 if left out. With `splits`, it follows from those.
    weight: Option<f64>,
    #[serde(default)]
    finish: Finish,
    numbered: Option<u32>,
    #[serde(default)]
    estimate: bool,
    /// The label of the slot that these cards belong to, if it is another one.
    slot: Option<String>,
    /// The label of the slot behind which these cards lie, if not in their own.
    behind: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SplitRecipe {
    weight: f64,
    /// How many cards come from which sheet: "3 common A, 7 common B".
    cards: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct OrderRecipe {
    weight: f64,
    /// The labels of all slots.
    slots: Vec<String>,
}

fn one() -> usize {
    1
}

impl Recipe {
    fn cook(self, library: &mut Library) -> Result<Product> {
        let mut cards = Cards::default();
        let sheets = self
            .sheets
            .iter()
            .map(|sheet| {
                sheet
                    .cook(library, &self.treatments, &self.misprints, &mut cards)
                    .map_err(|error| format!("sheet \"{}\": {error}", sheet.name).into())
            })
            .collect::<Result<Vec<Sheet>>>()?;

        let slots = self.slots.iter().map(|slot| {
            let slot_error = |error| format!("slot \"{}\": {error}", slot.label).into();
            slot.cook(&sheets, &self.slots).map_err(slot_error)
        });
        let slots = slots.collect::<Result<Vec<Slot>>>()?;
        for (i, slot) in slots.iter().enumerate() {
            let mut draws = slots.iter().flat_map(|slot| &slot.draws);
            if draws.any(|draw| draw.slot == Some(i)) != slot.draws.is_empty() {
                let label = &slot.label;
                return Err(format!("\"{label}\" needs either draws or another slot's").into());
            }
        }

        let orders = self.orders.iter().map(|order| order.cook(&slots));
        let orders = orders.collect::<Result<_>>()?;

        let picture = &self.wrapper.picture;
        if !Path::new(PICTURES).join(picture).is_file() {
            return Err(format!("there is no {picture} in {PICTURES}").into());
        }
        Ok(Product {
            id: self.id,
            set: self.set,
            kind: self.kind,
            released: self.released,
            price: self.price,
            contents: self.contents,
            wrapper: self.wrapper,
            notes: self.notes,
            sources: self.sources,
            cards: cards.list,
            sheets,
            slots,
            orders,
            omens: Vec::new(),
        })
    }
}

impl Wish {
    /// Finds the first pack with this card in it that does not stand for another one already.
    fn look_for(&self, product: &Product) -> Result<Omen> {
        const MOST: u64 = 20_000_000;
        const WORKERS: usize = 8;
        let cards = product.cards.iter().enumerate();
        let cards: Vec<usize> = cards
            .filter(|(_, card)| self.is(card))
            .map(|(i, _)| i)
            .collect();
        let &[card] = &cards[..] else {
            return Err(format!("{} cards are like that", cards.len()).into());
        };
        if product.copies_per_pack(card, self.finish) == 0.0 {
            return Err("it has another finish".into());
        }
        let is_taken = |seed: u64| product.omens.iter().any(|omen| omen.seed == seed);
        let first = AtomicU64::new(MOST);
        thread::scope(|scope| {
            for worker in 1..=WORKERS as u64 {
                let (first, is_taken) = (&first, &is_taken);
                scope.spawn(move || {
                    for seed in (worker..).step_by(WORKERS) {
                        if seed >= first.load(Ordering::Relaxed) {
                            return;
                        }
                        let omen = product.foretell(seed, card, self.finish);
                        if omen.is_some() && !is_taken(seed) {
                            first.fetch_min(seed, Ordering::Relaxed);
                        }
                    }
                });
            }
        });
        let omen = product.foretell(first.into_inner(), card, self.finish);
        omen.ok_or_else(|| "no pack has it".into())
    }

    fn is(&self, card: &Card) -> bool {
        card.set.eq_ignore_ascii_case(&self.set)
            && card.number == self.number
            && card.language == self.language
            && card.image.flaw == self.flaw
    }
}

impl SlotRecipe {
    fn cook(&self, sheets: &[Sheet], slots: &[SlotRecipe]) -> Result<Slot> {
        let splits = self.splits(slots)?;
        let index = |label: &String| {
            let slot = slots.iter().position(|slot| slot.label == *label);
            slot.ok_or_else(|| format!("no slot named \"{label}\""))
        };
        let mut draws = Vec::new();
        for (i, draw) in self.draws.iter().enumerate() {
            let sheet = sheets.iter().position(|sheet| sheet.name == draw.sheet);
            let weight = match draw.weight {
                Some(_) if !splits.is_empty() => {
                    return Err("a draw has a weight, but the splits already say it".into());
                }
                None if !splits.is_empty() => splits.iter().map(|s| average(s, i)).sum(),
                weight => weight.unwrap_or(1.0),
            };
            if weight <= 0.0 {
                return Err(format!("nothing is ever drawn from \"{}\"", draw.sheet).into());
            }
            draws.push(Draw {
                sheet: sheet.ok_or_else(|| format!("no sheet named \"{}\"", draw.sheet))?,
                weight,
                finish: draw.finish,
                numbered: draw.numbered,
                estimate: draw.estimate,
                slot: draw.slot.as_ref().map(index).transpose()?,
                behind: draw.behind.as_ref().map(index).transpose()?,
            });
        }
        Ok(Slot {
            label: self.label.clone(),
            count: self.count,
            draws,
            splits,
        })
    }

    fn splits(&self, slots: &[SlotRecipe]) -> Result<Vec<Vec<Split>>> {
        let lists = self.splits.iter().map(|list| {
            let list = list.iter().map(|split| split.cook(&self.draws));
            list.collect::<Result<Vec<Split>>>()
        });
        let lists = lists.collect::<Result<Vec<_>>>()?;
        if lists.is_empty() {
            let given_away = self.draws.iter().any(|draw| draw.slot.is_some());
            return if given_away {
                Err("only splits can have cards of another slot".into())
            } else {
                Ok(lists)
            };
        }
        // Every pack has to have the right number of cards, in this slot and in those that get
        // cards from it.
        for slot in slots {
            let gets_card =
                |draw: &DrawRecipe| draw.slot.as_ref().unwrap_or(&self.label) == &slot.label;
            if slot.label != self.label && !self.draws.iter().any(gets_card) {
                continue;
            }
            let count = |split: &Split| {
                let parts = split
                    .parts
                    .iter()
                    .filter(|part| gets_card(&self.draws[part.0]));
                parts.map(|part| part.1).sum::<usize>()
            };
            let mut total = 0;
            for list in &lists {
                let cards = list.first().map_or(0, count);
                if list.iter().any(|split| count(split) != cards) {
                    return Err("splits of the same cards differ in their number".into());
                }
                total += cards;
            }
            let SlotRecipe { label, count, .. } = slot;
            if total != *count {
                let error = format!("the splits have {total} cards for \"{label}\", not {count}");
                return Err(error.into());
            }
        }
        Ok(lists)
    }
}

/// How many cards one of the draws gives on average.
fn average(splits: &[Split], draw: usize) -> f64 {
    let total: f64 = splits.iter().map(|split| split.weight).sum();
    let cards = |split: &Split| {
        let parts = split.parts.iter().filter(|part| part.0 == draw);
        parts.map(|part| part.1).sum::<usize>() as f64
    };
    splits.iter().map(|s| s.weight * cards(s)).sum::<f64>() / total
}

impl SplitRecipe {
    fn cook(&self, draws: &[DrawRecipe]) -> Result<Split> {
        let mut parts = Vec::new();
        for part in self.cards.split(", ") {
            let (count, sheet) = part
                .split_once(' ')
                .ok_or_else(|| format!("\"{part}\" is no number of cards from a sheet"))?;
            let draw = draws.iter().position(|draw| draw.sheet == sheet);
            let draw = draw.ok_or_else(|| format!("no draw from \"{sheet}\""))?;
            parts.push((draw, count.parse()?));
        }
        Ok(Split {
            weight: self.weight,
            parts,
        })
    }
}

impl OrderRecipe {
    fn cook(&self, slots: &[Slot]) -> Result<Order> {
        let mut places = Vec::new();
        for label in &self.slots {
            let slot = slots.iter().position(|slot| slot.label == *label);
            let slot = slot.ok_or_else(|| format!("no slot named \"{label}\""))?;
            if places.contains(&slot) {
                return Err(format!("an order has \"{label}\" twice").into());
            }
            places.push(slot);
        }
        if places.len() != slots.len() {
            return Err("an order leaves out a slot".into());
        }
        Ok(Order {
            weight: self.weight,
            slots: places,
        })
    }
}

impl SheetRecipe {
    fn cook(
        &self,
        library: &mut Library,
        treatments: &[Treatment],
        misprints: &[Misprint],
        cards: &mut Cards,
    ) -> Result<Sheet> {
        let mut positions = Vec::new();
        for group in &self.groups {
            for card in group.cook(library)? {
                let index = cards.add(card);
                positions.extend(std::iter::repeat_n(index, group.copies));
            }
        }

        let mut collation = Collation::Shuffled;
        if let Some(pairs) = &self.pairs {
            positions = pair_up(positions, pairs, cards)?;
            collation = Collation::Paired;
        }
        if let Some(grid) = self.striped.as_ref().or(self.run.as_ref()) {
            let set = self.set.as_deref().ok_or("printed cards need a `set`")?;
            let rows: Vec<Vec<&str>> = grid
                .lines()
                .map(|line| line.split_whitespace().collect::<Vec<_>>())
                .filter(|row| !row.is_empty())
                .collect();
            for card in rows.concat() {
                let (set, number) = card.split_once('/').unwrap_or((set, card));
                if let Some(misprint) = misprints.iter().find(|m| m.set == set && m.cell == number)
                {
                    let mut card = library
                        .card(set, &misprint.number)?
                        .to_card(&misprint.name)?;
                    card.image.flaw = Some(misprint.flaw);
                    positions.push(cards.add(card));
                    continue;
                }
                let mut treatments = treatments.iter();
                let special = treatments.find(|t| t.set == set && lists(&t.numbers, number));
                let treatment = special.map_or("", |special| &special.name);
                positions.push(cards.add(library.card(set, number)?.to_card(treatment)?));
            }
            collation = Collation::Sequential;
            if self.striped.is_some() {
                let strips = self.strips.ok_or("a striped sheet needs its `strips`")?;
                let columns = rows.first().map_or(0, Vec::len);
                if rows.iter().any(|row| row.len() != columns) {
                    return Err("rows of the grid differ in length".into());
                }
                collation = Collation::Striped { columns, strips };
            }
        }
        if positions.is_empty() {
            return Err("no cards".into());
        }
        Ok(Sheet {
            name: self.name.clone(),
            collation,
            positions,
        })
    }
}

/// Puts the cards of a sheet in the order that `pairs` gives, each of them once.
fn pair_up(mut left: Vec<usize>, pairs: &str, cards: &Cards) -> Result<Vec<usize>> {
    let mut ordered = Vec::new();
    for pair in pairs.split_whitespace() {
        let (a, b) = pair
            .split_once('-')
            .ok_or_else(|| format!("{pair} is no pair"))?;
        let mut take = |number| {
            let place = left
                .iter()
                .position(|&card| cards.list[card].number == number)
                .ok_or_else(|| format!("{number} is not on the sheet, or in two pairs"))?;
            Ok::<_, String>(left.swap_remove(place))
        };
        let (a, b) = (take(a)?, take(b)?);
        if cards.list[a].treatment != cards.list[b].treatment {
            return Err(format!("{pair} are not the same kind of card").into());
        }
        ordered.extend([a, b]);
    }
    match left.first() {
        Some(&card) => Err(format!("{} is in no pair", cards.list[card].number).into()),
        None => Ok(ordered),
    }
}

impl Group {
    fn cook(&self, library: &mut Library) -> Result<Vec<Card>> {
        let found: Vec<Card> = library
            .set(&self.set, &self.language)?
            .iter()
            .filter(|card| self.contains(card))
            .map(|card| card.to_card(&self.treatment))
            .collect::<Result<_>>()?;
        if found.len() == self.expect {
            return Ok(found);
        }
        Err(format!(
            "{} {} {:?} has {} cards, expected {}",
            self.set,
            self.numbers,
            self.rarity,
            found.len(),
            self.expect
        )
        .into())
    }

    fn contains(&self, card: &ScryfallCard) -> bool {
        lists(&self.numbers, &card.collector_number)
            && self.rarity.is_none_or(|rarity| rarity == card.rarity())
    }
}

/// Whether a collector number is among some others, as in [`Group::numbers`].
fn lists(numbers: &str, number: &str) -> bool {
    numbers.split(',').map(str::trim).any(|range| {
        // Variants such as "158a" are not numbers, and are never part of a range.
        let in_range = range.split_once('-').is_some_and(|(first, last)| {
            let numbers = [first, number, last].map(str::parse::<u32>);
            matches!(numbers, [Ok(first), Ok(n), Ok(last)] if (first..=last).contains(&n))
        });
        range == number || in_range
    })
}

/// The product's card list, with each printing listed once.
#[derive(Default)]
struct Cards {
    list: Vec<Card>,
    index: HashMap<ImageRef, usize>,
}

impl Cards {
    fn add(&mut self, card: Card) -> usize {
        *self.index.entry(card.image.clone()).or_insert_with(|| {
            self.list.push(card);
            self.list.len() - 1
        })
    }
}

// --- Scryfall --------------------------------------------------------------------

/// The few fields of Scryfall's card objects that matter here.
#[derive(Clone, Deserialize, serde::Serialize)]
struct ScryfallCard {
    id: String,
    lang: String,
    name: String,
    set: String,
    collector_number: String,
    rarity: String,
    layout: String,
    border_color: String,
    /// The year in which this frame was new, or "future".
    frame: String,
    /// Missing on reversible cards, whose faces have one each.
    #[serde(default)]
    type_line: String,
    #[serde(default)]
    artist: String,
    #[serde(default)]
    image_uris: BTreeMap<String, String>,
    #[serde(default)]
    card_faces: Vec<ScryfallFace>,
    /// Missing on cards that have a picture on each side.
    card_back_id: Option<String>,
}

#[derive(Clone, Deserialize, serde::Serialize)]
struct ScryfallFace {
    #[serde(default)]
    name: String,
    #[serde(default)]
    type_line: String,
    #[serde(default)]
    image_uris: BTreeMap<String, String>,
}

#[derive(PartialEq, Eq)]
enum Back<'a> {
    Common,
    /// The address of a second picture.
    Own(&'a str),
    /// Half of a larger card, which Scryfall keeps with its backs, under this id.
    Apart(&'a str),
}

impl ScryfallCard {
    fn rarity(&self) -> Rarity {
        let front = self.card_faces.first().map_or("", |face| &face.type_line);
        let type_line = Some(self.type_line.as_str()).filter(|line| !line.is_empty());
        let type_line = type_line.unwrap_or(front);
        match (self.layout.as_str(), self.rarity.as_str()) {
            ("token" | "double_faced_token" | "emblem" | "art_series", _) => Rarity::Extra,
            // Scryfall lists the Poison Counter like a card to play with.
            _ if type_line == "Card" => Rarity::Extra,
            // Scryfall calls it "special", like the Invocations. Boosters have it in place of a
            // common.
            (_, "special") if self.name == "The Prismatic Piper" => Rarity::Common,
            // One of the timeshifted cards is a basic land.
            (_, "special") => Rarity::Special,
            _ if type_line.starts_with("Basic ") => Rarity::Land,
            (_, "common") => Rarity::Common,
            (_, "uncommon") => Rarity::Uncommon,
            (_, "rare") => Rarity::Rare,
            _ => Rarity::Mythic,
        }
    }

    fn image_url(&self) -> Option<&String> {
        let front = self.card_faces.first().map(|face| &face.image_uris);
        let images = Some(&self.image_uris).filter(|images| !images.is_empty());
        images.or(front)?.get("display")
    }

    /// The picture on the back, if the card has one of its own there.
    fn back(&self) -> Result<Back<'_>> {
        // Adventures and the like have a second face as well, but on the same picture.
        let second = self.card_faces.get(1);
        let picture = second.and_then(|face| face.image_uris.get("display"));
        match (picture, self.card_back_id.as_deref()) {
            (None, Some(COMMON_BACK)) => Ok(Back::Common),
            (None, Some(id)) if self.layout == "meld" => Ok(Back::Apart(id)),
            // On art cards of newer sets it only says "Reverse face not yet available".
            (Some(_), None) if self.layout == "art_series" => Ok(Back::Common),
            (Some(url), None) => Ok(Back::Own(url)),
            _ => Err(format!("{} {} has an unknown back", self.set, self.collector_number).into()),
        }
    }

    fn image_ref(&self) -> Result<ImageRef> {
        let missing = || format!("{} {} has no image", self.set, self.collector_number);
        let url = self.image_url().ok_or_else(missing)?;
        let version = url.rsplit_once('?').map_or("", |(_, version)| version);
        let image = ImageRef {
            id: self.id.clone(),
            version: version.parse()?,
            side: Side::Front,
            flaw: None,
        };
        // The app rebuilds addresses from the id, so make sure that still works.
        if *url != image.url() {
            return Err(format!("Scryfall changed its image addresses: {url}").into());
        }
        Ok(image)
    }

    /// Empty for English, because the app only points out other languages.
    fn language(&self) -> Result<&str> {
        match self.lang.as_str() {
            "en" => Ok(""),
            "ja" => Ok("Japanese"),
            "it" => Ok("Italian"),
            "grc" => Ok("Ancient Greek"),
            "ph" => Ok("Phyrexian"),
            // Scryfall's code for Elvish letters, which on the One Ring spell something else.
            "qya" if self.set == "ltr" => Ok("the Black Speech"),
            "qya" => Ok("Quenya"),
            "tlh" => Ok("Klingon"),
            // There is no code for this one, so Scryfall made it up.
            "dw" => Ok("Dwarvish"),
            code => Err(format!("{} is in an unknown language: {code}", self.name).into()),
        }
    }

    fn to_card(&self, treatment: &str) -> Result<Card> {
        // Art cards repeat one name on both sides. Other names stay as they are.
        let name = match &self.card_faces[..] {
            [front, back] if front.name == back.name => &front.name,
            _ => &self.name,
        };
        let back = self.back()?;
        let card = Card {
            image: self.image_ref()?,
            name: name.clone(),
            set: self.set.to_uppercase(),
            number: self.collector_number.clone(),
            rarity: self.rarity(),
            artist: self.artist.clone(),
            treatment: treatment.to_owned(),
            language: self.language()?.to_owned(),
            double_faced: back != Back::Common,
            back: match back {
                Back::Apart(id) => Some(id.to_owned()),
                _ => None,
            },
            white_border: self.border_color == "white",
            old_frame: self.frame != "2015",
        };
        // The app rebuilds this address, too.
        if let Back::Own(url) = back
            && url != card.back().url()
        {
            return Err(format!("Scryfall changed its image addresses: {url}").into());
        }
        Ok(card)
    }
}

/// Every set asked for so far, by its code and language.
#[derive(Default)]
struct Library {
    sets: HashMap<(String, String), Vec<ScryfallCard>>,
}

impl Library {
    /// The cards of a set. Without a `language`, each comes in English if it exists in English.
    fn set(&mut self, code: &str, language: &str) -> Result<&[ScryfallCard]> {
        let key = (code.to_owned(), language.to_owned());
        if !self.sets.contains_key(&key) {
            self.sets.insert(key.clone(), load_set(code, language)?);
        }
        Ok(&self.sets[&key])
    }

    fn card(&mut self, set: &str, number: &str) -> Result<&ScryfallCard> {
        self.set(set, "")?
            .iter()
            .find(|card| card.collector_number == number)
            .ok_or_else(|| format!("{set} has no card {number}").into())
    }
}

fn load_set(code: &str, language: &str) -> Result<Vec<ScryfallCard>> {
    let (file, query) = if language.is_empty() {
        (code.to_owned(), format!("set%3A{code}"))
    } else {
        let query = format!("set%3A{code}+lang%3A{language}&include_multilingual=true");
        (format!("{code}-{language}"), query)
    };
    let path = Path::new(CACHE).join(format!("{file}.json"));
    let age = fs::metadata(&path).and_then(|file| file.modified());
    if age.is_ok_and(|time| time.elapsed().is_ok_and(|age| age < CACHE_LIFETIME))
        // An older version may have left out what is needed now.
        && let Ok(cards) = serde_json::from_slice(&fs::read(&path)?)
    {
        return Ok(cards);
    }

    #[derive(Deserialize)]
    struct Page {
        data: Vec<ScryfallCard>,
        next_page: Option<String>,
    }
    println!("downloading {file} from Scryfall");
    let mut cards = Vec::new();
    let mut next = Some(format!(
        "https://api.scryfall.com/cards/search?q={query}&unique=prints&order=set\
         &include_extras=true&include_variations=true"
    ));
    while let Some(url) = next {
        let mut request = ehttp::Request::get(url);
        request.headers.insert("User-Agent", USER_AGENT);
        let response = ehttp::fetch_blocking(&request)?;
        if !response.ok {
            let (status, text) = (response.status, response.status_text);
            return Err(format!("Scryfall answered {status} {text} for {file}").into());
        }
        let page: Page = serde_json::from_slice(&response.bytes)?;
        cards.extend(page.data);
        next = page.next_page;
        thread::sleep(PAUSE);
    }
    fs::create_dir_all(CACHE)?;
    fs::write(path, serde_json::to_vec(&cards)?)?;
    Ok(cards)
}
