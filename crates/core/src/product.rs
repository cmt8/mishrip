use rand::{Rng, RngExt as _};
use serde::{Deserialize, Serialize};

use crate::Collation;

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
    pub slots: Vec<Slot>,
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
}

/// Scryfall's name for a picture, enough to rebuild its address.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct ImageRef {
    pub id: String,
    /// Changes when Scryfall replaces the scan, so stale copies are not reused.
    pub version: u64,
}

impl ImageRef {
    /// Where to download the card, at 672 x 936.
    pub fn url(&self) -> String {
        let (id, version) = (&self.id, self.version);
        let (a, b) = (&id[..1], &id[1..2]);
        format!("https://cards.scryfall.io/display/front/{a}/{b}/{id}.webp?{version}")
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
    SilverScroll,
    DoubleRainbow,
    Fracture,
    Facet,
    Galaxy,
    Singularity,
    Halo,
    Dragonscale,
    /// Art cards with the artist's signature stamped in gold.
    GoldStamped,
}

impl Finish {
    pub fn label(self) -> &'static str {
        match self {
            Self::Nonfoil => "Non-foil",
            Self::Foil => "Traditional foil",
            Self::SilverScroll => "Silver scroll foil",
            Self::DoubleRainbow => "Double rainbow foil",
            Self::Fracture => "Fracture foil",
            Self::Facet => "Facet foil",
            Self::Galaxy => "Galaxy foil",
            Self::Singularity => "Singularity foil",
            Self::Halo => "Halo foil",
            Self::Dragonscale => "Dragonscale foil",
            Self::GoldStamped => "Gold-stamped signature",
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
    /// Each card in the slot comes from one of these, picked by weight.
    pub draws: Vec<Draw>,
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
}

/// One card as it came out of the pack.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Pull {
    /// Index into [`Product::cards`].
    pub card: usize,
    pub finish: Finish,
    /// Index into [`Product::slots`].
    pub slot: usize,
    /// Serial number and print run.
    pub serial: Option<(u32, u32)>,
}

impl Slot {
    pub fn total_weight(&self) -> f64 {
        self.draws.iter().map(|draw| draw.weight).sum()
    }

    fn pick(&self, rng: &mut impl Rng) -> usize {
        let mut roll = rng.random::<f64>() * self.total_weight();
        for (i, draw) in self.draws.iter().enumerate() {
            if roll < draw.weight {
                return i;
            }
            roll -= draw.weight;
        }
        self.draws.len() - 1
    }
}

impl Product {
    /// Opens one pack. Cards come out in slot order.
    pub fn open(&self, rng: &mut impl Rng) -> Vec<Pull> {
        let mut pack = Vec::new();
        for (slot_index, slot) in self.slots.iter().enumerate() {
            let picks: Vec<usize> = (0..slot.count).map(|_| slot.pick(rng)).collect();
            for (i, draw) in slot.draws.iter().enumerate() {
                let count = picks.iter().filter(|&&pick| pick == i).count();
                let sheet = &self.sheets[draw.sheet];
                for position in sheet.collation.draw(sheet.positions.len(), count, rng) {
                    pack.push(Pull {
                        card: sheet.positions[position],
                        finish: draw.finish,
                        slot: slot_index,
                        serial: draw.numbered.map(|run| (rng.random_range(1..=run), run)),
                    });
                }
            }
        }
        pack
    }
}
