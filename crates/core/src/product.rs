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
    /// The other side has a picture of its own instead of the common back.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub double_faced: bool,
}

/// Scryfall's `card_back_id` for the back that Magic cards have had since 1993.
pub const COMMON_BACK: &str = "0aeebaf5-8c7d-4636-9e82-8c27447861f7";

impl Card {
    /// The picture on the other side.
    ///
    /// Tokens and art cards get the common back, although real ones do not have it: tokens are
    /// printed back to back, and Scryfall has no pictures of the backs of newer art cards.
    pub fn back(&self) -> ImageRef {
        if self.double_faced {
            ImageRef {
                side: Side::Back,
                ..self.image.clone()
            }
        } else {
            ImageRef::common_back()
        }
    }
}

/// Scryfall's name for a picture, enough to rebuild its address.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct ImageRef {
    pub id: String,
    /// Changes when Scryfall replaces the scan, so stale copies are not reused. Scryfall gives
    /// none for the common back, so it is 0 there.
    pub version: u64,
    /// Not in `data/`, which only names fronts. [`Card::back`] makes the others.
    #[serde(skip)]
    pub side: Side,
}

/// Which side of a card a picture shows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Side {
    #[default]
    Front,
    /// The other side of a double-faced card.
    Back,
    /// The back that all other cards share.
    Common,
}

impl ImageRef {
    /// The back that nearly all cards share.
    pub fn common_back() -> Self {
        Self {
            id: COMMON_BACK.to_owned(),
            version: 0,
            side: Side::Common,
        }
    }

    /// Where to download the picture, at 672 x 936.
    pub fn url(&self) -> String {
        let (id, version) = (&self.id, self.version);
        let (a, b) = (&id[..1], &id[1..2]);
        match self.side {
            Side::Front => {
                format!("https://cards.scryfall.io/display/front/{a}/{b}/{id}.webp?{version}")
            }
            Side::Back => {
                format!("https://cards.scryfall.io/display/back/{a}/{b}/{id}.webp?{version}")
            }
            // There is no WebP of this one, and the PNG is ten times as large.
            Side::Common => format!("https://backs.scryfall.io/large/{a}/{b}/{id}.jpg"),
        }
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
    /// Whether the whole card has a film under its ink. A stamped signature is not that.
    pub fn is_foil(self) -> bool {
        !matches!(self, Self::Nonfoil | Self::GoldStamped)
    }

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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalog;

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
            if card.double_faced {
                assert_eq!(back, front.replace("/front/", "/back/"), "{}", card.name);
            } else {
                assert_eq!(back, common, "{}", card.name);
            }
            assert_ne!(card.back(), card.image, "{}", card.name);
        }
    }

    #[test]
    fn only_cards_with_two_pictures_have_their_own_back() {
        let known = [
            ("ECL", "7", "a card that transforms", Side::Back),
            ("ECL", "347", "a reversible card", Side::Back),
            ("TEOE", "12", "a double-faced token", Side::Back),
            ("LEA", "232", "a normal card", Side::Common),
            ("TDM", "21", "an adventure, or omen", Side::Common),
            ("SOS", "13", "a card with a prepare spell", Side::Common),
            ("TTDM", "1", "a token", Side::Common),
            ("AFRA", "1", "an art card", Side::Common),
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
