//! Card vocabulary shared by the engine, the card database and card scripts.
//!
//! `no_std` + `alloc`: this crate is a dependency of `engine-core` and must stay pure.
//! All enums are **externally tagged** (serde default) because RON cannot express
//! internally tagged or untagged enums (spec §7.2, CLAUDE.md invariant 10).
//!
//! M1 scope: printed characteristics, keywords (haste, flash), spell abilities with modes and
//! targets, activated abilities, and `{T}` mana abilities. Triggers, statics and
//! replacements arrive in M2. Card files (`CardScript`) are parsed and validated by `card-db`.
#![no_std]

extern crate alloc;

pub mod chosen;
pub mod deck;
mod stickers;
pub use stickers::NameStickerSheet;
pub mod describe;
mod serialization;
mod type_words;
pub use type_words::TypeWord;
mod undercity;
/// Compatibility for clients using the original initiative room names.
pub use undercity::DungeonRoom as UndercityRoom;
pub use undercity::{Dungeon, DungeonAction, DungeonRoom};

pub use chosen::{
    CREATURE_TYPES, CardTypeChoices, ChoiceOf, ChoiceWord, Chosen, CreatureType, KeywordPair,
    OfChosen, WordChoice, is_creature_type, split_subtypes,
};

use alloc::boxed::Box;
use alloc::collections::BTreeMap;
use alloc::string::String;
use alloc::vec::Vec;
use core::fmt;
use serde::{Deserialize, Serialize};

/// Index of a [`CardDef`] inside a [`CardCatalog`]. Dense, assigned in catalog order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct CardDefId(pub u32);

/// One ability text in a catalog: ability `index` of card `card` — of the abilities
/// printed on it, or (`granted`) of the abilities it gives to other objects
/// ([`CardDef::granted`]). An object can have abilities of other cards (CR 113.2c), so
/// an ability is never named by a bare index into its object's own card.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Deserialize)]
pub struct AbilityId {
    pub card: CardDefId,
    pub index: u16,
    pub granted: bool,
    /// CR 113.2c, 602.5c, 607.5. The public donor of an acquired activation
    /// or trigger. Identical grants from different permanents have
    /// independent limits. A linked trigger acquired by becoming a
    /// copy records the spell or ability that granted it.
    #[serde(default)]
    pub gained_from: Option<u32>,
    /// CR 609.4b. The granting effect allows any color
    /// for this activation only.
    #[serde(default)]
    pub gained_any_color: bool,
}

// D-007. Retain the original three fields for ordinary abilities.
// StableHasher records even a serializer's skip_field marker, so only
// add the donor and conversion fields when relevant. Older saves
// deserialize to the same identities.
impl Serialize for AbilityId {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        use serde::ser::SerializeStruct;
        let mut fields = s.serialize_struct(
            "AbilityId",
            3 + usize::from(self.gained_from.is_some()) + usize::from(self.gained_any_color),
        )?;
        fields.serialize_field("card", &self.card)?;
        fields.serialize_field("index", &self.index)?;
        fields.serialize_field("granted", &self.granted)?;
        if let Some(from) = self.gained_from {
            fields.serialize_field("gained_from", &from)?;
        }
        if self.gained_any_color {
            fields.serialize_field("gained_any_color", &true)?;
        }
        fields.end()
    }
}

impl AbilityId {
    /// Printed ability `index` of `card`.
    pub const fn printed(card: CardDefId, index: u16) -> Self {
        AbilityId {
            card,
            index,
            granted: false,
            gained_from: None,
            gained_any_color: false,
        }
    }

    /// Text stored separately for a grant, delayed trigger or copy.
    pub const fn granted(card: CardDefId, index: u16) -> Self {
        AbilityId {
            granted: true,
            ..Self::printed(card, index)
        }
    }

    /// CR 305.6. The intrinsic activated ability of a basic land type.
    pub fn land_mana(kind: BasicLandType) -> Self {
        Self::printed(CardDefId::LAND_MANA, kind.produces() as u16)
    }
}

/// The five colors (CR 105.1).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum Color {
    White,
    Blue,
    Black,
    Red,
    Green,
}

impl Color {
    pub const ALL: [Color; 5] = [
        Color::White,
        Color::Blue,
        Color::Black,
        Color::Red,
        Color::Green,
    ];
}

/// One symbol of a printed mana cost (CR 107.4).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum ManaSymbol {
    Generic(u32),
    Colored(Color),
    /// `{C}`: specifically colorless mana.
    Colorless,
    /// `{X}` (CR 107.3): its value is announced while casting.
    X,
    /// A two-color hybrid symbol such as `{R/W}` (CR 107.4e): paid with either color.
    Hybrid(Color, Color),
    /// CR 107.4f: {W/P}, {U/P}, {B/P}, {R/P} or {G/P}.
    Phyrexian(Color),
    /// CR 107.4e, 202.3f. One mana of this color or two generic.
    MonocoloredHybrid(Color),
    /// CR 107.4e. One mana of this color or one colorless.
    ColorlessHybrid(Color),
    /// CR 107.4f. Either color or two life, announced once.
    HybridPhyrexian(Color, Color),
}

/// The six mana types (CR 106.1b): five colors plus colorless.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum ManaType {
    White,
    Blue,
    Black,
    Red,
    Green,
    Colorless,
}

impl ManaType {
    pub const ALL: [ManaType; 6] = [
        ManaType::White,
        ManaType::Blue,
        ManaType::Black,
        ManaType::Red,
        ManaType::Green,
        ManaType::Colorless,
    ];

    pub fn index(self) -> usize {
        self as usize
    }

    pub fn from_color(c: Color) -> Self {
        match c {
            Color::White => ManaType::White,
            Color::Blue => ManaType::Blue,
            Color::Black => ManaType::Black,
            Color::Red => ManaType::Red,
            Color::Green => ManaType::Green,
        }
    }

    pub fn symbol(self) -> &'static str {
        match self {
            ManaType::White => "{W}",
            ManaType::Blue => "{U}",
            ManaType::Black => "{B}",
            ManaType::Red => "{R}",
            ManaType::Green => "{G}",
            ManaType::Colorless => "{C}",
        }
    }
}

/// A printed mana cost. Serialized as its Oracle text form, e.g. `"{X}{R}"`, so card files
/// stay readable (it is a plain string, which RON handles natively).
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct ManaCost {
    pub symbols: Vec<ManaSymbol>,
}

impl Serialize for ManaCost {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&self.to_text())
    }
}

impl<'de> Deserialize<'de> for ManaCost {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let text = String::deserialize(d)?;
        ManaCost::parse(&text).map_err(serde::de::Error::custom)
    }
}

impl ManaCost {
    /// Mana value (CR 202.3).
    pub fn mana_value(&self) -> u32 {
        self.symbols
            .iter()
            .map(|s| match s {
                ManaSymbol::Generic(n) => *n,
                ManaSymbol::MonocoloredHybrid(_) => 2,
                ManaSymbol::Colored(_)
                | ManaSymbol::Colorless
                | ManaSymbol::Hybrid(..)
                | ManaSymbol::ColorlessHybrid(_)
                | ManaSymbol::HybridPhyrexian(..)
                | ManaSymbol::Phyrexian(_) => 1,
                // CR 202.3e: X is 0 everywhere except on the stack.
                ManaSymbol::X => 0,
            })
            .sum()
    }

    /// CR 700.5 (2026-11-06). A hybrid contributes once for either color or
    /// for devotion to both, regardless of which mana was spent.
    pub fn devotion(&self, colors: &[Color]) -> u32 {
        self.symbols
            .iter()
            .filter(|s| match s {
                ManaSymbol::Colored(c)
                | ManaSymbol::Phyrexian(c)
                | ManaSymbol::ColorlessHybrid(c)
                | ManaSymbol::MonocoloredHybrid(c) => colors.contains(c),
                ManaSymbol::Hybrid(a, b) | ManaSymbol::HybridPhyrexian(a, b) => {
                    colors.contains(a) || colors.contains(b)
                }
                _ => false,
            })
            .count() as u32
    }

    pub fn has_phyrexian(&self) -> bool {
        self.symbols.iter().any(|s| {
            matches!(
                s,
                ManaSymbol::Phyrexian(_) | ManaSymbol::HybridPhyrexian(..)
            )
        })
    }

    pub fn has_monocolored_hybrid(&self) -> bool {
        self.symbols
            .iter()
            .any(|s| matches!(s, ManaSymbol::MonocoloredHybrid(_)))
    }

    pub fn has_hybrid(&self) -> bool {
        self.symbols.iter().any(|s| {
            matches!(
                s,
                ManaSymbol::Hybrid(..)
                    | ManaSymbol::ColorlessHybrid(_)
                    | ManaSymbol::HybridPhyrexian(..)
                    | ManaSymbol::MonocoloredHybrid(_)
            )
        })
    }

    pub fn has_x(&self) -> bool {
        self.symbols.contains(&ManaSymbol::X)
    }

    pub fn to_text(&self) -> String {
        let mut out = String::new();
        for s in &self.symbols {
            match s {
                ManaSymbol::Generic(n) => {
                    let _ = core::fmt::Write::write_fmt(&mut out, format_args!("{{{n}}}"));
                }
                ManaSymbol::Colored(c) => out.push_str(ManaType::from_color(*c).symbol()),
                ManaSymbol::MonocoloredHybrid(c) | ManaSymbol::ColorlessHybrid(c) => {
                    out.push_str(if matches!(s, ManaSymbol::MonocoloredHybrid(_)) {
                        "{2/"
                    } else {
                        "{C/"
                    });
                    out.push_str(ManaType::from_color(*c).symbol().trim_start_matches('{'));
                }
                ManaSymbol::Phyrexian(c) => {
                    out.push_str(ManaType::from_color(*c).symbol().trim_end_matches('}'));
                    out.push_str("/P}");
                }
                ManaSymbol::Colorless => out.push_str("{C}"),
                ManaSymbol::X => out.push_str("{X}"),
                ManaSymbol::Hybrid(a, b) | ManaSymbol::HybridPhyrexian(a, b) => {
                    let suffix = if matches!(s, ManaSymbol::HybridPhyrexian(..)) {
                        "/P"
                    } else {
                        ""
                    };
                    let letter =
                        |c: &Color| ManaType::from_color(*c).symbol().trim_matches(['{', '}']);
                    let _ = core::fmt::Write::write_fmt(
                        &mut out,
                        format_args!("{{{}/{}{suffix}}}", letter(a), letter(b)),
                    );
                }
            }
        }
        out
    }

    /// CR 107.3g, 702.143e. A granted foretell price reduces only
    /// literal generic symbols, before X and other costs are chosen.
    pub fn granted_foretell(&self) -> Self {
        self.reduced_generic(2)
    }

    /// CR 107.3g, 118.9. Reduce the generic component of a printed
    /// cost. This precedes announcing X and adding costs or taxes.
    pub fn reduced_generic(&self, mut remaining: u32) -> Self {
        let mut reduced = self.clone();
        reduced.symbols.retain_mut(|s| {
            if let ManaSymbol::Generic(n) = s {
                let take = remaining.min(*n);
                *n -= take;
                remaining -= take;
                *n != 0
            } else {
                true
            }
        });
        if reduced.symbols.is_empty() {
            reduced.symbols.push(ManaSymbol::Generic(0));
        }
        reduced
    }

    /// Parse the textual form used by Oracle text, e.g. `"{2}{G}{G}"`.
    pub fn parse(text: &str) -> Result<ManaCost, ParseManaCostError> {
        let mut symbols = Vec::new();
        let mut rest = text.trim();
        while !rest.is_empty() {
            let Some(body) = rest.strip_prefix('{') else {
                return Err(ParseManaCostError);
            };
            let Some(end) = body.find('}') else {
                return Err(ParseManaCostError);
            };
            let sym = &body[..end];
            rest = &body[end + 1..];
            let color = |l: &str| match l {
                "W" => Some(Color::White),
                "U" => Some(Color::Blue),
                "B" => Some(Color::Black),
                "R" => Some(Color::Red),
                "G" => Some(Color::Green),
                _ => None,
            };
            if let Some((a, b)) = sym.strip_suffix("/P").and_then(|s| s.split_once('/')) {
                let (Some(a), Some(b)) = (color(a), color(b)) else {
                    return Err(ParseManaCostError);
                };
                if a == b {
                    return Err(ParseManaCostError);
                }
                symbols.push(ManaSymbol::HybridPhyrexian(a, b));
                continue;
            }
            if let Some((a, b)) = sym.split_once('/') {
                match (color(a), color(b)) {
                    (Some(a), Some(b)) if a != b => symbols.push(ManaSymbol::Hybrid(a, b)),
                    (None, Some(c)) if a == "2" => symbols.push(ManaSymbol::MonocoloredHybrid(c)),
                    (None, Some(c)) if a == "C" => symbols.push(ManaSymbol::ColorlessHybrid(c)),
                    (Some(c), None) if b == "P" => symbols.push(ManaSymbol::Phyrexian(c)),
                    _ => return Err(ParseManaCostError),
                }
                continue;
            }
            symbols.push(match sym {
                "W" => ManaSymbol::Colored(Color::White),
                "U" => ManaSymbol::Colored(Color::Blue),
                "B" => ManaSymbol::Colored(Color::Black),
                "R" => ManaSymbol::Colored(Color::Red),
                "G" => ManaSymbol::Colored(Color::Green),
                "C" => ManaSymbol::Colorless,
                "X" => ManaSymbol::X,
                n => ManaSymbol::Generic(n.parse().map_err(|_| ParseManaCostError)?),
            });
        }
        Ok(ManaCost { symbols })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ParseManaCostError;

impl fmt::Display for ParseManaCostError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("invalid mana cost")
    }
}

impl core::error::Error for ParseManaCostError {}

/// Card types (CR 205.2a).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum CardType {
    Artifact,
    Battle,
    Creature,
    Enchantment,
    Instant,
    Kindred,
    Land,
    Planeswalker,
    Sorcery,
}

impl CardType {
    /// CR 120.1. A permanent can be dealt damage if it has any
    /// of these card types. Players are checked independently.
    pub const fn can_be_dealt_damage(&self) -> bool {
        matches!(self, Self::Creature | Self::Planeswalker | Self::Battle)
    }

    /// CR 205.2a. The types of spells in ordinary play.
    pub const SPELL_TYPES: [Self; 8] = [
        Self::Artifact,
        Self::Battle,
        Self::Creature,
        Self::Enchantment,
        Self::Instant,
        Self::Kindred,
        Self::Planeswalker,
        Self::Sorcery,
    ];
}

/// CR 700.12. Any of these creature types makes the object an outlaw.
pub const OUTLAW_TYPES: [&str; 5] = ["Assassin", "Mercenary", "Pirate", "Rogue", "Warlock"];

/// CR 205.3i (2026-11-06): the land types.
pub const LAND_TYPES: [&str; 17] = [
    "Cave",
    "Desert",
    "Forest",
    "Gate",
    "Island",
    "Lair",
    "Locus",
    "Mine",
    "Mountain",
    "Plains",
    "Planet",
    "Power-Plant",
    "Sphere",
    "Swamp",
    "Tower",
    "Town",
    "Urza's",
];

/// CR 205.3g. The model stores the index internally, but persists
/// the subtype name, independently of this table's ordering.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ArtifactType(u8);
impl ArtifactType {
    const NAMES: &[&str] = &[
        "Equipment",
        "Fortification",
        "Vehicle",
        "Spacecraft",
        "Attraction",
        "Contraption",
        "Clue",
        "Blood",
        "Food",
        "Gold",
        "Treasure",
        "Map",
        "Powerstone",
        "Junk",
        "Book",
        "Bobblehead",
        "Communicator",
        "Heartwood",
        "Incubator",
        "Infinity",
        "Lander",
        "Mutagen",
        "Stone",
        "Vibranium",
    ];
    pub fn named(name: &str) -> Option<Self> {
        Self::NAMES
            .iter()
            .position(|&s| s == name)
            .map(|i| Self(i as u8))
    }
    pub fn name(self) -> &'static str {
        Self::NAMES[usize::from(self.0)]
    }
}
impl Serialize for ArtifactType {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(self.name())
    }
}
impl<'de> Deserialize<'de> for ArtifactType {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        Self::named(&String::deserialize(d)?)
            .ok_or_else(|| serde::de::Error::custom("unknown artifact type"))
    }
}

/// CR 205.3d, 205.3g–m and 205.3q. A subtype on an object of
/// the nine card types in this model has one parent type, except for
/// creature and spell types which each have two. With those and
/// artifact, enchantment, land and battle types accounted for, only
/// planeswalker types remain. For subtypes already on an object,
/// not a vocabulary for admitting new subtype names.
pub fn supports_subtype(types: &[CardType], name: &str) -> bool {
    use CardType::*;
    let has = |ty| types.contains(&ty);
    match name {
        "Adventure" | "Arcane" | "Lesson" | "Omen" | "Trap" => has(Instant) || has(Sorcery),
        "Siege" => has(Battle),
        "Aura" | "Cartouche" | "Curse" | "Role" | "Rune" | "Saga" | "Shrine" | "Background"
        | "Case" | "Class" | "Plan" | "Room" | "Shard" => has(Enchantment),
        t if ArtifactType::named(t).is_some() => has(Artifact),
        t if LAND_TYPES.contains(&t) || t == "Urza’s" => has(Land),
        t if is_creature_type(t) => has(Creature) || has(Kindred),
        _ => has(Planeswalker),
    }
}

/// Supertypes (CR 205.4a).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum Supertype {
    Basic,
    Legendary,
    Ongoing,
    Snow,
    World,
}

/// Basic land types (CR 205.3i). Each grants an intrinsic mana ability (CR 305.6).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum BasicLandType {
    Plains,
    Island,
    Swamp,
    Mountain,
    Forest,
}

impl BasicLandType {
    /// The five basic land types in color order (CR 205.3i).
    pub const ALL: [Self; 5] = [
        Self::Plains,
        Self::Island,
        Self::Swamp,
        Self::Mountain,
        Self::Forest,
    ];

    /// CR 205.3i. Other land subtypes grant no intrinsic mana ability.
    pub fn named(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|t| t.name() == name)
    }

    /// CR 305.6. The subtype on the card's type line.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Plains => "Plains",
            Self::Island => "Island",
            Self::Swamp => "Swamp",
            Self::Mountain => "Mountain",
            Self::Forest => "Forest",
        }
    }

    /// CR 305.6: Plains → W, Island → U, Swamp → B, Mountain → R, Forest → G.
    pub fn produces(self) -> Color {
        match self {
            BasicLandType::Plains => Color::White,
            BasicLandType::Island => Color::Blue,
            BasicLandType::Swamp => Color::Black,
            BasicLandType::Mountain => Color::Red,
            BasicLandType::Forest => Color::Green,
        }
    }
}

/// Immutable printed card data. The engine never reads this directly for objects on the
/// battlefield or stack; it goes through `engine_core::layers::chars` (CLAUDE.md invariant 3).
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(default)]
pub struct CardDef {
    pub name: String,
    pub mana_cost: Option<ManaCost>,
    pub supertypes: Vec<Supertype>,
    pub card_types: Vec<CardType>,
    pub land_types: Vec<BasicLandType>,
    pub creature_types: Vec<String>,
    pub power: Option<i32>,
    pub toughness: Option<i32>,
    pub keywords: Vec<Keyword>,
    pub abilities: Vec<AbilityDef>,
    /// Color indicator, unconditional color definition or token colors.
    /// `None` = derived from the mana cost (CR 202.2).
    pub colors: Option<Vec<Color>>,
    /// A token definition (CR 111): only created by effects, never in decks.
    pub token: bool,
    /// What effects call this definition when its name isn't unique: several different
    /// tokens are all named "Dragon" (CR 111.4), so they are told apart by key.
    pub key: Option<String>,
    /// Abilities written on this card that it doesn't have itself. Ones it gives to
    /// other objects (or to itself): the quoted text in "enchanted creature has
    /// \"{T}: …\"", referred to by index from [`ContinuousEffect::GrantAbilities`]; the
    /// object that gets one is its source. And ones that work for a while on no object at
    /// all ([`Effect::Lasting`]): "target creature can't be blocked this turn".
    pub granted: Vec<AbilityDef>,
    /// How the card's faces relate (CR 712, 716, 709). [`Layout::Normal`] for a card with
    /// one face.
    #[serde(skip_serializing_if = "Layout::is_normal")]
    pub layout: Layout,
    /// The card's other faces, in order: the back face of a double-faced card. Each is a
    /// whole face of its own (name, cost, types, abilities); this definition is the front
    /// face. In a catalog each face is also an entry of its own ([`CardCatalog::face`]),
    /// so an ability written on a back face is named like any other ([`AbilityId`]).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub faces: Vec<CardDef>,
    /// Set by the catalog on the entry it makes for another face of a card: that card.
    /// Such an entry is never a card of its own (no deck holds it, `find` skips it).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub face_of: Option<CardDefId>,
    /// CR 306.5a,c. Fixed printed loyalty. A planeswalker with
    /// starting loyalty X uses only its intrinsic counted replacement.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub loyalty: Option<u32>,
    /// CR 310.4. The printed number supplies the intrinsic entry replacement.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub defense: Option<u32>,
    /// CR 713. The other printed card in this meld pair, independent of copy effects.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub meld_partner: Option<String>,
}

/// How the faces of a card relate.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Layout {
    /// One face.
    #[default]
    Normal,
    /// A modal double-faced card (CR 712.3): either face may be cast, or played as a land
    /// (CR 712.8b, 712.9); it is put onto the stack or battlefield with that face up.
    Modal,
    /// A nonmodal ("transforming") double-faced card (CR 712.2): normally cast with its
    /// front face up; a permanent turns over by transforming (CR 701.27).
    Transform,
    /// An adventurer card (CR 716): face 1 is the Adventure, an instant or sorcery it may
    /// be cast as; as that spell resolves it is exiled, and may then be cast as its
    /// creature from exile (CR 716.3d). Everywhere else only its normal characteristics.
    Adventure,
    /// An omen card (CR 721): like an adventurer, but the Omen spell is shuffled into its
    /// owner's library as it resolves (CR 721.3d).
    Omen,
    /// A split card (CR 709): faces 1 and 2 are its halves, one of which is cast (CR
    /// 709.3); this definition is the two combined, which is what the card is everywhere
    /// but on the stack (CR 709.4): both names, the combined mana cost, every type.
    Split,
    /// CR 723. Only a copy can be cast as face 1, the prepare spell.
    Prepare,
    /// CR 713. A physical front. Only the card with the meld ability stores the combined result.
    Meld,
    /// CR 719. Catalog entry 1 supplies the inset characteristics
    /// for the prototyped spell or permanent. It isn't a back face.
    Prototype,
}

impl Layout {
    pub fn is_normal(&self) -> bool {
        *self == Layout::Normal
    }

    /// A double-faced card (CR 712.1): its back face is a face of its own, up only on the
    /// stack or battlefield.
    pub fn double_faced(self) -> bool {
        matches!(self, Layout::Modal | Layout::Transform)
    }

    /// This layout normally requires one of its other faces (CR 709.3).
    /// A card with fuse can also use the combined definition from hand.
    pub fn cast_by_faces_only(self) -> bool {
        self == Layout::Split
    }

    /// Face 1 is an alternative set of characteristics the card may have as a spell (CR
    /// 716.2, 721.2), not a face of its own on the battlefield.
    pub fn alternative_spell(self) -> bool {
        matches!(self, Layout::Adventure | Layout::Omen)
    }
}

impl CardDef {
    /// The printed characteristics defined by this face's own abilities.
    pub fn defined_pt(&self) -> (bool, bool) {
        self.abilities
            .iter()
            .fold((false, false), |(p, t), ability| {
                let (power, toughness) = ability.defined_pt();
                (p || power, t || toughness)
            })
    }

    /// CR 702.143a. These cards already have a printed foretell cost.
    pub fn has_foretell(&self) -> bool {
        self.abilities.iter().any(|a| {
            matches!(
                a,
                AbilityDef::AlternativeCost(AltCost {
                    kind: AltKind::Foretell,
                    ..
                })
            )
        })
    }

    /// CR 709.5. Only the combined entry has two doors.
    pub fn is_room(&self) -> bool {
        self.layout == Layout::Split
            && self.faces.len() == 2
            && self.creature_types.iter().any(|s| s == "Room")
    }

    /// The shared type line and two ordinary payable permanent halves.
    pub fn room_door(&self) -> bool {
        self.card_types == [CardType::Enchantment]
            && self.creature_types.len() == 1
            && self.creature_types[0] == "Room"
            && self.supertypes.is_empty()
            && self.mana_cost.as_ref().is_some_and(|mana| !mana.has_x())
            && self.abilities.iter().all(|a| {
                !matches!(
                    a,
                    AbilityDef::Spell(_) | AbilityDef::Aftermath | AbilityDef::AdditionalCost(_)
                )
            })
    }

    /// Face `face` of this card: 0 is this definition (the front face), 1 the first of
    /// [`CardDef::faces`]. Panics on a face the card doesn't have.
    pub fn face(&self, face: u8) -> &CardDef {
        match face {
            0 => self,
            n => &self.faces[n as usize - 1],
        }
    }

    /// Every face of the card, front first.
    pub fn all_faces(&self) -> impl Iterator<Item = &CardDef> {
        core::iter::once(self).chain(self.faces.iter())
    }

    /// CR 702.5a: the Aura's enchant restriction, if any.
    pub fn enchant(&self) -> Option<TargetFilter> {
        self.abilities.iter().find_map(|a| match a {
            AbilityDef::Enchant(f) => Some(f.clone()),
            _ => None,
        })
    }

    /// Printed colors (CR 105.2, 202.2).
    pub fn printed_colors(&self) -> Vec<Color> {
        if let Some(c) = &self.colors {
            return c.clone();
        }
        let mut out: Vec<Color> = Vec::new();
        for s in self.mana_cost.iter().flat_map(|m| &m.symbols) {
            // CR 105.2, 107.4e: a hybrid symbol is both its colors.
            let colors: &[Color] = match s {
                ManaSymbol::Colored(c)
                | ManaSymbol::Phyrexian(c)
                | ManaSymbol::ColorlessHybrid(c)
                | ManaSymbol::MonocoloredHybrid(c) => core::slice::from_ref(c),
                ManaSymbol::Hybrid(a, b) | ManaSymbol::HybridPhyrexian(a, b) => &[*a, *b],
                _ => &[],
            };
            for c in colors {
                if !out.contains(c) {
                    out.push(*c);
                }
            }
        }
        out.sort();
        out
    }

    pub fn has_type(&self, t: CardType) -> bool {
        self.card_types.contains(&t)
    }

    /// CR 306.5b, 107.3m. The first matching replacement is the
    /// intrinsic one. A fixed zero is distinct from announced X.
    pub fn intrinsic_loyalty(&self, ability: &AbilityDef) -> bool {
        let AbilityDef::Replacement {
            replaces: Replaces::ThisEnters,
            with,
        } = ability
        else {
            return false;
        };
        self.has_type(CardType::Planeswalker)
            && match with {
                ReplaceWith::EntersWithCounters {
                    kind: CounterKind::LOYALTY,
                    n,
                } => self.loyalty == Some(*n),
                ReplaceWith::EntersWithCounted {
                    kind: CounterKind::LOYALTY,
                    amount: Amount::X,
                } => self.loyalty.is_none() && self.mana_cost.as_ref().is_some_and(ManaCost::has_x),
                _ => false,
            }
    }

    /// CR 603.12, 707.9a. "This ability" on a reflexive copy
    /// includes the original trigger offering the payment. Identify
    /// the printed text by its direct link to the granted definition,
    /// independent of the source's current copiable values.
    pub fn paid_reflexive_parent(&self, index: usize) -> Option<u16> {
        let mut parents = self.abilities.iter().enumerate().filter_map(|(slot, a)| {
            let AbilityDef::Triggered {
                body:
                    Body::Effect(Mode {
                        effect: Effect::Pay { paid, .. },
                        ..
                    }),
                ..
            } = a
            else {
                return None;
            };
            matches!(paid.as_ref(), Effect::DelayedTrigger {
                window: DelayWindow::Reflexive, ability, ..
            } if usize::from(*ability) == index)
            .then_some(slot)
        });
        let only = parents.next()?;
        if parents.next().is_some() {
            return None;
        }
        u16::try_from(only).ok()
    }

    /// The ability `id` names on this card (`id.card` is this card).
    pub fn ability(&self, id: AbilityId) -> &AbilityDef {
        if id.granted {
            &self.granted[id.index as usize]
        } else {
            &self.abilities[id.index as usize]
        }
    }

    pub fn has_keyword(&self, k: Keyword) -> bool {
        Keyword::present(&self.keywords, k)
    }

    pub fn offering(&self) -> Option<Offering> {
        self.abilities.iter().find_map(|a| match a {
            AbilityDef::Offering(kind) => Some(*kind),
            _ => None,
        })
    }

    pub fn exile_discount(&self) -> Option<(Color, u32)> {
        self.abilities.iter().find_map(|a| match a {
            AbilityDef::ExileDiscount { color, each } => Some((*color, *each)),
            _ => None,
        })
    }

    /// CR 601.2f. A repeated target cost can appear with or
    /// without the strive ability word.
    pub fn extra_target_cost(&self) -> Option<&ManaCost> {
        self.abilities.iter().find_map(|a| match a {
            AbilityDef::Strive(price) | AbilityDef::ExtraTargetCost(price) => Some(price),
            _ => None,
        })
    }

    pub fn kicked_spell(&self) -> Option<&Body> {
        self.abilities.iter().find_map(|a| match a {
            AbilityDef::KickedSpell(body) => Some(body),
            _ => None,
        })
    }

    /// CR 702.174b. Only the permanent's own linked trigger
    /// supplies the optional gift choice while it is a spell.
    pub fn permanent_gift(&self) -> Option<Gift> {
        self.abilities.iter().find_map(|a| match a {
            AbilityDef::Triggered {
                when: Trigger::EntersGift(gift),
                ..
            } => Some(*gift),
            _ => None,
        })
    }

    /// CR 702.174. The offered gift and what the spell does if promised.
    pub fn gift(&self) -> Option<(Gift, &Body)> {
        self.abilities.iter().find_map(|a| match a {
            AbilityDef::Gift { gift, promised } => Some((*gift, promised)),
            _ => None,
        })
    }

    /// CR 702.102a. Besides the ordinary choice of a single half,
    /// the combined definition is a castable spell from hand.
    pub fn has_fuse(&self) -> bool {
        self.layout == Layout::Split && matches!(self.spell_ability(), Some(Body::Fused(_)))
    }

    /// The card's spell ability (instants and sorceries), if any.
    pub fn spell_ability(&self) -> Option<&Body> {
        self.abilities.iter().find_map(|a| match a {
            AbilityDef::Spell(b) => Some(b),
            _ => None,
        })
    }
}

/// Keyword abilities (CR 702). M1: the two that change timing rules.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum Keyword {
    /// CR 702.2: lethal from any damage (SBA 704.5h, and 702.2c for assignment).
    Deathtouch,
    /// CR 702.4: deals combat damage in both damage steps.
    DoubleStrike,
    /// CR 702.7: deals combat damage in the first damage step.
    FirstStrike,
    /// CR 702.15: its damage also gains its controller that much life.
    Lifelink,
    /// CR 702.111: can't be blocked except by two or more creatures.
    Menace,
    /// CR 702.19: excess combat damage may go to the player.
    Trample,
    /// CR 702.20: attacking doesn't cause it to tap.
    Vigilance,
    /// CR 702.8
    Flash,
    /// CR 702.9: can't be blocked except by creatures with flying and/or reach.
    Flying,
    /// CR 702.10
    Haste,
    /// CR 702.17: can block creatures with flying.
    Reach,
    /// CR 702.3: can't attack.
    Defender,
    /// CR 702.36: can't be blocked except by artifact and/or black creatures.
    Fear,
    /// CR 702.11: can't be the target of spells or abilities its controller's opponents
    /// control.
    Hexproof,
    /// CR 702.12: can't be destroyed.
    Indestructible,
    /// CR 702.13: can't be blocked except by artifact creatures and/or creatures that
    /// share a color with it.
    Intimidate,
    /// CR 702.18: can't be the target of spells or abilities.
    Shroud,
    /// CR 702.14: "[type]walk" — can't be blocked as long as the defending player controls
    /// a land of that type.
    Landwalk(BasicLandType),
    /// CR 702.28b: can't be blocked by creatures without shadow, and can't block creatures
    /// without it.
    Shadow,
    /// CR 702.31b: can't be blocked by creatures without horsemanship.
    Horsemanship,
    /// CR 702.25a: "Whenever this creature becomes blocked by a creature without
    /// flanking, the blocking creature gets -1/-1 until end of turn." The keyword marks
    /// who has it; the trigger is an ability of the card.
    Flanking,
    /// CR 702.73a: "This object is every creature type." A characteristic-defining ability
    /// (CR 604.3): it works in every zone and is applied first in layer 4 (CR 613.3), so an
    /// object that loses it later in the walk (layer 6) is still every creature type.
    Changeling,
    /// CR 702.51a: "For each colored mana in this spell's total cost, you may tap an
    /// untapped creature of that color you control rather than pay that mana. For each
    /// generic mana in this spell's total cost, you may tap an untapped creature you
    /// control rather than pay that mana."
    Convoke,
    /// CR 702.126a: "For each generic mana in this spell's total cost, you may tap an
    /// untapped artifact you control rather than pay that mana."
    Improvise,
    /// CR 702.90b–c: its damage to a player gives poison counters instead of loss of life;
    /// its damage to a creature puts -1/-1 counters on it instead of being marked.
    Infect,
    /// CR 702.80a: its damage to a creature puts -1/-1 counters on it instead of being
    /// marked.
    Wither,
    /// CR 702.164: "toxic N" — its combat damage to a player also gives that player its
    /// total toxic value (the sum of its toxic N, 702.164b) in poison counters.
    Toxic(u32),
    /// CR 702.16: "protection from [quality]" — it can't be targeted by spells or abilities
    /// from sources with the quality, enchanted or equipped by them, blocked by creatures
    /// with it (if it attacks), and damage they would deal it is prevented
    /// (`engine_core::protection`, D-108). "From A and from B" is two of these (702.16g).
    Protection(Quality),
    /// CR 702.26a: phasing — during its controller's untap step, before untapping, it
    /// phases out (and a permanent that phased out under that player's control phases in).
    Phasing,
    /// CR 702.66. Each card you exile from your graveyard can
    /// pay for one generic mana of this spell's total cost.
    Delve,
    /// CR 702.145b–d. The entry replacement is also a separate
    /// ability so its controller can order applicable replacements.
    Daybound,
    /// CR 702.145e–g. The back face paired with daybound.
    Nightbound,
    /// CR 702.52a. Replaces one draw from its owner's graveyard.
    Dredge(u32),
    /// CR 702.147. Can't block. Triggers a delayed sacrifice on attacking.
    Decayed,
    /// Hexproof from a quality restricts only opponents' targeting.
    /// Each quality is a separate hexproof ability (CR 702.11d–f).
    HexproofFrom(Quality),
    /// CR 702.14c. Landwalk specified by more than a basic land type.
    LandwalkWith(LandwalkTest),
    /// CR 702.118. A creature with greater power can't block this creature.
    Skulk,
    /// CR 702.61. Only while this spell is on the stack.
    SplitSecond,
    /// CR 702.81. A graveyard permission with an additional cost.
    Retrace,
    /// CR 702.131. A static ability on a permanent, a spell
    /// ability on an instant or sorcery.
    Ascend,
    /// CR 702.179a. A static ability checked by state-based actions.
    StartYourEngines,
    /// CR 702.11. Opponents' activated and triggered abilities.
    HexproofFromAbilities,
    /// CR 702.195. A static ability of a permanent.
    Storied,
    /// CR 702.114a. The CDA is also recorded as an explicit empty
    /// color list. The ability itself matters for spending mana.
    Devoid,
}

/// CR 702.1c. A list of shared abilities can name a family
/// whose individual instances have distinct qualities.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum SharedKeyword {
    Exact(Keyword),
    Hexproof,
    Landwalk,
    Protection,
}

impl SharedKeyword {
    pub fn includes(self, ability: Keyword) -> bool {
        match self {
            Self::Exact(k) => k == ability,
            Self::Hexproof => matches!(
                ability,
                Keyword::Hexproof | Keyword::HexproofFrom(_) | Keyword::HexproofFromAbilities
            ),
            Self::Landwalk => ability.is_landwalk(),
            Self::Protection => matches!(ability, Keyword::Protection(_)),
        }
    }
}

/// CR 702.14c. Each condition must hold on one land of the defending player.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum LandwalkTest {
    Nonbasic,
    Legendary,
    Artifact,
    Snow(Option<BasicLandType>),
    Desert,
}

impl LandwalkTest {
    pub fn name(self) -> &'static str {
        match self {
            Self::Nonbasic => "Nonbasic landwalk",
            Self::Legendary => "Legendary landwalk",
            Self::Artifact => "Artifact landwalk",
            Self::Snow(None) => "Snow landwalk",
            Self::Snow(Some(BasicLandType::Plains)) => "Snow plainswalk",
            Self::Snow(Some(BasicLandType::Island)) => "Snow islandwalk",
            Self::Snow(Some(BasicLandType::Swamp)) => "Snow swampwalk",
            Self::Snow(Some(BasicLandType::Mountain)) => "Snow mountainwalk",
            Self::Snow(Some(BasicLandType::Forest)) => "Snow forestwalk",
            Self::Desert => "Desertwalk",
        }
    }
}

/// What a protection ability is "from" (CR 702.16a, D-108): a quality a *source* — a spell,
/// the source of an ability, of damage, an Aura, an Equipment, a blocking creature — has or
/// not, judged on its characteristics as they are (or were last, once it has left).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum Quality {
    /// "From red": the source is that color (whatever other colors it has).
    Color(Color),
    /// CR 105.2c: the source has no color.
    Colorless,
    /// CR 105.2b: two or more colors.
    Multicolored,
    /// CR 105.2a: exactly one color.
    Monocolored,
    /// "From artifacts", "from creatures", "from instants" (CR 702.16a: a permanent with
    /// the type on the battlefield, an object of it elsewhere).
    CardType(CardType),
    /// "From snow" (CR 702.16a).
    Supertype(Supertype),
    /// "From Vampires" (CR 702.16a; a source with changeling is every creature type).
    CreatureType(CreatureType),
    /// CR 702.16j: every source.
    Everything,
    /// CR 702.16i, 702.16k: "from each of your opponents" — each object an opponent of the
    /// protected permanent's controller (of the protected player) controls, or owns and no
    /// other player controls.
    Opponents,
    /// "From the chosen color" (CR 607.2d): only in card text. A static ability's is bound to
    /// the color chosen for the effect's source in the layer walk; a resolving spell's or
    /// ability's when its effect begins. With no color chosen it protects from nothing (CR
    /// 607.5a). Final characteristics never have it.
    ChosenColor,
    /// CR 205.2a. A legal protection choice even though these types
    /// of object cannot be imported into the supported formats.
    NontraditionalType(NontraditionalType),
    /// CR 607.2d. A linked choice, bound before testing protection.
    ChosenCardType,
    /// CR 112.1 and 702.16b. An object on the stack as a spell.
    Spell,
    /// CR 400.7d. The permanent that a spell cast this turn became.
    PermanentCastThisTurn,
    /// CR 202.3, 702.16a. The source's mana value.
    ManaValueAtMost(u32),
    ManaValueAtLeast(u32),
    /// CR 701.54a. The current designation, independent of type.
    RingBearer,
    /// CR 702.16k. A lasting effect supplies the other player's seat.
    /// An unbound quality protects from nothing.
    Player(Option<u8>),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum NontraditionalType {
    Conspiracy,
    Dungeon,
    Phenomenon,
    Plane,
    Scheme,
    Vanguard,
}

impl Quality {
    /// CR 205.2a, 702.16a. Card types in rules order, specifically
    /// for the choice of a protection quality.
    pub const CARD_TYPE_CHOICES: [Self; 15] = [
        Self::CardType(CardType::Artifact),
        Self::CardType(CardType::Battle),
        Self::NontraditionalType(NontraditionalType::Conspiracy),
        Self::CardType(CardType::Creature),
        Self::NontraditionalType(NontraditionalType::Dungeon),
        Self::CardType(CardType::Enchantment),
        Self::CardType(CardType::Instant),
        Self::CardType(CardType::Kindred),
        Self::CardType(CardType::Land),
        Self::NontraditionalType(NontraditionalType::Phenomenon),
        Self::NontraditionalType(NontraditionalType::Plane),
        Self::CardType(CardType::Planeswalker),
        Self::NontraditionalType(NontraditionalType::Scheme),
        Self::CardType(CardType::Sorcery),
        Self::NontraditionalType(NontraditionalType::Vanguard),
    ];

    /// CR 105.2c. Colorless is a separate option, never a sixth color.
    pub const COLOR_OR_COLORLESS: [Self; 6] = Self::colors_or(Self::Colorless);
    /// CR 205.2b. Artifacts can themselves have colors.
    pub const COLOR_OR_ARTIFACT: [Self; 6] = Self::colors_or(Self::CardType(CardType::Artifact));

    const fn colors_or(quality: Self) -> [Self; 6] {
        [
            Self::Color(Color::White),
            Self::Color(Color::Blue),
            Self::Color(Color::Black),
            Self::Color(Color::Red),
            Self::Color(Color::Green),
            quality,
        ]
    }
}

impl Keyword {
    pub fn is_landwalk(self) -> bool {
        matches!(self, Self::Landwalk(_) | Self::LandwalkWith(_))
    }

    /// CR 702.11e. Every variant counts for a test for hexproof.
    pub fn present(keywords: &[Keyword], k: Keyword) -> bool {
        keywords.contains(&k)
            || (k == Keyword::Hexproof
                && keywords.iter().any(|k| {
                    matches!(k, Keyword::HexproofFrom(_) | Keyword::HexproofFromAbilities)
                }))
    }

    /// CR 702.164b: the total toxic value of an object with these keywords.
    pub fn total_toxic(keywords: &[Keyword]) -> u32 {
        keywords
            .iter()
            .map(|k| match k {
                Keyword::Toxic(n) => *n,
                _ => 0,
            })
            .sum()
    }
}

/// How often an object may activate one of its activated abilities (CR 602.5b; D-119):
/// `times` per turn ("Activate only once each turn", "… only twice each turn"), or for the
/// whole game without `each_turn` ("Activate only once"). Counted per object (a new object
/// starts again, CR 400.7) and per ability as written on its card (CR 602.5c).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct ActivationLimit {
    pub times: u32,
    pub each_turn: bool,
    /// CR 702.142. Requires an attack by this object this turn.
    /// The normal once-per-turn limit can be raised to two.
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub boast: bool,
    /// CR 702.177. Independent of ordinary once-per-turn limits.
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub exhaust: bool,
}

/// D-1140. CR 607. One activation notes the type it consumed. The
/// linked mana ability can spend a counter placed by any effect.
pub fn mana_storage(kind: CounterKind) -> [AbilityDef; 2] {
    [
        AbilityDef::Activated {
            cost: Cost {
                tap: true,
                mana: Some(ManaCost {
                    symbols: alloc::vec![ManaSymbol::Generic(1)],
                }),
                ..Cost::default()
            },
            body: Body::Effect(Mode {
                targets: Vec::new(),
                groups: Vec::new(),
                effect: Effect::Seq(alloc::vec![
                    Effect::PutCounters {
                        what: ObjRef::This,
                        kind,
                        count: Amount::Fixed(1),
                    },
                    Effect::NoteActivationMana,
                ]),
            }),
            timing: Timing::Instant,
            from: ActivationZone::Battlefield,
            only_if: Some(Condition::Compare {
                amount: Amount::CountersOnThis(kind),
                cmp: Cmp::Exactly,
                n: 0,
            }),
            cycling: false,
            equip: false,
            reduce: None,
            limit: None,
        },
        AbilityDef::Mana {
            cost: Cost {
                tap: true,
                remove_counters: Some((kind, 1)),
                ..Cost::default()
            },
            produce: ManaProduce::StoredType,
            instant_speed: false,
            once_each_turn: false,
            then: None,
            only_if: None,
            spend: None,
            riders: Default::default(),
        },
    ]
}

/// CR 702.84a. Expand "Unearth [cost]" into the activated ability and the two
/// abilities it sets up. The latter are catalog entries in [`CardDef::granted`],
/// indexed by `delayed` and `replacement`. Neither is given to the permanent.
pub fn unearth(cost: Cost, delayed: u16, replacement: u16) -> [AbilityDef; 3] {
    let body = |effect| {
        Body::Effect(Mode {
            targets: Vec::new(),
            groups: Vec::new(),
            effect,
        })
    };
    let returned = ObjRef::Noted;
    let activation = AbilityDef::Activated {
        from: ActivationZone::Graveyard,
        timing: Timing::Sorcery,
        cost,
        cycling: false,
        equip: false,
        only_if: None,
        reduce: None,
        limit: None,
        body: body(Effect::Seq(alloc::vec![
            Effect::Note(Box::new(Effect::PutInto {
                entering: Vec::new(),
                what: ObjRef::ThisCard,
                to: CardDest::Battlefield { tapped: false },
                shuffle: false,
                controller: None,
                counters: Vec::new(),
                transformed: false,
                below: 0,
            })),
            Effect::Apply {
                what: returned,
                effects: alloc::vec![ContinuousEffect::AddKeywords(alloc::vec![Keyword::Haste])],
                until_end_of_turn: false,
            },
            Effect::DelayedTrigger {
                ability: delayed,
                window: DelayWindow::Next,
                objects: Some(returned),
                one: true,
                player: None,
                amount: None,
                every_time: false,
            },
            Effect::Lasting {
                abilities: alloc::vec![replacement],
                about: Some(returned),
                until_end_of_turn: false,
                while_source: false,
                until_your_next_turn: false,
                until_your_turn_begins: false,
                until_your_next_end_step: false,
            },
        ])),
    };
    let end_step = AbilityDef::Triggered {
        when: Trigger::BeginningOf {
            step: TriggerStep::EndStep,
            whose: Who::Any,
        },
        body: body(Effect::Exile { what: returned }),
        intervening_if: None,
        once_each_turn: false,
    };
    let departure = AbilityDef::Replacement {
        replaces: Replaces::RememberedLeaves,
        with: ReplaceWith::Exile,
    };
    [activation, end_step, departure]
}

/// CR 702.88a–b: the one-shot trigger a spell's rebound replacement
/// creates. It remembers the card in exile (CR 603.7c).
pub fn rebound_upkeep() -> AbilityDef {
    AbilityDef::Triggered {
        when: Trigger::BeginningOf {
            step: TriggerStep::Upkeep,
            whose: Who::You,
        },
        body: Body::Effect(Mode {
            targets: Vec::new(),
            groups: Vec::new(),
            effect: Effect::PlayNow {
                from: PlaySource::Objects(ObjRef::Noted),
                cast_only: true,
                spells: Vec::new(),
                free: true,
                optional: true,
                count: Some(1),
            },
        }),
        intervening_if: None,
        once_each_turn: false,
    }
}

/// CR 702.95a. The two triggers work independently when creatures
/// enter together. Only the second fixes its partner at that event.
pub fn soulbond_trigger(self_enters: bool) -> AbilityDef {
    let what = if self_enters {
        ObjFilter::This
    } else {
        ObjFilter::Matching(Selector {
            types: alloc::vec![CardType::Creature],
            controller: Who::You,
            other: true,
            ..Default::default()
        })
    };
    AbilityDef::Triggered {
        when: Trigger::Enters(what),
        body: Body::Effect(Mode {
            targets: Vec::new(),
            groups: Vec::new(),
            effect: Effect::Soulbond,
        }),
        intervening_if: Some(Condition::CanPair),
        once_each_turn: false,
    }
}

/// CR 702.94a. A single trigger linked to revealing the first draw.
pub fn miracle_trigger() -> AbilityDef {
    AbilityDef::Triggered {
        when: Trigger::Miracle,
        body: Body::Effect(Mode {
            targets: Vec::new(),
            groups: Vec::new(),
            effect: Effect::Miracle,
        }),
        intervening_if: None,
        once_each_turn: false,
    }
}

/// CR 702.112a,c. The intervening condition is checked on this
/// permanent both as combat damage is dealt and when the trigger resolves.
pub fn renown(n: u32) -> AbilityDef {
    AbilityDef::Triggered {
        when: Trigger::Damage {
            by: Some(ObjFilter::This),
            to: DamageTo::Player(Who::Any),
            combat: Some(true),
            per: DamagePer::Each,
        },
        intervening_if: Some(Condition::SourceMatches {
            what: Selector {
                renowned: Some(false),
                ..Default::default()
            },
            or_control: None,
        }),
        once_each_turn: false,
        body: Body::Effect(Mode {
            targets: Vec::new(),
            groups: Vec::new(),
            effect: Effect::Renown(n),
        }),
    }
}

/// CR 702.99a. This ability is granted to the bearer. A copy of
/// the card can be cast immediately, never kept as a permission.
pub fn cipher_trigger() -> AbilityDef {
    AbilityDef::Triggered {
        when: Trigger::Damage {
            by: Some(ObjFilter::This),
            to: DamageTo::Player(Who::Any),
            combat: Some(true),
            per: DamagePer::Each,
        },
        intervening_if: None,
        once_each_turn: false,
        body: Body::Effect(Mode {
            targets: Vec::new(),
            groups: Vec::new(),
            effect: Effect::May(Box::new(Effect::PlayNow {
                from: PlaySource::EncodedCopy,
                cast_only: true,
                spells: Vec::new(),
                free: true,
                optional: true,
                count: Some(1),
            })),
        }),
    }
}

/// CR 702.192a. The first resolution creates this recurring trigger.
pub fn paradigm_trigger() -> AbilityDef {
    AbilityDef::Triggered {
        when: Trigger::BeginningOf {
            step: TriggerStep::PrecombatMain,
            whose: Who::You,
        },
        body: Body::Effect(Mode {
            targets: Vec::new(),
            groups: Vec::new(),
            effect: Effect::PlayNow {
                from: PlaySource::ParadigmCopy,
                cast_only: true,
                spells: Vec::new(),
                free: true,
                optional: true,
                count: Some(1),
            },
        }),
        intervening_if: None,
        once_each_turn: false,
    }
}

/// CR 702.35a. The owner of this exiled card chooses on resolution.
pub fn madness_trigger() -> AbilityDef {
    AbilityDef::Triggered {
        when: Trigger::Madness,
        body: Body::Effect(Mode {
            targets: Vec::new(),
            groups: Vec::new(),
            effect: Effect::Madness,
        }),
        intervening_if: None,
        once_each_turn: false,
    }
}

/// CR 702.74a. Printed and granted evoke have the same intervening
/// condition. Each instance checks whether an evoke cost was paid.
pub fn evoke_trigger() -> AbilityDef {
    AbilityDef::Triggered {
        when: Trigger::Enters(ObjFilter::This),
        intervening_if: Some(Condition::CastFor(AltKindName::Evoke)),
        body: Body::Effect(Mode {
            targets: Vec::new(),
            effect: Effect::ControllerSacrificesThis,
            groups: Vec::new(),
        }),
        once_each_turn: false,
    }
}

/// CR 702.185a, 608.3g. The permanent the spell became is
/// remembered by this one-shot delayed triggered ability.
pub fn warp_end(permission: u16) -> AbilityDef {
    AbilityDef::Triggered {
        when: Trigger::BeginningOf {
            step: TriggerStep::EndStep,
            whose: Who::Any,
        },
        body: Body::Effect(Mode {
            targets: Vec::new(),
            groups: Vec::new(),
            effect: Effect::WarpExile { permission },
        }),
        intervening_if: None,
        once_each_turn: false,
    }
}

/// CR 702.185a–b. A lasting rule for the owner of that exiled card.
pub fn warp_permission() -> AbilityDef {
    AbilityDef::PlayerRule {
        who: Who::You,
        rule: PlayerRule::PlayWarped,
        only_if: None,
    }
}

/// CR 903.3a, 702.124. These permissions apply only to deck construction.
/// Partner with also generates an ordinary enters trigger.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum CommanderRule {
    CanBeCommander,
    Partner,
    CharacterSelect,
    FatherAndSon,
    FriendsForever,
    Survivors,
    PartnerWith(String),
    ChooseBackground,
    DoctorsCompanion,
    /// CR 113.6n. A limit printed on this card, or no upper bound.
    DeckLimit(Option<u32>),
    /// CR 702.139. Checked only for an outside card in the companion slot.
    Companion(deck::CompanionRequirement),
    /// CR 101.1, 903.4. Ignore this card's all-colors definition
    /// when determining identity. Mana symbols still count.
    ExemptAllColors,
}

impl CommanderRule {
    /// CR 702.124n. A reference to partner without a specific name
    /// includes named and grouped partner but excludes the other variants.
    pub fn is_partner(&self) -> bool {
        matches!(
            self,
            Self::Partner
                | Self::PartnerWith(_)
                | Self::CharacterSelect
                | Self::FatherAndSon
                | Self::FriendsForever
                | Self::Survivors
        )
    }
}

impl CardDef {
    /// CR 301.5, 613.1f. The Equipment has this ability while it is enchanted.
    pub fn granted_by_equipment_aura(&self, index: usize) -> bool {
        self.abilities
            .iter()
            .any(|a| matches!(a, AbilityDef::Enchant(TargetFilter::Permanent(_))))
            && self.abilities.iter().any(|a| {
                let AbilityDef::Static {
                    affected,
                    effects,
                    only_if: None,
                } = a
                else {
                    return false;
                };
                let [ContinuousEffect::GrantAbilities(ids)] = effects.as_slice() else {
                    return false;
                };
                affected.is_equipment_host()
                    && matches!(ids.as_slice(),[id] if usize::from(*id)==index)
            })
    }

    /// D-1184. A resolving ability turns its source into Equipment
    /// and gives it this ability in the same continuous effect.
    pub fn granted_by_equipment_animation(&self, index: usize) -> bool {
        self.abilities.iter().any(|a| {
            if let AbilityDef::Static{affected,effects,..}=a {
                return effects.iter().any(|part|part.equips_group(affected))
                    && effects.iter().any(|part|matches!(part,ContinuousEffect::GrantAbilities(ids)
                        if ids.iter().any(|&i| usize::from(i)==index)));
            }
            let body = match a {
                AbilityDef::Activated { body, .. } | AbilityDef::Triggered { body, .. } => body,
                _ => return false,
            };
            let Body::Effect(mode) = body else { return false; };
            let effect = match &mode.effect {
                Effect::May(inner) => inner.as_ref(),
                other => other,
            };
            matches!(effect, Effect::Apply { what: ObjRef::This, effects, .. }
                if effects.iter().any(ContinuousEffect::makes_equipment)
                    && effects.iter().any(|part| matches!(part, ContinuousEffect::GrantAbilities(ids)
                        if ids.iter().any(|&i| usize::from(i) == index))))
        })
    }

    /// CR 100.2a, 113.6n. Apply the printed exception to the format's
    /// usual limit. None means any number within the deck size.
    pub fn deck_copy_limit(&self, usual: u32) -> Option<u32> {
        if self.supertypes.contains(&Supertype::Basic) {
            return None;
        }
        self.commander_rules()
            .find_map(|rule| match rule {
                CommanderRule::DeckLimit(n) => Some(*n),
                _ => None,
            })
            .unwrap_or(Some(usual))
    }

    fn commander_rules(&self) -> impl Iterator<Item = &CommanderRule> {
        self.abilities.iter().filter_map(|a| match a {
            AbilityDef::Commander(rule) => Some(rule),
            _ => None,
        })
    }

    fn legendary_card(&self) -> bool {
        !self.token && self.face_of.is_none() && self.supertypes.contains(&Supertype::Legendary)
    }

    fn background(&self) -> bool {
        self.has_type(CardType::Enchantment)
            && self.creature_types.iter().any(|t| t == "Background")
    }

    /// CR 903.3, 903.3a, 702.124k. Can this card be a sole commander?
    pub fn can_command(&self) -> bool {
        self.legendary_card()
            && !self.background()
            && (self.has_type(CardType::Creature)
                || self
                    .abilities
                    .iter()
                    .any(|a| matches!(a, AbilityDef::CreatureOutsideBattlefield { .. }))
                || self.creature_types.iter().any(|t| {
                    t == "Vehicle"
                        || t == "Spacecraft" && self.power.is_some() && self.toughness.is_some()
                })
                || self
                    .commander_rules()
                    .any(|r| *r == CommanderRule::CanBeCommander))
    }

    fn doctor(&self) -> bool {
        self.has_type(CardType::Creature)
            && !self.keywords.contains(&Keyword::Changeling)
            && self.creature_types.iter().any(|t| t == "Time Lord")
            && self.creature_types.iter().any(|t| t == "Doctor")
            && self
                .creature_types
                .iter()
                .all(|t| t == "Time Lord" || t == "Doctor" || !is_creature_type(t))
    }

    /// CR 702.124a–m. Any one pairing permission must account for both cards.
    pub fn can_partner(&self, other: &Self) -> bool {
        use CommanderRule::*;
        if self.name == other.name || !self.legendary_card() || !other.legendary_card() {
            return false;
        }
        if self.background() || other.background() {
            return (!self.background() || other.commander_rules().any(|r| *r == ChooseBackground))
                && (!other.background() || self.commander_rules().any(|r| *r == ChooseBackground));
        }
        self.commander_rules().any(|r| match r {
            Partner | CharacterSelect | FatherAndSon | FriendsForever | Survivors => {
                other.commander_rules().any(|s| r == s)
            }
            PartnerWith(name) => {
                *name == other.name
                    && other
                        .commander_rules()
                        .any(|s| matches!(s,PartnerWith(n) if *n==self.name))
            }
            DoctorsCompanion => self.has_type(CardType::Creature) && other.doctor(),
            CanBeCommander | ChooseBackground | DeckLimit(_) | Companion(_) | ExemptAllColors => {
                false
            }
        }) || (other.has_type(CardType::Creature)
            && other.commander_rules().any(|r| *r == DoctorsCompanion)
            && self.doctor())
    }
}

/// CR 702.124j. This triggers even on a nonlegendary card in a non-Commander game.
pub fn partner_search(name: &str) -> AbilityDef {
    AbilityDef::Triggered {
        when: Trigger::Enters(ObjFilter::This),
        intervening_if: None,
        once_each_turn: false,
        body: Body::Effect(Mode {
            targets: alloc::vec![TargetFilter::Player],
            groups: Vec::new(),
            effect: Effect::ChooseCards {
                who: PlayerRef::Target(0),
                from: CardZone::Library,
                cards: alloc::vec![Selector {
                    names: alloc::vec![String::from(name)],
                    ..Selector::default()
                }],
                count: Amount::Fixed(1),
                must: false,
                to: CardDest::Hand,
                reveal: true,
                shuffle: true,
                optional: true,
                share_land_type: false,
                selection: None,
                by: Picker::Owner,
                shown: HandShown::No,
                search_also: Vec::new(),
                from_all: false,
                gain_control: false,
            },
        }),
    }
}

/// CR 310.12b. This ability belongs to the Siege, not to its protector.
pub fn siege_defeated() -> AbilityDef {
    AbilityDef::Triggered {
        when: Trigger::SiegeDefeated,
        intervening_if: None,
        once_each_turn: false,
        body: Body::Effect(Mode {
            targets: Vec::new(),
            groups: Vec::new(),
            effect: Effect::Seq(alloc::vec![
                Effect::Note(Box::new(Effect::Exile { what: ObjRef::This })),
                Effect::CastDefeated,
            ]),
        }),
    }
}

/// D-1758. CR 400.7j. Only this new exile object gains the trigger.
pub fn exile_with_entry_trigger(ability: u16) -> AbilityDef {
    AbilityDef::Triggered {
        when: Trigger::BeginningOf {
            step: TriggerStep::Upkeep,
            whose: Who::You,
        },
        intervening_if: None,
        once_each_turn: false,
        body: Body::Effect(Mode {
            targets: Vec::new(),
            groups: Vec::new(),
            effect: Effect::May(Box::new(Effect::IfDone {
                first: Box::new(Effect::Note(Box::new(Effect::Exile { what: ObjRef::This }))),
                then: Box::new(Effect::Apply {
                    what: ObjRef::Noted,
                    until_end_of_turn: false,
                    effects: alloc::vec![ContinuousEffect::GrantAbilities(alloc::vec![ability])],
                }),
            })),
        }),
    }
}

/// D-1758. CR 113.8. An exiled card's owner controls the trigger.
pub fn exiled_land_trigger(kind: CounterKind) -> AbilityDef {
    AbilityDef::Triggered {
        when: Trigger::EntersWhileInExile(ObjFilter::Matching(Selector {
            types: alloc::vec![CardType::Land],
            controller: Who::You,
            ..Selector::default()
        })),
        intervening_if: None,
        once_each_turn: false,
        body: Body::Effect(Mode {
            targets: Vec::new(),
            groups: Vec::new(),
            effect: Effect::ChooseOne {
                who: PlayerRef::You,
                options: alloc::vec![
                    Effect::PutCounters {
                        what: ObjRef::ThisCard,
                        kind,
                        count: Amount::Fixed(1)
                    },
                    Effect::ReturnFromExileAndDraw(kind),
                ],
            },
        }),
    }
}

/// D-1763. CR 603.4, 702.62b. Further printed triggers
/// of a suspended card, independent of its upkeep trigger.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum SuspendedEvent {
    OpponentCastRemove,
    OpponentCastMayAdd,
    OpponentGraveyardMayRemove,
}

impl SuspendedEvent {
    pub fn trigger(self) -> AbilityDef {
        let remove = Effect::Suspend { last: false };
        let effect = match self {
            Self::OpponentCastRemove => remove,
            Self::OpponentGraveyardMayRemove => Effect::May(Box::new(remove)),
            Self::OpponentCastMayAdd => Effect::PlayerMay {
                who: PlayerRef::TriggeringPlayer,
                effect: Box::new(Effect::TriggeringPlayerPutsCounters {
                    kind: CounterKind::TIME,
                    count: 1,
                }),
            },
        };
        AbilityDef::Triggered {
            when: Trigger::WhileSuspended(self),
            intervening_if: None,
            once_each_turn: false,
            body: Body::Effect(Mode {
                targets: Vec::new(),
                groups: Vec::new(),
                effect,
            }),
        }
    }
}

/// CR 702.62a (D-210). Suspend has two ordinary triggers in exile.
/// Only the upkeep trigger rechecks whether it is suspended.
pub fn suspend_trigger(last: bool) -> AbilityDef {
    AbilityDef::Triggered {
        when: Trigger::Suspend { last },
        intervening_if: None,
        once_each_turn: false,
        body: Body::Effect(Mode {
            targets: Vec::new(),
            groups: Vec::new(),
            effect: Effect::Suspend { last },
        }),
    }
}

/// CR 702.63a–c. The replacement only occurs on the numbered
/// version. The intervening condition belongs solely to upkeep.
pub fn vanishing(n: Option<u32>) -> Vec<AbilityDef> {
    let mut out = Vec::new();
    if let Some(n) = n {
        out.push(AbilityDef::Replacement {
            replaces: Replaces::ThisEnters,
            with: ReplaceWith::EntersWithCounters {
                kind: CounterKind::TIME,
                n,
            },
        });
    }
    let trigger = |when, intervening_if, effect| AbilityDef::Triggered {
        when,
        intervening_if,
        once_each_turn: false,
        body: Body::Effect(Mode {
            targets: Vec::new(),
            groups: Vec::new(),
            effect,
        }),
    };
    out.push(trigger(
        Trigger::BeginningOf {
            step: TriggerStep::Upkeep,
            whose: Who::You,
        },
        Some(Condition::Compare {
            amount: Amount::CountersOnThis(CounterKind::TIME),
            cmp: Cmp::AtLeast,
            n: 1,
        }),
        Effect::RemoveCounters {
            from: CounterSubject::Object(ObjRef::This),
            kind: Some(CounterKind::TIME),
            count: Some(Amount::Fixed(1)),
            up_to: false,
        },
    ));
    out.push(trigger(Trigger::Vanishing, None, Effect::SacrificeThis));
    out
}

/// D-1548. Both grants belong to a single nonmana activation.
/// Its casting permission uses the card identified by the payment.
pub fn exile_hand_land_mana(cost: ManaCost, grant: u16, permission: u16) -> AbilityDef {
    AbilityDef::Activated {
        from: ActivationZone::Hand,
        cost: Cost {
            mana: Some(cost),
            exile_self: true,
            ..Cost::default()
        },
        timing: Timing::Instant,
        only_if: None,
        cycling: false,
        equip: false,
        reduce: None,
        limit: None,
        body: Body::Effect(Mode {
            targets: alloc::vec![TargetFilter::Permanent(alloc::vec![Selector {
                types: alloc::vec![CardType::Land],
                ..Selector::default()
            }])],
            effect: Effect::UntilCastLandMana { grant, permission },
            groups: Vec::new(),
        }),
    }
}

/// CR 605.1a. The land's controller can tap it for two colorless mana.
pub fn land_mana_pair() -> AbilityDef {
    AbilityDef::Mana {
        cost: Cost {
            tap: true,
            ..Cost::default()
        },
        produce: ManaProduce::Fixed(alloc::vec![ManaType::Colorless;2]),
        instant_speed: false,
        once_each_turn: false,
        only_if: None,
        spend: None,
        riders: Default::default(),
        then: None,
    }
}

/// D-966. The exiled card's owner can cast a spell face at
/// normal timing and cost. A land face is never a spell.
pub fn exiled_owner_cast() -> AbilityDef {
    AbilityDef::PlayerRule {
        who: Who::You,
        rule: PlayerRule::PlayThose {
            zone: PlayZone::Exile,
            or_exile: false,
            cards: alloc::vec![Selector {
                not_types: alloc::vec![CardType::Land],
                ..Selector::default()
            }],
            any_type: false,
            any_color: false,
            colorless_as_color: false,
        },
        only_if: None,
    }
}

/// CR 305.2, 601.3, 611.2a. A permission to play a specific
/// exiled card using the usual timing restrictions and costs.
pub fn play_exiled_cards() -> AbilityDef {
    play_exiled_cards_with_mana(false)
}

/// CR 609.4b. Allow spending mana as any color, preserving
/// the ordinary timing, cost and land-play requirements.
pub fn play_exiled_cards_with_mana(any_color: bool) -> AbilityDef {
    AbilityDef::PlayerRule {
        who: Who::You,
        rule: PlayerRule::PlayThose {
            zone: PlayZone::Exile,
            or_exile: false,
            cards: Vec::new(),
            any_type: false,
            any_color,
            colorless_as_color: false,
        },
        only_if: None,
    }
}

/// CR 400.7j, 708.9. The resulting exile object is remembered on
/// this activation. Permission begins on resolution and lasts this turn.
pub fn play_face_down_exile(permission: u16) -> AbilityDef {
    AbilityDef::Activated {
        cost: Cost {
            exile_permanents: Some(CostChoice {
                count: 1,
                what: alloc::vec![Selector {
                    face_down: Some(true),
                    ..Selector::default()
                }],
            }),
            ..Cost::default()
        },
        from: ActivationZone::Battlefield,
        timing: Timing::Instant,
        cycling: false,
        equip: false,
        only_if: None,
        reduce: None,
        limit: None,
        body: Body::Effect(Mode {
            targets: Vec::new(),
            groups: Vec::new(),
            effect: Effect::Lasting {
                abilities: alloc::vec![permission],
                about: Some(ObjRef::Noted),
                until_end_of_turn: true,
                while_source: false,
                until_your_next_turn: false,
                until_your_turn_begins: false,
                until_your_next_end_step: false,
            },
        }),
    }
}

/// D-870. Both the owner and the name come from the targeted permanent.
pub fn returned_name_ban() -> AbilityDef {
    AbilityDef::PlayerRule {
        who: Who::Any,
        rule: PlayerRule::CantCastNamed(None),
        only_if: None,
    }
}

/// CR 119.7. The lasting effect fixes the damaged player.
pub fn life_gain_ban() -> AbilityDef {
    AbilityDef::PlayerRule {
        who: Who::Any,
        rule: PlayerRule::CantChangeLife {
            enchanted: false,
            gain: true,
            loss: false,
        },
        only_if: None,
    }
}

/// D-2043. This restriction applies to all players, including
/// a new controller. The lasting effect supplies the permanent.
pub fn prevent_activations() -> AbilityDef {
    AbilityDef::PlayerRule {
        who: Who::Any,
        rule: PlayerRule::CantActivate {
            sources: Affected::Remembered,
            zones: alloc::vec![AffectZone::Battlefield],
            abilities: Activations::All,
        },
        only_if: None,
    }
}

/// D-770. The player is supplied by the lasting effect.
pub fn noncreature_cast_ban() -> AbilityDef {
    AbilityDef::PlayerRule {
        who: Who::Any,
        rule: PlayerRule::CantCast {
            spells: alloc::vec![Selector {
                not_types: alloc::vec![CardType::Creature],
                ..Selector::default()
            }],
            from: Vec::new(),
            more_than: None,
            unless_sorcery_timing: false,
        },
        only_if: None,
    }
}

/// CR 603.3b, 707.10. Copy that ability, optionally after
/// placing a counter and then checking the resulting total.
pub fn copy_creature_trigger(
    entering: bool,
    by: Who,
    threshold: Option<(CounterKind, u32)>,
) -> AbilityDef {
    let copy = Effect::May(Box::new(Effect::CopySpell {
        haste_and_sacrifice: None,
        what: ObjRef::Triggering,
        count: Amount::Fixed(1),
        copier: None,
        uncopyable: false,
        new_targets: true,
        except: Vec::new(),
    }));
    let effect = if let Some((kind, n)) = threshold {
        Effect::Seq(alloc::vec![
            Effect::PutCounters {
                what: ObjRef::This,
                kind,
                count: Amount::Fixed(1)
            },
            Effect::If {
                test: Condition::Compare {
                    amount: Amount::CountersOnThis(kind),
                    cmp: Cmp::AtLeast,
                    n
                },
                then: Box::new(copy),
            },
        ])
    } else {
        copy
    };
    AbilityDef::Triggered {
        when: Trigger::CreatureAbilityTriggered { entering, by },
        intervening_if: None,
        once_each_turn: false,
        body: Body::Effect(Mode {
            targets: Vec::new(),
            groups: Vec::new(),
            effect,
        }),
    }
}

/// CR 702.144a. The chosen opponent also copies the original.
pub fn demonstrate() -> AbilityDef {
    AbilityDef::Triggered {
        when: Trigger::CastThis,
        intervening_if: None,
        once_each_turn: false,
        body: Body::Effect(Mode {
            targets: Vec::new(),
            groups: Vec::new(),
            effect: Effect::May(Box::new(Effect::IfDone {
                first: Box::new(Effect::CopySpell {
                    haste_and_sacrifice: None,
                    uncopyable: false,
                    copier: None,
                    what: ObjRef::This,
                    count: Amount::Fixed(1),
                    new_targets: true,
                    except: Vec::new(),
                }),
                then: Box::new(Effect::ChooseOpponent(OpponentAction::CopyThisSpell)),
            })),
        }),
    }
}

/// CR 702.40a–b. Printed and granted instances use one definition.
pub fn storm() -> AbilityDef {
    cast_copy_trigger(Trigger::CastThis, Amount::TriggeringAmount)
}

/// CR 702.56a. The trigger remembers its own payment count.
pub fn replicate_trigger() -> AbilityDef {
    cast_copy_trigger(Trigger::CastThisReplicate, Amount::TriggeringAmount)
}

/// CR 702.153a. One copy only when this spell's casualty cost was paid.
pub fn casualty_trigger() -> AbilityDef {
    cast_copy_trigger(Trigger::CastThisCasualty, Amount::Fixed(1))
}

fn cast_copy_trigger(when: Trigger, count: Amount) -> AbilityDef {
    AbilityDef::Triggered {
        when,
        intervening_if: None,
        body: Body::Effect(Mode {
            targets: Vec::new(),
            effect: Effect::CopySpell {
                haste_and_sacrifice: None,
                uncopyable: false,
                copier: None,
                what: ObjRef::This,
                count,
                new_targets: true,
                except: Vec::new(),
            },
            groups: Vec::new(),
        }),
        once_each_turn: false,
    }
}

/// CR 702.60a,b. The reveal is optional before any cards are seen.
pub fn ripple(count: u32) -> AbilityDef {
    AbilityDef::Triggered {
        when: Trigger::CastThis,
        intervening_if: None,
        once_each_turn: false,
        body: Body::Effect(Mode {
            targets: Vec::new(),
            groups: Vec::new(),
            effect: Effect::May(Box::new(Effect::LibraryCast(LibraryCast::Ripple(count)))),
        }),
    }
}

/// CR 702.85a,c (D-171). Each instance triggers independently.
pub fn cascade() -> AbilityDef {
    AbilityDef::Triggered {
        when: Trigger::CastThis,
        intervening_if: None,
        once_each_turn: false,
        body: Body::Effect(Mode {
            targets: Vec::new(),
            groups: Vec::new(),
            effect: Effect::Cascade,
        }),
    }
}

/// One ability printed on a card (CR 113).
// Card definitions are built once when the catalog loads and then only read; the size
// difference between variants costs nothing that matters.
#[allow(clippy::large_enum_variant)]
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum AbilityDef {
    /// The spell ability of an instant or sorcery (CR 113.3a).
    Spell(Body),
    /// A non-mana activated ability (CR 602): `[cost]: [effect]`.
    Activated {
        cost: Cost,
        #[serde(default)]
        timing: Timing,
        /// "Activate only if [condition]" (for the ability's controller).
        #[serde(default)]
        only_if: Option<Condition>,
        body: Body,
        /// The zone the card must be in for the ability to be activated (CR 113.6).
        #[serde(default)]
        from: ActivationZone,
        /// A cycling ability (CR 702.29a, 702.29f: typecycling is cycling). Discarding
        /// the card to pay for it is "cycling" it (CR 702.29c).
        #[serde(default)]
        cycling: bool,
        /// Equip (CR 702.6). Other abilities may also attach the source.
        #[serde(default, skip_serializing_if = "core::ops::Not::not")]
        equip: bool,
        /// "This ability costs {1} less to activate for each …" (CR 602.2b, 601.2f,
        /// 118.7a): this much less generic mana, counted for its controller as the cost is
        /// determined. Serialized only when there is one.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        reduce: Option<ActivationCut>,
        /// "Activate only once each turn", "… only twice each turn", "Activate only once"
        /// (CR 602.1b, 602.5b; D-119): how often this object may activate this ability.
        /// Serialized only when there is one.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        limit: Option<ActivationLimit>,
    },
    /// CR 607.2a, 607.3. One reduction if the spell shares
    /// a card type with any card in this permanent's imprint.
    ImprintReduction(u32),
    /// A static ability: "[Selector] spells you cast cost {N} less to cast" (generic mana
    /// only, CR 118.7a). The selector is matched against the spell being cast.
    CostReduction {
        spells: Selector,
        amount: u32,
        /// Spells any player casts ("creature spells of the chosen type cost {2} less"),
        /// not only the controller's ("… spells you cast").
        #[serde(default, skip_serializing_if = "core::ops::Not::not")]
        anyone: bool,
    },
    /// "This spell costs {N} less to cast[, where N is …]": functions while it is cast.
    SelfCostReduction(Amount),
    /// An activated mana ability (CR 605.1a): no target, adds mana, resolves at once
    /// (CR 605.3b). Its cost includes `{T}` or a sacrifice (D-066); it may also cost mana
    /// and life.
    Mana {
        cost: Cost,
        produce: ManaProduce,
        /// CR 602.5e, 605.3a. This ability requires priority,
        /// even when payment would otherwise permit activation.
        #[serde(default, skip_serializing_if = "core::ops::Not::not")]
        instant_speed: bool,
        /// CR 602.5b–c. Limit this mana ability on this object.
        #[serde(default, skip_serializing_if = "core::ops::Not::not")]
        once_each_turn: bool,
        /// "Activate only if [condition]" (CR 602.5b).
        #[serde(default)]
        only_if: Option<Condition>,
        /// "Spend this mana only …" (CR 106.6).
        #[serde(default)]
        spend: Option<ManaRestriction>,
        /// What spending this mana does besides paying (CR 106.6): "that spell can't be
        /// countered", "when that mana is spent to cast …, …" (D-110). Serialized only
        /// when there is something.
        #[serde(default, skip_serializing_if = "ManaRiders::is_none")]
        riders: ManaRiders,
        /// What else it does as it resolves, after adding the mana (CR 605.3b): "This
        /// land deals 1 damage to you", "You gain 2 life". Nothing with a target (CR
        /// 605.5a) and nothing that moves a card to or from a library (CR 605.1a).
        #[serde(default)]
        then: Option<Effect>,
    },
    /// A triggered ability (CR 603): "[When/Whenever/At] `when`, [if `intervening_if`,] `body`."
    Triggered {
        when: Trigger,
        #[serde(default)]
        intervening_if: Option<Condition>,
        body: Body,
        /// "This ability triggers only once each turn" (D-112): it doesn't trigger again in
        /// a turn in which this object's ability has triggered (an object that changed zones
        /// is a new object, CR 400.7). Serialized only when set.
        #[serde(default, skip_serializing_if = "core::ops::Not::not")]
        once_each_turn: bool,
    },
    /// A static ability generating a continuous effect (CR 604, 611.3): `effects` apply to
    /// `affected`. One ability = one effect that may have parts in several layers (CR 613.6).
    Static {
        affected: Affected,
        effects: Vec<ContinuousEffect>,
        /// "… as long as [condition]" / "during your turn, …": the effect exists only
        /// while this holds for the source's controller.
        #[serde(default)]
        only_if: Option<Condition>,
    },
    /// A static ability generating a replacement effect (CR 614).
    Replacement {
        replaces: Replaces,
        with: ReplaceWith,
    },
    /// CR 702.5: "Enchant [filter]" — what an Aura spell targets and what the Aura can
    /// enchant (CR 303.4a).
    Enchant(TargetFilter),
    /// "As an additional cost to cast this spell, [sacrifice a creature / discard a card /
    /// pay N life]" (CR 601.2b, 601.2f). Only the non-mana parts of the cost are used.
    AdditionalCost(Cost),
    /// A static ability restricting how the `affected` creatures attack or block
    /// (CR 508.1c, 509.1b): "can't attack", "can't block", "can't be blocked".
    CombatRule {
        affected: Affected,
        rule: CombatRule,
    },
    /// A static ability that changes a rule of the game for players rather than any
    /// object's characteristics (CR 613.10, 613.11): "you have no maximum hand size", "you
    /// may play an additional land on each of your turns", "you have hexproof", "you may
    /// play lands from your graveyard". `who` is relative to the ability's controller; the
    /// rule holds while `only_if` holds for that controller.
    PlayerRule {
        who: Who,
        rule: PlayerRule,
        #[serde(default)]
        only_if: Option<Condition>,
    },
    /// A static ability that functions only while its card is in `zone` (CR 113.6b): "as
    /// long as this card is in your graveyard [and you control a Mountain], creatures you
    /// control have haste". So far only a [`AbilityDef::Static`] about permanents, from the
    /// graveyard; "you" is the card's owner.
    FromZone {
        zone: ActivationZone,
        ability: Box<AbilityDef>,
    },
    /// An alternative cost of the card's own (CR 118.9): a way to cast it, offered beside
    /// casting it for its mana cost.
    AlternativeCost(AltCost),
    /// CR 614.5, 707.10. A battlefield replacement adds one copy,
    /// with permission to choose new targets, each time you would
    /// copy a spell one or more times.
    AdditionalSpellCopy,
    /// CR 603.2d: "If [`cause`] causes a triggered ability of [`sources`] to trigger, that
    /// ability triggers an additional time." Not a replacement effect: it is counted as the
    /// ability triggers, from permanents on the battlefield (or, for an ability that looks
    /// back in time, as they last existed there). `sources` is matched against the source
    /// of the triggered ability, relative to this ability's source and controller; `cause:
    /// None` = whatever made it trigger (D-073).
    AdditionalTrigger {
        sources: ObjFilter,
        cause: Option<TriggerCause>,
        /// D-384. The trigger can also belong to a spell on the stack.
        #[serde(default, skip_serializing_if = "is_false")]
        include_spells: bool,
        /// D-1379. Also include emblems you own in the command zone.
        #[serde(default, skip_serializing_if = "is_false")]
        include_emblems: bool,
        /// CR 702.195c. Check at the same time as the source, including look-back.
        #[serde(default, skip_serializing_if = "is_false")]
        requires_story: bool,
    },
    /// CR 101.2, 701.6: "This spell can't be countered" (`spells: None`: an ability of the
    /// spell itself, which works on the stack) or "[`spells`] can't be countered" (an
    /// ability of a permanent; the spell is matched on the stack relative to this
    /// ability's source and controller). Not a replacement effect (CR 614.17): a spell or
    /// ability that would counter it does nothing to it (D-073).
    CantBeCountered { spells: Option<Selector> },
    /// CR 101.2, 701.6. A battlefield prohibition also covering
    /// activated and triggered abilities on the stack.
    SpellsAndAbilitiesCantBeCountered,
    /// CR 701.19c: "[the affected permanents] can't be regenerated" — regeneration shields
    /// aren't applied to them (they may still be made). A static ability, or a rule a
    /// lasting effect carries ("target creature can't be regenerated this turn").
    CantBeRegenerated(Affected),
    /// CR 605.1b, 106.12a: "Whenever [`tapped`] is tapped for mana, [`to`] adds an additional
    /// [`adds`]" — a triggered mana ability (D-102): it triggers as a mana ability with {T}
    /// in its cost of a matching permanent resolves and makes mana, and resolves right away
    /// (605.4a). `by`: who must have tapped it ("whenever you tap …"), relative to this
    /// ability's controller.
    ManaTrigger {
        tapped: Affected,
        by: Who,
        adds: ManaExtra,
        to: ManaTo,
        /// CR 605.4a. The designation is checked as the land produces mana.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        monarch: Option<Who>,
    },
    /// CR 502.3 (D-134): the permanent a lasting rule is about doesn't untap during
    /// its controller's next untap step. Does not affect other untap actions.
    DoesntUntapNext,
    /// CR 614.10a (D-134): replace your next untap step with nothing, once.
    SkipNextUntapStep,
    /// CR 118.8, 601.2b: one mandatory additional payment, chosen on
    /// announcement. A mana component adds to the spell's base cost.
    AdditionalCostChoice(Vec<Cost>),
    /// CR 601.2f. If the condition holds when the cost is determined,
    /// reduce generic mana for this spell (None) or for matching spells
    /// you cast while the source is on the battlefield (Some).
    ConditionalReduction {
        spells: Option<Selector>,
        amount: u32,
        only_if: Box<Condition>,
    },
    /// CR 702.88a (D-166): a static ability on a spell. Its replacement
    /// creates the delayed trigger at index `upkeep` of [`CardDef::granted`].
    Rebound { upkeep: u16 },
    /// A spell's optional additional payment (CR 118.8, 601.2b).
    OptionalCost { kind: OptionalCostKind, cost: Cost },
    /// CR 502.3, 611.3a (D-179): these permanents don't untap in
    /// their controllers' untap steps. Doesn't affect untap actions
    /// caused by other effects.
    DoesntUntap {
        what: UntapSubject,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        only_if: Option<Box<Condition>>,
    },
    /// CR 502.3 (D-196). During each other player's untap step, untap
    /// this permanent or the indicated permanents you control.
    UntapOtherPlayer {
        what: UntapSubject,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        only_if: Option<Box<Condition>>,
    },
    /// CR 601.3. A prohibition on casting this spell outside its
    /// turn or phase restriction, including casts during resolution.
    CastTiming(Timing),
    /// CR 702.37a–b, 702.168a. The cost to turn face up. All
    /// three abilities allow casting the face-down spell for {3}.
    TurnUp { kind: TurnUpKind, cost: ManaCost },
    /// CR 702.62a. Special action in hand and two abilities in exile.
    Suspend {
        n: u32,
        mana: ManaCost,
        upkeep: u16,
        last: u16,
    },
    /// Deck construction only. See [CommanderRule].
    Commander(CommanderRule),
    /// CR 601.2c,f. Reduce this spell once if any chosen target
    /// matches, including one chosen for a later instruction.
    TargetReduction {
        valid: Box<TargetFilter>,
        amount: u32,
    },
    /// CR 604.3a, 613.3. Unconditional extra creature subtypes in
    /// every zone. Apply before other type changes, like changeling.
    AdditionalCreatureTypes(Vec<CreatureType>),
    /// CR 602.2b, 601.2f. A permanent's reduction to activation costs.
    ActivationReduction {
        group: ActivationGroup,
        /// None means the power of this permanent.
        amount: Option<u32>,
        minimum_one: bool,
    },
    /// CR 701.43d, 607.2h. An optional attack cost, possibly
    /// linked to a separate "when you do" ability in `granted`.
    Exert {
        first_only: bool,
        trigger: Option<u16>,
    },
    /// CR 602.2a, 605.3. Exile this card from your hand to add
    /// a single mana. This ability is only active in its owner's hand.
    ExileHandForMana(ManaType),
    /// CR 307.5a and 603.7g. A timing permission paired with
    /// a delayed sacrifice for a spell cast outside sorcery timing.
    FlashWithSacrifice { cleanup: u16 },
    /// CR 103.6a. Put this card onto the battlefield from the kept hand.
    /// With a counter it enters with one, then exile one other card.
    BeginOnBattlefield {
        not_first: bool,
        counter_then_exile: Option<CounterKind>,
    },
    /// CR 702.174a–b. The ordinary spell body applies without the
    /// promise. The other body runs after giving the gift on resolution.
    Gift { gift: Gift, promised: Body },
    /// CR 101.1, 704.5j. Exempt matched permanents without
    /// changing the legendary supertype.
    IgnoreLegendRule(Box<Selector>),
    /// CR 601.2f. An opponent's spell targeting this permanent
    /// costs this much additional life to cast.
    TargetLife(u32),
    /// CR 702.127a, 709.4c. A graveyard casting permission, a
    /// prohibition elsewhere and an exile replacement on the spell.
    Aftermath,
    /// CR 702.187c. Mayhem with no price grants permission to play this card.
    MayhemPlay,
    /// CR 605.1b, 607.2d. A land's ability added one or more
    /// mana of your chosen color. Add one mana of that color.
    LandManaBonus,
    /// CR 603.6a. Entries that cannot cause a trigger.
    SuppressEntryTriggers(EntryTriggerLimit),
    /// CR 702.122a. A contribution only when this creature crews a Vehicle.
    CrewPower(CrewPower),
    /// CR 702.33g. Resolve this body when kicker was paid instead
    /// of requiring the targets of both alternatives.
    KickedSpell(Body),
    /// CR 702.47a. A static ability in hand. Pay this
    /// additional cost to add this text to an Arcane spell.
    SpliceArcane(ManaCost),
    /// CR 101.1, 118.7c. Only the colored component of
    /// the matching spell is reduced.
    ColoredReduction {
        spells: Selector,
        colors: Vec<Color>,
    },
    /// CR 118.7b–c, 601.2i. For the first instant or sorcery
    /// you cast each turn. Excess reduction applies to generic mana.
    FirstInstantSorceryReduction {
        color: Color,
        for_each: Box<Selector>,
    },
    /// CR 118.9d, 601.2f. A fixed generic cost increase.
    SpellTax {
        caster: TaxCaster,
        spells: TaxSpells,
        amount: u32,
    },
    /// CR 118.7a. Reduce a matching spell's price by the source's
    /// power, counters, a permanent count or this turn's player history.
    CountedReduction {
        spells: Selector,
        count: Box<Amount>,
        your_turn: bool,
    },
    /// CR 113.6b. Another spell of this subtype, from an
    /// ability active in the command zone and on the battlefield.
    CommandReduction { spells: Selector, amount: u32 },
    /// CR 702.192a. This spell sets up its delayed trigger only
    /// on the first resolution of its name for the controller.
    Paradigm { trigger: u16 },
    /// CR 701.27i. Apply as the permanent takes on this face.
    /// The indices name the granted abilities of the resulting face.
    AsTransformsEmblem { abilities: Vec<u16> },
    /// D-773. A permanent or the creature equipped by it
    /// cannot be sacrificed, whether as a cost or an effect.
    CantSacrifice { equipped: bool },
    /// D-736, CR 601.2f. Add this cost for each target after the first.
    Strive(ManaCost),
    /// CR 107.3a, 601.2b. Cap this spell's X at the number
    /// of players still in the game at announcement.
    XMaxPlayers,
    /// CR 118.8. One optional payment of 2 life reduces a permanent
    /// spell of this color by one mana of that color only.
    LifeForColor(Color),
    /// CR 601.3b, 609.4. A creature Aura may be cast as though
    /// it had flash when it targets a commander.
    FlashTargetingCommander,
    /// D-872. Announce a count before X. Choose eligible cards from
    /// the caster's hand while paying the corresponding additional cost.
    ExileDiscount { color: Color, each: u32 },
    /// CR 122.1d, 614.17. Permanents of these players keep
    /// their stun counters even when untapping is replaced.
    CantRemoveStunCounters(Who),
    /// CR 101.2, 122.6. None for the source itself, otherwise
    /// all permanents of the listed types and controllers.
    CantPutCounters {
        on: Option<Selector>,
        kind: Option<CounterKind>,
    },
    /// CR 601.2f, 602.2b. One increase per static ability when an
    /// opposing spell or activation targets any matching permanent.
    TargetTax {
        targets: TaxTargets,
        amount: u32,
        #[serde(default, skip_serializing_if = "core::ops::Not::not")]
        activated: bool,
    },
    /// CR 602.2b, 605.3. Pay this much additional life for each
    /// mana ability of this object, including intrinsic ones.
    ManaLifeTax(u32),
    /// CR 601.3. A prerequisite on casting this spell from any zone.
    CastIf(PlayerComparison),
    /// CR 614.17. Applies to cards in graveyards and optionally libraries.
    CantEnterFrom { cards: EntryBan, libraries: bool },
    /// CR 601.2a,f. Your spells cast from a specified zone.
    OriginReduction { origin: CastOrigin, amount: u32 },
    /// CR 702.170a. The generic part of plotting a card from hand.
    PlotReduction(u32),
    /// D-895. Reduce the generic cost of an Aura spell its controller
    /// casts targeting the creature this Aura enchants.
    EnchantedAuraDiscount(u32),
    /// CR 116.2m. Reduce the generic part of each unlock cost you pay.
    UnlockReduction(u32),
    /// CR 615.12. A static prohibition while on the battlefield.
    CantPreventDamage(Unpreventable),
    /// CR 118.8, 601.3. Casting this card through its own graveyard
    /// permission adds this counter payment to its other costs.
    GraveyardCounterCost(CounterCost),
    /// D-1053. A turn-based draw on each opponent's draw step.
    DrawDuringOpponentsDrawSteps,
    /// CR 205.3i, 604.3. A printed land subtype definition.
    AllNonbasicLandTypes,
    /// D-686. A printed definition that functions before the game
    /// begins and in every zone except the battlefield.
    CreatureOutsideBattlefield {
        subtype: CreatureType,
        power: i32,
        toughness: i32,
    },
    /// CR 101.2, 603.7. A prohibition on your own triggered
    /// abilities causing you to exile or sacrifice a permanent.
    CantMoveFromTrigger { on: Box<Selector>, exile: bool },
    /// CR 603.10a. A creature dying cannot cause an ability to trigger.
    SuppressCreatureDeathTriggers,
    /// CR 107.3, 614.17. This spell can't be countered at or above this X.
    CantBeCounteredAtX(u32),
    /// CR 107.3, 615.12. Damage by this spell can't be prevented at or above this X.
    CantPreventDamageAtX(u32),
    /// CR 120.6, 514.2. Keep damage marked on this permanent
    /// (None) or on creatures of the specified players.
    KeepMarkedDamage { creatures: Option<Who> },
    /// CR 101.2, 707.10. This spell can't be copied on the stack.
    CantCopyThisSpell,
    /// CR 611.2c. Spells of these colors can't counter your spells
    /// or target your creatures. A rule carried by a lasting effect.
    CantCounterOrTargetWithSpells(Vec<Color>),
    /// CR 702.99. The exile card grants its bearer a combat trigger.
    Cipher { trigger: u16 },
    /// D-1303. Announce any number of nonland permanents
    /// to sacrifice for one generic mana off per permanent.
    SacrificeNonlandDiscount,
    /// CR 502.3. The permanent a lasting rule refers to skips
    /// untapping during each of its controller's untap steps.
    DoesntUntapDuringStep,
    /// CR 702.133. A graveyard permission with a discard and an exit replacement.
    JumpStart,
    /// CR 611.2c. An opponent of the spell's controller cannot target
    /// the object of this lasting effect with spells or abilities.
    OpponentsCantTarget,
    /// CR 614.17, 708.8. A face-down creature enchanted by this
    /// Aura cannot be turned face up by a special action or effect.
    CantTurnEnchantedFaceUp,
    /// CR 601.3b. Only when targeting a permanent you control.
    FlashTargetingControlledPermanent,
    /// CR 702.48. One chosen permanent reduces this spell's total cost.
    Offering(Offering),
    /// CR 101.1, 702.185a. Grants only the card's warp cast.
    GraveyardWarp,
    /// CR 601.2f,i. Each earlier spell this caster cast adds {1}.
    PriorSpellTax,
    /// CR 303.4e. The Aura's controller determines whose
    /// spells and abilities may target the enchanted creature.
    OpponentsCantTargetEnchanted,
    /// CR 601.2f. Explicit mana increase for each target beyond the first.
    ExtraTargetCost(ManaCost),
    /// CR 101.2, 601.3. A prohibition on casting this spell from any zone.
    CantCastIf(PlayerComparison),
    /// CR 701.27i. Apply this choice as the new face comes up.
    AsTransformsChooseOpponent,
    /// CR 107.3a–b. This spell cannot be cast with X equal to zero.
    XMinimumOne,
    /// CR 614.17. Sacrifices caused by opposing spells and abilities.
    OpponentsCantCauseSacrifice,
    /// CR 120.3d, 609.4. Apply the result of wither to all damage
    /// dealt to creatures without granting an ability to its source.
    DamageAsWither,
    /// CR 607.2a, 601.2f. One generic mana per distinct type shared
    /// by the spell and any of the cards linked to this permanent.
    SharedExiledTypeReduction,
    /// CR 601.2f. While this permanent is untapped, raise the
    /// mana component of each spell's total cost to at least N.
    UntappedSpellMinimum(u32),
    /// CR 903.8, 119.4. Pay two life per previous command-zone cast
    /// in place of that cast's generic tax.
    CommanderLifeTax,
    /// CR 106.7, 601.2f. One generic reduction on this spell per
    /// opposing land capable of producing the specified type.
    OpposingLandReduction(ManaType),
    /// D-1539. CR 103.6b. Reveal this card once for its one-shot
    /// delayed trigger. It stays in its owner's hand.
    RevealOpening { trigger: u16 },
    /// D-2024. The permanent doesn't untap during the next untap
    /// step of the targeted player, even if control changes.
    DoesntUntapAtTargetStep,
    /// CR 700.5a. Counts once per devotion query, before layer four.
    DevotionBonus,
    /// CR 614.5, 701.44. A creature you control explores twice
    /// in place of each exploration.
    DoubleExplore,
    /// CR 118.7a, 601.2f,i. One generic mana per counter of this kind
    /// on the source, for the first matching spell you cast each turn.
    FirstSpellCounterReduction { spells: Selector, kind: CounterKind },
    /// CR 702.37e. Pay the sacrifice with the permanent still face down.
    MorphSacrifice(Box<Cost>),
    /// CR 607.2d. As this Equipment becomes attached to a creature,
    /// its controller chooses a creature card name and a creature type.
    ChooseAsAttached,
    /// CR 118.7c. Reduce your spells by these symbols, with excess
    /// applying to generic mana.
    FlexibleSpellReduction(Vec<Color>),
    /// CR 113.6f. Applies to the prospective caster in every zone.
    /// A separate permission must allow the cast in the first place.
    CastOnlyFromYourGraveyard,
    /// CR 118.9d, 601.2f. Reduce this kind of alternative price
    /// by the caster's command-zone casts of their commanders.
    ReduceByCommanderCasts(AltKindName),
    /// CR 614.5, 701.50d–e. Replace a creature's positive
    /// connive instruction with one draw then ordinary connive.
    DrawBeforeConnive,
    /// CR 118.8, 601.2f. An additional sacrifice of half the
    /// caster's permanents of this type, rounded up.
    SacrificeHalfOnCast(CardType),
    /// CR 702.33b. Two distinct fixed mana kickers, in printed order.
    KickerPair([ManaCost; 2]),
    /// CR 301.5c, 701.3b, 704.5n. Apply to attachment and
    /// continued attachment. Equip keeps its ordinary target.
    EquipMinimumPower(u32),
    /// CR 118.8, 601.3. Cast this card from the graveyard by paying
    /// this much life and discarding one card as additional costs.
    GraveyardLifeDiscard { life: u32 },
    /// CR 611.2d. A spell from this zone costs X less. Measure
    /// the amount once, when the resolving effect fixes X.
    OriginReductionX(CastOrigin),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Offering {
    Artifact,
    CreatureType(CreatureType),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Unpreventable {
    All,
    Combat,
    YourCreaturesCombat,
    ByThis,
}

/// D-889. The caster's individual zones and shared zones.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum CastOrigin {
    YourGraveyard,
    Exile,
    YourGraveyardOrExile,
    OutsideYourHand,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum EntryBan {
    Creature,
    Permanent,
    NonlandPermanent,
}

/// Objects protected by a single targeting cost increase (D-884).
/// Group filters include only permanents the source's player controls.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum TaxTargets {
    This,
    Commanders,
    Subtype(CreatureType),
    CreaturesOrPlaneswalkers,
    /// CR 601.2f. One charge for the player or any of their permanents.
    YouOrYourPermanents,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum TaxCaster {
    Anyone,
    You,
    Opponent,
    OutsideOwnTurn,
    OpponentOnYourTurn,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum TaxSpells {
    Any,
    Noncreature,
    /// CR 205.2b. A spell matching several types pays once.
    Types(Vec<CardType>),
    /// CR 601.2a. The zone the spell was cast from.
    GraveyardOrExile,
    /// CR 202.3e. Inclusive of every X at the value chosen.
    NoncreatureAtLeast(u32),
    /// CR 607.2d. The name chosen as this permanent entered.
    ChosenName,
    /// CR 205.2b. A spell with the specified type is exempt
    /// regardless of its other types.
    WithoutType(CardType),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum CrewPower {
    Bonus(u8),
    Toughness,
    /// CR 702.122, 702.171. Match both the ability and its source.
    CrewAndSaddleBonus(u8),
    CrewAndSaddleToughness,
}

/// CR 603.2, 603.6a. Apply only to the entry event.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum EntryTriggerLimit {
    Creatures,
    ArtifactsOrCreatures,
    OpposingPermanents,
}

/// CR 702.174. The gift a spell can promise an opponent.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Gift {
    Card,
    TappedFish,
    Food,
    Treasure,
    ExtraTurn,
    Octopus,
}

impl Gift {
    /// CR 702.174d–i. Shared by the spell instruction and the
    /// permanent's separately resolving triggered ability.
    pub fn effect(self) -> Effect {
        let who = PlayerRef::GiftRecipient;
        let count = Amount::Fixed(1);
        match self.token() {
            None if self == Gift::ExtraTurn => Effect::ExtraTurns {
                who,
                count,
                special: None,
            },
            None => Effect::Draw { who, amount: count },
            Some(t) if self == Gift::TappedFish => Effect::CreateTappedToken {
                who,
                count,
                token: t.into(),
            },
            Some(t) => Effect::CreateToken {
                who,
                count,
                token: t.into(),
            },
        }
    }

    pub fn entry_trigger(self) -> AbilityDef {
        AbilityDef::Triggered {
            when: Trigger::EntersGift(self),
            intervening_if: None,
            body: Body::Effect(Mode {
                targets: Vec::new(),
                groups: Vec::new(),
                effect: self.effect(),
            }),
            once_each_turn: false,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Card => "a card",
            Self::ExtraTurn => "an extra turn",
            Self::TappedFish => "a tapped Fish",
            Self::Octopus => "an Octopus",
            Self::Food => "a Food",
            Self::Treasure => "a Treasure",
        }
    }

    pub fn token(self) -> Option<&'static str> {
        match self {
            Self::Card | Self::ExtraTurn => None,
            Self::TappedFish => Some("u_1_1_fish"),
            Self::Octopus => Some("u_8_8_octopus"),
            Self::Food => Some("c_a_food_sac"),
            Self::Treasure => Some("c_a_treasure_sac"),
        }
    }

    pub fn prompt(self) -> &'static str {
        match self {
            Self::Card => "Promise an opponent a card?",
            Self::ExtraTurn => "Promise an opponent an extra turn?",
            Self::TappedFish => "Promise an opponent a tapped Fish?",
            Self::Octopus => "Promise an opponent an Octopus?",
            Self::Food => "Promise an opponent a Food?",
            Self::Treasure => "Promise an opponent a Treasure?",
        }
    }
}

/// CR 514.3a. A one-shot cleanup trigger about the permanent
/// the spell becomes, even after a change of controller.
pub fn cleanup_sacrifice() -> AbilityDef {
    AbilityDef::Triggered {
        when: Trigger::BeginningOf {
            step: TriggerStep::Cleanup,
            whose: Who::Any,
        },
        intervening_if: None,
        once_each_turn: false,
        body: Body::Effect(Mode {
            targets: Vec::new(),
            groups: Vec::new(),
            effect: Effect::ControllerSacrifices {
                what: ObjRef::Noted,
            },
        }),
    }
}

/// CR 602.2b. A price modifier attached to one specific ability.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ActivationCut {
    Count(Box<Amount>),
    /// D-521. One less generic mana for each distinct color
    /// of the chosen target of this equip ability.
    EquipTargetColors,
    /// D-1806. An alternative printed price for this equip ability.
    /// Either route has the same targets, timing and ability identity.
    EquipAlternative(Box<Cost>),
    /// D-1796. Reduce this ability's generic cost by one during your turn.
    YourTurn,
    /// D-2103. Use current power before the Equipment attaches.
    EquipTargetPower,
    /// D-2103. Count only this kind on the chosen creature.
    EquipTargetCounters(CounterKind),
    /// CR 602.2b. One tap ability with either of two fixed mana payments.
    TapAlternative(Box<Cost>),
    /// CR 107.14, 602.2b. A fixed energy payment instead of mana.
    EnergyAlternative(Box<Cost>),
}

/// D-232. Sources and abilities covered by a reduction.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ActivationGroup {
    /// Cycling abilities you activate, including typecycling.
    Cycling,
    /// Equip abilities you activate.
    Equip {
        which: EquipGroup,
        your_turn: bool,
    },
    Permanents(Box<Selector>),
    EnchantedArtifact,
    YourGraveyard {
        creatures: bool,
        with_commander: bool,
    },
    /// CR 702.49, including commander ninjutsu.
    Ninjutsu,
    /// CR 605.1a. Nonmana abilities you activate in any zone.
    YourNonmana,
    /// D-1333. Include mana abilities, even if the first activation was free.
    FirstArtifact,
    /// CR 602.2b, 601.2f. During your turn only.
    FirstTargetingYourCreature,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum EquipGroup {
    All,
    OtherEquipment,
    TargetingThis,
    ThisTargetingColorless,
    ThisEquipment,
    TargetingEnchanted,
}

/// CR 708.6. Which rules gave an object its public characteristics.
/// A megamorph spell is cast using a morph ability (CR 702.37b).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum FaceDown {
    Morph,
    Disguise,
    Manifest,
    Cloak,
    /// CR 406.3a, 702.143. In exile with no characteristics.
    Foretell,
    /// CR 406.3, 702.75a. The current and prior viewers retain access.
    Hideaway,
    /// CR 406.3. No player has been allowed to look at this exiled card.
    Exiled,
    /// CR 708.2. An effect specified a Forest land for the face-down side.
    Forest,
    /// CR 708.2a. A permanent turned face down or entering face
    /// down without a specified template.
    Turned,
    /// CR 708.2. An effect specifies a 2/2 Cyberman artifact creature.
    Cyberman,
    /// CR 708.2. A 2/2 Horror creature with no other characteristics.
    Horror,
}

impl FaceDown {
    /// CR 406.3, 702.143f, 708.9. An exile look permission is
    /// not the public reveal required for foretell at game end.
    pub const fn private_exile(self) -> bool {
        matches!(self, Self::Exiled | Self::Hideaway)
    }

    pub const fn card(self) -> CardDefId {
        match self {
            Self::Morph | Self::Manifest | Self::Turned => CardDefId::FACE_DOWN,
            Self::Disguise | Self::Cloak => CardDefId::DISGUISED,
            Self::Foretell | Self::Hideaway | Self::Exiled => CardDefId::FORETOLD,
            Self::Forest => CardDefId::FACE_DOWN_FOREST,
            Self::Cyberman => CardDefId::FACE_DOWN_CYBERMAN,
            Self::Horror => CardDefId::FACE_DOWN_HORROR,
        }
    }

    /// CR 701.40b, 701.58b. The card can be shown to pay its mana cost.
    pub const fn can_show_creature(self) -> bool {
        matches!(self, Self::Manifest | Self::Cloak)
    }

    pub fn cast_cost() -> ManaCost {
        ManaCost {
            symbols: alloc::vec![ManaSymbol::Generic(3)],
        }
    }
}

/// CR 701.40b–d, 701.58b–d, 702.37e, 702.168d. How the special
/// action is being paid for. Only the keywords are printed abilities.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum TurnUpKind {
    Morph,
    Megamorph,
    Disguise,
    ManaCost,
}

impl TurnUpKind {
    pub const fn face_down(self) -> Option<FaceDown> {
        match self {
            Self::Morph | Self::Megamorph => Some(FaceDown::Morph),
            Self::Disguise => Some(FaceDown::Disguise),
            Self::ManaCost => None,
        }
    }
}

/// CR 701.40, 701.58, 701.62. By default hand and library refer
/// to the player carrying out the instruction.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ManifestMode {
    Library {
        cloak: bool,
    },
    Hand {
        cloak: bool,
    },
    Dread,
    /// Manifest the top card of the event player's library.
    #[serde(rename = "DamagedPlayerLibrary")]
    TriggeringPlayerLibrary,
}

impl ManifestMode {
    pub const fn status(self) -> FaceDown {
        match self {
            Self::Library { cloak: true } | Self::Hand { cloak: true } => FaceDown::Cloak,
            _ => FaceDown::Manifest,
        }
    }
}

/// What a continuous untap-step rule applies to (CR 502.3).
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum UntapSubject {
    This,
    /// The object this permanent enchants, whatever its current
    /// types (CR 303.4m). The exception looks at that object's controller.
    Enchanted {
        unless_monarch: bool,
    },
    /// The creature this permanent equips (CR 301.5f).
    Equipped,
    Matching(Box<Selector>),
    /// Only if it attacked during its controller's last turn.
    AttackedLastTurn(PriorAttacker),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum PriorAttacker {
    This,
    Enchanted,
    Creature,
}

/// Which optional cost was chosen. A spell copy inherits this decision
/// separately from any alternative cost (CR 118.9d, 707.10).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum OptionalCostKind {
    Buyback,
    /// CR 702.42a. Choose all modes of this spell.
    Entwine,
    /// CR 702.33a. One kicker cost, paid at most once.
    Kicker,
    /// CR 702.175a. A single printed offspring cost.
    Offspring,
    /// CR 702.33c. Zero denotes the printed cost. A nonzero
    /// number records how often this spell was kicked.
    Multikicker(u32),
    /// CR 702.174a. The opponent chosen when promising this gift.
    Gift(u8),
    /// CR 702.166. Optional sacrifice of an artifact,
    /// enchantment or token when casting this spell.
    Bargain,
    /// CR 118.8, 701.67. A single optional waterbend cost.
    Waterbend,
    /// CR 702.157. The printed squad price carries zero, a
    /// cast spell carries the number of payments chosen.
    Squad(u32),
    /// CR 118.8, 701.68. One optional additional blight cost.
    Blight,
    /// CR 700.2. Paying the blight cost selects all modes instead.
    BlightAllModes,
    /// CR 702.153a. Required minimum power for the sacrifice.
    Casualty(u16),
    /// CR 702.56a. Zero for the printed ability, otherwise its
    /// distinct number of payments when casting this spell.
    Replicate(u32),
    /// CR 118.8, 601.3b. An additional cost allowing this
    /// spell to be cast as though it had flash.
    PayForFlash,
    /// CR 118.8, 601.2b,h. Reveal a matching card in hand or
    /// choose a permanent of that type at payment.
    RevealOrChoose,
    /// CR 701.59c. This spell's own additional cost.
    CollectEvidence,
    /// CR 702.33b,d. The paid subset, inherited by a spell copy.
    KickerPair(KickerPayment),
}

/// CR 702.33f. A reference to one or both printed kickers.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum KickerPayment {
    First,
    Second,
    Both,
}

impl KickerPayment {
    pub fn includes(self, required: Self) -> bool {
        self == Self::Both || self == required
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::First => "kicked with its first kicker",
            Self::Second => "kicked with its second kicker",
            Self::Both => "kicked twice",
        }
    }
}

impl Cost {
    /// CR 701.59. A single fixed threshold for the whole group.
    pub fn collect_evidence(minimum: u32) -> Self {
        Self {
            exile_from_graveyard: Some(GraveyardExile::Evidence(minimum)),
            ..Self::default()
        }
    }

    pub fn historic_minimum(&self) -> Option<u32> {
        match self.exile_from_graveyard {
            Some(GraveyardExile::Historic(n)) => Some(n),
            _ => None,
        }
    }

    pub fn evidence(&self) -> Option<u32> {
        match self.exile_from_graveyard {
            Some(GraveyardExile::Evidence(n)) => Some(n),
            _ => None,
        }
    }
}

/// CR 702.153. A creature you control with power N or greater.
pub fn casualty_cost(n: u16) -> Cost {
    Cost {
        sacrifice: Some(CostChoice {
            count: 1,
            what: alloc::vec![Selector {
                types: alloc::vec![CardType::Creature],
                power_min: Some(i32::from(n)),
                ..Default::default()
            }],
        }),
        ..Default::default()
    }
}

/// CR 702.166a. Sacrifice one permanent matching any
/// of these qualities. A token need not be a creature.
pub fn bargain_cost() -> Cost {
    Cost {
        sacrifice: Some(CostChoice {
            count: 1,
            what: alloc::vec![
                Selector {
                    types: alloc::vec![CardType::Artifact],
                    ..Default::default()
                },
                Selector {
                    types: alloc::vec![CardType::Enchantment],
                    ..Default::default()
                },
                Selector {
                    token: Some(true),
                    ..Default::default()
                },
            ],
        }),
        ..Default::default()
    }
}

impl CardDef {
    /// CR 702.47. This first slice admits targetless
    /// instructions whose quantities are fixed.
    pub fn arcane_splice(&self) -> Option<(&ManaCost, &Effect)> {
        let cost = self.abilities.iter().find_map(|a| {
            if let AbilityDef::SpliceArcane(c) = a {
                Some(c)
            } else {
                None
            }
        })?;
        let Body::Effect(mode) = self.spell_ability()? else {
            return None;
        };
        if !mode.targets.is_empty() || !mode.groups.is_empty() || self.abilities.len() != 2 {
            return None;
        }
        match &mode.effect {
            Effect::AddMana {
                who: PlayerRef::You,
                amount: Amount::Fixed(_),
                ..
            }
            | Effect::GainLife {
                who: PlayerRef::You,
                amount: Amount::Fixed(_),
            }
            | Effect::Draw {
                who: PlayerRef::You,
                amount: Amount::Fixed(_),
            }
            | Effect::CreateToken {
                who: PlayerRef::You,
                count: Amount::Fixed(_),
                ..
            } => Some((cost, &mode.effect)),
            _ => None,
        }
    }
}

impl OptionalCostKind {
    /// CR 700.2, 601.2b. The payment decision is also the mode choice.
    pub fn selects_all_modes(self) -> bool {
        matches!(self, Self::Entwine | Self::BlightAllModes)
    }

    /// Public casting decision shown on the stack (CR 601.2b, 707.10).
    pub fn stack_label(self) -> String {
        match self {
            Self::Buyback => "with buyback",
            Self::PayForFlash => "flash cost paid",
            Self::Entwine => "entwined",
            Self::Kicker => "kicked",
            Self::KickerPair(paid) => paid.label(),
            Self::Multikicker(n) => {
                return alloc::format!("kicked {n} time{}", if n == 1 { "" } else { "s" });
            }
            Self::Squad(n) => {
                return alloc::format!("squad paid {n} time{}", if n == 1 { "" } else { "s" });
            }
            Self::Replicate(n) => {
                return alloc::format!("replicate paid {n} time{}", if n == 1 { "" } else { "s" });
            }
            Self::Offspring => "with offspring",
            Self::Casualty(n) => return alloc::format!("casualty {n} paid"),
            Self::RevealOrChoose => "card revealed or permanent chosen",
            Self::Bargain => "bargained",
            Self::CollectEvidence => "evidence collected",
            Self::Waterbend => "waterbend paid",
            Self::Blight | Self::BlightAllModes => "blight paid",
            Self::Gift(p) => return alloc::format!("gift promised to P{p}"),
        }
        .into()
    }
}

/// What a triggered mana ability adds (D-102).
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ManaExtra {
    /// Exactly this mana ("an additional {G}", "{G}{G}").
    Types(Vec<ManaType>),
    /// One mana of any color.
    AnyColor,
    /// `count` mana in any combination of colors.
    Combination(u32),
    /// One mana of the color chosen for the ability's source as it entered (CR 607.2d).
    Chosen,
    /// "One mana of any type that land produced" (CR 106.12a; Dictate of Karametra).
    SameType,
    /// CR 106.12a. One extra unit if this type was produced.
    Matching(ManaType),
    /// As above, for the color chosen for the trigger's source.
    MatchingChosen,
    /// CR 607.2a. One mana of a produced type if the land
    /// shares a name with a card exiled by the linked trigger.
    SameTypeIfLinkedName,
    /// CR 205.3m, 608.2h. Count permanents at resolution, including
    /// any Kindred permanents with this creature type.
    PerSubtype { mana: ManaType, kind: CreatureType },
}

/// Who gets a triggered mana ability's mana (D-102).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ManaTo {
    /// The ability's controller ("add an additional {B}").
    You,
    /// The controller of the permanent tapped ("its controller adds").
    TappedController,
    /// The player who tapped it ("that player adds").
    Activator,
}

/// What made a triggered ability trigger, for [`AbilityDef::AdditionalTrigger`].
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum TriggerCause {
    /// "[A permanent matching this] entering the battlefield": the ability triggered on its
    /// entering (CR 603.6a), judged as it is on the battlefield.
    Enters(Selector),
    /// "[A creature matching this] dying": the ability triggered on its being put into a
    /// graveyard from the battlefield (CR 700.4), judged as it last existed there.
    Dies(Selector),
    /// "[A creature matching this] attacking": the ability triggered on its being declared
    /// as an attacker, alone or with others (CR 508.1m).
    Attacks(Selector),
    /// D-384. Casting or copying a spell of one of these types.
    /// `by` identifies the caster or copier, independently of the
    /// controller of the permanent whose ability triggered.
    CastOrCopy { by: Who, types: Vec<CardType> },
    /// CR 603.2d, 603.10a. Include any departure, not just death.
    /// Both halves of an entry-or-exit ability are one effect.
    Leaves { what: Selector, also_enters: bool },
    /// D-1628. A matching permanent dealt combat damage to a player.
    CombatDamageToPlayer(Selector),
    /// D-1628. A matching permanent was dealt damage.
    Damaged(Selector),
    /// D-2102. Any event, with a minimum count on the same
    /// battlefield used for the triggering source (CR 603.10).
    WhileYouControl { what: Selector, at_least: u32 },
    /// CR 121.2. A player drawing an individual card.
    Draw,
}

/// CR 609.4, 702.11. Which opposing objects or players can be
/// targeted as though they didn't have hexproof.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum HexproofException {
    Creatures,
    PlayersAndCreatures,
    PlayersAndPermanents,
}

/// CR 106.1b, 609.4b. Cost symbols and actual mana spent do not change.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ActivationMana {
    FromColor(Color),
    AnyColor,
    AnyType,
}

/// What an [`AbilityDef::PlayerRule`] changes for the players it is about.
// Built once when the catalog loads, then only read (as `AbilityDef`).
#[allow(clippy::large_enum_variant)]
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum PlayerRule {
    /// CR 402.2: "[You have] no maximum hand size".
    NoMaximumHandSize,
    /// "[Your] maximum hand size is N" (CR 402.2). Several of these and the next apply in
    /// timestamp order (CR 613.11).
    MaximumHandSize(u32),
    /// "[Your] maximum hand size is increased (reduced) by N".
    MaximumHandSizeBy(i32),
    /// CR 305.2: "[You] may play N additional lands on each of [your] turns".
    AdditionalLandPlays(u32),
    /// CR 305.2: "[You] may play any number of lands on each of [your] turns".
    AnyNumberOfLandPlays,
    /// CR 702.11c: "[You have] hexproof" — can't be the target of spells or abilities
    /// [your] opponents control.
    Hexproof,
    /// D-1076. The rule is about the opponent being targeted or
    /// controlling the targeted permanent.
    IgnoreHexproof {
        scope: HexproofException,
        anyone: bool,
    },
    /// Suppress only ward of creatures the affected players control.
    DisableCreatureWard,
    /// CR 702.18a: "[You have] shroud" — can't be the target of spells or abilities.
    Shroud,
    /// CR 401.5: "Play with the top card of your library revealed": every player sees it.
    TopCardRevealed,
    /// CR 401.5: "You may look at the top card of your library any time."
    LookAtTopCard,
    /// CR 601.3, 116.2a: "[You] may play lands and cast spells from [zone]" — the cards of
    /// the player's own `zone` that match one of `cards` (a land is played, anything else
    /// is cast). When and how is unchanged: a land is still the turn's land play, a spell
    /// is cast at the time and for the cost it always is.
    PlayFrom {
        zone: PlayZone,
        cards: Vec<Selector>,
    },
    /// "You may cast this card from your graveyard [or from exile]": an ability of the
    /// card itself, which functions in those zones (CR 113.6f). Whoever owns the card is
    /// "you".
    PlayThisFrom(Vec<PlayZone>),
    /// D-965. Play cards you don't own in exile with this counter.
    /// Mana of any type can be spent to cast spells this way.
    PlayOthersMarked(CounterKind),
    /// CR 601.3, 116.2a, 611.2c: "[you] may play those cards" — a lasting effect's own
    /// cards (D-103: the objects the effect that made it exiled or looked at, fixed as it
    /// began; a card that changes zones again is a new object, CR 400.7, and isn't one of
    /// them), in `zone`, that match one of `cards` (none: any). Whoever owns them. Timing
    /// and costs are unchanged, and a land played this way is the turn's land play.
    PlayThose {
        zone: PlayZone,
        /// CR 701.17. Follow milled cards to exile when a replacement
        /// sends them there instead of to the graveyard.
        #[serde(default, skip_serializing_if = "is_false")]
        or_exile: bool,
        cards: Vec<Selector>,
        /// D-526. Spend mana of any type for a spell cast this way.
        #[serde(default, skip_serializing_if = "is_false")]
        any_type: bool,
        /// D-837. Any color for this spell, excluding colorless.
        #[serde(default, skip_serializing_if = "is_false")]
        any_color: bool,
        /// D-1535. Only actual colorless units may substitute for a color.
        #[serde(default, skip_serializing_if = "is_false")]
        colorless_as_color: bool,
    },
    /// CR 702.16b, 702.16e, 702.16j, 702.16k: "[You have] protection from [quality]" — the
    /// player can't be the target of spells or abilities from sources with the quality, and
    /// damage they would deal the player is prevented (D-108). Appended last.
    Protection(Quality),
    /// CR 601.3, 101.2 (D-109): "[players] can't cast [spells matching `spells`]" — a
    /// prohibition, judged as a player would begin to cast a spell, by the face being cast
    /// (601.3e). It beats every permission (101.2).
    CantCast {
        /// The spells it is about: those matching one of these (none: every spell).
        spells: Vec<Selector>,
        /// "… from [zones]": only spells cast from these zones (none: from anywhere).
        /// "From anywhere other than their hands" is every zone but the hand.
        from: Vec<AffectZone>,
        /// "Can't cast more than N [such] spells each turn": it holds only once the player
        /// has cast N such spells this turn (each judged as it was cast; copies weren't).
        more_than: Option<u32>,
        /// "Can cast spells only any time they could cast a sorcery" (CR 307.5): it holds
        /// only when the player couldn't cast a sorcery now.
        unless_sorcery_timing: bool,
    },
    /// CR 602.5 (D-109): "activated abilities of [`sources`] can't be activated" / "[players]
    /// can't activate abilities of …". Mana abilities are activated abilities (CR 605.3).
    CantActivate {
        /// Whose abilities: permanents or cards matching, the enchanted permanent, or what a
        /// lasting effect is about.
        sources: Affected,
        /// Only sources in these zones (none: anywhere — cycling from a hand too).
        zones: Vec<AffectZone>,
        /// Which of their activated abilities.
        abilities: Activations,
    },
    /// CR 601.3, 609.4, 702.8a (D-109): "[you] may cast [spells matching] as though they had
    /// flash" — a permission about timing only (CR 117.1a), never about where from.
    CastAsThoughFlash {
        /// The spells it is about: those matching one of these (none: every spell).
        spells: Vec<Selector>,
    },
    /// CR 119.7, 119.8 (D-111): "[you] can't gain life" (`gain`), "[you] can't lose life"
    /// (`loss`), "your life total can't change" (both). No such event happens for the
    /// player — an effect's, lifelink's, damage's life loss (the damage is still dealt),
    /// paying life; a replacement effect for that life gain does nothing; a cost of more
    /// than 0 life can't be paid while losing life can't happen.
    CantChangeLife {
        gain: bool,
        loss: bool,
        /// CR 303.4e. Restrict only this Aura's current host.
        #[serde(default, skip_serializing_if = "is_false")]
        enchanted: bool,
    },
    /// CR 702.185a. A card exiled by the delayed trigger, after this turn.
    PlayWarped,
    /// Hexproof from a quality restricts only opponents' targeting.
    /// Each quality is a separate hexproof ability (CR 702.11d–f).
    HexproofFrom(Quality),
    /// CR 609.4, 702.10. A permission to activate tap abilities.
    /// Does not change the creature's actual keywords.
    ActivateAsThoughHaste { other: bool },
    /// CR 702.142. Your creatures can boast twice on your turns.
    BoastTwice,
    /// CR 121.2b. Maximum number of cards a player may
    /// actually draw in a turn. Zero prohibits all draws.
    DrawLimit(u32),
    /// CR 110.4, 601.3, 305.2. One play of this type from
    /// your graveyard through this permission per turn.
    GraveyardPlay(CardType),
    /// CR 118.3, 601.2h. Two life can pay for each {B}.
    PayLifeForBlack,
    /// CR 609.4b. This changes what a mana unit can pay,
    /// never its color, type or attached spending restriction.
    SpendManaAs {
        any_type: bool,
        creature_spells: bool,
    },
    /// CR 607.2a. Ordinary play of the cards exiled by this source.
    PlayLinked,
    /// CR 106.4, 500.5. Retention from a static ability.
    KeepUnspent(Option<Color>),
    /// CR 109.2, 609.4b. Any color for activating
    /// abilities of creature permanents you control.
    CreatureActivationMana,
    /// CR 602.5d–e. Equip at instant timing.
    EquipInstant { your_turn: bool },
    /// CR 702.6. The first equip activation may cost zero.
    FirstEquipZero { your_turn: bool },
    /// CR 724.2. Decide for an opponent searching their own library.
    ControlSearch,
    /// D-481. Replace each find with exile and grant ordinary play.
    ExileFound,
    /// D-518. An independent casting permission with ordinary costs.
    ZoneSpell(ZoneSpell),
    /// CR 701.23f. Limit each library this player searches to its top four.
    SearchTopFour,
    /// CR 606.3. A timing permission only for this permanent.
    LoyaltyInstant,
    /// D-953. Change the per-turn limit to two on this source or
    /// on the controller's planeswalkers. Multiple copies agree.
    LoyaltyTwice { this: bool },
    /// D-954. Each extra permission ignores prior activations once
    /// per planeswalker controlled by the affected player this turn.
    AdditionalLoyalty(u32),
    /// D-539. Reduce each spell targeting a creature by this
    /// much generic mana, once for this static ability.
    CreatureTargetDiscount(u32),
    /// CR 104.2a–b. A prohibition on winning by effect does
    /// not apply to the last remaining player.
    CantWinGame,
    /// CR 104.3, 704.5a. Protect against every ordinary loss
    /// or only the state-based check for 0 or less life.
    CantLoseGame { life_only: bool },
    /// D-870. The granted rule receives a public name on resolution.
    /// In a player view the name is already bound.
    CantCastNamed(Option<String>),
    /// CR 101.2, 122.1. None prohibits every kind.
    CantGetCounters(Option<CounterKind>),
    /// D-894. A noncreature spell's mana value cannot exceed
    /// the number of lands its caster controls.
    NoncreatureLandLimit,
    /// CR 109.5, 611.2a. Play the exiled card until the same
    /// player exiles another card with this same source.
    PlayLatestExile,
    /// CR 601.3a. Check the proposed spell with every X at its announced value.
    ForbidManaValueAtMost(u32),
    /// CR 101.2, 701.23a. This player's own spells and
    /// abilities can't make them search their own library.
    CantCauseOwnSearch,
    /// CR 502.3. Maximum of this kind the player can select to
    /// untap during their own untap step.
    UntapLimit { what: Box<Selector>, count: u32 },
    /// CR 701.38d. One more vote, optionally at the voter's discretion.
    AdditionalVote { optional: bool },
    /// CR 509.1a. The attacking player, or the controller of a
    /// resolving effect, chooses blocks on the defender's behalf.
    ChooseBlocks { attacking_player: bool },
    /// CR 611.2a, 611.2c. One instant or sorcery spell from
    /// those exiled cards over the entire duration.
    CastOneExiledSpell,
    /// CR 114.4, 606.3. Only the timing changes.
    PlaneswalkerLoyaltyInstant,
    /// CR 702.143a. Nonland cards in your hand without foretell
    /// gain it with a cost reduced by two generic mana.
    ForetellHand,
    /// D-1324. A lasting rule using the resolving spell's announced X.
    AdditionalLandPlaysX,
    /// CR 701.25b. Optional additional cards for each surveil.
    AdditionalSurveil(u32),
    /// CR 606.5. Each instance adds [+1] to the total cost
    /// of a loyalty ability of a planeswalker.
    RaiseLoyaltyCost,
    /// CR 508.1a. The effect controller chooses the attackers,
    /// while the active player still chooses their destinations.
    ChooseAttackers,
    /// CR 702.170f. The top card gains plot for its mana cost.
    /// Each plot ability there can be used on a nonland card.
    PlotTop,
    /// CR 118.3, 601.2h, 602.2b, 605.3. The exception for mana
    /// abilities concerns activating them, regardless of the outer cost.
    CantPayLifeForActions { mana_abilities: bool },
    /// CR 701.21a. Creature or nonland sacrifices made to cast a spell
    /// or activate an ability. Use the permanent's current types.
    CantSacrificeForActions { nonland: bool },
    /// CR 402.3, 701.20. Players play with their hands revealed.
    HandRevealed,
    /// CR 607.2d. The current name is bound for public views.
    ChosenNameBan {
        action: NamedAction,
        name: Option<String>,
    },
    /// CR 508.1k, 601.3. Once this player has declared an attacker
    /// this turn, they cannot cast another spell while the rule applies.
    CantCastAfterAttacking,
    /// CR 101.2, 601.3. Also applies to a cast during resolution.
    CastOnlyDuringOwnTurn,
    /// CR 602.5, 605.3. Includes mana abilities in all zones.
    ActivateOnlyDuringOwnTurn,
    /// CR 609.4b. Spend mana as any color to cast planeswalker spells.
    PlaneswalkerSpellMana,
    /// D-1543. While this class level is active, play the cards
    /// privately exiled by this source, spending mana as any color.
    ClassExile,
    /// CR 729.1. Change the life instruction of radiation.
    RadiationGain,
    /// CR 202.3e, 601.3a. Maximum legal mana value for a
    /// noncreature spell, including every announced X.
    NoncreatureManaLimit(u32),
    /// CR 601.3a, 607.2d. The source's own entry choice
    /// excludes one mana value, including the proposed X.
    ForbidChosenNoncreatureValue,
    /// CR 609.4, 120.3b. Only damage to the affected player
    /// while they already have zero or less life has this result.
    InfectDamageAtNonpositiveLife,
    /// CR 702.190. Creature spells only, using any sneak ability.
    GraveyardSneak,
    /// CR 114.4, 609.4b. This emblem permits playing the cards
    /// exiled by its source and paying spell costs with any color.
    PlayEmblemExile,
    /// CR 120.3a, 120.4c. Damage is still dealt and causes its
    /// other results, including any lifelink gain or poison.
    DamageCausesNoLifeLoss,
    /// CR 401.5, 601.3, 609.4. The controller of the lasting
    /// effect may look at and play the current top card of its
    /// affected player's library, spending mana as any color.
    PlayAffectedLibraryTop,
    /// CR 701.23a. Applies to the searcher regardless of whose
    /// library it is and who controls the resolving object.
    CantSearchLibraries,
    /// CR 601.2i, 611.2a. A limit on spells cast after this
    /// restriction began. A player's view shows the remaining number.
    AdditionalSpellLimit(u32),
    /// CR 101.1, 704.5i. Retain planeswalkers at zero loyalty.
    KeepZeroLoyalty,
    /// CR 606.3, 611.2c. Check subtype and controller on activation.
    LoyaltyInstantForSubtype(String),
    /// CR 702.85b. After exiling the group but before the spell offer.
    CascadeLand,
    /// CR 607.2a, 609.4. Cast the cards linked by a printed
    /// exile trigger at instant timing, spending any type of mana.
    CastLinkedWithFlash,
    /// CR 121.2, 701.20. A mandatory reveal, even on a missed type.
    RevealFirstDraw { own_turn: bool },
    /// CR 610.5, 702.175. Creature spells gain this price and
    /// the linked granted entry trigger at the start of casting.
    CreatureOffspring { cost: ManaCost, trigger: u16 },
    /// CR 116.2d, 701.23. Each player may pay this much generic
    /// mana as a special action to ignore this rule until cleanup.
    SearchBanUntilPaid(u32),
    /// CR 113.6f, 305.2. Can be granted to a card in a
    /// graveyard. Includes playing the card as a land.
    PlayThisGraveyardCard,
    /// CR 609.4b. This permission follows the permanent's
    /// activations, including those acquired after it entered.
    SourceActivationMana(ActivationMana),
    /// CR 607.2a, 609.4b. The linked cards can be played and
    /// mana can be spent as any color to cast spells this way.
    PlayLinkedAnyColor,
    /// CR 607.2a. Only face-up cards still in linked exile
    /// can supply names for this prohibition.
    CantCastLinkedName,
}

impl PlayerRule {
    /// A card's own zone permission functions off the battlefield.
    pub fn self_play_permission(&self) -> bool {
        matches!(self, Self::PlayThisFrom(_) | Self::PlayThisGraveyardCard)
    }
}

/// CR 601.3, 602.5 and 605.3. Which action the linked rule prohibits.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum NamedAction {
    Cast,
    Activate { except_mana: bool },
}

/// CR 601.3. A casting permission outside the hand. Each scope
/// identifies the eligible cards, duration and any use limit.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ZoneSpell {
    TopCreature {
        max_power: i32,
    },
    TopInstantOrSorcery,
    TopArtifact,
    GraveyardCreature(CreatureType),
    GraveyardAuraOrEquipment,
    GraveyardForLand,
    /// CR 611.2a. One resolution allows one cast this turn.
    GraveyardCreatureThisTurn,
    /// CR 601.3, 614.1. A cast through this permission creates
    /// the indexed replacement for its own stack object.
    GraveyardInstantOrSorcery {
        exile: u16,
    },
    /// CR 611.2a, 701.17. One spell using the still-present
    /// public objects from a single mill instruction.
    MilledThisTurn,
    /// CR 611.2c. The caster can use any graveyard until cleanup.
    /// Each spell so cast gets its own exile replacement.
    AnyGraveyardSpellsThisTurn {
        exile: u16,
    },
    /// CR 601.3, 400.7a. No per-turn limit. Only a spell
    /// cast using this permission gains haste through cleanup.
    TopCreatureHaste {
        min_power: i32,
    },
    /// D-883. One use shared with a land play. The mana value
    /// ceiling is for spells only. Grant this trigger in both cases.
    GraveyardPermanent {
        max_mana_value: u32,
        grant: u16,
    },
    /// CR 400.7h, 609.4b. Cast the remembered exiled card using
    /// mana as any type. Bind the replacement through cleanup.
    ExiledThisTurn {
        exile: u16,
    },
    /// CR 601.3. One spell only. No land play or granted ability.
    GraveyardPermanentSpell {
        max_mana_value: u32,
    },
    /// CR 601.2i, 400.7a, 614.12. One creature spell this turn.
    /// It also has this type and enters with a finality counter.
    GraveyardCreatureFinality {
        kind: CreatureType,
        replacement: u16,
    },
    /// CR 601.3a. An unlimited permission checked on each proposed spell.
    TopManaValueMinimum {
        min_mana_value: u32,
    },
    /// CR 400.7h, 611.2c. One targeted card in your graveyard.
    /// A spell cast this way gets the indexed replacement.
    GraveyardTargetThisTurn {
        exile: u16,
    },
    /// CR 607.4. Each active player has one use across land and
    /// spell plays from the same source's face-up linked cards.
    SharedExile,
    /// CR 701.17c. One spell from this player's graveyard during
    /// their own turn. Includes mills before this source entered.
    GraveyardMilled,
    /// D-1848. An ongoing permission for spells from owned cards in
    /// the linked exile group. The chosen route supplies the counter.
    LinkedCreatureFinality {
        kind: CreatureType,
        replacement: u16,
    },
    /// CR 400.7, 601.3. The current graveyard object arrived
    /// this turn from a zone other than the battlefield.
    GraveyardCreatureFromOutsideBattlefield,
    /// CR 400.7, 601.3. Shared by one land play or one
    /// permanent spell after a move from the library this turn.
    GraveyardPermanentFromLibrary,
    /// CR 701.18b, 601.2f. Each owner can play just their remembered
    /// cards. Only an opponent casting this way pays the increase.
    OwnedExile {
        opponent_more: u32,
    },
    /// CR 607.2a, 118.8. Creature spells from owned cards exiled
    /// with this permanent, removing counters on your turn.
    LinkedCreatureCounters {
        count: u32,
    },
    /// CR 701.61a, 614.1c. Until end of turn, each creature
    /// spell from your graveyard requires a separate forage.
    GraveyardCreatureForage {
        replacement: u16,
    },
    /// CR 400.7h. The one targeted card in any graveyard, with
    /// ordinary timing, payment and destination.
    RememberedGraveyardCard,
    /// CR 601.3b,e, 609.4. Only a noncreature spell cast using
    /// this permission may be cast as though it had flash.
    TopNoncreatureAsFlash,
    /// CR 118.8, 601.3. Cast from the top by also sacrificing
    /// one nonland permanent, using normal timing.
    TopForNonland,
    /// CR 205.3m, 601.3e. Any spell of this subtype, including
    /// kindred spells, from your graveyard with normal timing.
    GraveyardSubtype(CreatureType),
    /// CR 118.8. Cast from the top by also removing one counter
    /// from a creature you control, using normal timing.
    TopForCreatureCounter,
    /// CR 118.8, 601.2a. Once during each of your turns, cast
    /// a creature spell from your graveyard by also exiling
    /// this many other cards from your graveyard.
    GraveyardCreatureForExile {
        others: u32,
    },
    /// D-2716. One land play or one cast using this allowance.
    /// Each has its own ability index on the same permanent.
    AnyGraveyardFromLibrary {
        land: bool,
    },
    /// CR 702.41. One artifact spell from this recorded group. The
    /// index identifies the spell's additional affinity ability.
    ExiledArtifactWithAffinity {
        affinity: u16,
    },
}
impl ZoneSpell {
    pub fn permanent_limit(self) -> Option<u32> {
        match self {
            Self::GraveyardPermanent { max_mana_value, .. }
            | Self::GraveyardPermanentSpell { max_mana_value } => Some(max_mana_value),
            _ => None,
        }
    }
    pub fn library(self) -> bool {
        matches!(
            self,
            Self::TopCreature { .. }
                | Self::TopInstantOrSorcery
                | Self::TopArtifact
                | Self::TopCreatureHaste { .. }
                | Self::TopManaValueMinimum { .. }
                | Self::TopNoncreatureAsFlash
                | Self::TopForNonland
                | Self::TopForCreatureCounter
        )
    }
    pub fn your_turn(self) -> bool {
        !matches!(
            self,
            Self::TopCreature { .. }
                | Self::TopInstantOrSorcery
                | Self::GraveyardSubtype(_)
                | Self::GraveyardCreatureThisTurn
                | Self::GraveyardCreatureFinality { .. }
                | Self::GraveyardCreatureForage { .. }
                | Self::LinkedCreatureFinality { .. }
                | Self::TopCreatureHaste { .. }
                | Self::TopManaValueMinimum { .. }
                | Self::TopNoncreatureAsFlash
                | Self::TopForNonland
                | Self::TopForCreatureCounter
                | Self::MilledThisTurn
                | Self::GraveyardTargetThisTurn { .. }
                | Self::RememberedGraveyardCard
                | Self::AnyGraveyardSpellsThisTurn { .. }
                | Self::ExiledThisTurn { .. }
                | Self::ExiledArtifactWithAffinity { .. }
                | Self::OwnedExile { .. }
        )
    }
}

/// Which activated abilities a [`PlayerRule::CantActivate`] prohibits.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Activations {
    /// Every activated ability, mana abilities included.
    All,
    /// "… unless they're mana abilities".
    NotMana,
    /// Loyalty abilities only (CR 606).
    Loyalty,
}

/// A zone a card may be played or cast from by a [`PlayerRule`] (its owner's, for the
/// zones each player has).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum PlayZone {
    Graveyard,
    /// The top card of the library only.
    LibraryTop,
    Exile,
}

/// What a [`AbilityDef::CombatRule`] forbids its affected creatures.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum CombatRule {
    /// "can't attack"
    CantAttack,
    /// "can't block"
    CantBlock,
    /// "can't be blocked" (`by: None`), or "can't be blocked by [creatures matching]". The
    /// selector is relative to the ability's source and controller.
    CantBeBlocked { by: Option<Selector> },
    /// "can't block [attackers matching]" ("can block only creatures with flying" is
    /// "can't block creatures without flying").
    CantBlockAttackers(Selector),
    /// "can't block this creature": the source of the ability, or of the lasting effect
    /// that carries the rule ("target creature can't block this creature this turn").
    CantBlockSource,
    /// CR 508.1c. Attack power strictly exceeds this ability's
    /// controller's hand size.
    CantAttackAboveHandSize,
    /// CR 509.1b. Compare the blocker's power to the ability's
    /// source, which need not be the attacking creature.
    CantBeBlockedByPower { greater: bool },
    /// CR 509.1b. This creature can't block a stronger attacker.
    CantBlockStronger,
    /// "attacks each combat if able" (a requirement, CR 508.1d).
    MustAttack,
    /// "blocks each combat if able" (a requirement, CR 509.1c).
    MustBlock,
    /// "blocks this creature if able": the source of the ability or of the lasting effect
    /// (CR 509.1c; "target creature blocks this creature this turn if able").
    MustBlockSource,
    /// "must be blocked if able": a requirement of the defending player's, obeyed when at
    /// least one creature blocks it (CR 509.1c).
    MustBeBlocked,
    /// "All creatures able to block this creature do so": each creature able to block it
    /// has the requirement to block it (CR 509.1c).
    MustBeBlockedByAll,
    /// "can't attack alone" (a restriction, CR 506.5, 508.1c).
    CantAttackAlone,
    /// "[These] can't attack [`on`] unless their controller pays `amount` for each" (a cost to
    /// attack, CR 508.1d, 508.1h): generic mana, counted for the ability's source and
    /// controller as the total cost is determined. `on` is relative to that controller.
    AttackTax { on: Taxed, amount: Amount },
    /// CR 107.4f, 508.1h. One Phyrexian symbol per matching attack.
    AttackPhyrexian { on: Taxed, color: Color },
    /// CR 509.1d. A uniform generic cost per blocking creature.
    BlockTax(u32),
    /// CR 509.1b. Check against the source when declaring blockers.
    CantBeBlockedIf {
        by: Option<Selector>,
        test: Box<Condition>,
    },
    /// CR 508.1b–c, 508.5. A restriction on the proposed attack.
    /// A condition on the defending player includes their planeswalkers.
    CantAttackAt {
        on: Taxed,
        unless: Option<DefenderTest>,
    },
    /// CR 508.1c, 509.1b. Evaluate on the completed battlefield
    /// view at the relevant declaration, independently for each rule.
    Conditional {
        test: Box<Condition>,
        rule: Box<CombatRule>,
    },
    /// CR 508.5. The defending player for this attacker must
    /// control a matching set for this restriction to apply.
    CantBeBlockedIfDefenderControls {
        by: Option<Selector>,
        what: Box<Selector>,
        at_least: u32,
    },
    /// Compare to the attacking player (not to all opponents).
    CantBlockUnlessYouControlMore(CardType),
    /// CR 702.3b, 609.4. Ignore defender only to declare an attack.
    CanAttackWithDefender,
    /// CR 508.1b, 609.4. Ignore defender only when attacking
    /// a player who attacked you on their last turn.
    CanAttackLastAttackersWithDefender,
    /// CR 510.1a. Changes the assignment rule, never actual power.
    Assignment(CombatAssignment),
    /// CR 508.1b. The restriction names a player directly.
    CantRepeatPlayer,
    /// CR 608.2i. During its current controller's previous turn.
    CantAttackAfterAttackingLastTurn,
    /// CR 509.1b. When this creature is blocked, restrict the
    /// number of creatures declared as blockers for it.
    BlockerLimit(BlockerLimit),
    /// CR 701.15b. Goaded by the controller of this rule's source.
    Goad,
    /// CR 508.1d. Attack the effect's controller if able.
    MustAttackYou,
    /// CR 508.1d. Attack a player other than that controller if able.
    MustAttackOtherPlayer,
    /// CR 802.3a. The entire attack or only attacks on you.
    MaxAttackers { max: u32, you: bool },
    /// CR 802.4b. Count each defender's declaration separately.
    MaxBlockers(u32),
    /// CR 802.4b. Count only opponents of this rule's controller.
    MaxOpponentBlockers(u32),
    /// CR 508.1b. Excludes the owner, not their planeswalkers.
    CantAttackOwner,
    /// CR 508.1c. Prevent attacks against the owner and their planeswalkers.
    CantAttackOwnerOrWalkers,
    /// Check goad at the time blockers are declared.
    CantBlockIfGoaded,
    /// CR 508.1c. Applies to attacks against this permanent only.
    MaxAttackingSource(u32),
    /// CR 509.1a. Additional opponents allowed, or any number.
    AdditionalBlocks(Option<u32>),
    /// CR 508.1c. Disallow attacks on this permanent.
    CantAttackSource,
    /// CR 609.4. The attacker’s controller chooses at assignment.
    AsUnblocked { while_attacking: bool },
    /// CR 508.1c. During this player's next turn, they cannot
    /// attack the specified player or permanents that player controls.
    CantAttackPlayerOrPermanents,
    /// D-1330. Restricted defender and their planeswalkers only.
    CantAttackPlayerOrWalkers,
    /// CR 506.5, 508.1c. No other attacker can be declared with it.
    CanOnlyAttackAlone,
    /// CR 508.1h. Price each attacker by its own counters.
    AttackCounterTax { on: Taxed },
    /// CR 701.15b, 613.11. Compare the current powers, including modifiers.
    GoadLowerPower,
    /// CR 506.5, 509.1b. Another creature must also be declared as a blocker.
    CantBlockAlone,
    /// CR 508.1c, 802. Only the nearest opponent on that side
    /// or a planeswalker they control can be attacked.
    NearestDefender { right: bool },
    /// D-1799. Goad only while a creature shares the source's name.
    GoadSameName,
    /// CR 609.4, 702.10b. Ignore summoning sickness only when
    /// declaring attacks. Optionally allow only opponents of this
    /// source's controller and their planeswalkers.
    AttackAsThoughHaste { opponents_only: bool },
    /// D-2105. If an opponent declares any attackers, each
    /// creature they control attacks if able.
    MustJoinAttack,
    /// CR 508.1c, 601.2i. The prospective attacker's current controller
    /// has cast a spell this turn, even if the spell was countered.
    CantAttackAfterCasting,
    /// CR 508.1c, 611.2c. Only the remembered player's creatures,
    /// and only planeswalkers you control with this subtype.
    CantAttackPlaneswalkersOfType(String),
    /// CR 508.1b–c, 607.2d. Use the direction chosen by the source
    /// as it entered. No linked choice means no restriction.
    ChosenAttackDirection,
    /// CR 508.5, 509.1b. Check the defending player for
    /// this attacker when blockers are declared.
    CantBeBlockedIfDefenderHasCounter(CounterKind),
    /// CR 508.1b–c. Only the specified player, never a permanent.
    CantAttackPlayer,
    /// CR 508.1c, 310.9. Check a battle's actual controller.
    CantAttackYouOrYourPermanents,
    /// CR 508.1d. Attack an opponent tied for the highest life
    /// among the attacking player's opponents, if able.
    MustAttackHighestLifeOpponent,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum BlockerLimit {
    AtLeast(u32),
    AtMost(u32),
    All,
}

impl BlockerLimit {
    /// Intersect the restrictions on one attack. "All" includes
    /// tapped creatures and others that can't block (CR 509.1b).
    pub fn bounds(limits: &[Self], defending_creatures: usize) -> (u32, Option<u32>) {
        let mut low = 0;
        let mut high: Option<u32> = None;
        for &limit in limits {
            match limit {
                Self::AtLeast(n) => low = low.max(n),
                Self::AtMost(n) => high = Some(high.map_or(n, |m| m.min(n))),
                Self::All => low = low.max(defending_creatures as u32),
            }
        }
        (low, high)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum CombatAssignment {
    NoDamage,
    Toughness,
    ToughnessIfGreater,
    ToughnessIfVigilant,
}

/// A property of one defending player for one proposed or actual attack.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum DefenderTest {
    Controls { what: Box<Selector>, present: bool },
    Poisoned,
    Monarch,
    GraveyardAtLeast(u32),
    FewerThanYou(CardType),
}

/// Which attacks a restriction or cost to attack applies to, relative to the
/// controller of the ability that imposes it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Taxed {
    /// Attacking that player ("can't attack you").
    You,
    /// Attacking that player or a planeswalker they control.
    YouOrYourPlaneswalkers,
    /// Attacking a planeswalker they control.
    YourPlaneswalkers,
    /// Attacking at all ("this creature can't attack unless …").
    Anyone,
}

/// Whose / which player, relative to the ability's controller.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Who {
    #[default]
    Any,
    You,
    Opponent,
}

/// Matches permanents (or, for "dies", the object as it last existed on the battlefield).
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash, Deserialize)]
#[serde(default)]
pub struct Selector {
    /// Must have at least one of these card types (empty = any).
    pub types: Vec<CardType>,
    /// Must have none of these card types ("noncreature").
    pub not_types: Vec<CardType>,
    pub supertypes: Vec<Supertype>,
    /// By default must have at least one of these subtypes (empty = any).
    /// Subtypes are compared as the object currently has them (CR 205.3).
    pub subtypes: Vec<String>,
    /// Must have none of these subtypes ("non-Dragon", "non-Zombie").
    pub not_subtypes: Vec<String>,
    /// Must be at least one of these colors (empty = any): "black creatures".
    pub colors: Vec<Color>,
    /// "with power N or greater" / "with toughness N or greater". Read from the object's
    /// final characteristics, so these are for targets, triggers, conditions and one-shot
    /// effects — not for the affected set of a static ability (card-db rejects that).
    pub power_min: Option<i32>,
    pub toughness_min: Option<i32>,
    /// `Some(true)` = tapped only, `Some(false)` = untapped only.
    pub tapped: Option<bool>,
    /// CR 110.5, 708.1. Check the status of a spell or permanent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub face_down: Option<bool>,
    /// Must have all of these keywords ("with flying").
    pub keywords: Vec<Keyword>,
    /// CR 702.164. Presence of any toxic ability, independent of N.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub with_toxic: Option<bool>,
    /// CR 702.16. Match any protection ability, regardless of quality.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub with_protection: Option<bool>,
    /// CR 113.2c, 305.6. Match the presence or absence of any ability,
    /// including implicit mana abilities from basic land types.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub with_abilities: Option<bool>,
    /// CR 702.124n. Match partner on a current permanent using the catalog.
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub with_partner: bool,
    pub controller: Who,
    /// "another" / "other": excludes the ability's own source.
    pub other: bool,
    /// D-752. A branch of a permanent union that identifies just the source.
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub only_source: bool,
    /// `Some(false)` = nontoken.
    pub token: Option<bool>,
    /// "attacking" (CR 506.4: from being declared as an attacker until it is removed from
    /// combat or combat ends) / not attacking.
    pub attacking: Option<bool>,
    /// "blocking" / not blocking.
    pub blocking: Option<bool>,
    /// "with power N or less".
    pub power_max: Option<i32>,
    /// "without flying": has none of these keywords.
    pub not_keywords: Vec<Keyword>,
    /// "with mana value N or greater" / "N or less" (CR 202.3; both = "exactly N").
    pub mana_value_min: Option<u32>,
    pub mana_value_max: Option<u32>,
    /// Must have one of these names ("a card named …"; empty = any).
    pub names: Vec<String>,
    /// Must be none of these colors ("nonblack").
    pub not_colors: Vec<Color>,
    /// Must have none of these supertypes ("nonbasic", "nonlegendary").
    pub not_supertypes: Vec<Supertype>,
    /// "with toughness N or less".
    pub toughness_max: Option<i32>,
    /// "A creature you own": who owns the permanent, whoever controls it (CR 108.3).
    /// Not used for cards outside the battlefield, where `controller` is the owner.
    #[serde(default)]
    pub owner: Who,
    /// "That has an Adventure" (CR 716.2a): an adventurer card, whether or not it is
    /// using its Adventure's characteristics now.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub has_adventure: Option<bool>,
    /// CR 202.1, 602.1, 605.1. Test costs and ability identity.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mana_test: Option<ManaTest>,
    /// `Some(true)`: one of "those cards" — what an earlier instruction of the resolving
    /// spell or ability noted ([`Effect::Note`]); `Some(false)`: not one of them ("destroy
    /// all other creatures" after creating tokens). Only the resolving effect knows them:
    /// card-db allows this only in the selectors of one-shot effects it filters itself.
    #[serde(default)]
    pub noted: Option<bool>,
    /// "Of the chosen type" / "that aren't of the chosen type" / "of the chosen color":
    /// compared with the choice of the ability's source (CR 607.2d) where the selector is
    /// used. A selector with `Type` has no `subtypes` of its own, with `Color` no `colors`
    /// (card-db sees to that).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub chosen: Option<OfChosen>,
    /// "With mana value X or less", where X is worked out as the spell or ability
    /// resolves. The resolution turns it into a plain `mana_value_max` (D-082, D-190).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mana_value_at_most: Option<Box<Amount>>,
    /// Must have *all* of these card types, in addition to one of `types` ("artifact
    /// creature": `types` creature, `all_types` artifact; CR 205.2a: an object can have
    /// several card types). Read from the object's final characteristics, so a creature an
    /// effect makes an artifact too starts to match (CR 613.1d). Serialized only when set.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub all_types: Vec<CardType>,
    /// Whether the object came into the zone it is in this turn (CR 400.7: an object that
    /// changes zones is a new object, so this is "was created this turn"; a change of
    /// control doesn't count) — "creature cards that died this turn", "permanents that
    /// entered this turn". Serialized only when set.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub entered: Option<Entered>,
    /// "With a +1/+1 counter on it", "with three or more charge counters on it": every one of
    /// these must hold of the counters the object has (CR 122.1; a counter is not a
    /// characteristic, but the object's `Characteristics::counters` hold them, so a gone
    /// permanent is judged by the counters it last had, CR 608.2h). Serialized only when set.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub counters: Vec<CounterTest>,
    /// "If you cast it", "if it was cast", "if you cast it from your hand" (CR 400.7d,
    /// 601.2a): how the permanent came to be — the permanent a cast spell became as it
    /// resolved. Only in [`ObjFilter::ThisMatching`] (card-db sees to that). Serialized only
    /// when set.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cast: Option<CastTest>,
    /// "With mana cost {0} or {1}": its mana cost is exactly one of these (CR 202.1; a card
    /// with no mana cost has none of them, CR 202.1b, and one with {X} in it isn't {0}). Empty:
    /// any. Serialized only when set.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub mana_costs: Vec<ManaCost>,
    /// "A token you created" (D-113): a token an effect created (CR 111.1–111.2) — not a copy
    /// of a permanent spell that became a token as it resolved, which isn't "created" (CR
    /// 608.3f, 111.13). Judged on the object, or on the turn's record of zone changes (D-100:
    /// a created token's entry comes from no zone). Serialized only when set.
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub created: bool,
    /// CR 122.1: at least one counter of any kind, or none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub has_counters: Option<bool>,
    /// CR 903.3: designation of the underlying card, in any zone.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub commander: Option<bool>,
    /// CR 105.2. A condition on the number of colors of this object.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color_count: Option<ColorCount>,
    /// D-140: a relationship between two permanents. The other object may
    /// be the source, its host, or the host of the object being tested.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub attachment: Option<AttachmentFilter>,
    /// D-186. When nonempty, one of these complete alternatives
    /// must also match. For example, an artifact creature or a
    /// Dragon. A permanent satisfying both is one match.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub one_of: Vec<Selector>,
    /// D-190, D-383. A comparison worked out on resolution, or
    /// when the spell is cast for an event filter.
    /// Mutually exclusive with `mana_value_at_most`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mana_value_test: Option<Box<ManaValueTest>>,
    /// D-202. A battlefield relationship for targets and resolving effects.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub combat_relation: Option<CombatRelation>,
    /// D-214. A fact about damage actually dealt or received.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub damage: Option<DamageTest>,
    /// D-260. History independent of the current combat.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub declared: Option<DeclarationTest>,
    /// CR 700.6. Legendary, artifact or Saga. Test the union once.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub historic: Option<bool>,
    /// CR 208.4b. Compare actual power to power after layer 7b.
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub above_base_power: bool,
    /// CR 608.2b,h. No creature in this controller group has
    /// greater power. Ties qualify, even below zero.
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub greatest_power: bool,
    /// CR 613.4. Compare the two final characteristics of this creature.
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub toughness_above_power: bool,
    /// D-1812. Inclusive signed bounds on current power plus toughness.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub total_pt_min: Option<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub total_pt_max: Option<i32>,
    /// CR 201.2a, 709.4. None of this object's names may match.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub not_name: Option<String>,
    /// CR 208.4b. Exact values after setting effects, before modifiers.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base_power: Option<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base_toughness: Option<i32>,
    /// CR 205.3m. Require every member of `subtypes` on this card.
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub require_all_subtypes: bool,
    /// CR 702.112b. The permanent's designation, independent of counters.
    pub renowned: Option<bool>,
    /// CR 205.2a. Count distinct card types on the played face.
    #[serde(default)]
    pub min_card_types: Option<u8>,
    /// CR 613.4. Compare both final characteristics of one creature.
    #[serde(default)]
    pub equal_pt: bool,
}

crate::serialize_with_extensions!(Selector {
    fields: [
        types, not_types, supertypes, subtypes, not_subtypes, colors, power_min,
        toughness_min, tapped, face_down => face_down.is_some(), keywords,
        with_toxic => with_toxic.is_some(),
        with_protection => with_protection.is_some(),
        with_abilities => with_abilities.is_some(), with_partner => *with_partner,
        controller, other, only_source => *only_source, token, attacking, blocking,
        power_max, not_keywords, mana_value_min, mana_value_max, names, not_colors,
        not_supertypes, toughness_max, owner, has_adventure => has_adventure.is_some(),
        mana_test => mana_test.is_some(), noted, chosen => chosen.is_some(),
        mana_value_at_most => mana_value_at_most.is_some(),
        all_types => !all_types.is_empty(), entered => entered.is_some(),
        counters => !counters.is_empty(),
        cast => cast.is_some(), mana_costs => !mana_costs.is_empty(),
        created => *created, has_counters => has_counters.is_some(),
        commander => commander.is_some(), color_count => color_count.is_some(),
        attachment => attachment.is_some(), one_of => !one_of.is_empty(),
        mana_value_test => mana_value_test.is_some(),
        combat_relation => combat_relation.is_some(), damage => damage.is_some(),
        declared => declared.is_some(), historic => historic.is_some(),
        above_base_power => *above_base_power, greatest_power => *greatest_power,
        toughness_above_power => *toughness_above_power,
        total_pt_min => total_pt_min.is_some(), total_pt_max => total_pt_max.is_some(),
        not_name => not_name.is_some(), base_power => base_power.is_some(),
        base_toughness => base_toughness.is_some(),
        require_all_subtypes => *require_all_subtypes,
    ],
    added: [
        renowned => renowned.is_some(), min_card_types => min_card_types.is_some(),
        equal_pt => *equal_pt,
    ],
});

/// CR 508.4, 509.4. Entering combat already attacking or
/// blocking does not satisfy these tests.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum DeclarationTest {
    Attacked(bool),
    Blocked(bool),
}

/// CR 120.3–4, 400.7. Damage done by or to this object.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum DamageTest {
    ReceivedThisTurn,
    DealtThisTurn,
    DealtToYouThisTurn,
    DealtToOpponentThisTurn,
    NeverDealt,
    EverDealt,
    NotReceivedThisTurn,
    DealtCombatToYouThisTurn,
    /// D-1810. The permanent that dealt damage keeps its identity.
    ReceivedFromThis,
    /// D-1810. Use the dealer's type and controller at the hit.
    ReceivedFromYours(CreatureType),
}

/// CR 506.4, 508.5, 509.1g, 603.2. A relationship to combat or
/// to the player identified by the triggering event.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum CombatRelation {
    /// The player attacked by the trigger's attacker, including via
    /// a planeswalker. Identified by the trigger even if that attacker left.
    ControlledByDefender,
    BlockingTriggeredAttacker,
    BlockingSource,
    BlockedBySource,
    AttackingYou,
    AttackingYouOrWalker,
    /// D-213. The player named by this event (e.g. dealt damage
    /// or whose turn it is), even outside combat.
    ControlledByTriggeringPlayer,
    /// CR 509.1h. Status after the declaration of blockers.
    UnblockedAttacker,
    /// D-1092. Use the source's last blocks if it left.
    BlockedBySourceLki,
    /// CR 508.4. Attacking an opponent directly, regardless of the attacker’s controller.
    AttackingOpponent,
    /// CR 508.4, 608.2c. Attacking an opponent directly and
    /// different from the attacker identified by the trigger.
    OtherAttackingOpponent,
    /// CR 702.171c. Tapped to pay this object's saddle cost this turn.
    SaddledSource,
    /// CR 508.4. An opponent or a planeswalker controlled by one.
    AttackingOpponentOrWalker,
    /// CR 508.1d. A requirement applied to this creature when declared.
    RequiredToAttack,
    /// CR 702.122b. Tapped to crew this source this turn.
    CrewedSource,
    /// CR 508.1b. Attacking this Aura's enchanted player directly.
    AttackingEnchantedPlayer,
}

/// A variable mana value comparison at the time of an instruction.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ManaValueTest {
    Exactly(Amount),
    LessThan(Amount),
    /// CR 603.3d, 608.2h. A graveyard target must have lower
    /// mana value than the departed permanent that triggered this.
    LessThanDeparted,
    /// CR 202.3e, 608.2b. A target's controller and graveyard
    /// are both read again on resolution.
    AtMostControllerGraveyard,
    /// D-748. Current power (or last known power) of the source.
    AtMostSourcePower,
    /// D-748. Actual life gained by this ability's controller this turn.
    AtMostLifeGained,
    /// D-749. Count permanents of this subtype that you control.
    AtMostControlledSubtype(String),
    /// D-749. Current or last known mana value of the triggering spell.
    AtMostTriggeringSpellManaValue,
    /// D-1237. Exclude the card that specific permanent became.
    LessThanDepartedOther,
    /// D-1627. Life actually lost by this ability's controller this turn.
    AtMostLifeLost,
    /// D-1764. Strict comparison to the attacking source's current or last power.
    BelowSourcePower,
    /// CR 110.4a, 608.2b. Permanent cards currently in your graveyard.
    AtMostGraveyardPermanents,
    /// D-2130. A strict lower bound including a current player counter count.
    GreaterThan(Amount),
}

/// CR 202.1, 602.1, 605.1. Ability checks need a catalog.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ManaTest {
    CostContainsX,
    HasManaAbility,
    /// CR 107.5. The ability exists even if it can't be activated now.
    HasTapSymbol,
    /// CR 202.3, 601.3a. Includes zero. Count announced X on the stack.
    EvenValue,
    /// CR 202.3. Zero is even.
    OddValue,
    /// CR 602.1. Includes activated mana abilities even when the
    /// object could not activate one in its current zone.
    HasActivatedAbility,
}

/// Which numbers of colors satisfy a selector (CR 105.2a–c).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ColorCount {
    Colored,
    Monocolored,
    Multicolored,
    All,
}

/// Which attachment relationship a selector requires (CR 301.5a, 303.4b).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum AttachmentFilter {
    /// This permanent is attached to the source.
    OnSource,
    /// The source is attached to this permanent.
    Host,
    /// This permanent is attached to a permanent of the stated type and controller.
    OnType(CardType, Who),
    /// CR 301.5a. Has an Equipment attached, whoever controls it.
    Equipped(bool),
    /// CR 303.4b. Has an Aura attached, whoever controls it.
    Enchanted(bool),
    /// CR 700.9. Has a counter or an Equipment, or an Aura
    /// controlled by this permanent's controller.
    Modified,
    /// CR 303.4e. Attached to any permanent controlled by this player.
    OnPermanent(Who),
    /// CR 303.4b,e. Check the identity and current controller of
    /// Auras attached to this permanent in the battlefield view.
    EnchantedBy { other: bool, controller: Who },
    /// CR 303.4. The source enchants this permanent's controller.
    ControlledByEnchantedPlayer,
}

impl AttachmentFilter {
    /// Status of the tested permanent, available from its snapshot.
    pub fn is_status(self) -> bool {
        matches!(
            self,
            Self::Equipped(_) | Self::Enchanted(_) | Self::Modified
        )
    }
}

/// CR 601.2i, 702.85. Supported conditions for a permanent to
/// grant cascade to a spell. Only the selector is serialized.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CascadeGrant<'a> {
    FirstSpell,
    FirstTreasure,
    FirstExile,
    EnchantmentFromHand,
    InstantOrSorceryFromHand,
    ColorlessFromHandAtLeast(u32),
    AtLeast(u32),
    Subtype(&'a str),
}

impl Selector {
    /// CR 506.5. An attacking creature regardless of controller or defender.
    pub fn attacking_creature() -> Self {
        Self {
            types: alloc::vec![CardType::Creature],
            attacking: Some(true),
            ..Default::default()
        }
    }

    /// CR 508.1b. Only attacks on opposing players qualify.
    pub fn attacking_an_opponent() -> Self {
        Self {
            combat_relation: Some(CombatRelation::AttackingOpponent),
            ..Default::default()
        }
    }

    /// CR 202.3. Include permanent cards, excluding lands even
    /// when they have another permanent type.
    pub fn nonland_permanent_up_to_x() -> Self {
        Self {
            types: KeepByType::PERMANENT_TYPES
                .into_iter()
                .filter(|t| *t != CardType::Land)
                .collect(),
            not_types: alloc::vec![CardType::Land],
            mana_value_at_most: Some(Box::new(Amount::X)),
            ..Default::default()
        }
    }

    /// CR 601.2a,i. Match the original caster, independent of
    /// ownership and of subsequent changes in control.
    pub fn spells_cast_by_you(types: Vec<CardType>) -> Self {
        Self::cast_by(types, Who::You)
    }

    /// CR 205.3m. A subtype alone also includes kindred spells.
    pub fn subtype_spells_cast_by_you(kind: CreatureType) -> Self {
        Self {
            subtypes: alloc::vec![kind.name().into()],
            ..Self::spells_cast_by_you(Vec::new())
        }
    }

    fn spell_subtype_grant(&self) -> Option<CreatureType> {
        let [name] = self.subtypes.as_slice() else {
            return None;
        };
        let kind = CreatureType::named(name)?;
        (*self == Self::subtype_spells_cast_by_you(kind)).then_some(kind)
    }

    /// CR 108.2, 701.18b. Playing a card by casting it requires
    /// an actual card, including when cast from outside the hand.
    pub fn played_spell_card(minimum: u8) -> Self {
        let mut spells = Self::spells_cast_by_you(Vec::new());
        if let Some(test) = &mut spells.cast {
            test.card_only = true;
        }
        spells.min_card_types = Some(minimum);
        spells
    }

    /// CR 601.2a, 611.3. Use the chosen face's actual colors.
    pub fn colored_legends_cast_by_you() -> Self {
        Self {
            supertypes: alloc::vec![Supertype::Legendary],
            color_count: Some(ColorCount::Colored),
            ..Self::spells_cast_by_you(Vec::new())
        }
    }

    /// CR 400.7d. Was this permanent cast, irrespective of who cast it?
    pub fn was_cast() -> Self {
        Self::cast_by(Vec::new(), Who::Any)
    }

    fn cast_by(types: Vec<CardType>, by: Who) -> Self {
        Self {
            types,
            cast: Some(CastTest {
                by,
                first_spell: false,
                first_from: None,
                artifact_mana: false,
                first_treasure: false,
                first_exile: false,
                from: None,
                any_owner: false,
                caster_zone: false,
                card_only: false,
                negated: false,
            }),
            ..Default::default()
        }
    }

    /// CR 400.7d, 614.12. A prospective nontoken creature
    /// without a cast, irrespective of controller and former zone.
    pub fn uncast_nontoken_creature() -> Self {
        Self {
            types: alloc::vec![CardType::Creature],
            token: Some(false),
            cast: Some(CastTest {
                by: Who::Any,
                first_spell: false,
                first_from: None,
                artifact_mana: false,
                first_treasure: false,
                first_exile: false,
                from: None,
                any_owner: false,
                caster_zone: false,
                card_only: false,
                negated: true,
            }),
            ..Self::default()
        }
    }

    /// CR 601.2h–i. Includes paid casts of copies of cards.
    pub fn artifact_paid_spells() -> Self {
        let mut spells = Self::spells_cast_by_you(Vec::new());
        if let Some(test) = &mut spells.cast {
            test.artifact_mana = true;
        }
        spells
    }

    pub fn first_cast_from(origin: CastOrigin) -> Self {
        let mut spells = Self::spells_cast_by_you(Vec::new());
        if let Some(test) = &mut spells.cast {
            test.first_from = Some(origin);
        }
        spells
    }

    pub fn cascade_spell(grant: CascadeGrant<'_>) -> Self {
        use CascadeGrant::*;
        let mut cards = Self {
            controller: Who::You,
            cast: Some(CastTest {
                by: Who::You,
                first_spell: grant == FirstSpell,
                first_from: None,
                artifact_mana: false,
                first_treasure: grant == FirstTreasure,
                first_exile: grant == FirstExile,
                from: match grant {
                    FirstExile => Some(AffectZone::Exile),
                    EnchantmentFromHand
                    | InstantOrSorceryFromHand
                    | ColorlessFromHandAtLeast(_) => Some(AffectZone::Hand),
                    _ => None,
                },
                any_owner: grant == FirstExile,
                caster_zone: false,
                card_only: false,
                negated: false,
            }),
            ..Default::default()
        };
        match grant {
            FirstSpell | FirstTreasure | FirstExile => (),
            EnchantmentFromHand => cards.types.push(CardType::Enchantment),
            InstantOrSorceryFromHand => {
                cards.controller = Who::Any;
                cards.types.extend([CardType::Instant, CardType::Sorcery]);
            }
            ColorlessFromHandAtLeast(n) => {
                cards.mana_value_min = Some(n);
                cards.not_colors = Color::ALL.to_vec();
            }
            AtLeast(n) => cards.mana_value_min = Some(n),
            Subtype(t) => cards.subtypes.push(t.into()),
        }
        cards
    }

    fn cascade_filter(&self) -> Option<CascadeGrant<'_>> {
        use CascadeGrant::*;
        let cast = self.cast?;
        let kind = if cast.first_spell {
            FirstSpell
        } else if cast.first_treasure {
            FirstTreasure
        } else if cast.first_exile {
            FirstExile
        } else if cast.from == Some(AffectZone::Hand)
            && self.types == [CardType::Instant, CardType::Sorcery]
        {
            InstantOrSorceryFromHand
        } else if cast.from == Some(AffectZone::Hand) {
            self.mana_value_min
                .map_or(EnchantmentFromHand, ColorlessFromHandAtLeast)
        } else if let Some(n) = self.mana_value_min {
            AtLeast(n)
        } else if let [t] = self.subtypes.as_slice()
            && is_creature_type(t)
        {
            Subtype(t)
        } else {
            return None;
        };
        (*self == Self::cascade_spell(kind)).then_some(kind)
    }
}

/// What a [`Selector`] asks about how its object was cast (CR 400.7d, 601.2a).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Deserialize)]
pub struct CastTest {
    /// D-1622. First spell this player cast this turn, from any zone.
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub first_spell: bool,
    /// D-1795. Mana from at least one artifact was spent on this cast.
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub artifact_mana: bool,
    /// D-510. First spell this player cast this turn for
    /// which mana from a Treasure was spent.
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub first_treasure: bool,
    /// D-767. First spell cast from exile by its caster this turn.
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub first_exile: bool,
    /// Who cast it, relative to the ability's controller (`Any`: "if it was cast").
    pub by: Who,
    /// "From your hand": cast from that zone of the ability's controller.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub from: Option<AffectZone>,
    /// D-175. "From a graveyard" rather than "from your graveyard".
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub any_owner: bool,
    /// D-386. “Their hand” is the caster's hand, independently
    /// of who controls the triggered ability.
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub caster_zone: bool,
    /// D-386. Casting a card excludes casting a copy of a card.
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub card_only: bool,
    /// "If you didn't cast it from your hand": the object must *not* pass the rest.
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub negated: bool,
    /// CR 601.2i. First spell from any of these origins this turn.
    #[serde(default)]
    pub first_from: Option<CastOrigin>,
}

crate::serialize_with_extensions!(CastTest {
    fields: [
        first_spell => *first_spell,
        artifact_mana => *artifact_mana,
        first_treasure => *first_treasure,
        first_exile => *first_exile,
        by,
        from => from.is_some(),
        any_owner => *any_owner,
        caster_zone => *caster_zone,
        card_only => *card_only,
        negated => *negated,
    ],
    added: [first_from => first_from.is_some()],
});

/// A condition on how many counters of one kind an object has: at least `min` and, if `max`
/// is given, at most that many.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct CounterTest {
    pub kind: CounterKind,
    pub min: u32,
    pub max: Option<u32>,
}

impl CounterTest {
    /// Does an object with `n` counters of the kind pass?
    pub fn holds(&self, n: u32) -> bool {
        n >= self.min && self.max.is_none_or(|m| n <= m)
    }

    /// Test the counters in a snapshot, including zero of an absent kind.
    pub fn holds_on(&self, counters: &[(CounterKind, u32)]) -> bool {
        self.holds(
            counters
                .iter()
                .find(|(kind, _)| *kind == self.kind)
                .map_or(0, |(_, n)| *n),
        )
    }
}

/// What a [`Selector`] asks about when its object came into its zone.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Entered {
    /// Came into this zone this turn, from anywhere (or was created here).
    ThisTurn,
    /// Came into this zone this turn from that zone (a token created here came from none).
    ThisTurnFrom(AffectZone),
    /// Didn't come into this zone this turn.
    NotThisTurn,
    /// CR 701.17. Milled this turn and still the same object.
    MilledThisTurn,
}

impl Selector {
    /// D-866, CR 305.9. A play rule limited to nonlands still
    /// covers every spell. It grants no permission for a land face.
    pub fn all_spells(cards: &[Self]) -> bool {
        cards.is_empty()
            || matches!(cards,[s] if s.not_types==[CardType::Land] &&
            *s==Self{not_types:s.not_types.clone(),..Default::default()})
    }

    /// A damage source can test its own counter total (D-234).
    pub fn only_counter_test(&self) -> bool {
        self.counters.len() == 1
            && *self
                == Self {
                    counters: self.counters.clone(),
                    ..Default::default()
                }
    }
    /// The card predicates supported for an exile payment outside the
    /// battlefield. The cost supplies the zone and player.
    pub fn exile_cost_filter(&self) -> bool {
        *self
            == Self {
                types: self.types.clone(),
                not_types: self.not_types.clone(),
                subtypes: self.subtypes.clone(),
                not_subtypes: self.not_subtypes.clone(),
                colors: self.colors.clone(),
                color_count: self.color_count,
                not_colors: self.not_colors.clone(),
                other: self.other,
                ..Self::default()
            }
    }

    /// CR 205.4. Only a single positive supertype.
    pub fn sole_supertype(&self) -> Option<Supertype> {
        let [kind] = self.supertypes.as_slice() else {
            return None;
        };
        (*self
            == Self {
                supertypes: alloc::vec![*kind],
                ..Self::default()
            })
        .then_some(*kind)
    }

    /// CR 702.167. The same test on permanents and graveyard cards.
    pub fn nonland_with_activation() -> Self {
        Self {
            not_types: alloc::vec![CardType::Land],
            other: true,
            mana_test: Some(ManaTest::HasActivatedAbility),
            ..Self::default()
        }
    }

    /// D-119: does it ask only what an object's characteristics say (including its counters,
    /// commander designation and controller, kept with last known information, CR 608.2h)
    /// — not whether it is tapped,
    /// attacking or blocking, who owns it, whether it is a token, or how it arrived, which only
    /// a live object tells? "Another" (an object other than the source) and "of the chosen
    /// type" are answered too.
    pub fn asks_only_characteristics(&self) -> bool {
        let kept = Selector {
            types: self.types.clone(),
            not_types: self.not_types.clone(),
            supertypes: self.supertypes.clone(),
            subtypes: self.subtypes.clone(),
            not_subtypes: self.not_subtypes.clone(),
            colors: self.colors.clone(),
            color_count: self.color_count,
            power_min: self.power_min,
            above_base_power: self.above_base_power,
            greatest_power: self.greatest_power,
            base_power: self.base_power,
            base_toughness: self.base_toughness,
            toughness_above_power: self.toughness_above_power,
            equal_pt: self.equal_pt,
            total_pt_min: self.total_pt_min,
            total_pt_max: self.total_pt_max,
            toughness_min: self.toughness_min,
            keywords: self.keywords.clone(),
            with_toxic: self.with_toxic,
            with_protection: self.with_protection,
            with_partner: self.with_partner,
            with_abilities: self.with_abilities,
            controller: self.controller,
            other: self.other,
            power_max: self.power_max,
            not_keywords: self.not_keywords.clone(),
            mana_value_min: self.mana_value_min,
            mana_value_max: self.mana_value_max,
            names: self.names.clone(),
            not_name: self.not_name.clone(),
            not_colors: self.not_colors.clone(),
            not_supertypes: self.not_supertypes.clone(),
            toughness_max: self.toughness_max,
            has_adventure: self.has_adventure,
            mana_test: self.mana_test,
            chosen: self.chosen,
            all_types: self.all_types.clone(),
            counters: self.counters.clone(),
            has_counters: self.has_counters,
            damage: self.damage,
            declared: self.declared,
            historic: self.historic,
            commander: self.commander,
            mana_costs: self.mana_costs.clone(),
            ..Selector::default()
        };
        kept == *self
    }

    /// CR 613.4. Neither base nor final stats are available to earlier layers.
    pub fn looks_at_pt(&self) -> bool {
        self.looks_at_base_pt() || self.looks_at_final_pt()
    }

    pub fn looks_at_base_pt(&self) -> bool {
        self.base_power.is_some()
            || self.base_toughness.is_some()
            || self.one_of.iter().any(Selector::looks_at_base_pt)
    }

    pub fn checks_total_pt(&self) -> bool {
        self.total_pt_min.is_some() || self.total_pt_max.is_some()
    }

    fn looks_at_final_pt(&self) -> bool {
        self.power_min.is_some()
            || self.above_base_power
            || self.greatest_power
            || self.toughness_above_power
            || self.equal_pt
            || self.checks_total_pt()
            || self.power_max.is_some()
            || self.toughness_min.is_some()
            || self.toughness_max.is_some()
            || self.one_of.iter().any(Selector::looks_at_final_pt)
    }

    /// D-383, D-2130. A spell's mana value compared with a property of the
    /// permanent watching the cast or its controller, evaluated at the event.
    pub fn compares_cast_mana_value(&self) -> bool {
        self.mana_value_at_most.is_none()
            && self.mana_value_min.is_none()
            && self.mana_value_max.is_none()
            && matches!(
                self.mana_value_test.as_deref(),
                Some(
                    ManaValueTest::Exactly(Amount::SourcePower | Amount::CountersOnThis(_))
                        | ManaValueTest::LessThan(Amount::SourcePower)
                        | ManaValueTest::GreaterThan(Amount::PlayerCounters {
                            players: Who::You,
                            highest: false,
                            ..
                        })
                )
            )
    }

    /// A variable amount used to filter cards or spells.
    pub fn resolving_mana_value(&self) -> Option<&Amount> {
        match self.mana_value_test.as_deref() {
            None => self.mana_value_at_most.as_deref(),
            Some(
                ManaValueTest::LessThanDeparted
                | ManaValueTest::LessThanDepartedOther
                | ManaValueTest::AtMostControllerGraveyard
                | ManaValueTest::AtMostSourcePower
                | ManaValueTest::BelowSourcePower
                | ManaValueTest::AtMostGraveyardPermanents
                | ManaValueTest::AtMostLifeGained
                | ManaValueTest::AtMostLifeLost
                | ManaValueTest::AtMostControlledSubtype(_)
                | ManaValueTest::AtMostTriggeringSpellManaValue,
            ) => None,
            Some(
                ManaValueTest::Exactly(a)
                | ManaValueTest::LessThan(a)
                | ManaValueTest::GreaterThan(a),
            ) => Some(a),
        }
    }

    /// These properties can depend on the type and controller of
    /// other permanents, even in a branch of an alternative.
    pub fn checks_attachments(&self) -> bool {
        self.attachment.is_some_and(AttachmentFilter::is_status)
            || self.one_of.iter().any(Self::checks_attachments)
    }

    /// A land play is identified independently of the permanent's
    /// controller after entry. The card's owner (CR 108.3) is
    /// independent of both players.
    pub fn land_play_filter(&self) -> bool {
        self.types == [CardType::Land]
            && self
                .subtypes
                .iter()
                .all(|s| LAND_TYPES.contains(&s.as_str()))
            && *self
                == Self {
                    types: self.types.clone(),
                    supertypes: self.supertypes.clone(),
                    not_supertypes: self.not_supertypes.clone(),
                    subtypes: self.subtypes.clone(),
                    min_card_types: self.min_card_types,
                    owner: self.owner,
                    other: self.other,
                    ..Self::default()
                }
    }

    /// A branch of a union is a single test of the same permanent,
    /// with no further choice, binding, memory or zone lookup.
    pub fn simple_branch(&self) -> bool {
        self.one_of.is_empty()
            && self.combat_relation.is_none()
            && self.chosen.is_none()
            && self.noted.is_none()
            && self.attachment.is_none_or(AttachmentFilter::is_status)
            && self.resolving_mana_value().is_none()
            && self.cast.is_none()
            && self.entered.is_none()
            && !self.created
            && self.owner == Who::Any
    }
}

/// What a trigger condition or replacement watches: the source itself, or matching objects.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ObjFilter {
    This,
    Matching(Selector),
    /// "this creature or another [selector]": the source itself whatever it is, or any
    /// *other* object matching the selector.
    ThisOr(Selector),
    /// "Enchanted creature", "equipped creature": the permanent the source is attached to.
    Host,
    /// One of the objects a lasting effect is about ([`Effect::Lasting`]).
    Remembered,
    /// The source itself, if it matches the selector as the event happens: "when this land
    /// enters untapped", "when this enters, if you cast it" (D-111). For
    /// a departing object, check what it was like before it left (D-138).
    ThisMatching(Selector),
    /// CR 603.2c: a single object must satisfy any one of these alternatives.
    /// An object meeting several alternatives matches just once.
    AnyOf(Vec<Selector>),
    /// Match the source itself only when it meets the first
    /// condition. Other objects must meet the second.
    ThisMatchingOr {
        this: Box<Selector>,
        other: Box<Selector>,
    },
}

impl ObjFilter {
    /// CR 303.4. This relationship refers to a player and requires
    /// the full battlefield immediately after entry.
    pub fn enchanted_player_controls(&self) -> bool {
        matches!(
            self,
            Self::Matching(Selector {
                attachment: Some(AttachmentFilter::ControlledByEnchantedPlayer),
                ..
            })
        )
    }

    /// CR 400.7f. Additional tests do not change the fact
    /// that each matching event concerns the host itself.
    pub fn requires_host(&self) -> bool {
        matches!(
            self,
            Self::Host
                | Self::Matching(Selector {
                    attachment: Some(AttachmentFilter::Host),
                    ..
                })
        )
    }

    /// CR 301.5, 603.2c. This source or its equipped creature.
    pub fn this_or_equipped() -> Self {
        Self::ThisOr(Selector {
            types: alloc::vec![CardType::Creature],
            attachment: Some(AttachmentFilter::Host),
            ..Selector::default()
        })
    }

    /// CR 301.5, 603.2d. An equipped permanent and each Equipment
    /// attached to it, regardless of who controls the Equipment.
    pub fn equipped_or_equipment() -> Self {
        Self::ThisMatchingOr {
            this: Box::new(Selector {
                attachment: Some(AttachmentFilter::Equipped(true)),
                ..Selector::default()
            }),
            other: Box::new(Selector {
                subtypes: alloc::vec!["Equipment".into()],
                attachment: Some(AttachmentFilter::OnSource),
                ..Selector::default()
            }),
        }
    }
}

/// One alternative in “a spell that targets …” (CR 601.2i, D-123). The caster and the
/// controller of the trigger can differ. “You” is the controller of the trigger.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum CastTarget {
    /// The source of this triggered ability (heroic).
    This,
    Player(Who),
    /// A matching permanent on the battlefield (CR 109.2).
    Permanent(Box<Selector>),
}

/// The player or planeswalker attacked, relative to a trigger's controller.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Attacked {
    Player(Who),
    Planeswalker(Who),
    PlayerOrPlaneswalker(Who),
    /// CR 508.3a. A direct attack on a player tied for or
    /// holding the highest life total among all players.
    HighestLifePlayer,
    /// CR 508.3a. Count at declaration, for a direct attack only.
    PlayerWithLands(u32),
}

/// CR 508.4. The defenders specified for a batch of tokens.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum AttackAssignment {
    /// One group per opponent, also allowing their planeswalkers.
    #[default]
    OpponentsOrWalkers,
    /// One group per opponent, attacking that player only.
    OpponentsOnly,
    /// The attacker makes a group attacking the same opponent.
    AttackedOpponent,
}

impl AttackAssignment {
    fn allows_walkers(&self) -> bool {
        *self == Self::OpponentsOrWalkers
    }
}

/// Part of the declaration event (CR 508.1m), checked when it happens.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum AttackCheck {
    Against(Attacked),
    /// This and other matching creatures are declared together.
    WithOthers {
        what: Selector,
        at_least: u32,
    },
    /// The total power of all creatures declared as attackers in this combat.
    WithTotalPower {
        at_least: u32,
    },
    /// “Attacks while …” describes the game at declaration only.
    While(Condition),
    /// The attacking creature's first declaration this turn.
    FirstAttack,
    /// A declaration in the first combat phase, optionally alone.
    FirstCombat {
        alone: bool,
    },
    /// CR 508.1m. Filter a player declaration by direct attacks on you.
    AgainstYouAtLeast(u32),
    /// CR 508.3. One or more declared attackers of the player host.
    AgainstEnchantedPlayer,
    /// CR 903.3. Either or both must be declared.
    SourceOrYourCommander,
    /// The creature is goaded as attackers are declared.
    Goaded,
    /// CR 508.3d–e. One of you and the enchanted opponent attacks
    /// the other player or a planeswalker they control.
    BetweenAuraPlayers,
    /// CR 702.171b. Check as attackers are declared.
    Saddled,
    /// CR 702.149a. At least one other creature declared
    /// in the same attack has strictly greater power.
    WithGreaterPower,
    /// CR 508.3, 603.4. Check both the defender and the
    /// designation when the opponent declares attackers.
    AgainstYouAsMonarch,
    /// CR 603.2, 508.1m. Test the ability's controller on
    /// declaration, including attacks on nonplayer defenders.
    ControllerHasMostLife,
    /// CR 508.3d. This declaration reaches the threshold for the
    /// first time this turn, even if the source has changed.
    FirstWithTotalPower {
        at_least: u32,
    },
}

/// Trigger conditions (CR 603.1). M2 vocabulary.
// Built once when the catalog loads, then only read.
#[allow(clippy::large_enum_variant)]
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Trigger {
    /// CR 603.6a: "When/Whenever [filter] enters".
    Enters(ObjFilter),
    /// "When/Whenever [filter] dies" — leaves the battlefield for a graveyard; looks back in
    /// time (CR 603.10a).
    Dies(ObjFilter),
    /// CR 603.2b: "At the beginning of [whose] [step]".
    BeginningOf {
        step: TriggerStep,
        whose: Who,
    },
    /// "Whenever [who] casts a spell [of these types]" (empty = any spell).
    Cast {
        by: Who,
        #[serde(default)]
        types: Vec<CardType>,
        /// "… a noncreature spell", "a Spirit or Arcane spell", "a multicolored spell":
        /// the spell is one of `types` or matches one of these (both empty = any spell).
        /// What the spell is on the stack is compared; who controls it is `by`.
        #[serde(default)]
        spells: Vec<Selector>,
        /// "… casts their first noncreature spell each turn": only the `nth` spell of this
        /// kind that player has cast this turn (each judged as it was cast). Serialized only
        /// when set.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        nth: Option<u32>,
        /// "Whenever you cast or copy …" (magecraft): also when that player puts a copy of
        /// such a spell on the stack (CR 707.10). Serialized only when set.
        #[serde(default, skip_serializing_if = "core::ops::Not::not")]
        copies: bool,
    },
    /// CR 508.1m: "Whenever [filter] attacks" — it is declared as an attacker.
    Attacks(ObjFilter),
    /// One ability with several trigger events: "Whenever this creature enters or attacks".
    Any(Vec<Trigger>),
    /// CR 702.29c: "When you cycle this card" (`this`) — it triggers from wherever the card
    /// went — or "Whenever [who] cycles a card", watched from the battlefield.
    Cycles {
        by: Who,
        this: bool,
    },
    /// CR 603.6c: "When/Whenever [filter] leaves the battlefield" — for any zone; looks
    /// back in time (CR 603.10a).
    Leaves(ObjFilter),
    /// Damage being dealt (CR 120): "whenever this creature deals combat damage to a
    /// player", "whenever a creature you control deals damage to an opponent", "whenever
    /// this creature is dealt damage". In the ability, "that player" is the player dealt
    /// damage and "that much" the amount; "it"/"that creature" (`ObjRef::Triggering`) is
    /// the permanent dealt damage, or — when a player was dealt it — the source of the
    /// damage.
    Damage {
        /// What dealt it (`None`: any source).
        by: Option<ObjFilter>,
        to: DamageTo,
        /// Only combat damage (`Some(true)`), only noncombat damage (`Some(false)`), or
        /// either.
        combat: Option<bool>,
        per: DamagePer,
    },
    /// CR 120.9, 603.2c. Once across the players damaged by qualifying
    /// sources in one batch. The amount is the number of those players.
    PlayersDamaged {
        by: GroupDealer,
        opponents_only: bool,
        combat: Option<bool>,
    },
    /// CR 702.83b, 506.5: "Whenever [filter] attacks alone" — it is the only creature
    /// declared as an attacker.
    AttacksAlone(ObjFilter),
    /// "Whenever [who] attacks [with N or more creatures]": once for a declaration of
    /// attackers (CR 508.1) with at least `at_least` attackers that match `with` (any
    /// attacker, if `None`).
    PlayerAttacks {
        by: Who,
        with: Option<Selector>,
        at_least: u32,
    },
    /// "Whenever [who] gains life" (CR 119.9); "that much" is the life gained.
    GainsLife(Who),
    /// "Whenever [who] loses life" — damage included (CR 119.3); "that much" is the loss.
    LosesLife(Who),
    /// CR 116.2a, 305.1. A land actually played by a player.
    PlaysLand {
        by: Who,
        land: Selector,
        from: Option<AffectZone>,
    },
    /// "Whenever [who] draws a card" (CR 121.1); `nth`: only their Nth card of the turn
    /// ("whenever you draw your second card each turn").
    Draws {
        who: Who,
        nth: Option<u32>,
    },
    /// "Whenever [who] discards a card" (CR 701.9); "it" is the card, where it went.
    Discards(Who),
    /// CR 701.9c. A discard for which type information can matter.
    DiscardsMatching {
        /// CR 603.2c. Group qualifying cards by discarding player.
        #[serde(default, skip_serializing_if = "core::ops::Not::not")]
        one_or_more: bool,
        /// CR 603.2c. The first qualifying group in the turn, including
        /// groups before this ability was active.
        #[serde(default, skip_serializing_if = "core::ops::Not::not")]
        first: bool,
        who: Who,
        types: Vec<CardType>,
        not_types: Vec<CardType>,
        /// CR 603.2c. One discarded card may have several qualifying
        /// subtypes but still contributes only once.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        subtypes: Vec<String>,
        other: bool,
    },
    /// "Whenever [who] sacrifices [a permanent]" (CR 701.21); looks back (CR 603.10a).
    Sacrifices {
        who: Who,
        what: ObjFilter,
    },
    /// CR 509.1h: "Whenever [filter] blocks" — once, however many creatures it blocks.
    Blocks(ObjFilter),
    /// CR 509.1h: "Whenever [filter] becomes blocked" — once, by however many creatures.
    BecomesBlocked(ObjFilter),
    /// "Whenever [filter] attacks and isn't blocked": no blocker was declared for it.
    Unblocked(ObjFilter),
    /// "Whenever [blocker] blocks [attacker]" / "whenever [attacker] becomes blocked by
    /// [blocker]": once for each such pair. "It"/"that creature" is the blocker — or the
    /// attacker, where the blocker is this permanent (or what it is attached to).
    BlockedBy {
        attacker: ObjFilter,
        blocker: ObjFilter,
    },
    /// CR 603.2e, 701.26a: "Whenever [filter] becomes tapped" — an untapped permanent is
    /// tapped, whatever taps it (a cost, an effect, attacking). Entering tapped isn't
    /// becoming tapped. "It" is the permanent.
    BecomesTapped(ObjFilter),
    /// CR 715.2b: a chapter ability, "{rN} — [effect]": "When one or more lore counters are
    /// put onto this Saga, if the number of lore counters on it was less than N and became
    /// at least N, [effect]." Counters it enters with count (CR 122.6).
    Chapter(u32),
    /// CR 601.2i, 702.40a: "When you cast this spell" — triggers from the spell itself on
    /// the stack. "That much" is the number of spells every player cast this turn before
    /// it (storm).
    CastThis,
    /// CR 601.2i, 702.33d–e: this spell's own cast trigger qualified
    /// by the linked kicker decision, fixed at casting.
    CastThisKicked(bool),
    /// CR 601.2h–i. A positive variable creature sacrifice paid for this spell.
    CastThisSacrificed,
    /// CR 702.21a. Unlike other targeting triggers, ward can be suppressed separately.
    Ward,
    /// "Whenever this permanent becomes the target of a spell or ability [an opponent
    /// controls]": a spell or ability whose controller is `by` (relative
    /// to this permanent's controller) is put on the stack with it as a target, or has it
    /// as a new target (D-089). `only_spells`: "of a spell". "It"/"that spell or ability"
    /// (`ObjRef::Triggering`) is the spell or ability; "that player" its controller.
    BecomesTarget {
        by: Who,
        #[serde(default, skip_serializing_if = "core::ops::Not::not")]
        only_spells: bool,
    },
    /// CR 603.12: the trigger of a reflexive triggered ability ("when you do, …", "when
    /// [something happens] this way"). Never matched against events: such an ability is
    /// created only where its event has just happened during a resolution
    /// ([`DelayWindow::Reflexive`]), and triggers as it is created.
    Reflexive,
    /// CR 106.6, 603.7a (D-110): "When that mana is spent to cast [a spell matching any of
    /// `spells`; none: any spell]" — the delayed triggered ability a unit of mana carries
    /// ([`ManaRiders::when_spent`]). Never matched against events: it triggers as the mana
    /// is spent (CR 601.2h), once for each unit (106.6a). `shares_type_with_commander`: "…
    /// that shares a creature type with your commander" (CR 903.3e: the commander's
    /// current characteristics, wherever it is; with two, either).
    ManaSpent {
        spells: Vec<Selector>,
        #[serde(default, skip_serializing_if = "core::ops::Not::not")]
        shares_type_with_commander: bool,
    },
    /// A zone-change trigger (CR 603.6) by its zones (D-112): an object matching `what` is
    /// moved from one of `from` (empty: anywhere) to one of `to` (empty: anywhere).
    /// Leaving the battlefield (`from` = the battlefield) and leaving a graveyard (`from` = a
    /// graveyard) look back in time (CR 603.10a): the object as it last was there, the
    /// abilities that existed just before; anything else is judged after the event, in the
    /// zone it went to (603.6c: "from anywhere" is never a leaves-the-battlefield ability).
    /// `one_or_more`: "whenever one or more …" — once for the event however many objects it
    /// moves (CR 603.2c); "that many" (`Amount::TriggeringAmount`) is how many matched.
    ChangesZone {
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        from: Vec<AffectZone>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        to: Vec<AffectZone>,
        what: ObjFilter,
        #[serde(default, skip_serializing_if = "core::ops::Not::not")]
        one_or_more: bool,
    },
    /// "Whenever [who] create(s) a token / one or more [kind of] tokens" (D-112): tokens
    /// created (CR 111.2: by the player under whose control they enter), each matching
    /// `what` as it is on the battlefield; a permanent spell's copy that becomes a token is
    /// not created (CR 111.13). `one_or_more`: once for the event however many.
    TokensCreated {
        by: Who,
        what: ObjFilter,
        #[serde(default, skip_serializing_if = "core::ops::Not::not")]
        one_or_more: bool,
    },
    /// CR 701.34a. One occurrence per proliferation, including
    /// choosing no recipients.
    Proliferates(Who),
    /// CR 701.16a: one occurrence per investigation, regardless of the tokens made.
    Investigates {
        who: Who,
        first_only: bool,
    },
    /// "Whenever [who] casts a spell that targets [something]" (D-123). The kind of
    /// spell is judged as in [`Trigger::Cast`]. At least one chosen target must match
    /// one of `targets` (CR 115.9b). “Targets only” (`only`) additionally requires just
    /// one distinct object or player among all chosen targets (CR 115.9c).
    CastTargeting {
        by: Who,
        #[serde(default)]
        types: Vec<CardType>,
        #[serde(default)]
        spells: Vec<Selector>,
        targets: Vec<CastTarget>,
        #[serde(default, skip_serializing_if = "core::ops::Not::not")]
        only: bool,
    },
    /// CR 508.3a: one trigger per matching declared attacker (D-128).
    AttacksWhen {
        attacker: ObjFilter,
        check: Box<AttackCheck>,
    },
    /// CR 508.3b–e: once per matching declaration.
    PlayerAttacksWhen {
        by: Who,
        check: Box<AttackCheck>,
    },
    /// CR 702.30a: at the beginning of your upkeep, if this permanent came
    /// under your control since the beginning of your last upkeep.
    Echo,
    /// CR 726.3, 603.2e. `began` checks the monarch as this turn began.
    BecomesMonarch {
        who: Who,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        began: Option<Who>,
    },
    /// The two inherent abilities of the designation (CR 726.2), never on a card.
    MonarchEndStep,
    MonarchCombatDamage,
    /// D-151: a player's first gain or loss of life this turn. `own_turn`
    /// requires that it is that player's turn.
    FirstLife {
        who: Who,
        gained: bool,
        own_turn: bool,
    },
    /// D-153: counters put on a permanent, including as it enters (CR 122.6).
    CountersPlaced {
        what: ObjFilter,
        /// None watches each counter regardless of kind.
        kind: Option<CounterKind>,
        by_you: bool,
        how: CounterTrigger,
    },
    /// You get one or more counters of this kind.
    PlayerCountersAdded {
        kind: CounterKind,
        own_turn: bool,
    },
    /// CR 701.44b: a creature controlled by `who` has explored. A
    /// land / nonland filter requires a card actually revealed that way.
    Explores {
        who: Who,
        land: Option<bool>,
    },
    /// D-160 (CR 702.79, 702.93). "When [this] dies, if it had …"
    /// tests the unchanging last known information of the dying permanent.
    DiesWithCounters {
        what: ObjFilter,
        test: CounterTest,
    },
    /// CR 701.50: a creature controlled by `who` has connived.
    Connives {
        who: Who,
    },
    /// CR 603.2, 603.3a. The event only counts on the indicated
    /// turns, relative to the controller of this trigger's source.
    DuringTurn {
        yours: bool,
        event: Box<Trigger>,
    },
    /// CR 603.2h. Keep triggering until this player chooses the
    /// one optional instruction of this ability this turn.
    UntilActionTaken(Box<Trigger>),
    /// CR 705.2. Only called flips have these outcomes.
    FlippedCoin {
        who: Who,
        won: bool,
    },
    /// CR 400.7d, 702.33e. This enters and its spell was (or wasn't)
    /// kicked. The choice cannot change while the trigger is pending.
    EntersKicked(bool),
    /// CR 603.2c, 706.2. Each matching die triggers separately.
    RolledDie {
        who: Who,
        sides: Option<u16>,
        natural: bool,
        result: Option<DieFilter>,
    },
    /// Once per batch. Event amount is the highest result in it.
    RolledDice {
        who: Who,
    },
    /// CR 603.2c, 706.2. Once per batch. Use the sum of modified results.
    RolledDiceResult {
        who: Who,
    },
    /// CR 717.2c. This permanent became this level.
    ClassLevelReached(u8),
    /// D-195. Test whether this was the first actual draw of
    /// the drawing player's own draw step (CR 121.2, 504.1).
    DrawStepCard {
        who: Who,
        first: bool,
    },
    /// CR 701.23a–b. The searcher looks through their own library,
    /// regardless of how many cards they find.
    SearchesOwnLibrary(Who),
    /// CR 701.57b. The event records the N of the completed discovery.
    Discovers(Who),
    /// CR 603.10, 708.8. Match the newly face-up permanent.
    TurnedFaceUp(ObjFilter),
    /// CR 603.2c,e, 701.26b. Once for each actual untap.
    BecomesUntapped(ObjFilter),
    /// CR 502.3, 603.2c. You untap one or more permanents during
    /// your untap step. The event records how many you untapped.
    YourUntapGroup,
    /// CR 702.62a. Upkeep while suspended, or last time counter removed.
    Suspend {
        last: bool,
    },
    /// CR 702.35a. This card was discarded into exile by madness.
    Madness,
    /// CR 702.170a. This card in exile became plotted.
    BecomesPlotted,
    /// CR 702.175a. Only for the permanent whose linked cost was paid.
    EntersOffspring,
    /// CR 702.110b. A creature was sacrificed to exploit.
    Exploited {
        /// "A creature you control" rather than only this source.
        your_creatures: bool,
        /// Only nontoken creatures sacrificed to exploit.
        nontoken: bool,
    },
    /// CR 701.43d. Only the corresponding attack cost can trigger this.
    ExertedByThisCost,
    /// Whenever you exert a creature.
    Exerted,
    /// CR 303.4m, 503.1. The upkeep player controls this Aura's
    /// host. The event records both the player and the permanent.
    EnchantedUpkeep,
    /// CR 503.1. The first upkeep to begin this turn belongs
    /// to the enchanted player.
    EnchantedFirstUpkeep,
    /// CR 701.6a. A spell was actually countered. Test the
    /// countering effect's controller independently of the caster.
    SpellCountered {
        by: Who,
        cast_by_you: bool,
    },
    /// CR 121.2. The active player draws their nth card this turn.
    ActiveDraw(u32),
    /// CR 601.2i. The active player casts their nth spell this turn.
    ActiveCast(u32),
    /// CR 102.1, 603.4. The caster is not the active player.
    OutsideOwnTurnCast,
    /// CR 205.3, 601.2i. Compare the spell to this ability's bearer.
    CastSharingCreatureType,
    /// D-1329. First instant, first sorcery or first spell with
    /// this creature type other than the spell that became this source.
    FirstCastOfEach {
        subtype: String,
    },
    /// D-875. The player casting this spell does not own it.
    CastUnowned(Who),
    /// CR 702.63a–b. The last time counter was removed from this permanent.
    Vanishing,
    /// CR 113.6m, 603.6a. This card's ability to return from the
    /// graveyard functions there and watches matching entrants.
    EntersWhileInGraveyard(ObjFilter),
    /// CR 509.3g. One or more creatures an opponent controls
    /// attacked you and weren't blocked.
    UnblockedAttackOnYou,
    /// D-580, CR 106.12a. You tapped this permanent for mana.
    /// The triggered ability itself is not a mana ability.
    TapThisForMana,
    /// CR 106.12a. The source and the activator are separate.
    TappedForMana {
        what: ManaProducer,
        by: Who,
        off_turn: bool,
    },
    /// CR 603.4. The cause of a completed entry remains fixed.
    EntersNotByThisAbility(ObjFilter),
    /// CR 603.6c, 700.4. Including a permanent leaving with
    /// its owner, excluding moves to a graveyard.
    LeavesWithoutDying {
        what: ObjFilter,
        one_or_more: bool,
    },
    /// CR 603.3b. A creature entering or attacking causes
    /// an ability of that same creature to trigger.
    CreatureAbilityTriggered {
        entering: bool,
        by: Who,
    },
    /// CR 602.2b, 605.3. You finished activating an
    /// ability that uses the stack.
    ActivateNonmana,
    /// D-603. Per source dealing damage to this permanent.
    /// The trigger refers to the dealer, not the recipient.
    DamagedBySource,
    /// CR 700.13. Once per spell, activation or triggered
    /// ability with a qualifying initial target.
    CommitsCrime(Who),
    /// CR 602.2b. The equipment is still attached when the
    /// nonmana activation is complete, whoever activated it.
    ActivateEquipped,
    /// D-605. Nonmana activation of a permanent of any listed type.
    ActivatePermanent {
        by: Who,
        of: Vec<CardType>,
    },
    /// CR 305.4. Count a group of lands put onto the
    /// battlefield, excluding each land played in that event.
    UnplayedLandGroup(ObjFilter),
    /// CR 400.7d, 603.2c. One or more qualifying permanents enter
    /// together and no mana was spent to cast any of them.
    NoManaEntryGroup(ObjFilter),
    /// CR 603.2c, 603.6c. First event each turn in which at
    /// least one land card enters your graveyard from anywhere.
    FirstGraveyardLand,
    /// CR 603.4. Each of your main phases, if you have
    /// not yet added mana with this ability this turn.
    MainBeforeMana,
    /// CR 113.6m, 700.13. You committed a crime while
    /// this card was in your graveyard.
    CrimeWhileInGraveyard,
    /// CR 113.6m, 603.10a. Watch a death from a graveyard,
    /// using the state before the permanent left.
    DiesWhileInGraveyard(ObjFilter),
    /// CR 603.8. This permanent has no counters of this
    /// kind. Independent of how the state came about.
    NoCounters(CounterKind),
    /// CR 603.8. This permanent has at least this many counters
    /// of the specified kind, regardless of how they got there.
    CounterThreshold {
        kind: CounterKind,
        at_least: u32,
    },
    /// CR 603.2c. At least one opponent lost exactly this
    /// much life in the same event. One trigger for the group.
    OpponentsLoseExactly(u32),
    /// CR 603.2c. One trigger for the group at any positive loss.
    OpponentsLoseLife,
    /// CR 508.3. Count your declared attackers separately
    /// for each player they attack. Exclude planeswalkers.
    AttackEachPlayer {
        with: Selector,
        at_least: u32,
    },
    /// CR 701.54d. Even when no creature could be chosen.
    RingTempted,
    /// CR 701.54a. A creature was actually chosen this time.
    ChoosesRingBearer {
        other: bool,
    },
    /// CR 702.94a. This card was revealed for miracle as it was drawn.
    Miracle,
    /// CR 122.6, 603.2c. One trigger per recipient across
    /// counter kinds. None includes all permanents and players.
    YouPutCounters {
        on: Option<ObjFilter>,
    },
    /// CR 702.179d. A player designation, with no source.
    OpponentsLostLifeForSpeed,
    /// D-842. An opponent draws during their own turn while
    /// controlling at least one matching permanent.
    ActiveOpponentDraws(Selector),
    /// D-842. Test control at the life gain, before the trigger resolves.
    ActiveOpponentGainsLife(Selector),
    /// CR 508.3. Each opponent attacked directly by a player
    /// matching this restriction generates one separate event.
    OpponentAttacked(Who),
    /// CR 508.3. One group for each opposing player or planeswalker
    /// attacked, regardless of the attacking player's identity.
    OpponentOrWalkerAttacked,
    /// CR 603.2, 607.2d. One match even when several of the
    /// opposing spell's characteristics equal the chosen number.
    OpponentCastChosenNumber {
        include_stats: bool,
    },
    /// CR 701.37a–c. This permanent became monstrous.
    BecomesMonstrous,
    /// CR 603.10c, 701.3d. The subject is the former host.
    BecomesUnattached,
    /// CR 615.6–7. Once for the damage actually prevented
    /// to this ability's controller in one simultaneous batch.
    DamagePreventedToYou,
    /// CR 709.5h. Only the half carrying this printed ability.
    UnlockThisDoor,
    /// CR 709.5i. You fully unlock a Room.
    FullyUnlockRoom,
    /// CR 120.9, 603.2c. For each source and each recipient.
    SourceDamage {
        by: Who,
        /// CR 113.7. Exclude this ability's source.
        #[serde(default, skip_serializing_if = "core::ops::Not::not")]
        other: bool,
        /// A player filter, or None for any player or permanent.
        to: Option<Who>,
        combat: Option<bool>,
        amount: Option<(Cmp, u32)>,
    },
    /// D-1078. One occurrence per matching object or player.
    /// The subject is the opponent's spell or ability on the stack.
    OpponentTargets {
        what: ObjFilter,
        also_you: bool,
    },
    /// CR 601.2c, 603.2c. The subject is the permanent, not
    /// the spell or ability. Keep one trigger per new target.
    PermanentTargeted {
        what: ObjFilter,
        by: Who,
        source: TargetingSource,
    },
    /// D-669. The first end step of a specific remembered player.
    ExiledCardOwnerEndStep,
    /// CR 310.12b. The last defense counter was actually removed.
    SiegeDefeated,
    /// CR 603.4. Next end step, if any of the remembered cards
    /// remain in exile. Test the same objects again on resolution.
    EndStepIfStillExiled,
    /// CR 603.2c, 701.17. Only actual mills can match.
    Milled {
        who: Who,
        cards: MillFilter,
        group: MillGroup,
    },
    /// CR 603.2b. Check who is enchanted when the step begins.
    EnchantedPlayerStep {
        step: TriggerStep,
        opponent: bool,
    },
    /// CR 601.2i. The caster is bound when the spell becomes cast.
    EnchantedPlayerCasts {
        noncreature: bool,
    },
    /// CR 400.7d, 603.2c. The entrants that came directly
    /// from a graveyard or were cast from one.
    GraveyardEntryGroup(ObjFilter),
    /// CR 107.3a. Check the actual mana cost, even for X = 0.
    CastPermanentWithX,
    /// An instant or sorcery with {X}, or a nonmana activation with {X} in its cost.
    CastOrActivateWithX,
    /// CR 508.1f, 603.2e. The status change was not the
    /// declaration tap. An attacking creature can still qualify.
    TappedOutsideDeclaration(ObjFilter),
    /// CR 603.8. A state trigger for controlling at least
    /// this many matching permanents, including tokens.
    ControlThreshold {
        what: Selector,
        at_least: u32,
    },
    /// CR 603.2c, 701.26a. One occurrence for the whole set.
    TappedGroup(Selector),
    /// CR 603.2c, 603.10a. A single trigger for one or more Foods.
    SacrificedFoodGroup,
    /// CR 701.61a. Either payment completes a forage action.
    Foraged,
    /// CR 700.14. Mana spent on spells crossed this threshold.
    Expend(u32),
    /// CR 701.22d. The controller finished scrying. Bind the number seen.
    Scry,
    /// CR 701.25d. The controller finished surveilling.
    Surveil,
    /// CR 113.6m, 603.2b. Return this card from its graveyard.
    StepWhileInGraveyard {
        step: TriggerStep,
        whose: Who,
    },
    /// CR 603.2. The source entered during the declare attackers step.
    EntersDuringDeclareAttackers,
    /// CR 113.6m, 509.3g, 603.4. A printed ability of this
    /// exiled card. Recheck its identity on resolution.
    UnblockedWhileInExile(ObjFilter),
    /// D-1380. Check this permanent's combat role only at the
    /// moment its controller completes casting a spell.
    CastWhileAttacking,
    /// CR 702.157, 607. This permanent entered with squad paid.
    EntersSquad,
    /// CR 702.49. Both ninjutsu and commander ninjutsu.
    ActivateNinjutsu,
    /// CR 509.3g. The attacker is attacking a player directly.
    UnblockedAgainstPlayer(ObjFilter),
    /// CR 727.2. Source-less triggers controlled by the holder at the event.
    InitiativeTaken,
    InitiativeUpkeep,
    InitiativeCombatDamage,
    /// CR 309.4c. Its source is the dungeon in the command zone.
    EnterRoom(UndercityRoom),
    /// CR 702.143c. You performed the foretell special action.
    Foretell,
    /// CR 702.153a. This spell was cast with its casualty cost paid.
    CastThisCasualty,
    /// CR 603.10. Look back at the combat role and goad designation.
    GoadedCombatantDies,
    /// CR 106.6a. A unit carries a delayed trigger when spent
    /// on a spell or activation, including a mana activation.
    ManaSpentOnSpellOrAbility,
    /// CR 702.140d. A mutating creature spell merged with this permanent.
    Mutates,
    /// D-1328. The controller of the resolving instruction is the event player.
    OpponentDestroysNoncreature,
    /// CR 603.10d. This permanent stays on the battlefield and
    /// changes controllers. The previous controller controls the trigger.
    ControlChangedFromYou,
    /// CR 603.2c. One or more of your creatures became targets
    /// of an activated ability in one event.
    CreaturesTargetedByActivation,
    /// CR 702.174b. The permanent gives its promised gift on resolution.
    EntersGift(Gift),
    /// CR 702.174k. A separate entry trigger requires the promise.
    EntersIfGiftPromised,
    /// CR 603.2c. One trigger for each opposing source and each
    /// recipient among you and permanents you control.
    OpponentSourceDamage,
    /// CR 701.27f. Evaluate the object just after transformation.
    Transformed(ObjFilter),
    /// CR 603.2c, 701.14. One or more of your creatures fight.
    YourCreaturesFight,
    /// CR 509.3, 603.2c. One or more of your creatures become blocked.
    YourCreaturesBecomeBlocked,
    /// CR 506.1, 601.2i. Your cast in any combat phase.
    CastDuringCombat,
    /// CR 603.7a–b. Choose the opponent while creating the
    /// delayed ability, then watch only that player's end step.
    ChosenOpponentEndStep,
    /// CR 607.2d. A permanent chosen by the linked ability of this object leaves.
    ChosenCreatureLeaves,
    /// CR 603.10f. Look back at the choice on this permanent.
    ChosenOpponentLoses,
    /// CR 113.6b, 603.4. The gained trigger rechecks this exile object.
    EntersWhileInExile(ObjFilter),
    /// CR 702.122e. A crew ability of this permanent resolves.
    BecomesCrewed,
    /// CR 603.4. Recheck suspension at resolution.
    WhileSuspended(SuspendedEvent),
    /// CR 608.2p, 715.2e. The final chapter ability of a Saga you control resolves.
    FinalChapterResolves,
    /// CR 603.2e. The first tap of each permanent this turn.
    FirstTapThisTurn(ObjFilter),
    /// D-1773. Valiant counts only your spells and abilities.
    FirstTargetThisTurn {
        valiant: bool,
    },
    /// CR 113.6m, 601.2i. A cast by the owner of this graveyard card.
    CastWhileInGraveyard(GraveyardCast),
    /// CR 113.6m, 603.4. One trigger per card. The intervening
    /// condition requires the same graveyard object at resolution.
    MilledWhileInGraveyard {
        who: Who,
        cards: MillFilter,
    },
    /// CR 702.56a. Only if the linked cost was paid at least once.
    CastThisReplicate,
    /// CR 113.6m, 508.3a. One occurrence for each declared attacker.
    AttacksWhileInGraveyard(ObjFilter),
    /// CR 508.3c. One occurrence for the entire qualifying declaration.
    PlayerAttacksWhileInGraveyard(Box<Selector>),
    /// CR 603.2c, 603.2e. Each distinct creature or creature spell
    /// you control targeted by an opponent's spell or ability.
    OpponentTargetsCreatureOrSpell,
    /// CR 603.10f. See the battlefield before the losses.
    PlayerLoses(LosingPlayer),
    /// CR 603.11. One play through this source's linked permission.
    PlayedLinkedCard,
    /// CR 508.3. One declaration grouped across all players
    /// attacked by creatures of this type you control.
    PlayersAttackedBy(CreatureType),
    /// CR 509.3b,d. The matching creature blocks or becomes blocked
    /// by this creature. It is the subject of both events.
    BlocksOrBecomesBlockedByThis(ObjFilter),
    /// CR 603.8. No matching permanent under this source's
    /// current controller. Once triggered, do not test again.
    ControlsNone(Selector),
    /// CR 113.6k, 603.10. This discarded card's own ability,
    /// carrying the opposing spell or ability's controller.
    DiscardedByOpponent,
    /// CR 119.4. A life payment, carrying its price before loss replacement.
    PaysLife(Who),
    /// CR 603.6a. An entrant from no previous zone qualifies.
    EntersExceptFrom {
        excluded: Vec<AffectZone>,
        what: ObjFilter,
    },
    /// CR 603.2c. For each time counter removed while this card
    /// is in exile, or once for the last one only.
    TimeRemovedInExile {
        last: bool,
    },
    /// CR 603.2c. One occurrence per opposing source hitting you,
    /// carrying the opponent who controlled it at that instant.
    OpponentDealsDamageToYou,
    /// CR 113.6m, 508.3c. One trigger for a declaration of at
    /// least this many attackers by the graveyard card's owner.
    AttackCountWhileInGraveyard(u32),
    /// CR 605.1–4. This source's activated or triggered mana
    /// ability finished. The amount is its actual production.
    ManaAbilityResolves,
    /// CR 606.2. Activation of a loyalty ability by this player.
    /// CR 309.7. The ability controller completes any dungeon.
    DungeonCompleted,
    ActivateLoyalty,
    /// CR 702.100b. This permanent evolved.
    Evolves,
    /// CR 603.7b. A player fixed when the delayed ability was created casts a spell.
    WatchedPlayerCasts,
    /// CR 702.122e. The first crew resolution of this permanent
    /// this turn used exactly this many creatures.
    FirstCrewedBy(u32),
    /// CR 121.2, 303.4. Each draw by the player this Aura
    /// enchanted at the time of the event.
    EnchantedPlayerDraws,
    /// CR 607.2d. The player chosen as this entered casts a spell.
    ChosenPlayerCasts,
    /// CR 732.1a. Either direction, after the first designation.
    DayNightSwitch,
    /// CR 113.6m, 732.1a. This card's own graveyard ability.
    DayNightSwitchWhileInGraveyard,
    /// CR 603.2c. Each counter of this kind actually removed
    /// from the permanent is one occurrence.
    CounterRemovedFromThis(CounterKind),
    /// CR 603.12a. One trigger for one or more payments. The
    /// remembered payment count caps its modal choice.
    PaidModes,
    /// CR 601.2i, 603.7e. Only the controller casting the exact
    /// card tracked by this delayed ability.
    CastRememberedCard,
    /// CR 702.112b. The permanent gained the designation.
    BecomesRenowned(ObjFilter),
    /// CR 113.6m, 701.54d. This card's owner was tempted while
    /// the card was in their graveyard, even without a bearer.
    RingTemptedWhileInGraveyard,
    /// CR 608.2c, 701.26a. The trigger controller performed the tap.
    YouTapOpponentCreature {
        one_or_more: bool,
    },
    /// CR 701.65b–67c, 702.189b. Each successful bending action.
    YouBend,
    /// CR 603.2d, 715.2e. A final chapter of a Saga you control
    /// has triggered, even if it never resolves.
    FinalChapterTriggered,
    /// CR 113.6m, 603.2c. A card in a graveyard watches combat damage
    /// to players by matching sources its owner controls.
    CombatDamageWhileInGraveyard {
        by: Box<Selector>,
        per: DamagePer,
    },
    /// CR 603.2. Test the phase at the event, including on one
    /// branch of a trigger with several alternatives.
    DuringPhase {
        phase: PhaseWindow,
        event: Box<Trigger>,
    },
    /// CR 607.1. Only the reveal from this permanent's own rule.
    RevealsFirstDraw(RevealedDraw),
    /// CR 601.2i. Ignore the first matching spell cast by each
    /// player this turn. A spell copied onto the stack is not cast.
    CastAfterFirst {
        by: Who,
        kind: Option<CardType>,
    },
    /// CR 701.30d. You win a clash, including one begun by another player.
    WinsClash,
    /// CR 603.2c, 603.2e. Each distinct player or permanent newly
    /// targeted by an activated or triggered ability you control.
    YourAbilityTargetsPlayerOrPermanent,
    /// CR 502.3–4. This object untapped in its controller's untap step.
    UntapsDuringYourUntap,
    /// CR 113.6m, 708.8. This card in a graveyard watches a
    /// permanent its owner controls turn face up.
    TurnedFaceUpWhileInGraveyard,
    /// CR 603.7b. The next spell or activation with the {X}
    /// mana symbol, whichever comes first.
    NextCastOrActivateWithX,
    /// CR 113.6m, 121.2. The card returns itself from its
    /// owner's graveyard on this player's nth actual draw.
    DrawWhileInGraveyard {
        who: Who,
        nth: u32,
    },
    /// CR 601.2i, 702.33f. A linked kicker on the cast spell.
    CastThisKicker(KickerPayment),
    /// CR 400.7d, 702.33f. A linked kicker on the entering spell.
    EntersKicker(KickerPayment),
    /// CR 115.9a. Event amount is the number of target
    /// occurrences on the spell, including repeated choices.
    CastWithTargets(Who),
    /// CR 110.1, 602.2b. A nonmana activation from any permanent,
    /// including a typeless one. An empty ActivatePermanent type
    /// list still matches no types.
    ActivateAnyPermanent(Who),
    /// CR 707.10. This player puts a copy of a spell on the stack.
    SpellCopied(Who),
    /// D-2496. CR 113.6m, 701.34a. The owner proliferates.
    ProliferatesWhileInGraveyard,
    /// CR 509.3a,d, 603.2c. One occurrence per group of
    /// pairs. Save the identities of the opposing combatants.
    EquippedBlocksOrBlockedByGroup,
    /// D-2806. CR 603.2c. Once per source you control of
    /// this color, across every recipient of simultaneous damage.
    ControlledSourceDamage(Color),
    /// D-2807. One or more cards entering a graveyard from anywhere
    /// while this permanent has the required number of counters.
    GraveyardGroupWhileCounters {
        what: ObjFilter,
        kind: CounterKind,
        at_least: core::num::NonZeroU32,
    },
    /// CR 400.3, 603.7c. The single permanent remembered by this
    /// delayed trigger moves from the battlefield to your graveyard.
    RememberedToYourGraveyard,
    /// CR 603.10d. Look back to each permanent your opponent
    /// gained control of from you, including the source itself.
    OpponentGainsControlFromYou,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum RevealedDraw {
    Creature,
    BasicLand,
    Land,
    Nonland,
}

/// CR 732.1. What the instruction does, independent of the current time.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum DayNightChange {
    Day,
    Night,
    /// If it is night, make it day. Otherwise make it night.
    Switch,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum LosingPlayer {
    Any,
    Opponent,
    Enchanted,
    /// CR 608.2i. Attacked directly this turn by a creature
    /// you controlled with the given subtype at declaration.
    AttackedBy(CreatureType),
}

/// Cast events that a card in its owner's graveyard can watch.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum GraveyardCast {
    Cascade,
    Multicolored,
    Creature,
    Noncreature,
    Historic,
    SecondCreature,
    YourCommander,
    OutsideYourHand,
    Planeswalker,
    ColorlessManaValueAtLeast(u32),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum MillGroup {
    Card,
    Player,
    /// A single event even when more than one player mills.
    Batch,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum MillFilter {
    Any,
    Nonland,
    Creature,
}

/// CR 115.1. The stack object which just acquired a target.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum TargetingSource {
    SpellOrAbility,
    Spell,
    InstantOrSorcery,
}

/// CR 106.12a, 608.2h. Which kind of permanent produced mana,
/// including one sacrificed for the ability's own cost.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ManaProducer {
    Land,
    NonbasicLand,
    LandType(BasicLandType),
    Artifact,
}

/// CR 106.3. Source characteristics observed per mana unit on
/// entering spells. Preserve the earlier Artifact and Creature tags.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum PaidSource {
    Artifact,
    Treasure,
    Creature,
}

/// Which occurrences of a placement event the ability watches for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum CounterTrigger {
    /// Once per individual counter.
    Each,
    /// Once per permanent receiving any positive number.
    OneOrMore,
    /// First time this permanent received the specified kind this
    /// turn, or any kind when no kind is specified (D-994).
    First,
    /// The nth counter of this kind on that permanent, including passing n in a batch.
    Reaches(u32),
    /// One or more counters on one or more matching permanents.
    Group,
}

impl Trigger {
    /// CR 305.1, 601.2i. Each land play or actual spell cast.
    pub fn plays_land_or_casts_spell() -> Self {
        Self::Any(alloc::vec![
            Self::PlaysLand {
                by: Who::Any,
                land: Selector {
                    types: alloc::vec![CardType::Land],
                    ..Default::default()
                },
                from: None,
            },
            Self::Cast {
                by: Who::Any,
                types: Vec::new(),
                spells: Vec::new(),
                copies: false,
                nth: None,
            },
        ])
    }

    /// CR 400.7d, 603.4. The event determines the zone, owner and
    /// caster. Check the creature type only on other entrants.
    pub fn your_graveyard_entry(from_spell: bool) -> Self {
        let origin = if from_spell {
            let mut s = Selector::spells_cast_by_you(Vec::new());
            s.cast.as_mut().unwrap().from = Some(AffectZone::Graveyard);
            s
        } else {
            Selector {
                owner: Who::You,
                entered: Some(Entered::ThisTurnFrom(AffectZone::Graveyard)),
                ..Default::default()
            }
        };
        Self::self_or_creature_entry(origin, Who::You)
    }

    /// D-1633. A permanent entering directly from your graveyard,
    /// regardless of who controls it after it enters.
    pub fn direct_from_your_graveyard() -> Self {
        Self::self_or_creature_entry(
            Selector {
                owner: Who::You,
                entered: Some(Entered::ThisTurnFrom(AffectZone::Graveyard)),
                ..Default::default()
            },
            Who::Any,
        )
    }

    fn self_or_creature_entry(origin: Selector, controller: Who) -> Self {
        Self::Enters(ObjFilter::ThisMatchingOr {
            this: Box::new(origin.clone()),
            other: Box::new(Selector {
                types: alloc::vec![CardType::Creature],
                controller,
                ..origin
            }),
        })
    }

    /// D-1249. Exactly the paired self-or-other events.
    pub fn watches_your_graveyard_entries(&self) -> bool {
        matches!(self, Self::Any(v)
            if matches!(v.as_slice(),[
                Self::Enters(ObjFilter::ThisMatchingOr { .. }),
                Self::Enters(ObjFilter::ThisMatchingOr { .. }),
            ]) && v == &[Self::your_graveyard_entry(false),Self::your_graveyard_entry(true)])
    }

    /// CR 603.2c, 603.6. One event for the cards that arrived in
    /// this player's graveyard from their library by any means.
    pub fn your_library_arrival_group(&self) -> bool {
        matches!(self, Self::ChangesZone {
            from, to, what: ObjFilter::Matching(cards), one_or_more: true
        } if from == &[AffectZone::Library] && to == &[AffectZone::Graveyard]
            && cards == &Selector { owner: Who::You, token: Some(false), ..Default::default() })
    }

    /// D-602. CR 603.2c and 603.10a. One set of dying creatures,
    /// each as it last existed on the battlefield.
    pub fn grouped_creature_deaths(&self) -> bool {
        matches!(self, Self::ChangesZone {
            from,to,what:ObjFilter::Matching(s),one_or_more:true
        } if from==&[AffectZone::Battlefield] && to==&[AffectZone::Graveyard] && s.types==[CardType::Creature])
    }

    /// D-1784. Both events belong to a single printed graveyard ability.
    pub fn graveyard_entry_or_attack(&self) -> bool {
        matches!(self,Self::Any(events) if matches!(events.as_slice(),
            [Self::EntersWhileInGraveyard(ObjFilter::Matching(a)),
             Self::AttacksWhileInGraveyard(ObjFilter::Matching(b))]
            if a==b && a.chosen.is_none()))
    }

    /// CR 510.2, 603.2c. Use the same event matcher and damage
    /// grouping whether a combat trigger is on or off the battlefield.
    pub fn combat_damage_to_player(by: &Selector, per: DamagePer) -> Self {
        Self::Damage {
            by: Some(ObjFilter::Matching(by.clone())),
            to: DamageTo::Player(Who::Any),
            combat: Some(true),
            per,
        }
    }

    /// CR 113.6m. An ability returning its own card from a
    /// graveyard functions there.
    pub fn returns_from_graveyard(&self) -> bool {
        matches!(
            self,
            Self::EntersWhileInGraveyard(_)
                | Self::AttacksWhileInGraveyard(_)
                | Self::PlayerAttacksWhileInGraveyard(_)
                | Self::AttackCountWhileInGraveyard(_)
                | Self::StepWhileInGraveyard { .. }
                | Self::CombatDamageWhileInGraveyard { .. }
                | Self::CastWhileInGraveyard(_)
                | Self::MilledWhileInGraveyard { .. }
                | Self::CrimeWhileInGraveyard
                | Self::DrawWhileInGraveyard { .. }
                | Self::RingTemptedWhileInGraveyard
                | Self::ProliferatesWhileInGraveyard
                | Self::DayNightSwitchWhileInGraveyard
                | Self::TurnedFaceUpWhileInGraveyard
                | Self::DiesWhileInGraveyard(_)
        ) || self.graveyard_entry_or_attack()
    }

    /// D-588, D-1755. CR 603.6c, 603.10. This ability is on the new
    /// graveyard object. Zone matching tests any required origin.
    pub fn own_graveyard_entry(&self) -> bool {
        matches!(self, Self::ChangesZone {
            from, to, what: ObjFilter::This, one_or_more: false
        } if (from.is_empty() || from == &[AffectZone::Library]) && to == &[AffectZone::Graveyard])
    }

    /// CR 603.6c. One actual card arriving from anywhere,
    /// observed in its destination even for a battlefield departure.
    pub fn graveyard_card_from_anywhere(&self) -> bool {
        matches!(self,Self::ChangesZone{
            from,to,what:ObjFilter::Matching(s),one_or_more:false
        } if from.is_empty() && to==&[AffectZone::Graveyard] && s.token==Some(false))
    }

    /// CR 603.6. A single permanent card entering your graveyard
    /// from a zone other than the battlefield. Its owner controls
    /// it there (CR 108.4a).
    pub fn your_graveyard_permanent(&self) -> bool {
        matches!(self, Self::ChangesZone {
            from, to, what: ObjFilter::Matching(s), one_or_more: false
        } if !from.is_empty() && !from.contains(&AffectZone::Battlefield)
            && !from.contains(&AffectZone::Graveyard) && to == &[AffectZone::Graveyard]
            && s.controller==Who::You && s.token==Some(false)
            && s.not_types.contains(&CardType::Instant) && s.not_types.contains(&CardType::Sorcery))
    }

    /// CR 603.6c. The single new card of a departure with either
    /// public destination, even when several permanents leave at once.
    pub fn died_or_exiled(&self) -> bool {
        matches!(self, Self::ChangesZone {from, to, one_or_more: false, ..}
            if from == &[AffectZone::Battlefield] && to.len() == 2
                && to.contains(&AffectZone::Graveyard) && to.contains(&AffectZone::Exile))
    }

    /// D-299. A single-use delayed ability can watch one remembered
    /// permanent leave for a graveyard or exile (CR 603.7c, 701.66a).
    pub fn watches_departure(&self) -> bool {
        matches!(self, Self::ChangesZone {
            from, to, what: ObjFilter::Remembered, one_or_more: false
        } if from == &[AffectZone::Battlefield] && !to.is_empty()
            && to.iter().all(|zone| matches!(zone, AffectZone::Graveyard | AffectZone::Exile)))
    }

    /// CR 603.6a, 603.10a. “Enters from a graveyard” sees the new permanent.
    /// “Leaves a graveyard” or “leaves the battlefield” sees the old object.
    pub fn looks_back(from: &[AffectZone], to: &[AffectZone]) -> bool {
        from == [AffectZone::Battlefield]
            || (from == [AffectZone::Graveyard] && to != [AffectZone::Battlefield])
            // Both possible origins observe a departure, even
            // when the observing permanent itself is exiled.
            || (to == [AffectZone::Exile]
                && from.len() == 2
                && from.contains(&AffectZone::Battlefield)
                && from.contains(&AffectZone::Graveyard))
    }
}

/// CR 109.2. A subtype alone can include a noncreature permanent.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum GroupDealer {
    Any,
    YourCreatures(Option<CreatureType>),
    YourPermanents(CreatureType),
    /// CR 603.2c. One group for each opposing controller.
    OpponentsCreatures,
    /// CR 603.2c. One group across all controllers.
    CreaturesOfType(CreatureType),
}

/// What a damage trigger's damage was dealt to.
// Built once when the catalog loads, then only read.
#[allow(clippy::large_enum_variant)]
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum DamageTo {
    /// D-487. The player chosen when creating a delayed trigger.
    RememberedPlayer,
    /// D-857. The player fixed by a lasting effect or any
    /// permanent they control at the time damage would be dealt.
    RememberedPlayerOrPermanents,
    /// A player or a permanent.
    Anything,
    Player(Who),
    Permanent(ObjFilter),
    /// "An opponent or a permanent an opponent controls": a player or a permanent (D-073).
    Either {
        player: Who,
        permanent: ObjFilter,
    },
    /// D-771. Compare land counts only at the damage event.
    PlayerWithMoreLands,
    /// CR 603.2. Match the player attached at the damage event.
    EnchantedPlayer,
    /// D-1396. Either of the two players chosen as this entered.
    OneOfChosenPlayers,
    /// CR 607.2d. One entry choice and the permanents that player
    /// controls as damage would be dealt.
    ChosenPlayerOrPermanents,
    /// CR 601.2a, 707.10. A copy put onto the stack has no caster.
    GrantingCaster,
}

/// How damage dealt at the same time counts for a damage trigger (CR 510.2: combat damage
/// is dealt simultaneously; CR 120.9: "that much" is only the damage of the sources asked
/// for).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum DamagePer {
    /// Once for each source and each recipient: "whenever this creature deals damage to a
    /// player".
    Each,
    /// Once for each recipient, whatever number of sources: "whenever this creature is
    /// dealt damage", "whenever one or more creatures you control deal combat damage to a
    /// player".
    Recipient,
    /// Once for each source, whatever number of recipients: "whenever this creature deals
    /// damage".
    Source,
    /// CR 510.2. One or more creatures an opponent controls deal
    /// combat damage to you. Remember the opponent for that group.
    SourceController,
    /// CR 120.9, 510.2. Once per recipient. Remember all
    /// contributing sources, individually, for this occurrence.
    RecipientWithSources,
    /// D-1634. CR 120.10. Check excess for each recipient.
    /// A single grouped trigger does not identify a recipient.
    Excess { together: bool },
}

impl Trigger {
    /// CR 701.18b. One printed play trigger requires the same
    /// count for spells and land plays, optionally alongside entry.
    pub fn played_card_type_count(&self) -> Option<(bool, u8)> {
        let Self::Any(events) = self else { return None };
        let (entry, plays) = match events.as_slice() {
            [Self::Enters(ObjFilter::This), rest @ ..] => (true, rest),
            other => (false, other),
        };
        let [
            Self::Cast {
                by: Who::You,
                types,
                spells,
                copies: false,
                nth: None,
            },
            Self::PlaysLand {
                by: Who::You,
                land,
                from: None,
            },
        ] = plays
        else {
            return None;
        };
        let n = land.min_card_types?;
        ((2..=8).contains(&n)
            && types.is_empty()
            && spells == &[Selector::played_spell_card(n)]
            && *land
                == Selector {
                    types: alloc::vec![CardType::Land],
                    min_card_types: Some(n),
                    ..Selector::default()
                })
        .then_some((entry, n))
    }

    /// CR 603.2c. One ability watches two alternatives. A one-shot
    /// registration must be shared by both event detectors.
    pub fn watches_spell_or_loyalty(&self) -> bool {
        matches!(self, Self::Any(events) if matches!(events.as_slice(), [
            Self::Cast { by:Who::You, types, spells, copies:false, nth:None },
            Self::ActivateLoyalty
        ] if types == &[CardType::Instant, CardType::Sorcery] && spells.is_empty()))
    }

    /// CR 603.10a,d. A single printed ability also watches its
    /// own departure, even when nobody else gains control.
    pub fn watches_control_loss(&self) -> bool {
        matches!(self, Trigger::Any(events) if matches!(events.as_slice(),
            [Trigger::Leaves(ObjFilter::This), Trigger::ControlChangedFromYou]))
    }

    /// D-1087, D-2034. The attackers identified by the declaration
    /// filter or the creatures declared against a single destination.
    pub fn identifies_declared_group(&self) -> bool {
        match self {
            Self::PlayerAttacks { .. }
            | Self::OpponentAttacked(_)
            | Self::OpponentOrWalkerAttacked
            | Self::AttackEachPlayer { .. } => true,
            Self::PlayerAttacksWhen { check, .. } => matches!(
                check.as_ref(),
                AttackCheck::Against(Attacked::Player(Who::You))
            ),
            _ => false,
        }
    }

    /// CR 106.6, 903.3. The mana paid specifically for a commander
    /// spell owned by the spender, regardless of the cast zone.
    pub fn spent_on_your_commander(&self) -> bool {
        matches!(self,Self::ManaSpent { spells, shares_type_with_commander:false }
            if spells == &[Selector { commander:Some(true), owner:Who::You, ..Selector::default() }])
    }

    /// The single trigger events this ability watches for.
    pub fn events(&self) -> Vec<&Trigger> {
        self.events_during(|_| true)
    }

    /// The events whose turn restrictions match. A restriction can
    /// belong to just one alternative (CR 603.2c).
    pub fn events_during(&self, matches: impl Fn(bool) -> bool + Copy) -> Vec<&Trigger> {
        self.events_at(|window| match window {
            Timing::DuringTurn { yours } => matches(yours),
            _ => true,
        })
    }

    /// CR 603.2c. Apply turn and phase restrictions at event time.
    /// Structural queries use events() to examine all alternatives.
    pub fn events_at(&self, matches: impl Fn(Timing) -> bool + Copy) -> Vec<&Trigger> {
        let (timing, inner) = match self {
            Trigger::Any(v) => return v.iter().flat_map(|e| e.events_at(matches)).collect(),
            Trigger::UntilActionTaken(event) => return event.events_at(matches),
            Trigger::DuringTurn { yours, event } => (Timing::DuringTurn { yours: *yours }, event),
            Trigger::DuringPhase { phase, event } => (
                Timing::DuringPhase {
                    phase: *phase,
                    yours: None,
                },
                event,
            ),
            other => return alloc::vec![other],
        };
        if matches(timing) {
            inner.events_at(matches)
        } else {
            Vec::new()
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum TriggerStep {
    Upkeep,
    DrawStep,
    EndStep,
    /// "At the beginning of combat" (the beginning of combat step, CR 507).
    BeginCombat,
    /// "At end of combat" (as the end of combat step begins, CR 511.2).
    EndCombat,
    /// "At the beginning of [the] precombat main phase" (CR 505.1).
    PrecombatMain,
    /// "At the beginning of [the] postcombat main phase".
    PostcombatMain,
    /// CR 505.1a–b. Every main phase, including extra ones.
    EachMain,
    /// CR 505.1a–b. Only the first postcombat main phase.
    SecondMain,
    /// CR 514.3a. The trigger waits until cleanup actions have finished.
    Cleanup,
    /// CR 511.2. End of the first combat phase this turn.
    EndFirstCombat,
}

/// An intervening "if" clause (CR 603.4), evaluated for the ability's controller.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Condition {
    LifeAtMost(i32),
    LifeAtLeast(i32),
    /// "if you control N or more [selector]" (the selector is relative to the ability's
    /// controller and source).
    Control {
        what: Selector,
        at_least: u32,
    },
    /// "if you have N or more [cards] in your graveyard" (card types and subtypes only).
    CardsInGraveyard {
        cards: Selector,
        at_least: u32,
    },
    /// "during your turn" / "during turns other than yours".
    YourTurn,
    NotYourTurn,
    /// "as long as there are N or fewer [selector]" on the battlefield ("you control no
    /// untapped lands" is `at_most: 0`).
    ControlAtMost {
        what: Selector,
        at_most: u32,
    },
    /// "as long as you have N or fewer cards in hand" (hellbent is `0`).
    HandAtMost(u32),
    /// "if [something counted] is N or more / N or less / exactly N / not N": "if you
    /// control exactly one creature", "if there are four or more card types among …".
    /// The amount must stand alone (`Amount::stands_alone`); in a static ability it must
    /// be countable inside the layer walk (`Amount::countable_in_layers`).
    Compare {
        amount: Amount,
        cmp: Cmp,
        n: u32,
    },
    /// "If you control a commander" (CR 903.3d: a permanent that is a commander);
    /// `own`: one you own as well ("if you control your commander"). Not inside the layer
    /// walk (card-db refuses it in a static ability's condition).
    ControlCommander {
        own: bool,
    },
    /// "If its [evoke] cost was paid": the permanent the ability is on was the spell cast
    /// with that alternative cost (CR 702.74a). Only `Evoke` so far.
    CastFor(AltKindName),
    /// "If it's a creature card", "if that creature has flying", "if that land was nonbasic"
    /// (D-119): one object, `what`, matches any of `matches` (or, `negated`, none of them).
    /// Judged as the instruction is reached (CR 608.2c) on the object as it is if it is
    /// still where it was expected, else as it last existed (CR 608.2h). An object about
    /// which nothing is known (an illegal target, CR 608.2b) decides nothing: neither the
    /// instruction nor its "otherwise" happens. The selectors ask only what last known
    /// information keeps (`Selector::asks_only_characteristics`), except for checking
    /// equipment or tapped status on a live target as the first instruction
    /// or attacking status immediately after a stat change (D-2822).
    /// Only in `Effect::If` and
    /// `Effect::IfElse` (card-db refuses it anywhere else).
    Is {
        what: ObjRef,
        matches: Vec<Selector>,
        #[serde(default, skip_serializing_if = "core::ops::Not::not")]
        negated: bool,
    },
    /// CR 102.3, 603.4: at least one opponent currently has more life.
    OpponentHasMoreLife,
    /// One opponent controls strictly more of this kind than you do.
    /// Compare players separately, not the total for all opponents.
    OpponentControlsMore(Selector),
    /// A property of this source permanent. An activation may check
    /// an alternative permanent you control. An intervening if checks
    /// the source again on resolution (CR 603.4, 608.2h).
    SourceMatches {
        what: Selector,
        or_control: Option<Box<Selector>>,
    },
    /// D-142. Compare the controller's current life to their starting
    /// life or to an opponent's total. Use signed life for comparison.
    PlayerComparison(PlayerComparison),
    /// A comparison on the chain's one target, as this instruction
    /// resolves (CR 608.2b, 608.2h).
    TargetAtMost {
        what: Measure,
        count: Amount,
    },
    /// CR 800.4j. Requires an opponent who is still active.
    OpponentsTurn,
    /// D-175: a condition on this resolving spell's casting event.
    /// Addendum asks for a cast during your main phase too.
    SpellWasCast {
        test: CastTest,
        main_phase: bool,
    },
    /// CR 607.2f. The linked as-enters ability selected this word.
    ChosenWord(ChoiceWord),
    /// CR 701.42. Test current characteristics before exiling either card.
    MeldPartner {
        kind: CardType,
        name: String,
        /// CR 603.4. An upkeep trigger can also require land
        /// cards in the ability controller's graveyard.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        graveyard_lands: Option<u32>,
    },
    /// CR 717.2a. The activated ability requires the preceding level.
    /// The static ability grants text at this level and above.
    ClassLevel {
        level: u8,
        at_least: bool,
    },
    /// D-213. Count the permanents this event's player controls
    /// or, for None, the number of cards in their hand.
    TriggeringPlayerCount {
        permanents: Option<Selector>,
        cmp: Cmp,
        n: u32,
    },
    /// D-243. The entire previous turn, including nonactive players.
    NoSpellsLastTurn,
    /// D-243. At least two casts by one player on the previous turn.
    PlayerCastTwoLastTurn,
    /// CR 603.4, 723.3a. The source has no prepared designation.
    Unprepared,
    /// CR 601.2h, 400.7d. Each listed color needs its own unit
    /// actually spent to cast this object. A negative check negates
    /// the whole requirement.
    ManaSpent {
        colors: Vec<Color>,
        paid: bool,
    },
    /// CR 201.2a, 603.4. No name shared by the entering object with
    /// another creature you control or a creature card in your graveyard.
    EnteringNameUnique,
    /// CR 608.2h. Compare the entering creature to all other creatures.
    EnteringPowerGreater,
    /// You control at least one of the creatures tied for greatest power.
    ControlGreatestPower,
    /// The controller has both gained and lost life this turn.
    /// The two histories are independent of the net life change.
    GainedAndLostLife,
    /// CR 608.2c, 608.2h. At this instruction the size of your
    /// library is no greater than the indicated amount.
    LibraryAtMost(Amount),
    /// CR 603.4. The step player or original controller of
    /// the entrant has more of these permanents than you.
    TriggeringPlayerControlsMore(Selector),
    /// CR 603.4, 608.2h. Of the declared attackers, how many
    /// are attacking you or a planeswalker you control?
    DeclaredAttackingYouOrWalker {
        at_least: u32,
    },
    /// CR 608.2i. None of the declared creatures attacked you directly.
    NoneAttackedYou,
    /// CR 603.4. The same object must actually be on the battlefield.
    SourceOnBattlefield,
    /// CR 702.100a,c. Compare both creatures' power and toughness
    /// at trigger time and again at resolution.
    Evolve,
    /// D-387. Count matching permanents other than the one
    /// that triggered this ability by entering.
    ControlExceptEntering {
        what: Selector,
        at_least: u32,
    },
    /// CR 202.3, 603.4. Control a permanent of this type tied
    /// for (or alone at) the highest mana value of its type.
    ControlGreatestManaValue(CardType),
    /// CR 603.4. The player who drew or cast was not the active player.
    TriggeringPlayerNotActive,
    /// CR 702.186. The source has been harnessed.
    Harnessed,
    /// D-460. One opponent must have cast all the required spells.
    OpponentCastAtLeast(u32),
    /// CR 603.4, 505.1. Recheck on resolution.
    YourMainPhase,
    /// D-586. From your hand and a separate cast by you this game.
    FromHandAndAnotherNamed(String),
    /// CR 702.105a. Only players, counting ties with the attacker.
    AttackingHighestLifePlayer,
    /// D-600. The triggering spell's actual payment
    /// exceeds this permanent's current power.
    CastPaymentExceedsPower,
    /// D-568. The other condition must hold during the specified turn.
    DuringTurn {
        yours: bool,
        other: Box<Condition>,
    },
    /// CR 508.5, 603.4. You are the defending player for
    /// the individual attacker that triggered this ability.
    DefendingThisAttack,
    /// CR 106.3, 601.2h–i, 603.4. A unit from a Treasure
    /// or at least this much mana from creatures.
    CastTreasureMana,
    CastCreatureMana(u32),
    /// CR 702.176a. The impending cost was paid and a time counter remains.
    Impending,
    /// D-762. Check both counts when applying the instruction.
    SourceCountersOrHand {
        counters: u32,
        cards: u32,
    },
    /// D-763. The equipped creature is blocking or blocked
    /// by at least one creature of one of these subtypes.
    EquippedInCombatWith(Vec<String>),
    /// CR 513.1. Only the end step of your own turn.
    YourEndStep,
    /// CR 118.9, 601.2b. Both battlefield tests must hold.
    ControlPair(Box<[Selector; 2]>),
    /// CR 702.178a, 702.179d. Speed is compared with four.
    MaxSpeed(bool),
    /// CR 106.3, 601.2h. At least one unit from this very permanent.
    CastWithManaFromThis,
    /// CR 700.11. A permanent card entered your graveyard this turn.
    DescendedThisTurn,
    /// CR 607.2a. Check at the event and again at resolution.
    HasLinkedExile,
    /// CR 400.7j. Inspect the just-returned permanent after
    /// moving a single remembered card from exile.
    ReturnedUnderYou,
    /// CR 702.95a. Both creatures must still be eligible for pairing.
    CanPair,
    /// CR 720.3a. An intervening condition on your end step.
    ToSolve {
        count: Amount,
        threshold: u32,
    },
    /// CR 702.169. A designation of this permanent.
    Solved,
    /// CR 608.2c,h. Compare the recipient with every other player
    /// when the particular resolving instruction is reached.
    TriggeringPlayerMost(PlayerMeasure),
    /// CR 603.4. The opponent attacked has more life than at
    /// least one other opponent of this ability's controller.
    AttackedOpponentMoreLife,
    /// CR 122.6. Any kind, even after the counter was removed.
    SourceReceivedCounterThisTurn,
    /// CR 603.4. No other opponent has more life than the
    /// player attacked in the triggering declaration.
    AttackedOpponentHighestLife,
    /// CR 120.4, 608.2i. A player was dealt combat damage this turn
    /// by a source with this creature type at the time.
    CombatDamageBy(CreatureType),
    /// CR 113.6b, 603.4. This very object must remain present.
    SourceInCommandOrBattlefield,
    /// CR 702.191. A creature whose power or toughness is
    /// less than the mana spent on the triggering spell.
    Increment,
    /// CR 508.1, 508.4. You declared at least one token attacker this turn.
    AttackedWithToken,
    /// CR 120.4. A legendary creature dealt combat damage to an opponent this turn.
    OpponentHitByLegendaryCreature,
    /// CR 608.2c. Exclude the ability's single target in addition
    /// to the source excluded by the selector.
    ControlExceptTarget(Selector),
    /// CR 309.7. This player completed a dungeon during this game.
    CompletedDungeon,
    /// CR 727.1. This player has the initiative now.
    HasInitiative,
    /// CR 508.1, 603.4. A poisoned player under direct attack now.
    PoisonedPlayerUnderAttack,
    /// CR 506.1. Includes both boundary steps of every combat.
    DuringCombat,
    /// CR 508.1. The active player declared at least one
    /// attacker against this ability's controller this turn.
    ActivePlayerAttackedYou,
    /// CR 120.10, 603.4. Check who controlled the creature or
    /// planeswalker when excess damage was dealt this turn.
    OpponentPermanentExcess,
    /// CR 508.5, 603.4. Compare this attacker's defending player
    /// with the ability's controller at both checks.
    DefenderControlsMore(CardType),
    /// CR 701.23, 800.4i. An opponent has searched their own library this turn.
    OpponentSearchedOwnLibrary,
    /// CR 706.2. The final die result exceeds the triggering damage
    /// or exactly equals the stated result.
    RollBeatsDamageOrEquals(u16),
    /// CR 107.1b, 608.2h. Compare signed power at resolution, including
    /// the last known power of either permanent if it has left.
    EnteringPowerLessThanSource,
    /// CR 115.9, 603.4. The triggering spell currently targets
    /// another permanent this ability's controller controls.
    TargetsAnotherYouControl,
    /// CR 603.4, 608.2i. Check identities and control at entry.
    AnotherCreatureEnteredLastTurn,
    /// CR 309.7, 603.4. This controller has yet to complete the Tomb.
    IncompleteTomb,
    /// CR 500.7. The current turn was inserted into normal turn order.
    ExtraTurn,
    /// CR 113.6b, 603.4. Only this object in the command zone.
    SourceInCommand,
    /// CR 608.2h, 702.171. Check the source at resolution.
    SourceSaddled(bool),
    /// CR 720.3a, 701.60b. No suspected permanents of this subtype under your control.
    ToSolveWithoutSuspected(CreatureType),
    /// CR 603.4. Across turns since the controller's previous turn ended.
    NoCombatDamageSinceLastTurn,
    /// CR 608.2i. This player performed each kind of bending this turn.
    BentAllThisTurn,
    /// CR 603.4, 508.7a. Exclude the triggering attacker, and
    /// compare current destinations to the player it attacked.
    NoOtherAttackerAtPlayer,
    /// CR 400.7, 603.4. Only the original object in the ability
    /// controller's graveyard satisfies this intervening condition.
    SourceInYourGraveyard,
    /// CR 120.4b, 603.4. A positive hit by this permanent on a
    /// different creature, even if the recipient has since left.
    SourceDamagedAnotherCreature,
    /// CR 701.59c, 707.10. The linked optional cost on this spell.
    EvidenceCollected,
    /// CR 701.37b. This permanent has the monstrous designation.
    SourceMonstrous,
    /// CR 305.2a, 601.2i. The controller played a land or cast a
    /// spell this turn from somewhere other than their own hand.
    PlayedOutsideHandThisTurn,
    /// CR 608.2h. Count actual cards owned by the event player,
    /// each once regardless of how many such counters it has.
    TriggeringPlayerOwnsMarkedExile {
        kind: CounterKind,
        at_least: u32,
    },
    /// D-2486. A creature other than the spell's one target died
    /// this turn. Compare the battlefield objects, not their cards.
    CreatureDiedOtherThanTarget,
    /// CR 602.5, 603.4. Count cards leaving your graveyard this
    /// turn, with an optional independent sacrifice alternative.
    GraveyardDepartures {
        minimum: u32,
        or_sacrificed: Option<SacrificeKind>,
    },
    /// D-2497. Ties for greatest current toughness count.
    ControlGreatestToughness,
    /// D-2811. CR 603.4, 607.2a. The played land or cast spell
    /// shares a card type with a card still in this source's linked exile.
    SharesCardTypeWithLinkedExile,
    /// CR 122.6. This permission's controller actually placed
    /// a lore counter on this particular object during this turn.
    PutLoreOnSourceThisTurn,
    /// CR 608.2h. Read a triggering player's life total when an
    /// instruction is reached, before offering an optional payment.
    TriggeringPlayerLifeAtMost(i32),
}

/// D-847. Public quantities about one player.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum PlayerMeasure {
    HandSize,
    Lands,
    Life,
}

/// Two quantities compared by an ability (CR 103.4, 107.1b).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum PlayerComparison {
    LifeAtLeastStartingPlus(u32),
    LifeAtMostHalfStarting,
    OpponentHasLessLife,
    OpponentHasMoreCardsInHand,
    MoreCardsInHandThanEachOpponent,
    /// CR 119, 800.4i. Sum each player's losses independently
    /// over the whole turn, including a player who has left.
    LostLifeThisTurn {
        opponent: bool,
        at_least: u32,
    },
    /// The active player is you and this is one of your first N turns.
    YourFirstTurns(u32),
    LifeBelowStarting,
}

impl Condition {
    /// CR 506.5. Count the creatures attacking now, independently
    /// of their controller and of the original declaration.
    pub fn one_attacking_creature() -> Self {
        Self::Compare {
            amount: Amount::Count(Selector::attacking_creature()),
            cmp: Cmp::Exactly,
            n: 1,
        }
    }

    /// CR 301.5d. Ask about the source's current host, whoever controls it.
    pub fn attached_to_creature() -> Self {
        Self::Compare {
            amount: Amount::Count(Selector {
                types: alloc::vec![CardType::Creature],
                attachment: Some(AttachmentFilter::Host),
                ..Default::default()
            }),
            cmp: Cmp::AtLeast,
            n: 1,
        }
    }

    pub fn enduring_story() -> Self {
        Self::Compare {
            amount: Amount::EnduringStory,
            cmp: Cmp::AtLeast,
            n: 1,
        }
    }

    /// The selectors of what it counts.
    pub fn selectors_mut(&mut self, f: &mut dyn FnMut(&mut Selector)) {
        match self {
            Condition::Control { what, .. }
            | Condition::ControlAtMost { what, .. }
            | Condition::TriggeringPlayerControlsMore(what)
            | Condition::ControlExceptEntering { what, .. }
            | Condition::ControlExceptTarget(what)
            | Condition::OpponentControlsMore(what) => f(what),
            Condition::SourceMatches { what, or_control } => {
                f(what);
                if let Some(other) = or_control {
                    f(other);
                }
            }
            Condition::TriggeringPlayerCount { permanents, .. } => {
                if let Some(what) = permanents {
                    f(what)
                }
            }
            Condition::CardsInGraveyard { cards, .. } => f(cards),
            Condition::LibraryAtMost(amount)
            | Condition::ToSolve { count: amount, .. }
            | Condition::Compare { amount, .. }
            | Condition::TargetAtMost { count: amount, .. } => amount.selectors_mut(f),
            Condition::ControlPair(pair) => pair.iter_mut().for_each(f),
            Condition::DuringTurn { other, .. } => other.selectors_mut(f),
            Condition::Is { matches, .. } => matches.iter_mut().for_each(f),
            Condition::PlayerComparison(_)
            | Condition::OpponentHasMoreLife
            | Condition::LifeAtMost(_)
            | Condition::LifeAtLeast(_)
            | Condition::OpponentHitByLegendaryCreature
            | Condition::IncompleteTomb
            | Condition::CompletedDungeon
            | Condition::ActivePlayerAttackedYou
            | Condition::HasInitiative
            | Condition::PoisonedPlayerUnderAttack
            | Condition::CombatDamageBy(_)
            | Condition::ToSolveWithoutSuspected(_)
            | Condition::AttackedWithToken
            | Condition::SourceMonstrous
            | Condition::PutLoreOnSourceThisTurn
            | Condition::SourceReceivedCounterThisTurn
            | Condition::OpponentPermanentExcess
            | Condition::DescendedThisTurn
            | Condition::OpponentSearchedOwnLibrary
            | Condition::MaxSpeed(_)
            | Condition::YourEndStep
            | Condition::YourTurn
            | Condition::YourMainPhase
            | Condition::DuringCombat
            | Condition::FromHandAndAnotherNamed(_)
            | Condition::AttackingHighestLifePlayer
            | Condition::ExtraTurn
            | Condition::NotYourTurn
            | Condition::OpponentsTurn
            | Condition::ReturnedUnderYou
            | Condition::NoneAttackedYou
            | Condition::TriggeringPlayerNotActive
            | Condition::TriggeringPlayerOwnsMarkedExile { .. }
            | Condition::TriggeringPlayerLifeAtMost(_)
            | Condition::TriggeringPlayerMost(_)
            | Condition::DeclaredAttackingYouOrWalker { .. }
            | Condition::Evolve
            | Condition::Increment
            | Condition::CastPaymentExceedsPower
            | Condition::AttackedOpponentMoreLife
            | Condition::NoOtherAttackerAtPlayer
            | Condition::AttackedOpponentHighestLife
            | Condition::DefenderControlsMore(_)
            | Condition::DefendingThisAttack
            | Condition::EquippedInCombatWith(_)
            | Condition::EnteringPowerLessThanSource
            | Condition::RollBeatsDamageOrEquals(_)
            | Condition::SourceCountersOrHand { .. }
            | Condition::SourceSaddled(_)
            | Condition::CreatureDiedOtherThanTarget
            | Condition::TargetsAnotherYouControl
            | Condition::HasLinkedExile
            | Condition::SharesCardTypeWithLinkedExile
            | Condition::CanPair
            | Condition::Solved
            | Condition::CastWithManaFromThis
            | Condition::CastTreasureMana
            | Condition::CastCreatureMana(_)
            | Condition::SourceOnBattlefield
            | Condition::EvidenceCollected
            | Condition::PlayedOutsideHandThisTurn
            | Condition::SourceDamagedAnotherCreature
            | Condition::SourceInYourGraveyard
            | Condition::SourceInCommand
            | Condition::SourceInCommandOrBattlefield
            | Condition::GainedAndLostLife
            | Condition::NoSpellsLastTurn
            | Condition::BentAllThisTurn
            | Condition::NoCombatDamageSinceLastTurn
            | Condition::GraveyardDepartures { .. }
            | Condition::AnotherCreatureEnteredLastTurn
            | Condition::PlayerCastTwoLastTurn
            | Condition::OpponentCastAtLeast(_)
            | Condition::HandAtMost(_)
            | Condition::ControlCommander { .. }
            | Condition::CastFor(_)
            | Condition::Impending
            | Condition::ManaSpent { .. }
            | Condition::Unprepared
            | Condition::Harnessed
            | Condition::EnteringNameUnique
            | Condition::EnteringPowerGreater
            | Condition::ControlGreatestPower
            | Condition::ControlGreatestToughness
            | Condition::ControlGreatestManaValue(_)
            | Condition::ChosenWord(_)
            | Condition::MeldPartner { .. }
            | Condition::ClassLevel { .. }
            | Condition::SpellWasCast { .. } => {}
        }
    }
}

/// An [`AltKind`] by name, for conditions about how a spell was cast.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum AltKindName {
    Evoke,
    Dash,
    Escape,
    /// D-860. The spell’s own printed alternative cost.
    Rather,
    Blitz,
    Prowl,
}

/// How a counted amount is compared with a number.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Cmp {
    AtLeast,
    AtMost,
    Exactly,
    Not,
}

impl Cmp {
    pub fn holds(self, value: u32, n: u32) -> bool {
        match self {
            Cmp::AtLeast => value >= n,
            Cmp::AtMost => value <= n,
            Cmp::Exactly => value == n,
            Cmp::Not => value != n,
        }
    }
}

// Built once when the catalog loads, then only read (as `AbilityDef`).
#[allow(clippy::large_enum_variant)]
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Affected {
    /// CR 702.95. The paired source and the creature paired with it.
    Pair,
    /// The source permanent itself.
    This,
    /// The object the source is attached to ("enchanted creature", CR 303.4m).
    Enchanted,
    /// Every permanent matching the selector (re-evaluated continuously, CR 611.3a).
    All(Selector),
    /// The objects a lasting effect is about ([`Effect::Lasting`]): "target creature can't
    /// be blocked this turn".
    Remembered,
    /// Every object in these zones matching the selector (CR 611.3a, 613.1; D-091):
    /// "each instant and sorcery card in your graveyard has flashback", "creatures you
    /// control are the chosen type; the same is true for creature spells you control and
    /// creature cards you own that aren't on the battlefield". A nonspell card outside
    /// the battlefield uses its owner (CR 108.4a). The all-zone wording includes both
    /// controlled spells and owned cards on the stack (D-1765).
    InZones {
        cards: Selector,
        zones: Vec<AffectZone>,
    },
    /// Only this permanent, or the permanent it is attached to (`host`), if it matches.
    /// Tested when the static ability's effect begins applying (CR 613.6, D-125).
    /// Only on [`AbilityDef::Static`]. An attachment test also looks at other permanents
    /// in the same layer view, so it isn't part of an ordinary [`Selector`].
    Qualified {
        host: bool,
        filter: Selector,
        attachment: Option<AttachmentTest>,
    },
}

impl Affected {
    /// D-2414. The grant follows an attachment whose host is Equipment.
    pub fn is_equipment_host(&self) -> bool {
        matches!(self, Self::Qualified { host:true, filter, attachment: None }
            if filter.subtypes == ["Equipment"]
                && *filter == Selector { subtypes: filter.subtypes.clone(), ..Selector::default() })
    }
}

/// What must be attached to the permanent (CR 301.5a, 303.4b).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum AttachmentTest {
    Equipment,
    Aura,
    /// An Aura other than the source of the ability.
    OtherAura,
    /// CR 301.5a. Two or more Equipment, whoever controls them.
    MultipleEquipment,
}

/// A zone a static ability's effect can reach (CR 400.1). The battlefield is the usual one.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum AffectZone {
    Battlefield,
    Stack,
    Hand,
    Graveyard,
    Library,
    Exile,
    Command,
}

impl AffectZone {
    pub const ALL: [Self; 7] = [
        Self::Battlefield,
        Self::Stack,
        Self::Hand,
        Self::Graveyard,
        Self::Library,
        Self::Exile,
        Self::Command,
    ];

    pub fn all(zones: &[Self]) -> bool {
        zones.len() == Self::ALL.len() && Self::ALL.iter().all(|z| zones.contains(z))
    }
}

impl Selector {
    /// D-091, D-1765. This all-zone wording includes spells you control
    /// and cards you own that aren't on the battlefield (CR 108.2, 112.1).
    pub fn includes_owned_spells(&self, zones: &[AffectZone]) -> bool {
        self.controller == Who::You && self.owner == Who::Any && AffectZone::all(zones)
    }
}

/// The parts of a continuous effect, each applied in its own layer (CR 613.1, 613.6).
/// Layer 1 is applied separately, before these effects (D-023).
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ContinuousEffect {
    /// Layer 2: "You control [affected]" — the effect's controller gains control.
    GainControl,
    /// Layer 4: add card types and/or subtypes ("is also a creature").
    AddTypes {
        #[serde(default)]
        card_types: Vec<CardType>,
        #[serde(default)]
        subtypes: Vec<String>,
        #[serde(default)]
        land_types: Vec<BasicLandType>,
    },
    /// Layer 5
    SetColors(Vec<Color>),
    /// Layer 6
    AddKeywords(Vec<Keyword>),
    /// Layer 6
    LoseKeywords(Vec<Keyword>),
    /// Layer 6: "loses all abilities".
    LoseAllAbilities,
    /// Layer 7b: "has base power and toughness P/T" / "becomes P/T".
    SetPT(i32, i32),
    /// Layer 7c: "+P/+T".
    ModifyPT(i32, i32),
    /// Layer 7d: switch power and toughness.
    SwitchPT,
    /// Layer 7c: "+X/+X" (or "-X/-0" …) with amounts that are worked out when the spell or
    /// ability resolves and then stay fixed (CR 608.2h). Only in one-shot effects (`Apply`,
    /// `ApplyAll`): the engine turns it into a plain `ModifyPT` as the effect begins.
    ModifyPTBy {
        power: Box<Signed>,
        toughness: Box<Signed>,
    },
    /// Layer 7a: a characteristic-defining ability (CR 604.3, 613.4a) — "this creature's
    /// power and toughness are each equal to the number of …". Only in a static ability
    /// that affects its own source; it functions in every zone. `None` leaves that
    /// characteristic as printed ("*/4").
    SetPTBy {
        power: Option<Box<Amount>>,
        toughness: Option<Box<Amount>>,
    },
    /// Layer 6: "has [quoted ability]" / "gains [quoted ability]" (CR 113.2c) — the
    /// abilities with these indices in [`CardDef::granted`] of the card this effect is
    /// written on. The affected object is the source of what it gains.
    GrantAbilities(Vec<u16>),
    /// Layer 4: "isn't a [card type]" (CR 205.1a). Also loses
    /// subtypes no longer supported by a remaining card type.
    RemoveTypes(Vec<CardType>),
    /// Layer 4: "is the chosen type in addition to its other types" — the creature type
    /// chosen for the effect's source (CR 607.2d). Nothing if none was chosen (CR 607.5a);
    /// only a creature or kindred gains it (CR 205.3d).
    AddChosenType,
    /// CR 607.2a, 613.1d. Include the creature types of the
    /// last linked creature card while keeping existing ones.
    AddLinkedCreatureTypes,
    /// CR 613.4b. The same card supplies base power and toughness.
    SetLinkedBase,
    /// Layer 7c: "double its power (and/or toughness)" (CR 701.10a–c): the creature gets +X/+0
    /// (and/or +0/+Y) where X is its power (Y its toughness) as the spell or ability that
    /// doubles it resolves — a negative one gives a negative bonus. Only in one-shot effects
    /// (`Apply`, `ApplyAll`): the engine makes it a plain `ModifyPT` for each creature as the
    /// effect begins (its values come from every creature before any is changed).
    DoublePT { power: bool, toughness: bool },
    /// Layer 4: "… and loses all other creature types" (CR 205.1a, 205.1b): the object's
    /// creature types — and "every creature type" (changeling, a characteristic-defining
    /// ability applied first, CR 613.3) — are removed; its other subtypes and its card types
    /// stay. Written before the `AddTypes` of the same effect, whose creature types then
    /// replace the old ones ("becomes a 1/1 Frog", "a 3/3 Turtle artifact creature").
    LoseCreatureTypes,
    /// Layer 7b (CR 613.4b): "has base power and toughness X/X", "has base power 3" — sets
    /// power and/or toughness (`None` leaves that one alone). In one-shot effects (`Apply`,
    /// `ApplyAll`) the amounts are worked out as the effect begins and then stay fixed (CR
    /// 608.2h): the engine stores it with `Amount::Fixed` amounts.
    SetBasePT {
        power: Option<Box<Amount>>,
        toughness: Option<Box<Amount>>,
    },
    /// Layer 4, CR 205.1a. Replace the card types, keeping all
    /// correlated subtypes and adding the given ones. Combine with
    /// LoseCreatureTypes for "loses all other creature types".
    SetTypes {
        card_types: Vec<CardType>,
        subtypes: Vec<String>,
    },
    /// Layer 4: "isn't an Equipment" (CR 205.1a).
    RemoveSubtypes(Vec<String>),
    /// Layer 4: "is no longer snow" (CR 205.4).
    LoseSnow,
    /// CR 305.7. Replace all land types. Setting one or more basic
    /// land types also replaces rules-text and intrinsic abilities.
    SetLandTypes(Vec<BasicLandType>),
    /// Layer 5, "in addition to its other colors" (CR 105.3).
    AddColors(Vec<Color>),
    /// Layer 6. Grant one protection ability for each color outside
    /// the combined color identity of the effect controller's commanders.
    /// With no commander this part does nothing (CR 903.4f).
    ProtectionOutsideIdentity,
    /// CR 205.3m, 613.1d. A layer-four type change, distinct
    /// from granting a keyword or the changeling CDA.
    AddAllCreatureTypes,
    /// CR 113.11, 613.1f. Lose these keywords and prevent
    /// subsequent grants of them for the duration of the effect.
    CantHaveKeywords(Vec<Keyword>),
    /// CR 613.1f, 702.14. Remove all landwalk abilities.
    LoseLandwalk,
    /// CR 702.16. All protection qualities.
    LoseProtection,
    /// CR 702.21. Remove each ward trigger, regardless of cost.
    LoseWard,
    /// CR 613.1f. A resolving effect removes the original enchant
    /// restriction before granting enchant for the returned creature.
    LoseGraveyardEnchant,
    /// CR 611.3a, 613.4c. A static modifier whose count is
    /// recomputed separately for each affected object.
    ModifyEach {
        power: i32,
        toughness: i32,
        per: AffectedCount,
    },
    /// CR 611.3a, 613.4b. Set both base stats to the specified
    /// current value. Reevaluate during every layer walk.
    SetBaseEqual(StaticBase),
    /// CR 612.8, 613.1c. Replace the object's names in layer 3.
    SetName(String),
    /// CR 113.2c, 613.1f. Gain activated abilities from matching
    /// permanents, or from cards in graveyards.
    GainActivated {
        from: Box<Selector>,
        different_name: bool,
        nonmana: bool,
        #[serde(default, skip_serializing_if = "is_false")]
        loyalty_only: bool,
        graveyards: bool,
        #[serde(default, skip_serializing_if = "is_false")]
        any_color: bool,
    },
    /// CR 613.1b. Each owner controls their own affected objects.
    OwnerControl,
    /// CR 607.2a. All activated abilities of qualifying cards
    /// exiled by this permanent's linked instruction.
    GainLinkedActivated(Box<Selector>),
    /// CR 401.5, 613.1f. A matching revealed top card.
    GainTopActivated(Box<Selector>),
    /// CR 205.4, 613.1d. Retain all other supertypes.
    MakeLegendary,
    /// CR 613.4b, 701.12g. Set one signed value in layer 7b.
    SetBaseStat { stat: CreatureStat, value: i32 },
    /// CR 305.7, 607.2d. Replace the land types with the one chosen as the source entered.
    SetChosenLandType,
    /// CR 608.2h, 611.2c. Each creature gets a fixed adjustment
    /// based on its controller's counters as this effect begins.
    ModifyByControllerCounters { kind: CounterKind, negative: bool },
    /// CR 701.11. Fix twice the current signed value of each
    /// selected stat as a layer 7c bonus on resolution.
    TriplePT { power: bool, toughness: bool },
    /// CR 702.16n. The granting Aura can remain attached.
    AuraProtection(Quality),
    /// CR 613.1e–f, 702.11d. Read the recipient's own colors.
    HexproofFromOwnColors,
    /// CR 702.16p. Chosen color, preserving the Aura controller's
    /// Auras and Equipment already attached to the same creature.
    ProtectionKeepingAttachments,
    /// D-1747. Read this permanent's linked choice in layer six.
    ChosenKeywordPair([Keyword; 3]),
    /// CR 611.2c, 613.1f. Runtime layer-6 payload captured when
    /// GainCastActivations resolves. Never authored on a card.
    FixedActivations(Vec<AbilityId>),
    /// CR 613.1d. Leave the object's copiable supertype intact.
    LoseLegendary,
    /// CR 702.167c, 602.5c. One use per turn per granted instance.
    GainCraftActivated,
    /// CR 612.8. The name last chosen as the source became attached.
    SetAttachedName,
    /// CR 205.1a. Replace creature types with the linked choice.
    SetAttachedCreatureType,
    /// CR 105.3, 607.2d. Add this source's linked color in layer 5.
    AddChosenColor,
    /// CR 105.3, 607.2d. Replace all prior colors with the
    /// source permanent's linked choice in layer 5.
    SetChosenColor,
    /// CR 702.167c, 613.4a. Both stats equal the current sum
    /// of the signed powers of this permanent's craft materials.
    SetCraftPower,
    /// CR 702.1c, 702.167c. Share the listed abilities of cards
    /// still exiled from the craft payment.
    GainCraftKeywords(Vec<SharedKeyword>),
    /// CR 702.16h,n. Each color, allowing all attached Auras to stay.
    ProtectionKeepingAuras,
    /// CR 702.16n. Colors of the granting Aura controller's permanents.
    /// Only the granting Aura itself may remain attached.
    ProtectionFromControlledColors,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum CreatureStat {
    Power,
    Toughness,
}

impl CreatureStat {
    pub fn name(self) -> &'static str {
        match self {
            Self::Power => "power",
            Self::Toughness => "toughness",
        }
    }
}

/// D-1018. A signed characteristic compared with a count frozen
/// immediately before a group of permanents changes zones.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct StatComparison {
    pub stat: CreatureStat,
    pub relation: StatRelation,
    pub count: Amount,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum StatRelation {
    AtMost,
    LessThan,
    GreaterThan,
}

/// A static effect setting both base stats in layer 7b.
/// The recipient supplies mana value and counters. The
/// static ability's controller supplies player information.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum StaticBase {
    ManaValue,
    Counters(CounterKind),
    LifeTotal,
    CreaturesYouControl,
}

/// Properties available before layer 7c. “Other” excludes the
/// recipient. “You” is the controller of the static ability.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum AffectedCount {
    SharingCreatureType {
        you_control: bool,
    },
    SameNameYouControl,
    LegendaryYouControl,
    Counters(CounterKind),
    Equipment,
    Colors,
    ManaSymbols(Color),
    /// CR 508.1, 508.4. Each declaration of this attacker.
    AttacksThisTurn,
    /// CR 303.4. Count each attachment only once.
    Aura,
    AuraOrEquipment,
    /// CR 122.1. Include counters of every kind on this recipient.
    AllCounters,
    /// CR 802.2a. Permanents controlled by this attacker's defending player.
    DefenderControls(CardType),
}

/// The proposed draw must satisfy the indicated condition. "Extra"
/// excludes the first card drawn in each draw step of the drawing player.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum DrawCondition {
    EmptyLibrary,
    EmptyHand,
    Extra,
    OpponentExtra,
    /// CR 121.6. Includes the first draw in your draw step.
    Each,
    /// CR 611.2a, 614.5. A single draw by the remembered player.
    NextOfRemembered,
}

/// CR 108.2, 111.6, 614.1a. Check the moving object in its current zone.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum GraveyardObject {
    CardOrToken,
    Card,
    CreatureCard,
    InstantOrSorceryCard,
    /// D-1531. A permanent, spell or card of either color. This
    /// includes tokens and copies of spells.
    EitherColor([Color; 2]),
}

/// Events a static replacement effect watches for (CR 614). M2 vocabulary.
// Built once when the catalog loads, then only read (as `AbilityDef`).
#[allow(clippy::large_enum_variant)]
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Replaces {
    /// "If an effect would create one or more tokens under your control" (CR 614.16).
    CreateTokens,
    /// "If an effect would put one or more counters on a permanent you control" (CR 614.16;
    /// includes counters a permanent enters with, CR 122.6).
    PutCountersOnYourPermanents,
    /// "If a card would be put into a graveyard from anywhere".
    CardToGraveyard,
    /// "If this creature would die" (battlefield → graveyard).
    ThisDies,
    /// "This permanent enters …" (CR 614.1c–d): a self ETB replacement.
    ThisEnters,
    /// "Each other [selector] enters …" (CR 614.1c): another permanent matching the
    /// selector — as it would exist on the battlefield (CR 614.12), relative to this
    /// ability's source and controller — would enter the battlefield.
    OtherEnters(Selector),
    /// "If [a source] would deal [combat] damage [to …]" (CR 614.1a, 615.1a). `by: None` =
    /// any source; `combat: None` = any damage.
    Damage {
        by: Option<ObjFilter>,
        /// The source must be a permanent or a spell, respectively.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        by_zone: Option<AffectZone>,
        /// Combat damage from unblocked attacking creatures only.
        #[serde(default, skip_serializing_if = "core::ops::Not::not")]
        unblocked: bool,
        /// The permanent generating this replacement must be untapped.
        #[serde(default, skip_serializing_if = "core::ops::Not::not")]
        untapped: bool,
        to: DamageTo,
        combat: Option<bool>,
        /// CR 615.1a. Only during your turn (true) or opponents' turns (false).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        your_turn: Option<bool>,
        /// D-1509. At least four card types in this controller's graveyard.
        #[serde(default, skip_serializing_if = "core::ops::Not::not")]
        delirium: bool,
    },
    /// "If [a creature an opponent controls] would die" (CR 700.4): a permanent matching
    /// the selector — relative to this ability's source and controller, as the permanent
    /// last existed on the battlefield — would be put into a graveyard from the battlefield.
    Dies(Selector),
    /// "If this card would be put into a graveyard from anywhere" (CR 113.6b: it functions
    /// in every zone).
    ThisToGraveyard,
    /// "If [an effect would create] one or more [`token`] tokens [would be created] [under
    /// your control]" (CR 614.16, 111.2): each kind of token of the event is matched as it
    /// would be created — its printed characteristics, controlled by the player creating it
    /// — relative to this ability's source and controller. `effect_only`: "if an effect
    /// would …" (every token in this engine is created by an effect, so it changes only
    /// the text).
    Tokens { token: Selector, effect_only: bool },
    /// "If one or more [`kind`] counters would be put on [a permanent matching `on`]" (CR
    /// 614.16, 122.6: counters a permanent enters with too, matched as it would exist on
    /// the battlefield). `kind: None` = counters of any kind; `effect_only`: "if an effect
    /// would put …" excludes unmodified costs and turn-based actions (CR 614.16).
    Counters {
        on: Selector,
        kind: Option<CounterKind>,
        effect_only: bool,
        /// CR 122.6a. Who puts the counters, independently of who gets them.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        by: Option<Who>,
        /// A player may also receive these counters.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        players: Option<Who>,
    },
    /// "If [you / an opponent / a player] would gain life" (CR 119.10: a gain of 0 is no
    /// event), lifelink's included (CR 120.4c). Relative to this ability's controller.
    GainLife(Who),
    /// "If [you / an opponent / a player] would get one or more [`kind`] counters" (CR
    /// 614.1a, 122.1: counters on players; `kind: None` = any kind). Relative to this
    /// ability's controller.
    PlayerCounters { who: Who, kind: Option<CounterKind> },
    /// CR 614.10: a player's upkeep step would begin.
    Upkeep,
    /// CR 702.84a: that permanent would leave the battlefield for a zone other
    /// than exile. A resolving ability's lasting effect, independent of the permanent.
    RememberedLeaves,
    /// CR 700.4, 614.1a. This specific permanent would move from
    /// the battlefield to a graveyard before the turn ends.
    RememberedDies,
    /// D-469. Only the spell cast by the resolving permission.
    RememberedSpellToGraveyard,
    /// Draw a single card (CR 121.2, 121.6).
    Draw(DrawCondition),
    /// Gain life while your life total is at most this value.
    GainLifeAtMost(i32),
    /// CR 400.3, 614.1a. The card's owner determines whose graveyard.
    OpponentCardToGraveyard,
    /// CR 702.89a. Destruction of the permanent enchanted by this Aura.
    EnchantedDestroyed,
    /// CR 614.10. The player would begin a scheduled extra turn.
    ExtraTurn(Who),
    /// CR 106.6, 603.7, 614.12. The spell linked by mana spent
    /// or by a cast trigger enters. A commander can count its casts.
    RememberedEnters { per_command_cast: bool },
    /// CR 614.10. This permanent's controller would begin a draw step.
    YourDrawStep,
    /// D-458. An opponent would lose life during your turn.
    OpponentLosesLifeOnYourTurn,
    /// CR 106.12b. Your mana ability with a tap symbol in its cost.
    ProduceMana { basic_land_only: bool },
    /// CR 108.4, 400.3. An opponent owns it and you did not
    /// control it immediately before the move.
    UncontrolledOpponentCardToGraveyard,
    /// CR 106.4. You would lose unspent mana.
    LoseMana,
    /// CR 701.34a. You would proliferate.
    Proliferate,
    /// CR 701.17a. An opponent would mill a positive number.
    OpponentMills,
    /// CR 120.4c. The life lost from damage dealt to you
    /// after prevention, alongside simultaneous life gains.
    DamageLifeLoss { needs_creature: bool },
    /// CR 104.3. Any loss the controller could suffer.
    YourGameLoss,
    /// CR 400.3, 614.1a. To that graveyard from anywhere.
    ToGraveyard { owner: Who, what: GraveyardObject },
    /// CR 611.2c, 700.4. Follow an object actually dealt damage.
    /// An optional creature restriction is checked when it would die.
    RememberedDamagedDies { creature_only: bool },
    /// CR 706.1. You would roll one or more numbered dice.
    RollDice,
    /// CR 708.11. Applies from the prospective face-up ability set.
    ThisTurnsFaceUp,
    /// CR 701.9. Only effects, not costs or cleanup.
    EffectDiscard,
    /// CR 121.2a. A single instruction for an opponent to draw at least two.
    OpponentDrawsMultiple,
    /// CR 614.1a. This permanent would leave for a zone other than exile.
    ThisLeaves,
    /// CR 106.12b. Any land tapped for two or more mana.
    LandProducesMultiple,
    /// CR 614.1a. The controller would flip a coin.
    FlipCoin,
    /// CR 121.2a. A nonempty draw instruction while you have
    /// at most the specified number of cards in hand.
    DrawWithSmallHand(u32),
    /// CR 614.10. Each occurrence this turn for the remembered player.
    TurnPart(TurnPart),
    /// CR 614.6. The remembered instant or sorcery spell would
    /// move from the stack to your graveyard, for any reason.
    RememberedInstantOrSorceryToGraveyard,
    /// D-2809. CR 614.10, 502. Every player's entire untap step.
    Untap,
}

/// CR 615.5. The rest of a prevention effect happens immediately
/// after the damage event, before state-based actions.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum AfterPrevention {
    /// CR 603.12. Queue a reflexive trigger remembering the
    /// total damage actually prevented on this permanent.
    ReflexiveDamage(u16),
    /// D-1081. The spell deals damage to the creature source
    /// or a noncreature source's controller, once per dealer.
    ReturnDamage,
    Counters {
        kind: CounterKind,
        remove: bool,
        /// Change one counter, or as many as the damage prevented.
        one: bool,
    },
    /// The damaged player, or every opponent of this effect's controller.
    Mill { opponents: bool, twice: bool },
    /// The controller of the source that would deal the damage draws.
    DrawDealer,
    /// You gain life for the whole amount prevented by the effect.
    GainLife,
    /// Create one token of this kind for each 1 damage prevented.
    Tokens(String),
    /// Exile that many cards from the top of your library.
    ExileTop,
    /// Both instructions use the damage amount even if fewer
    /// counters can be removed (CR 609.3).
    RemoveAndCreate { kind: CounterKind, token: String },
    /// CR 121.2c, 615.12. The dealer's controller and recipient
    /// each draw half the damage that would be dealt, rounded down.
    DrawHalfEach,
    /// CR 615.5, 615.12. This permanent's controller chooses
    /// an opponent to take it, even for unpreventable damage.
    GiveControl,
    /// CR 609.3, 615.5. Only counters actually removed count
    /// toward the number of rad counters given to each player.
    RemoveAndRadiate { kind: CounterKind },
    /// CR 615.5, 615.12. One counter on the permanent supplying
    /// the prevention for each source dealing damage to you.
    CounterOnThis(CounterKind),
}

/// CR 614.9. The new recipient of the original damage.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum DamageRedirect {
    This,
    Host,
    Remembered,
    You,
    SourceController,
    RecipientController,
}

/// CR 615.10. Amount prevented from each matching damage event.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum PreventionAmount {
    Fixed(u32),
    HalfUp,
    AllBut(u32),
    Count(Box<Selector>),
}

#[allow(clippy::large_enum_variant)]
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ReplaceWith {
    /// CR 106.6. Preserve the mana and change its type.
    ConvertMana(ManaType),
    /// "… twice that many … instead" (tokens or counters).
    Twice,
    /// "… exile it instead".
    Exile,
    /// CR 614.6. Put a counter on the new card as it goes to exile.
    ExileWithCounter(CounterKind),
    /// "… shuffle it into its owner's library instead".
    ShuffleIntoLibrary,
    /// "enters tapped".
    EntersTapped,
    /// "enters with N [kind] counters".
    EntersWithCounters { kind: CounterKind, n: u32 },
    /// "enters with a [kind] counter on it for each …": counted as the event is modified
    /// (so not counting the permanent that is entering), relative to the controller of
    /// the ability's source. For the permanent itself, `Amount::X` is the X it was cast
    /// with (CR 107.3m).
    EntersWithCounted { kind: CounterKind, amount: Amount },
    /// CR 106.3, 400.7d. Add one counter per unit actually spent
    /// from a source of this type to cast the entering permanent.
    EntersWithSourceMana {
        kind: CounterKind,
        source: PaidSource,
    },
    /// "Prevent that damage" (CR 615.1a): all of it.
    Prevent,
    /// "[This permanent] enters tapped unless [condition]" (CR 614.1d). The condition is
    /// judged as the event is modified — on the battlefield as it is before the permanent
    /// enters, so it never counts itself nor anything entering with it — for the player
    /// it will enter under the control of (CR 109.5).
    EntersTappedUnless(Condition),
    /// "As this permanent enters, you may [do something]. If you don't, it enters tapped."
    /// (CR 614.12a: chosen as the event is modified, by the player it will enter under the
    /// control of; nothing uses the stack.)
    EntersTappedUnlessYou(AsEnters),
    /// "If this permanent would enter, [you may] [do something] instead. If you do, put it
    /// onto the battlefield. If you don't, put it into its owner's graveyard." (CR 614.1a,
    /// 614.12a: chosen as the event is modified, by the player it would enter under the
    /// control of.)
    EntersOnlyIfYou(AsEnters),
    /// "… reveal it and shuffle it into its owner's library instead" (CR 701.20a).
    RevealShuffleIntoLibrary,
    /// "… [twice / that many plus one / half] that many … instead" (CR 614.1a): the number
    /// the event is about — tokens of the kinds the effect applies to, counters of the kind
    /// it applies to, damage, life — changed by `Calc` (D-073). Numbers saturate.
    Scale(Calc),
    /// "… those tokens plus [`n` / that many] [these] tokens are created instead" (CR
    /// 614.1a): `n: None` = as many of each as there are tokens the effect applies to.
    AddTokens { tokens: Vec<String>, n: Option<u32> },
    /// "… that many [these] tokens are created instead" / "instead create one of each":
    /// every token the effect applies to is replaced by one of each of these (D-073).
    ReplaceTokens(Vec<String>),
    /// "As this permanent enters, choose a creature type / a color" (CR 614.1c, 614.12a):
    /// chosen as the event is modified, by the player it will enter under the control of;
    /// the permanent has the choice from the moment it is on the battlefield (CR 607.2d).
    Choose(ChoiceOf),
    /// CR 612.5, 701.12h. Optional exchange with another creature.
    ExchangeText,
    /// CR 616.1b. The incoming controller chooses the new controller.
    EntersUnderOpponent,
    /// "You may have this permanent enter [tapped] as a copy of [a permanent matching `of`]
    /// [, except …]" (CR 614.1c, 707.5): chosen as the event is modified (CR 614.12a) by
    /// the player it will enter under the control of, among the permanents on the
    /// battlefield before it enters; `of` is relative to that player. Choosing nothing,
    /// it enters as itself. `tapped`: it enters tapped if it enters as a copy.
    EntersAsCopy {
        of: Selector,
        #[serde(default)]
        except: Vec<CopyExcept>,
        #[serde(default)]
        tapped: bool,
        /// CR 707.9e. Only the final accepted copy effect grants these.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        counters: Option<CopyCounters>,
        /// CR 514.2. Revert this copy effect at cleanup.
        #[serde(default, skip_serializing_if = "core::ops::Not::not")]
        until_end_of_turn: bool,
        /// D-789. Choose a card from any graveyard instead.
        #[serde(default, skip_serializing_if = "core::ops::Not::not")]
        graveyard: bool,
        /// D-1879. A separate ability remembers the chosen model.
        /// This is outside the copied characteristics.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        origin_trigger: Option<u16>,
    },
    /// CR 614.10: skip that step or turn.
    Skip,
    /// A conditional "enters with". If the test is false, no
    /// replacement is applicable (CR 614.12, 616.1).
    EntersWithIf {
        kind: CounterKind,
        n: u32,
        test: EntryCondition,
    },
    /// CR 702.136. A +1/+1 counter as this enters or lasting haste.
    Riot,
    /// CR 723.3a. Give the permanent its prepared designation as it enters.
    EntersPrepared,
    /// CR 702.145b. A double-faced card entering at night enters transformed.
    Daybound,
    /// CR 615.10. Per source and recipient, never a consumable shield.
    PreventAmount(PreventionAmount),
    /// CR 614.9. Deal the damage to someone or something else instead.
    Redirect(DamageRedirect),
    /// CR 702.44. The kind is determined by the entering object's
    /// copiable values. Count colors spent to cast it.
    Sunburst,
    /// CR 614.1a, 614.16. Put that many counters on the permanent
    /// instead of dealing damage to it.
    DamageCounters(CounterKind),
    /// CR 615.5. All matching damage is prevented.
    PreventThen {
        effect: AfterPrevention,
        /// Apply once for each source instead of once for the event.
        per_source: bool,
        /// CR 615.12. The instruction uses the damage that would be
        /// dealt even when no damage can be prevented.
        #[serde(default, skip_serializing_if = "core::ops::Not::not")]
        always: bool,
    },
    /// CR 702.128b, 707.5. Always offer the copy. Only an embalmed
    /// token keeps the additional Zombie, color and cost exceptions.
    EntersAsCopyWithEmbalm { of: Selector },
    /// Controller wins in place of the proposed draw (CR 104.2b).
    WinGame,
    /// Draw this many cards for the controller instead (CR 121.6).
    DrawForYou(u8),
    /// CR 702.89a. Remove damage from the enchanted permanent and destroy this Aura.
    UmbraArmor,
    /// CR 614.12a, 607.2d. Count matching permanents using this
    /// creature type choice before the choosing permanent enters.
    ChooseTypeWithCounters { kind: CounterKind, count: Selector },
    /// CR 702.82a,c. Sacrifice any number of eligible permanents
    /// and enter with this many +1/+1 counters for each one.
    Devour { n: u32, quality: DevourQuality },
    /// CR 614.1d. Set the entry status without an untap event.
    EntersUntapped,
    /// CR 607.2b. Record only cards exiled this way.
    LinkedExile,
    /// D-578. Gain life as part of the replacement.
    LinkedExileGainLife(u32),
    /// CR 702.150a. Entry with fewer loyalty counters for
    /// Phyrexian mana symbols paid with life.
    Compleated,
    /// CR 614.1c, 122.6. A single replacement applies both.
    EntersTappedWithCounters { kind: CounterKind, n: u32 },
    /// CR 614.1a, 616.1. Only if the proposed amount is smaller.
    RaiseDamageToPower,
    /// CR 120.4c. Do not reduce the life total below this value.
    LifeFloor(u32),
    /// CR 119.5. None uses the player's starting life total.
    ExileAndSetLife(Option<u32>),
    /// CR 614.12. Another creature enters with +1/+1 counters
    /// equal to this source's power and an additional creature type.
    EntersWithPowerAndSubtype(String),
    /// CR 614.12a. Choose a basic land type, then enter tapped unless life is paid.
    ChooseLandThenPayLife(u32),
    /// CR 121.6. Finish this action in place of the proposed draw.
    DrawInstead(DrawAction),
    /// CR 120.4b, 614.1a. A variable addition to this damage event.
    DamagePlus(DamageBonus),
    /// CR 614.12a. Choose one creature type from this printed list.
    ChooseCreatureType(Vec<CreatureType>),
    /// CR 706.6. Roll one additional die and ignore the lowest.
    ExtraDie,
    /// CR 614.1e. Put this many +1/+1 counters on this object.
    TurnUpCounters(Amount),
    /// CR 614.1a, 701.9c. Preserve the discard without revealing.
    OptionalLibraryTop,
    /// CR 702.155, 715.3b. Choose the starting lore count.
    ReadAhead,
    /// CR 614.12 and 611.2a. +1/+1 counters on the triggering spell as
    /// it enters, plus the keyword until the trigger controller’s next turn.
    EntersWithCountersAndKeyword { n: u32, keyword: Keyword },
    /// CR 611.2d. One +1/+1 counter per permanent controlled by the
    /// trigger controller with any of these subtypes as the trigger resolves.
    EntersWithCountersForTypes(Vec<CreatureType>),
    /// CR 121.2c. You and the affected player each draw one card.
    DrawTogether,
    /// D-1321. Lock in this source's counter count when the trigger resolves.
    EntersWithCountersFromSource(CounterKind),
    /// CR 614.16, 707.2. The first time you would create tokens each
    /// turn, you may make copies of this Equipment's creature instead.
    FirstTokensAsEquipped,
    /// D-1323. Apply to the whole next simultaneous entry this turn.
    /// Read the remembered creature's copiable values as it happens.
    EntersAsRememberedCopy,
    /// CR 613.2a. An as-enters update to its own copiable values.
    EntersAsCreature(EntryCreature),
    /// CR 614.12a, 122.6. Remove all counters from any number of
    /// these permanents and enter with n +1/+1 counters per removal.
    EntersByRemovingCounters { types: Vec<CardType>, n: u32 },
    /// CR 603.7a, 614.1a. One trigger per replaced departure.
    ExileUntilEndStep { trigger: u16 },
    /// CR 614.16. Choose a single token template for the entire
    /// creation event, or keep the original tokens.
    ChooseTokensInstead(Vec<String>),
    /// CR 106.6. The same production with a single colorless unit.
    OneColorless,
    /// CR 614.16, 707.2. First token creation each turn, using
    /// the enchanted permanent's copiable values.
    FirstTokensAsEnchanted,
    /// CR 603.7f, 603.12. Trigger once for each permanent
    /// exiled by this replacement.
    ExileThenTrigger { trigger: u16 },
    /// CR 614.6, 614.16. Token creation is part of the modified
    /// event. No triggered ability intervenes.
    ExileAndCreateToken(String),
    /// CR 614.5, 705.2. Two coins per original, keeping one.
    DoubleCoins,
    /// CR 121.2a. Add one to the entire draw instruction.
    DrawOneMore,
    /// CR 614.12a. The incoming controller may choose tapped entry
    /// and get a fixed number of player counters as a result.
    MayEnterTappedForCounters { kind: CounterKind, n: u32 },
    /// CR 614.16. On your own turn, replace your first creation
    /// with copies of one creature other than this permanent.
    FirstTokensAsOtherCreature,
    /// D-2144. The recipient mills that many cards instead.
    DamageMill,
    /// CR 107.3m, 614.12, 706.2. Roll X dice as this object enters.
    EntersWithRolledCounters { kind: CounterKind, sides: u16 },
    /// CR 607.2q, 702.66. One +1/+1 counter for each instant
    /// or sorcery card exiled with this spell's delve ability.
    EntersWithDelvedSpells,
    /// CR 614.12. Compare the mana value as the recipient would enter,
    /// including the results of earlier entry copy effects.
    EntersWithCountersByManaValue {
        kind: CounterKind,
        cmp: Cmp,
        threshold: u32,
        then: u32,
        otherwise: u32,
    },
    /// CR 119.10, 614.6. Keep the player and pending amount.
    LoseLifeInstead,
    /// CR 701.69. Remove earlier damage marks while leaving the new damage intact.
    HealOtherDamage,
    /// CR 614.12, 732.1. Make it day as this permanent enters if unset.
    StartDay,
    /// CR 114.2, 614.12. A command-zone emblem linked to this entrant.
    EntersEmblem { abilities: Vec<u16> },
    /// CR 303.4k, 708.11. The controller may attach this Aura to a
    /// creature it could enchant as the Aura turns face up.
    MayAttachOnTurnUp,
    /// CR 607.2e, 614.12. Record the entering controller's life total.
    NoteLife,
    /// CR 615.1a and 700.8c. Prevent the damage as long
    /// as the controller of this effect has a full party.
    PreventWithFullParty,
    /// CR 614.13a, 707.9e. Exile two creature cards from graveyards.
    /// Copy one and use the other's power for extra +1/+1 counters.
    ExileTwoToCopy,
    /// CR 707.3, 708.11. Entry or turn-up copy. The additional
    /// abilities are copiable. The duration is local to this effect.
    CopyUntilTurnedDown {
        of: Selector,
        except: Vec<CopyExcept>,
    },
    /// CR 500.7, 614.6. Exile the permanent instead of moving
    /// it to a graveyard. Its last controller gains one extra turn.
    ExileAndTakeExtraTurn,
    /// CR 702.188. Only a spell cast using web-slinging. Use the
    /// returned permanent's mana value when its cost was paid.
    EntersWithReturnedManaValue,
    /// CR 202.3e, 611.2d. Measure the creature spell when its
    /// cast trigger resolves. The count belongs to this entry alone.
    EntersWithCountersFromSpellValue { subtract: u32 },
}

/// CR 613.2a. Set power and toughness and add one creature type.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct EntryCreature {
    pub power: i32,
    pub toughness: i32,
    pub subtype: CreatureType,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum DamageBonus {
    Power,
    Counters(CounterKind),
    /// CR 608.2i, 614.1a. Apply only if a permanent the current
    /// controller controlled left the battlefield this turn.
    Revolt(core::num::NonZeroU32),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum DrawAction {
    /// Optional. Name land or nonland and reveal through the first match.
    ChooseLandOrNonland,
    /// Keep one of the top three and put the rest in the graveyard.
    KeepOneOfThree,
    /// CR 121.6a. If nothing can return, lose the game.
    ReturnCreatureOrLose,
    /// CR 121.6. Exile the top card and allow the drawing player
    /// to play it this turn using this permission.
    ExileForPlay(u16),
    /// CR 607.2b. Link the hidden card to this printed replacement.
    ExileHidden,
    /// CR 121.6, 611.2a. Replace each of your draws with a
    /// face-up exile and permission to play those cards this turn.
    ExileForTurn { permission: u16, count: u32 },
}

impl DrawAction {
    fn exile_for_turn(permission: u16, count: u32) -> Effect {
        Effect::Seq(alloc::vec![
            Effect::Note(Box::new(Effect::ExileTop {
                who: PlayerRef::You,
                count: Amount::Fixed(count),
            })),
            Effect::Lasting {
                abilities: alloc::vec![permission],
                about: Some(ObjRef::Noted),
                until_end_of_turn: true,
                while_source: false,
                until_your_next_turn: false,
                until_your_turn_begins: false,
                until_your_next_end_step: false,
            }
        ])
    }

    pub fn optional(self) -> bool {
        matches!(self, Self::ChooseLandOrNonland)
    }
    /// No spell is cast and no ability goes onto the stack.
    pub fn effect(self) -> Effect {
        match self {
            Self::ChooseLandOrNonland => {
                let find = |until| Effect::DigUntil {
                    who: PlayerRef::You,
                    until: alloc::vec![until],
                    share_target_type: false,
                    share_dying_creature_type: false,
                    gain_control: false,
                    on_decline: None,
                    count: Amount::Fixed(1),
                    found_to: CardDest::Hand,
                    rest_to: CardDest::LibraryBottom,
                    rest_random: false,
                    shuffle: false,
                };
                Effect::ChooseOne {
                    who: PlayerRef::You,
                    options: alloc::vec![
                        find(Selector {
                            types: alloc::vec![CardType::Land],
                            ..Selector::default()
                        }),
                        find(Selector {
                            not_types: alloc::vec![CardType::Land],
                            ..Selector::default()
                        }),
                    ],
                }
            }
            Self::ExileHidden => Effect::Imprint(Box::new(Effect::ExileTopFaceDown)),
            Self::ExileForPlay(permission) => Self::exile_for_turn(permission, 1),
            Self::ExileForTurn { permission, count } => Self::exile_for_turn(permission, count),
            Self::ReturnCreatureOrLose => Effect::Seq(alloc::vec![
                Effect::Note(Box::new(Effect::ChooseCards {
                    who: PlayerRef::You,
                    from: CardZone::Graveyard,
                    cards: alloc::vec![Selector {
                        types: alloc::vec![CardType::Creature],
                        ..Selector::default()
                    }],
                    count: Amount::Fixed(1),
                    must: true,
                    to: CardDest::Battlefield { tapped: false },
                    reveal: false,
                    shuffle: false,
                    optional: false,
                    share_land_type: false,
                    selection: None,
                    by: Picker::Owner,
                    shown: HandShown::No,
                    search_also: Vec::new(),
                    from_all: false,
                    gain_control: false
                })),
                Effect::If {
                    test: Condition::Compare {
                        amount: Amount::Noted(Vec::new()),
                        cmp: Cmp::Exactly,
                        n: 0
                    },
                    then: Box::new(Effect::LoseGame {
                        who: PlayerRef::You,
                        at_life: None
                    })
                }
            ]),
            Self::KeepOneOfThree => Effect::Dig {
                attach_equipment: false,
                note_revealed: false,
                entry_counters: None,
                who: PlayerRef::You,
                count: Amount::Fixed(3),
                reveal: false,
                take: Take::Exactly(1),
                cards: Vec::new(),
                to: CardDest::Hand,
                reveal_taken: false,
                rest: CardDest::Graveyard,
                rest_random: false,
            },
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum DevourQuality {
    Creature,
    Artifact,
    Food,
    Land,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum EntryCondition {
    CastFromYourHand,
    /// D-859. The incoming controller cast it, from any zone.
    CastByYou,
    Check(Box<Condition>),
    /// CR 614.12, 702.33d. Use the spell on the stack, including a copy.
    Kicked(bool),
    /// CR 702.138b–c. Only an actual cast from a graveyard using escape.
    Escaped,
    /// CR 702.176a. The spell's impending cost was paid.
    Impending,
}

/// CR 707.9e. An additional effect of entering as a copy. These
/// counters do not become part of the copiable values.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum CopyCounters {
    /// Add as many as the entering spell's X.
    X(CounterKind),
    /// One if you control the actual permanent chosen.
    IfYouControl(CounterKind),
    /// One of each indicated kind for the entering copy's types.
    ForTypes(Vec<(CardType, CounterKind)>),
    /// D-2315. When the prospective copy is a creature, it gets
    /// additional +1/+1 counters and a copiable changeling ability.
    IfCreatureWithChangeling(u32),
    /// CR 707.9e. A positive +1/+1 counter bonus fixed at copy selection.
    PlusOne(u32),
}

/// An exception to the copying process (CR 707.9): it becomes part of the copy's copiable
/// values, so a copy of the copy has it too (CR 707.3, 707.9a–b).
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum CopyExcept {
    /// CR 707.9b. A fixed name replaces the copied name.
    SetName(String),
    /// Add the legendary supertype as a copiable value (CR 707.9b).
    Legendary,
    /// "except it isn't legendary" (CR 707.9b).
    NotLegendary,
    /// "except it has [keywords]" (CR 707.9a).
    AddKeywords(Vec<Keyword>),
    /// "except it's a [types] in addition to its other types" (CR 707.9b).
    AddTypes {
        #[serde(default)]
        card_types: Vec<CardType>,
        #[serde(default)]
        subtypes: Vec<String>,
    },
    /// "except it's [P]/[T]" — base power and toughness (CR 707.9b); a
    /// characteristic-defining ability of the original that defines them isn't copied
    /// (CR 707.9d).
    SetPT { power: i32, toughness: i32 },
    /// "except it's [colors]" (CR 707.9b, 707.9d: no color indicator or color-defining
    /// ability of the original is copied). Empty: colorless.
    SetColors(Vec<Color>),
    /// "except its creature types are [subtypes]": the creature types are replaced (its
    /// other subtypes stay).
    SetCreatureTypes(Vec<String>),
    /// "except it has [these abilities]" — "this ability", "'At the beginning of …'"
    /// (CR 707.9a): indices into [`CardDef::granted`] of the card the copy effect is
    /// written on.
    HasAbilities(Vec<u16>),
    /// CR 707.9b. The specified colors in addition to the copied colors.
    AddColors(Vec<Color>),
    /// CR 702.128–129. Both keywords also specify the copied color.
    NoManaCost,
    /// CR 707.9a. Add the three vanishing abilities unless the
    /// copied values already include vanishing (with any number).
    VanishingIfNew { n: u32, indices: [u16; 3] },
    /// CR 707.9b,d. Artifact replaces the other card types.
    ArtifactOnly,
    /// D-1056. Set the only type to artifact and subtype to Vehicle.
    VehicleOnly,
    /// CR 707.9b,d. Replace all types and subtypes, preserving supertypes.
    CreatureOnly(CreatureType),
    /// CR 613.2a, 707.2. Carry the entering object's changes
    /// through later copies without dropping any printed abilities.
    EntryCreature(EntryCreature),
    /// CR 707.9b,d. Replace all types and subtypes with artifact and Food.
    FoodOnly,
    /// CR 707.9b. Add snow as a copiable supertype.
    Snow,
    /// CR 306.5b, 707.9b. The new starting loyalty replaces the
    /// printed amount for the intrinsic entry replacement.
    StartingLoyalty(u32),
    /// CR 702.95a, 707.9b. Remove both entry triggers before the
    /// copy enters. Static abilities benefiting a pair remain.
    RemoveSoulbond,
}

/// What a token copy effect copies.
// Built once when the catalog loads, then only read: the size difference costs nothing.
#[allow(clippy::large_enum_variant)]
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum CopyWhat {
    /// One object: "a copy of target creature", "of this creature", "of equipped
    /// creature", "of that artifact".
    Obj(ObjRef),
    /// "For each [permanent matching], create a token that's a copy of it": every
    /// permanent matching as this resolves (relative to the controller and source).
    Each(Selector),
    /// The controller of the permanent that entered creates the copy.
    TriggeringController,
    /// CR 701.36. The controller chooses a creature token they
    /// control as the instruction resolves. This does not target.
    Populate,
    /// CR 700.4, 707.9. The last controller of a destroyed creature
    /// that actually died makes copies with each base stat halved.
    DeadWithHalfStats,
    /// D-596. Each token that matched one entry event.
    EnteringTokens,
    /// D-737. Each legal permanent in a single target group.
    EachTarget,
    /// D-792. A player is targeted. Their permanents are
    /// selected by the effect only as it resolves.
    EachOfPlayer { what: Selector, target: u8 },
    /// D-842. The targeted player creates a copy of the source.
    SourceForPlayer(u8),
    /// D-1052. One target creates a copy of another target.
    TargetForPlayer { player: u8, model: u8 },
    /// CR 608.2d. Choose a current permanent as the instruction resolves.
    Choose(Selector),
    /// CR 607.2a, 607.3. One face-up card exiled by the linked ability.
    LinkedCard,
    /// CR 607.3, 508.4. A copy of each linked card per opponent,
    /// attacking that player.
    LinkedPerOpponent,
    /// CR 608.2d, 608.2h. Choose one entrant on resolution,
    /// including a permanent that has since left.
    OneEntrant,
    /// CR 608.2h, 701.9c. The card of one qualifying discard,
    /// even if it already left the public zone it was discarded to.
    DiscardedCreature,
    /// CR 707.2, 707.9. One group of current creature cards.
    YourGraveyardCreatures,
    /// CR 508.4. Copy the targeted attacker against the
    /// same player this declaration trigger is about.
    AttackingSamePlayer,
    /// CR 115.9c, 608.2h. The permanent a spell targeted when cast.
    OriginalCastTarget,
    /// CR 608.2d, 707.9. Choose a creature per opponent, then
    /// copy one with their total power and toughness.
    CombinedCreature(CreatureType),
    /// CR 608.2h, 707.2. The permanent paid to activate the ability.
    SacrificedPermanent,
    /// CR 607.1c, 607.2c. Copy the entrant, then exile all
    /// earlier tokens created by this linked ability.
    ReplacePriorTokens,
    /// CR 508.4, 608.2h. Copy the attacker once per opponent
    /// other than the player it attacked, attacking that opponent.
    AttackingOtherOpponents,
    /// CR 608.2h, 707.2. Create a token from the spell that
    /// supplied this cast trigger, using its last known values.
    CastSpellToken,
    /// CR 603.7, 608.2h, 707.2. Use a departed permanent's battlefield
    /// values. An explicit entry instruction may halve a counter count.
    DelayedDeparture { half_counters: Option<CounterKind> },
    /// D-2242. Copy one dead permanent after exiling the cards
    /// it became. Each resulting copy has its own return trigger.
    DeadForLinkedReturn,
    /// CR 111.12, 608.2h. One model per permanent actually
    /// destroyed by the preceding targeted instruction.
    DestroyedThisWay,
    /// CR 122.6, 707.2. A battlefield target supplies copiable
    /// values. Each copy enters with the specified extra counters.
    TargetWithEntryCounters {
        target: u8,
        kind: CounterKind,
        number: u32,
    },
    /// CR 201.2b, 608.2d. Choose any number of matching tokens
    /// with different names during resolution. Copy each once.
    ChooseDifferentNames(Selector),
    /// CR 303.4i, 608.2h, 707.2. Copy each nontoken
    /// attachment of the triggering attacker onto that attacker.
    AttachedNontokens,
    /// CR 406.3a, 608.2h, 707.2. One model per face-up creature
    /// card you own in exile with at least one counter of this kind.
    OwnedExileCreaturesWithCounter(CounterKind),
}

/// What a player may do as a permanent enters (CR 614.12a) so that it enters untapped.
// Built once when the catalog loads, then only read (as `AbilityDef`).
#[allow(clippy::large_enum_variant)]
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum AsEnters {
    /// "pay N life" (CR 119.4: only a player with at least N life can).
    PayLife(u32),
    /// "reveal a [selector] card from your hand" (CR 701.20; the card stays there).
    Reveal(Selector),
    /// "discard a [selector] card" (CR 701.9).
    Discard(Selector),
    /// D-1047. Declining still suffices if the player controls
    /// a permanent of that same creature type.
    RevealOrControl(CreatureType),
    /// CR 614.13a. Sacrifice the full number of qualifying
    /// lands before this permanent may enter.
    SacrificeLands {
        count: u32,
        subtype: Option<BasicLandType>,
        untapped: bool,
    },
}

/// An amount with a sign: "+X" or "-X".
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Signed {
    #[serde(default)]
    pub negative: bool,
    pub amount: Amount,
}

/// Counter kinds (CR 122). Counters with the same name are interchangeable (CR 122.1).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum CounterKind {
    /// +1/+1 (CR 122.1a)
    PlusOne,
    /// -1/-1
    MinusOne,
    /// Any other kind, by its name ("charge", "lore", "oil"): it does nothing by itself —
    /// only what refers to it (D-084). Kinds with rules of their own (CR 122.1b–j) are not
    /// compiled.
    Named(CounterName),
    /// D-992. A single +X/+Y or -X/-Y counter. The sign
    /// applies to both components, including zero. Unit pairs
    /// use PlusOne or MinusOne instead (CR 122.3).
    Stat {
        subtract: bool,
        power: u8,
        toughness: u8,
    },
}

/// The name of a kind of counter, lower case ("charge", "lore"): at most
/// [`CounterName::MAX`] bytes, so that a counter kind stays a plain value.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct CounterName {
    len: u8,
    bytes: [u8; CounterName::MAX],
}

impl CounterKind {
    /// CR 122.1a. Canonical kinds for numeric counters. The two
    /// special unit pairs keep their original identities and saves.
    pub fn stat(subtract: bool, power: u8, toughness: u8) -> Option<Self> {
        match (power, toughness) {
            (0, 0) => None,
            (1, 1) => Some(if subtract {
                Self::MinusOne
            } else {
                Self::PlusOne
            }),
            _ => Some(Self::Stat {
                subtract,
                power,
                toughness,
            }),
        }
    }

    /// CR 702.62a. Suspend uses time counters in exile.
    pub const TIME: CounterKind = CounterKind::Named(CounterName::constant("time"));
    /// D-704. A vow counter has no rules of its own.
    pub const VOW: CounterKind = CounterKind::Named(CounterName::constant("vow"));
    /// A marker on a card in exile (D-373).
    pub const VOID: CounterKind = CounterKind::Named(CounterName::constant("void"));
    /// CR 711.2. Level counters govern the level symbols.
    pub const LEVEL: CounterKind = CounterKind::Named(CounterName::constant("level"));
    /// Charge counters. Station symbols (CR 722) count these.
    pub const CHARGE: CounterKind = CounterKind::Named(CounterName::constant("charge"));
    /// Lore counters, which Sagas use to track their progress (CR 715.3).
    pub const LORE: CounterKind = CounterKind::Named(CounterName::constant("lore"));
    /// Loyalty counters: a planeswalker's loyalty on the battlefield (CR 306.5c).
    pub const LOYALTY: CounterKind = CounterKind::Named(CounterName::constant("loyalty"));
    /// CR 120.4a. Used for the excess threshold of a creature that's also a battle.
    pub const DEFENSE: CounterKind = CounterKind::Named(CounterName::constant("defense"));
    /// Poison counters, on a player: ten or more lose the game (CR 122.1f, 704.5c).
    pub const POISON: CounterKind = CounterKind::Named(CounterName::constant("poison"));
    /// Energy counters, on a player: `{E}` is one, paid by removing it (CR 107.14).
    pub const ENERGY: CounterKind = CounterKind::Named(CounterName::constant("energy"));
    /// Experience counters, on a player: no rules of their own (CR 122.1).
    pub const EXPERIENCE: CounterKind = CounterKind::Named(CounterName::constant("experience"));
    /// CR 122.1i, 729.
    pub const RAD: CounterKind = CounterKind::Named(CounterName::constant("rad"));
    /// Shield counters (CR 122.1c): destruction by an effect and damage are replaced by
    /// removing one.
    pub const SHIELD: CounterKind = CounterKind::Named(CounterName::constant("shield"));
    /// Stun counters (CR 122.1d): untapping is replaced by removing one.
    pub const STUN: CounterKind = CounterKind::Named(CounterName::constant("stun"));
    /// Finality counters (CR 122.1h): going to a graveyard from the battlefield is replaced
    /// by going to exile.
    pub const FINALITY: CounterKind = CounterKind::Named(CounterName::constant("finality"));

    /// CR 122.1b: the keyword counters this engine has, and the keyword each gives.
    /// Exalted counters remain unsupported.
    pub const KEYWORDS: [(CounterKind, Keyword); 14] = [
        (Self::named("decayed"), Keyword::Decayed),
        (Self::named("flying"), Keyword::Flying),
        (Self::named("first strike"), Keyword::FirstStrike),
        (Self::named("double strike"), Keyword::DoubleStrike),
        (Self::named("deathtouch"), Keyword::Deathtouch),
        (Self::named("haste"), Keyword::Haste),
        (Self::named("hexproof"), Keyword::Hexproof),
        (Self::named("indestructible"), Keyword::Indestructible),
        (Self::named("lifelink"), Keyword::Lifelink),
        (Self::named("menace"), Keyword::Menace),
        (Self::named("reach"), Keyword::Reach),
        (Self::named("shadow"), Keyword::Shadow),
        (Self::named("trample"), Keyword::Trample),
        (Self::named("vigilance"), Keyword::Vigilance),
    ];

    const fn named(name: &str) -> CounterKind {
        CounterKind::Named(CounterName::constant(name))
    }

    /// The keyword a keyword counter of this kind gives (CR 122.1b).
    pub fn keyword(self) -> Option<Keyword> {
        Self::KEYWORDS
            .iter()
            .find(|(k, _)| *k == self)
            .map(|(_, kw)| *kw)
    }

    /// The keyword counter that gives `k`, if there is one (CR 122.1b).
    pub fn of_keyword(k: Keyword) -> Option<CounterKind> {
        Self::KEYWORDS
            .iter()
            .find(|(_, kw)| *kw == k)
            .map(|(c, _)| *c)
    }
}

impl CounterName {
    pub const MAX: usize = 24;

    /// A name known when the program is written (lower case letters only).
    const fn constant(name: &str) -> Self {
        let b = name.as_bytes();
        assert!(!b.is_empty() && b.len() <= Self::MAX);
        let mut bytes = [0u8; Self::MAX];
        let mut i = 0;
        while i < b.len() {
            assert!(b[i].is_ascii_lowercase() || b[i] == b' ');
            bytes[i] = b[i];
            i += 1;
        }
        CounterName {
            len: b.len() as u8,
            bytes,
        }
    }

    /// `None` if the name is empty, too long, or not plain ASCII letters, digits, spaces or
    /// hyphens.
    pub fn new(name: &str) -> Option<Self> {
        if name.is_empty()
            || name.len() > Self::MAX
            || !name
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b' ' || b == b'-')
        {
            return None;
        }
        let mut bytes = [0u8; Self::MAX];
        for (i, b) in name.bytes().enumerate() {
            bytes[i] = b.to_ascii_lowercase();
        }
        Some(CounterName {
            len: name.len() as u8,
            bytes,
        })
    }

    pub fn as_str(&self) -> &str {
        core::str::from_utf8(&self.bytes[..self.len as usize]).unwrap_or("")
    }
}

impl core::fmt::Debug for CounterName {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "{:?}", self.as_str())
    }
}

impl Serialize for CounterName {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(self.as_str())
    }
}

impl<'de> Deserialize<'de> for CounterName {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let s = String::deserialize(d)?;
        CounterName::new(&s).ok_or_else(|| serde::de::Error::custom("not a counter name"))
    }
}

/// What a spell or ability does: either a single effect or a modal choice (CR 700.2).
// Card definitions are built once when the catalog loads and then only read; the size
// difference between variants costs nothing that matters.
#[allow(clippy::large_enum_variant)]
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Body {
    Effect(Mode),
    /// "Choose `min`..=`max` —" followed by modes (CR 700.2). Modes are distinct unless explicitly repeatable.
    Modal {
        /// CR 700.2d. Each instance has a separate set of targets.
        #[serde(default, skip_serializing_if = "core::ops::Not::not")]
        repeat: bool,
        /// CR 700.2i. Nonempty only for spells with a pawprint
        /// budget. Each occurrence spends this mode's weight from max.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        pawprints: Vec<u8>,
        min: u8,
        max: u8,
        modes: Vec<Mode>,
        /// "If you control a commander as you cast this spell, you may choose both
        /// instead": while the condition holds as the modes are chosen (CR 601.2b, 700.2a;
        /// for a triggered ability, as it is put on the stack, 700.2b), up to this many may
        /// be. Serialized only when set.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        more: Option<MoreModes>,
        /// D-337. Previously chosen modes are unavailable on this ability.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        restriction: Option<ModeRestriction>,
        /// CR 702.172a, 702.183a. One additional price per mode.
        /// Tiered permits just one choice. Preserve the D-368 save key.
        #[serde(default, rename = "spree", skip_serializing_if = "Vec::is_empty")]
        mode_costs: Vec<ManaCost>,
        /// CR 702.120a. One price repeated for each extra mode.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        escalate: Option<ManaCost>,
        /// CR 702.120a. Alternative to a repeated mana price.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        escalate_action: Option<EscalateAction>,
    },
    /// CR 702.102. A single spell resolving both halves left to right.
    /// Each has its own target slots. This is not a choice of modes.
    Fused(Box<[Mode; 2]>),
    /// CR 603.3c, 700.2b. A trigger's controller may choose two
    /// modes, each of which must target a different player.
    OptionalPlayerPair(Vec<Mode>),
    /// CR 603.3c, 700.2b. Choose one legal mode uniformly
    /// at random when announcing this triggered ability.
    RandomMode(Vec<Mode>),
    /// CR 603.3c, 700.2b. Choose one or more modes with one
    /// different target opponent for each.
    DistinctOpponentModes(Vec<Mode>),
    /// CR 115.3, 608.2f. Two parts of one instruction with
    /// independent target lists. Both are performed together.
    Simultaneous(Box<[Mode; 2]>),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum EscalateAction {
    TapCreature,
    Discard,
}

impl EscalateAction {
    /// CR 601.2f. One choice of distinct objects pays the combined cost.
    pub fn price(self, modes: usize) -> Cost {
        let count = modes.saturating_sub(1) as u32;
        if count == 0 {
            return Cost::default();
        }
        let mut cost = Cost::default();
        match self {
            Self::TapCreature => {
                cost.tap_others = Some(CostChoice {
                    count,
                    what: alloc::vec![Selector {
                        types: alloc::vec![CardType::Creature],
                        ..Default::default()
                    }],
                })
            }
            Self::Discard => {
                cost.discard = Some(CostChoice {
                    count,
                    what: alloc::vec![Selector::default()],
                })
            }
        }
        cost
    }

    pub fn description(self, count: usize) -> alloc::string::String {
        match (self, count) {
            (_, 0) => "No additional cost".into(),
            (Self::TapCreature, 1) => "Tap an untapped creature you control".into(),
            (Self::TapCreature, n) => alloc::format!("Tap {n} untapped creatures you control"),
            (Self::Discard, 1) => "Discard a card".into(),
            (Self::Discard, n) => alloc::format!("Discard {n} cards"),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ModeRestriction {
    ThisTurn,
    ThisGame,
}

/// [`Body::Modal::more`]: up to `max` modes instead while `only_if` holds for the controller.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct MoreModes {
    pub only_if: Condition,
    pub max: u8,
}

impl Body {
    /// Whether choosing modes also determines an additional cost.
    pub fn priced_modes(&self) -> bool {
        matches!(self, Self::Modal { mode_costs, escalate, escalate_action, .. } if !mode_costs.is_empty() || escalate.is_some() || escalate_action.is_some())
    }

    /// Announce one complete tuple of modes to preserve repetition or payment.
    pub fn grouped_modes(&self) -> bool {
        self.priced_modes() || matches!(self, Self::Modal { repeat: true, .. })
    }

    pub fn restriction(&self) -> Option<ModeRestriction> {
        match self {
            Body::Modal { restriction, .. } => *restriction,
            Body::Effect(_)
            | Body::Fused(_)
            | Body::DistinctOpponentModes(_)
            | Body::Simultaneous(_)
            | Body::OptionalPlayerPair(_)
            | Body::RandomMode(_) => None,
        }
    }

    pub fn modes(&self) -> &[Mode] {
        match self {
            Body::Effect(m) => core::slice::from_ref(m),
            Body::Fused(halves) | Body::Simultaneous(halves) => halves.as_slice(),
            Body::Modal { modes, .. }
            | Body::DistinctOpponentModes(modes)
            | Body::OptionalPlayerPair(modes)
            | Body::RandomMode(modes) => modes,
        }
    }

    pub fn is_modal(&self) -> bool {
        matches!(
            self,
            Body::Modal { .. }
                | Body::OptionalPlayerPair(_)
                | Body::DistinctOpponentModes(_)
                | Body::RandomMode(_)
        )
    }
}

/// One mode: its targets (one per "target" word, CR 115.3) and its effect. `Target(i)`
/// inside `effect` refers to `targets[i]` of this mode.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Mode {
    #[serde(default)]
    pub targets: Vec<TargetFilter>,
    pub effect: Effect,
    /// One "target" word that takes several targets ("two target creatures", "up to two
    /// target creatures"): see [`TargetGroup`].
    #[serde(default)]
    pub groups: Vec<TargetGroup>,
}

/// The slots `first .. first + count` of a mode's targets normally represent one
/// instance of "target" (CR 115.3) with the same filter. A required pair using
/// "another target" may have two different permanent filters (D-317).
/// All must be different and at least `min` must be chosen. Remaining slots can be skipped
/// independently of the targets of a later instruction (D-292).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct TargetGroup {
    pub first: u8,
    pub count: u8,
    pub min: u8,
    /// CR 601.2c: "from an opponent's graveyard". All the cards
    /// for this instance of "target" must be in the same graveyard.
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub one_graveyard: bool,
    /// CR 601.2d: allocate this instruction among the chosen slots as
    /// soon as all the targets have been chosen.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub division: Option<Division>,
    /// D-192. A variable group uses a single filter. Its actual targets
    /// are stored individually on the stack, even for groups larger than
    /// the number of printed slots a mode can describe.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub variable: Option<VariableTargets>,
    /// D-563. A condition both members of a mandatory pair must meet.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pair: Option<TargetRelation>,
}

impl TargetGroup {
    /// CR 115.3, 115.7 (2026-11-06). Each occurrence of "target"
    /// owns its own slots. The final variable group can extend past
    /// the printed slots, including after an optional first target.
    fn contains_slot(&self, slot: usize) -> bool {
        let first = usize::from(self.first);
        slot >= first && (self.variable.is_some() || slot < first + usize::from(self.count))
    }

    /// Bind the expanded slot to the printed filter of its group.
    /// Fixed groups can have a different filter per slot.
    pub fn filter_slot(groups: &[Self], slot: usize) -> usize {
        groups
            .last()
            .filter(|g| g.variable.is_some() && g.contains_slot(slot))
            .map_or(slot, |g| usize::from(g.first))
    }

    /// Two slots share the same instance of "target" only within a
    /// group. An object may appear once in each independent group.
    pub fn same_word(groups: &[Self], a: usize, b: usize) -> bool {
        groups
            .iter()
            .any(|g| g.contains_slot(a) && g.contains_slot(b))
    }

    /// D-2619. One printed group of up to a fixed number of
    /// distinct targets, all using the same permanent filter.
    pub fn optional_permanents(targets: &[TargetFilter], groups: &[Self]) -> bool {
        matches!(groups, [Self {
            first: 0,
            count: n @ 2..,
            min: 0,
            one_graveyard: false,
            division: None,
            variable: None,
            pair: None,
        }] if usize::from(*n) == targets.len())
            && matches!(
                targets.first(),
                Some(TargetFilter::Creature | TargetFilter::Permanent(_))
            )
            && targets.windows(2).all(|pair| pair[0] == pair[1])
    }

    /// D-2104. One mandatory instant or sorcery target in
    /// any player's graveyard, chosen before deciding to cast.
    pub fn any_graveyard_spell(targets: &[TargetFilter], groups: &[Self]) -> bool {
        groups.is_empty()
            && matches!(targets,[TargetFilter::CardInGraveyard{cards,whose:Who::Any}]
            if !cards.types.is_empty() && cards.types.iter().all(|t|matches!(t,CardType::Instant|CardType::Sorcery))
            && *cards==Selector{types:cards.types.clone(),..Selector::default()})
    }

    /// D-1813. "Up to one target instant [or sorcery] card from
    /// your graveyard." Announcing no target also permits no cast.
    pub fn optional_graveyard_spell(targets: &[TargetFilter], groups: &[Self]) -> bool {
        matches!(
            groups,
            [Self {
                first: 0,
                count: 1,
                min: 0,
                one_graveyard: false,
                division: None,
                variable: None,
                pair: None
            }]
        ) && matches!(targets,[TargetFilter::CardInGraveyard{cards,whose:Who::You}]
                if matches!(cards.types.as_slice(),[CardType::Instant|CardType::Sorcery])
                    && *cards==Selector{types:cards.types.clone(),..Selector::default()})
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum TargetRelation {
    DifferentControllers,
    SharedCreatureType,
    /// D-810. Slot two is in the first target's controller's graveyard.
    ControllersGraveyard,
    /// D-2803. CR 205.2a. Includes kindred.
    SharedCardType,
    /// D-2803. CR 110.4. Only the six permanent types.
    SharedPermanentType,
}

/// CR 115.3, 601.2c. The number of choices for a single target word.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum VariableTargets {
    ExactlyX,
    UpToX,
    AnyNumber,
    OneOrMore,
    /// CR 601.2c. A separate target choice for each opponent.
    PerOpponent {
        required: bool,
    },
    /// D-562. Any number of cards in your graveyard with
    /// distinct mana values, each no greater than X.
    DifferentManaValuesUpToX,
    /// CR 603.12. Use the amount recorded by the reflexive
    /// trigger instead of an announced X.
    UpToTriggeringAmount,
    /// D-732. At most one target per player, including you.
    PerPlayer,
    /// D-735. A mandatory first target plus one per payment
    /// of this spell's linked multikicker cost.
    OnePlusKicks,
    /// D-844. The sum of the chosen mana values must not
    /// exceed this amount. A separate count limit may apply.
    TotalManaValue {
        limit: TargetManaLimit,
        max: Option<u8>,
    },
    /// D-1009. Divide up to one counter per life gained this turn.
    /// The target count and the shares are announced together.
    UpToLifeGained,
    /// CR 601.2c. One printed target slot repeated up to a
    /// fixed maximum, including zero when legal targets exist.
    UpToFixed(u8),
    /// CR 601.2c, 608.2b. Any number of creatures sharing their
    /// current toughness. Recheck only the remaining legal targets.
    EqualToughness,
    /// CR 601.2c, 608.2b. Any number of tapped creatures,
    /// each controlled by a different player.
    DistinctControllers,
    /// CR 601.2c. One mandatory target per player, including you.
    EachPlayer,
    /// CR 601.2c–d. Divide the greatest power among creatures
    /// you control before paying costs.
    UpToGreatestPower,
    /// CR 201.2b. Each creature card in this graveyard
    /// must have a name distinct from the other targets.
    DifferentNamesUpTo(u8),
    /// CR 601.2c, 602.2b. Count at target announcement.
    UpToArtifactsOfType(ArtifactType),
    /// D-1778. Any number of creature cards with total
    /// power no greater than this fixed limit.
    TotalPower(u32),
    /// CR 603.3d. One pool of targets limited by the current
    /// number of opponents, with no assignments by player.
    UpToOpponentCount,
    /// D-1809. Count permanents of one type controlled by the
    /// ability's controller when announcing the division.
    UpToControlledType(CardType),
    /// D-2126. Twice the announced X, with no minimum.
    UpToTwiceX,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum TargetManaLimit {
    Fixed(u32),
    /// The amount remembered by a reflexive trigger.
    TriggeringAmount,
    /// CR 107.3m. The X announced for the entering permanent.
    EntryX,
}

impl VariableTargets {
    pub fn mana_limit(self, trigger_amount: u32, x: u32) -> Option<u32> {
        match self {
            Self::TotalManaValue { limit, .. } => Some(match limit {
                TargetManaLimit::Fixed(n) => n,
                TargetManaLimit::TriggeringAmount => trigger_amount,
                TargetManaLimit::EntryX => x,
            }),
            _ => None,
        }
    }

    /// A separate slot per eligible player. Some(true) means
    /// every slot requires a target, Some(false) allows skipping.
    pub fn per_seat(self) -> Option<bool> {
        match self {
            Self::PerOpponent { required } => Some(required),
            Self::PerPlayer => Some(false),
            Self::EachPlayer => Some(true),
            _ => None,
        }
    }

    /// The announced limit is X, the amount of an earlier
    /// sacrifice, or the number of multikicker payments.
    pub fn bounds(self, announced: u32, legal: usize) -> (usize, usize) {
        let x = announced as usize;
        match self {
            Self::OnePlusKicks => {
                let count = x.saturating_add(1);
                (count, count.min(legal))
            }
            Self::ExactlyX => (x, x.min(legal)),
            Self::UpToTwiceX => (0, x.saturating_mul(2).min(legal)),
            Self::UpToX
            | Self::UpToTriggeringAmount
            | Self::UpToLifeGained
            | Self::UpToArtifactsOfType(_)
            | Self::UpToGreatestPower
            | Self::UpToControlledType(_)
            | Self::UpToOpponentCount => (0, x.min(legal)),
            Self::AnyNumber
            | Self::DifferentManaValuesUpToX
            | Self::EqualToughness
            | Self::DistinctControllers
            | Self::TotalPower(_) => (0, legal),
            Self::UpToFixed(n) | Self::DifferentNamesUpTo(n) => (0, legal.min(usize::from(n))),
            Self::TotalManaValue { max, .. } => {
                (0, max.map_or(legal, |n| legal.min(usize::from(n))))
            }
            Self::OneOrMore => (1, legal),
            // Called on one opponent's options at a time.
            Self::PerOpponent { required } => (usize::from(required), legal.min(1)),
            Self::PerPlayer => (0, legal.min(1)),
            Self::EachPlayer => (1, legal.min(1)),
        }
    }
}

/// One announced total divided among targets (CR 601.2d).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Division {
    pub kind: DivisionKind,
    /// Base amount. For a variable division this is one per life
    /// gained (UpToLifeGained) or per announced unit (UpToX).
    pub total: u32,
    /// D-733. Divide X units of the base total, doubled once X
    /// reaches this threshold. Never double the individual shares.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub double_at_x: Option<u32>,
}

impl Division {
    pub fn amount(self, x: u32) -> u32 {
        match self.double_at_x {
            None => self.total,
            Some(n) => self
                .total
                .saturating_mul(x)
                .saturating_mul(if x >= n { 2 } else { 1 }),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum DivisionKind {
    Damage,
    Counters(CounterKind),
    Prevention,
}

impl DivisionKind {
    /// Each target receives its part of a single simultaneous event.
    pub fn share(self, slot: u8, amount: u32) -> Effect {
        match self {
            Self::Damage => Effect::DealDamage {
                to: TargetRef::Target(slot),
                by: DamageBy::This,
                amount: Amount::Fixed(amount),
            },
            Self::Counters(kind) => Effect::PutCounters {
                what: ObjRef::Target(slot),
                kind,
                count: Amount::Fixed(amount),
            },
            Self::Prevention => Effect::PreventNext {
                to: TargetRef::Target(slot),
                amount,
            },
        }
    }
}

impl Mode {
    /// D-2800. The spell's announced X belongs to token creation.
    /// Read the player's actual permanents after all replacements,
    /// rebinding the resolution frame's X for the second instruction.
    pub fn tokens_then_shrink(token: &str, kind: CreatureType) -> Self {
        let n = Amount::Count(Selector {
            controller: Who::You,
            subtypes: alloc::vec![kind.name().into()],
            ..Selector::default()
        });
        let penalty = Box::new(Signed {
            negative: true,
            amount: Amount::X,
        });
        Self {
            targets: alloc::vec![TargetFilter::Player, TargetFilter::Creature],
            groups: alloc::vec![TargetGroup {
                first: 1,
                count: 1,
                min: 0,
                one_graveyard: false,
                division: None,
                variable: None,
                pair: None,
            }],
            effect: Effect::Seq(alloc::vec![
                Effect::CreateToken {
                    token: token.into(),
                    count: Amount::X,
                    who: PlayerRef::Target(0)
                },
                Effect::SetX(Amount::ForTargetedPlayer(Box::new(n))),
                // CR 608.2b. No player information is available when
                // the first target has become illegal.
                Effect::If {
                    test: Condition::Compare {
                        amount: Amount::X,
                        cmp: Cmp::AtLeast,
                        n: 1
                    },
                    then: Box::new(Effect::Apply {
                        what: ObjRef::Target(1),
                        effects: alloc::vec![ContinuousEffect::ModifyPTBy {
                            power: penalty.clone(),
                            toughness: penalty
                        }],
                        until_end_of_turn: true,
                    }),
                },
            ]),
        }
    }

    /// Only this complete sequence permits the targeted count to
    /// use a second, optional creature target (CR 601.2c).
    pub fn tokens_then_shrink_parts(&self) -> Option<(&str, CreatureType)> {
        let Effect::Seq(steps) = &self.effect else {
            return None;
        };
        let [
            Effect::CreateToken { token, .. },
            Effect::SetX(Amount::ForTargetedPlayer(count)),
            _,
        ] = steps.as_slice()
        else {
            return None;
        };
        let Amount::Count(cards) = count.as_ref() else {
            return None;
        };
        let [name] = cards.subtypes.as_slice() else {
            return None;
        };
        let kind = CreatureType::named(name)?;
        (*self == Self::tokens_then_shrink(token, kind)).then_some((token, kind))
    }

    /// CR 707.9b,d. Fix the name, add legendary, replace card
    /// types and subtypes, and preserve any other supertypes.
    pub fn copy_creature_until_your_turn(name: &str, kinds: &[String]) -> Option<Self> {
        let (first, rest) = kinds.split_first()?;
        let first = CreatureType::named(first)?;
        if name.is_empty() || rest.iter().any(|s| !is_creature_type(s)) {
            return None;
        }
        let mut except = alloc::vec![
            CopyExcept::SetName(name.into()),
            CopyExcept::Legendary,
            CopyExcept::CreatureOnly(first),
        ];
        if !rest.is_empty() {
            except.push(CopyExcept::AddTypes {
                card_types: Vec::new(),
                subtypes: rest.to_vec(),
            });
        }
        Some(Self {
            targets: alloc::vec![TargetFilter::CreatureOrGraveyardCreature],
            groups: alloc::vec![TargetGroup {
                first: 0,
                count: 1,
                min: 0,
                one_graveyard: false,
                division: None,
                variable: None,
                pair: None,
            }],
            effect: Effect::BecomeCopyUntilYourTurn { except },
        })
    }

    /// CR 400.7j, 508.5. Count actual land cards in graveyards
    /// after the attacker's controller and the defender each act.
    pub fn discard_or_sacrifice_for_lands() -> Self {
        Self {
            targets: Vec::new(),
            groups: Vec::new(),
            effect: Effect::Seq(alloc::vec![
                Effect::Note(Box::new(Effect::DiscardOrSacrificeWithDefender)),
                Effect::Draw {
                    who: PlayerRef::You,
                    amount: Amount::NotedInGraveyard(Some(CardType::Land)),
                },
            ]),
        }
    }

    /// D-2728. An ordered effect on any number of players, creatures
    /// and planeswalkers. The same set of exiled cards is playable
    /// through the end of the spell controller's next turn.
    pub fn exile_top_for_target_damage(permission: u16) -> Self {
        Self {
            targets: alloc::vec![TargetFilter::PlayerOr(alloc::vec![Selector {
                types: alloc::vec![CardType::Creature, CardType::Planeswalker],
                ..Default::default()
            }])],
            groups: alloc::vec![TargetGroup {
                first: 0,
                min: 0,
                count: 1,
                one_graveyard: false,
                division: None,
                variable: Some(VariableTargets::AnyNumber),
                pair: None,
            }],
            effect: Effect::Seq(alloc::vec![
                Effect::Note(Box::new(Effect::ExileTopForTargetDamage)),
                Effect::Lasting {
                    abilities: alloc::vec![permission],
                    about: Some(ObjRef::Noted),
                    until_end_of_turn: false,
                    while_source: false,
                    until_your_next_turn: true,
                    until_your_turn_begins: false,
                    until_your_next_end_step: false,
                }
            ]),
        }
    }

    /// CR 608.2c,d, 609.3. Only the opponent is targeted. They
    /// choose once from each current public pool, in order.
    pub fn opponent_exiles_in_sequence() -> Self {
        let choose = |from, filter| Effect::ChooseCards {
            who: PlayerRef::Target(0),
            from,
            cards: alloc::vec![filter],
            count: Amount::Fixed(1),
            must: true,
            to: CardDest::Exile,
            reveal: false,
            shuffle: false,
            optional: false,
            share_land_type: false,
            selection: None,
            by: Picker::Owner,
            shown: HandShown::No,
            search_also: Vec::new(),
            from_all: false,
            gain_control: false,
        };
        let creature = Selector {
            types: alloc::vec![CardType::Creature],
            token: Some(false),
            ..Selector::default()
        };
        let nonland = Selector {
            not_types: alloc::vec![CardType::Land],
            ..Selector::default()
        };
        Self {
            targets: alloc::vec![TargetFilter::Opponent],
            groups: Vec::new(),
            effect: Effect::Imprint(Box::new(Effect::Seq(alloc::vec![
                choose(CardZone::Battlefield, creature),
                choose(CardZone::Graveyard, nonland)
            ]))),
        }
    }

    /// CR 611.2c. Use the controller's opponents as this resolves.
    pub fn grant_damage_to_caster(index: u16) -> Self {
        Self {
            targets: Vec::new(),
            groups: Vec::new(),
            effect: Effect::ApplyAll {
                affected: Selector {
                    controller: Who::Opponent,
                    ..Default::default()
                },
                effects: alloc::vec![ContinuousEffect::GrantAbilities(alloc::vec![index])],
                until_end_of_turn: true,
            },
        }
    }

    /// CR 400.7h, 603.7e. Both parts bind to the same legal target
    /// on resolution. The permission need not be the one used to cast.
    pub fn graveyard_cast_with_activations(permission: u16, watch: u16) -> Self {
        Self {
            targets: alloc::vec![TargetFilter::CardInGraveyard {
                whose: Who::Any,
                cards: Selector {
                    types: alloc::vec![CardType::Creature],
                    ..Default::default()
                },
            }],
            groups: Vec::new(),
            effect: Effect::Seq(alloc::vec![
                Effect::Lasting {
                    abilities: alloc::vec![permission],
                    about: Some(ObjRef::Target(0)),
                    until_end_of_turn: true,
                    while_source: false,
                    until_your_next_turn: false,
                    until_your_turn_begins: false,
                    until_your_next_end_step: false,
                },
                Effect::DelayedTrigger {
                    ability: watch,
                    window: DelayWindow::ThisTurn,
                    player: None,
                    amount: None,
                    objects: Some(ObjRef::Target(0)),
                    one: true,
                    every_time: false,
                },
            ]),
        }
    }

    /// CR 603.3d, 608.2b. The event supplies the graveyard
    /// and upper bound. Both rewards use the actual exile result.
    pub fn exile_after_damage(kind: CounterKind) -> Self {
        Self {
            targets: alloc::vec![TargetFilter::EventPlayersGraveyard {
                cards: Selector::default(),
                defender: false
            }],
            groups: alloc::vec![TargetGroup {
                first: 0,
                count: 1,
                min: 0,
                one_graveyard: false,
                division: None,
                variable: Some(VariableTargets::UpToTriggeringAmount),
                pair: None,
            }],
            effect: Effect::Seq(alloc::vec![
                Effect::Note(Box::new(Effect::EachTarget(Box::new(Effect::Exile {
                    what: ObjRef::Target(0)
                })))),
                Effect::PutCounters {
                    what: ObjRef::This,
                    kind,
                    count: Amount::Noted(alloc::vec![Selector {
                        types: alloc::vec![CardType::Creature],
                        ..Default::default()
                    }])
                },
                Effect::GainLife {
                    who: PlayerRef::You,
                    amount: Amount::Noted(alloc::vec![Selector {
                        not_types: alloc::vec![CardType::Creature],
                        ..Default::default()
                    }])
                }
            ]),
        }
    }

    /// CR 400.7j, 608.2c, 701.24c. The exile result supplies
    /// the cards to mark. The loss check sees all marked cards.
    pub fn mark_exile_and_shuffle_source(kind: CounterKind, at_least: u32) -> Self {
        Self {
            targets: alloc::vec![TargetFilter::DamagedPlayersCreature],
            groups: Vec::new(),
            effect: Effect::Seq(alloc::vec![
                Effect::Note(Box::new(Effect::Exile {
                    what: ObjRef::Target(0)
                })),
                Effect::PutCounters {
                    what: ObjRef::Noted,
                    kind,
                    count: Amount::Fixed(1)
                },
                Effect::If {
                    test: Condition::TriggeringPlayerOwnsMarkedExile { kind, at_least },
                    then: Box::new(Effect::LoseGame {
                        who: PlayerRef::TriggeringPlayer,
                        at_life: None
                    }),
                },
                Effect::PutInto {
                    what: ObjRef::This,
                    to: CardDest::LibraryTop,
                    shuffle: true,
                    controller: None,
                    counters: Vec::new(),
                    transformed: false,
                    below: 0,
                    entering: Vec::new()
                },
            ]),
        }
    }

    pub fn marked_exile_loss(&self) -> Option<(CounterKind, u32)> {
        if self.targets != [TargetFilter::DamagedPlayersCreature] {
            return None;
        }
        let Effect::Seq(steps) = &self.effect else {
            return None;
        };
        let [
            _,
            _,
            Effect::If {
                test: Condition::TriggeringPlayerOwnsMarkedExile { kind, at_least },
                ..
            },
            _,
        ] = steps.as_slice()
        else {
            return None;
        };
        (*at_least > 0 && *self == Self::mark_exile_and_shuffle_source(*kind, *at_least))
            .then_some((*kind, *at_least))
    }

    pub fn damage_exile_counter(&self) -> Option<CounterKind> {
        if self.variable_targets() != Some(VariableTargets::UpToTriggeringAmount) {
            return None;
        }
        let Effect::Seq(effects) = &self.effect else {
            return None;
        };
        let [
            Effect::Note(_),
            Effect::PutCounters { kind, .. },
            Effect::GainLife { .. },
        ] = effects.as_slice()
        else {
            return None;
        };
        (*self == Self::exile_after_damage(*kind)).then_some(*kind)
    }

    /// CR 601.2c, 602.2b. One group of creatures you control,
    /// with the number of targets bound on announcement.
    fn controlled_creatures(bound: VariableTargets, effect: Effect) -> Self {
        Self {
            targets: alloc::vec![TargetFilter::Permanent(alloc::vec![Selector {
                types: alloc::vec![CardType::Creature],
                controller: Who::You,
                ..Default::default()
            }])],
            groups: alloc::vec![TargetGroup {
                first: 0,
                count: 1,
                min: 0,
                one_graveyard: false,
                division: None,
                variable: Some(bound),
                pair: None
            }],
            effect,
        }
    }

    /// CR 701.50c. Exactly X legal targets at announcement.
    pub fn connive_then_phase() -> Self {
        Self::controlled_creatures(VariableTargets::ExactlyX, Effect::ConniveThenPhase)
    }

    pub fn power_and_indestructible(kind: ArtifactType) -> Self {
        Self::controlled_creatures(
            VariableTargets::UpToArtifactsOfType(kind),
            Effect::EachTarget(Box::new(Effect::Apply {
                what: ObjRef::Target(0),
                effects: alloc::vec![
                    ContinuousEffect::ModifyPT(1, 0),
                    ContinuousEffect::AddKeywords(alloc::vec![Keyword::Indestructible])
                ],
                until_end_of_turn: true,
            })),
        )
    }

    pub fn power_and_indestructible_type(&self) -> Option<ArtifactType> {
        let VariableTargets::UpToArtifactsOfType(kind) = self.variable_targets()? else {
            return None;
        };
        (*self == Self::power_and_indestructible(kind)).then_some(kind)
    }

    /// CR 608.2b–c. The same optional group of lands receives
    /// both instructions, even if some were already untapped.
    pub fn untap_land_animation(&self) -> Option<(u8, &[String], i32, i32)> {
        let VariableTargets::UpToFixed(limit @ 2..) = self.variable_targets()? else {
            return None;
        };
        let [TargetFilter::Permanent(filters)] = self.targets.as_slice() else {
            return None;
        };
        if !matches!(filters.as_slice(), [s] if s.types == [CardType::Land]) {
            return None;
        }
        let Effect::Seq(parts) = &self.effect else {
            return None;
        };
        let [Effect::EachTarget(first), Effect::EachTarget(last)] = parts.as_slice() else {
            return None;
        };
        if !matches!(
            **first,
            Effect::Untap {
                what: ObjRef::Target(0)
            }
        ) {
            return None;
        }
        let (types, p, t) = last.creature_animation()?;
        Some((limit, types, p, t))
    }

    /// CR 509.1b, 611.2c. Grant haste to the legal group together.
    /// Each surviving target also gets an independent blocking restriction.
    pub fn haste_and_evasion(kind: ArtifactType, rule: u16) -> Self {
        let each = |e| Effect::EachTarget(Box::new(e));
        Self::controlled_creatures(
            VariableTargets::UpToArtifactsOfType(kind),
            Effect::Seq(alloc::vec![
                each(Effect::Apply {
                    what: ObjRef::Target(0),
                    effects: alloc::vec![ContinuousEffect::AddKeywords(alloc::vec![
                        Keyword::Haste
                    ])],
                    until_end_of_turn: true
                }),
                each(Effect::Lasting {
                    about: Some(ObjRef::Target(0)),
                    abilities: alloc::vec![rule],
                    until_end_of_turn: true,
                    while_source: false,
                    until_your_next_turn: false,
                    until_your_turn_begins: false,
                    until_your_next_end_step: false
                }),
            ]),
        )
    }

    pub fn haste_and_evasion_rule(&self) -> Option<(ArtifactType, u16)> {
        let VariableTargets::UpToArtifactsOfType(kind) = self.variable_targets()? else {
            return None;
        };
        let Effect::Seq(steps) = &self.effect else {
            return None;
        };
        let Effect::EachTarget(last) = steps.last()? else {
            return None;
        };
        let Effect::Lasting { abilities, .. } = last.as_ref() else {
            return None;
        };
        let [rule] = abilities.as_slice() else {
            return None;
        };
        (*self == Self::haste_and_evasion(kind, *rule)).then_some((kind, *rule))
    }

    /// CR 400.7j. The condition follows the single card returned by
    /// the first instruction, in its new zone.
    pub fn returned_condition(&self) -> Option<&Condition> {
        let Effect::Seq(parts) = &self.effect else {
            return None;
        };
        let [
            Effect::Note(first),
            Effect::If {
                test:
                    test @ Condition::Is {
                        what: ObjRef::Noted,
                        ..
                    },
                ..
            },
        ] = parts.as_slice()
        else {
            return None;
        };
        (self.groups.is_empty()
            && matches!(
                self.targets.as_slice(),
                [TargetFilter::CardInGraveyard { .. }]
            )
            && matches!(
                **first,
                Effect::ReturnToBattlefield {
                    what: ObjRef::Target(0)
                }
            ))
        .then_some(test)
    }

    /// D-2185. Choosing no target is different from having an
    /// illegal target when the spell would resolve.
    pub fn return_for_energy(grant: u32) -> Self {
        Self {
            targets: alloc::vec![TargetFilter::CardInGraveyard {
                cards: Selector {
                    types: alloc::vec![CardType::Artifact, CardType::Creature],
                    ..Selector::default()
                },
                whose: Who::You
            }],
            groups: alloc::vec![TargetGroup {
                first: 0,
                count: 1,
                min: 0,
                one_graveyard: false,
                division: None,
                variable: None,
                pair: None,
            }],
            effect: Effect::ReturnForEnergy { grant },
        }
    }

    /// CR 701.23, 701.24, 608.2g. Bind the public exile group once.
    /// Return the opponent's choice, then cast from the remainder.
    pub fn search_distinct_then_cast() -> Self {
        let search = Effect::ChooseCards {
            who: PlayerRef::You,
            from: CardZone::Library,
            cards: alloc::vec![Selector {
                color_count: Some(ColorCount::Monocolored),
                ..Selector::default()
            }],
            count: Amount::Fixed(3),
            must: false,
            to: CardDest::Exile,
            reveal: false,
            shuffle: false,
            optional: false,
            share_land_type: false,
            selection: Some(CardSelectionRule::DifferentNames),
            by: Picker::Owner,
            shown: HandShown::No,
            search_also: Vec::new(),
            from_all: false,
            gain_control: false,
        };
        Self {
            targets: Vec::new(),
            groups: Vec::new(),
            effect: Effect::Seq(alloc::vec![
                Effect::Note(Box::new(search)),
                Effect::ChooseOpponent(OpponentAction::ShuffleNotedExile),
                Effect::PlayNow {
                    from: PlaySource::Objects(ObjRef::Noted),
                    cast_only: true,
                    spells: Vec::new(),
                    free: true,
                    optional: true,
                    count: None,
                },
                Effect::ExileResolvingSpell,
            ]),
        }
    }

    /// D-2713. Each opponent's optional search and tapped entry
    /// finish before the next offer. Shuffle all searchers at the end.
    pub fn share_basic_lands(limit: u32) -> Self {
        Self {
            targets: Vec::new(),
            groups: Vec::new(),
            effect: Effect::ChooseCards {
                who: PlayerRef::EachOpponent,
                from: CardZone::Library,
                cards: alloc::vec![Selector {
                    types: alloc::vec![CardType::Land],
                    supertypes: alloc::vec![Supertype::Basic],
                    ..Selector::default()
                }],
                count: Amount::Fixed(limit),
                must: false,
                to: CardDest::Battlefield { tapped: true },
                reveal: false,
                shuffle: true,
                optional: true,
                share_land_type: false,
                selection: Some(CardSelectionRule::GiveOneLand),
                by: Picker::Owner,
                shown: HandShown::No,
                search_also: Vec::new(),
                from_all: false,
                gain_control: false,
            },
        }
    }

    /// CR 608.2d, 707.12. Pick a player, who exiles a spell card.
    /// The trigger's controller may cast its copy immediately.
    pub fn random_graveyard_copy() -> Self {
        let choose = Effect::ChooseCards {
            who: PlayerRef::Each,
            from: CardZone::Graveyard,
            cards: alloc::vec![Selector {
                types: alloc::vec![CardType::Instant, CardType::Sorcery],
                ..Selector::default()
            }],
            count: Amount::Fixed(1),
            must: true,
            to: CardDest::Exile,
            reveal: false,
            shuffle: false,
            optional: false,
            share_land_type: false,
            selection: Some(CardSelectionRule::RandomPlayer),
            by: Picker::Owner,
            shown: HandShown::No,
            search_also: Vec::new(),
            from_all: false,
            gain_control: false,
        };
        let play = Effect::PlayNow {
            from: PlaySource::ExiledCopy,
            cast_only: true,
            spells: Vec::new(),
            free: true,
            optional: true,
            count: Some(1),
        };
        Self {
            targets: Vec::new(),
            groups: Vec::new(),
            effect: Effect::Seq(alloc::vec![Effect::Note(Box::new(choose)), play]),
        }
    }

    /// CR 615.1a. Remember only the targeted spell object. Its
    /// copies and creatures dealing damage at its instruction differ.
    pub fn prevent_spell_damage(index: u16) -> Self {
        Self {
            targets: alloc::vec![TargetFilter::SpellMatching(Selector {
                types: alloc::vec![CardType::Instant, CardType::Sorcery],
                ..Selector::default()
            })],
            groups: Vec::new(),
            effect: Effect::Lasting {
                abilities: alloc::vec![index],
                about: Some(ObjRef::Target(0)),
                until_end_of_turn: true,
                while_source: false,
                until_your_next_turn: false,
                until_your_turn_begins: false,
                until_your_next_end_step: false,
            },
        }
    }

    pub fn spell_damage_prevention(&self) -> Option<u16> {
        if let Effect::Lasting { abilities, .. } = &self.effect
            && let [index] = abilities.as_slice()
            && *self == Self::prevent_spell_damage(*index)
        {
            Some(*index)
        } else {
            None
        }
    }

    /// D-1445. Only an instant or sorcery spell may be offered.
    pub fn offer_spell_copies() -> Self {
        Self::target_instant_or_sorcery(Effect::OfferSpellCopies)
    }

    /// CR 115.1a. Both a copy offer and a vote on a spell
    /// use exactly one announced instant or sorcery spell.
    pub fn target_instant_or_sorcery(effect: Effect) -> Self {
        Self {
            targets: alloc::vec![TargetFilter::SpellMatching(Selector {
                types: alloc::vec![CardType::Instant, CardType::Sorcery],
                ..Selector::default()
            })],
            groups: Vec::new(),
            effect,
        }
    }
    /// CR 608.2b,g, 707.12. Exile both legal cards together, then
    /// make the copies before casting them in the chosen order.
    pub fn copy_targeted_graveyard_spells() -> Self {
        let target = |whose| TargetFilter::CardInGraveyard {
            whose,
            cards: Selector {
                types: alloc::vec![CardType::Instant, CardType::Sorcery],
                ..Selector::default()
            },
        };
        Self {
            targets: alloc::vec![target(Who::You), target(Who::Opponent)],
            groups: Vec::new(),
            effect: Effect::Seq(alloc::vec![
                Effect::Note(Box::new(Effect::Exile {
                    what: ObjRef::TargetedGraveyardCards
                })),
                Effect::PlayNow {
                    from: PlaySource::ExiledCopies,
                    cast_only: true,
                    spells: Vec::new(),
                    optional: false,
                    free: true,
                    count: None,
                },
                Effect::ThisSpellTo {
                    to: CardDest::Exile,
                    shuffle: false
                }
            ]),
        }
    }

    /// D-1549. Two occurrences of "target", each independently
    /// optional. X constrains each card before it becomes a spell.
    pub fn graveyard_pair(exile: u16) -> Self {
        let target = |kind| TargetFilter::CardInGraveyard {
            whose: Who::You,
            cards: Selector {
                types: alloc::vec![kind],
                mana_value_at_most: Some(Box::new(Amount::X)),
                ..Selector::default()
            },
        };
        let group = |first| TargetGroup {
            first,
            min: 0,
            count: 1,
            one_graveyard: false,
            variable: None,
            pair: None,
            division: None,
        };
        Self {
            targets: alloc::vec![target(CardType::Instant), target(CardType::Sorcery)],
            groups: alloc::vec![group(0), group(1)],
            effect: Effect::PlayNow {
                from: PlaySource::GraveyardPair { exile },
                cast_only: true,
                spells: Vec::new(),
                free: true,
                optional: true,
                count: None,
            },
        }
    }

    /// CR 608.2g. Cast a spell of the specified types from your
    /// graveyard at its normal price. Only an instant or sorcery
    /// has its move to the graveyard replaced.
    pub fn paid_graveyard_cast(&self) -> Option<u16> {
        let Effect::PlayNow {
            from: PlaySource::GraveyardSpell { exile },
            cast_only: true,
            free: false,
            optional: true,
            count: Some(1),
            spells,
        } = &self.effect
        else {
            return None;
        };
        let [filter] = spells.as_slice() else {
            return None;
        };
        (self.targets.is_empty()
            && self.groups.is_empty()
            && filter.types.contains(&CardType::Instant)
            && filter.types.contains(&CardType::Sorcery)
            && filter
                .types
                .iter()
                .all(|ty| CardType::SPELL_TYPES.contains(ty))
            && *filter
                == Selector {
                    types: filter.types.clone(),
                    ..Default::default()
                })
        .then_some(*exile)
    }

    /// D-1530. The mana value restricts the graveyard target, not
    /// the proposed spell. Pay for the actual cast, including any X.
    pub fn paid_loyalty_recast(&self) -> Option<u16> {
        let Effect::PlayNow {
            from: PlaySource::GraveyardTargets { exile },
            cast_only: true,
            free: false,
            optional: true,
            count: Some(1),
            spells,
        } = &self.effect
        else {
            return None;
        };
        let [
            TargetFilter::CardInGraveyard {
                whose: Who::You,
                cards,
            },
        ] = self.targets.as_slice()
        else {
            return None;
        };
        (self.groups.is_empty()
            && spells.is_empty()
            && *cards
                == Selector {
                    types: alloc::vec![CardType::Instant, CardType::Sorcery],
                    mana_value_max: Some(3),
                    ..Selector::default()
                })
        .then_some(*exile)
    }

    /// CR 608.2c–d. A mandatory choice after the preceding surveil,
    /// then a permission concerning just that card.
    pub fn chosen_graveyard_spell(&self) -> Option<u16> {
        if !self.targets.is_empty() || !self.groups.is_empty() {
            return None;
        }
        let Effect::Seq(steps) = &self.effect else {
            return None;
        };
        let [
            Effect::Surveil {
                who: PlayerRef::You,
                amount: Amount::Fixed(1..),
            },
            Effect::Note(pick),
            Effect::Lasting {
                about: Some(ObjRef::Noted),
                abilities,
                until_end_of_turn: true,
                while_source: false,
                until_your_next_turn: false,
                until_your_turn_begins: false,
                until_your_next_end_step: false,
            },
        ] = steps.as_slice()
        else {
            return None;
        };
        let [ability] = abilities.as_slice() else {
            return None;
        };
        (**pick == Effect::graveyard_spell_choice()).then_some(*ability)
    }

    /// CR 702.6e. This equip variant has one mandatory target.
    pub fn equips_planeswalker(&self) -> bool {
        self.groups.is_empty()
            && self.effect == Effect::EquipPlaneswalker
            && matches!(self.targets.as_slice(), [TargetFilter::Permanent(filters)] if filters.as_slice() == [Selector {
                types: alloc::vec![CardType::Planeswalker],
                controller: Who::You,
                ..Selector::default()
            }])
    }

    /// D-1596. Only the graveyard cards from this discard event
    /// can pay for the permission. The subsequent effect sees the
    /// new exile object, never the original group.
    pub fn exile_discard_rule(&self) -> Option<u16> {
        if self.targets.is_empty()
            && self.groups.is_empty()
            && let Effect::Seq(parts) = &self.effect
            && let [
                Effect::Note(choice),
                Effect::Lasting {
                    abilities,
                    about: Some(ObjRef::Noted),
                    until_end_of_turn: true,
                    while_source: false,
                    until_your_next_turn: false,
                    until_your_turn_begins: false,
                    until_your_next_end_step: false,
                },
            ] = parts.as_slice()
            && let [rule] = abilities.as_slice()
            && let Effect::ChooseCards {
                who: PlayerRef::You,
                from: CardZone::Graveyard,
                cards,
                count: Amount::Fixed(1),
                must: false,
                to: CardDest::Exile,
                reveal: false,
                shuffle: false,
                optional: false,
                share_land_type: false,
                selection: None,
                by: Picker::Owner,
                shown: HandShown::No,
                from_all: false,
                gain_control: false,
                search_also,
            } = choice.as_ref()
            && search_also.is_empty()
            && cards
                == &[Selector {
                    noted: Some(true),
                    ..Selector::default()
                }]
        {
            Some(*rule)
        } else {
            None
        }
    }

    /// D-1414. A fixed reward for destroying a creature you controlled
    /// among at most one target per player.
    pub fn destroy_each_player_reward(&self) -> Option<u32> {
        if self.variable_targets() == Some(VariableTargets::PerPlayer)
            && self.targets == [TargetFilter::Creature]
            && let Effect::Seq(steps) = &self.effect
            && let [
                Effect::Note(batch),
                Effect::If {
                    test:
                        Condition::Compare {
                            amount: Amount::Noted(group),
                            cmp: Cmp::AtLeast,
                            n: 1,
                        },
                    then,
                },
            ] = steps.as_slice()
            && let Effect::EachTarget(inner) = batch.as_ref()
            && matches!(
                inner.as_ref(),
                Effect::Destroy {
                    what: ObjRef::Target(0)
                }
            )
            && group.as_slice()
                == [Selector {
                    types: alloc::vec![CardType::Creature],
                    controller: Who::You,
                    ..Default::default()
                }]
            && let Effect::PutCounters {
                what: ObjRef::This,
                kind: CounterKind::PlusOne,
                count: Amount::Fixed(n @ 1..),
            } = then.as_ref()
        {
            return Some(*n);
        }
        None
    }

    /// CR 400.7j, 122.6. The counter enters with the permanent.
    /// A replacement may prevent either part.
    pub fn return_with_goad(kind: CounterKind, rules: [u16; 3]) -> Self {
        Self {
            targets: alloc::vec![TargetFilter::CardInGraveyard {
                whose: Who::Opponent,
                cards: Selector {
                    types: alloc::vec![CardType::Creature],
                    ..Selector::default()
                }
            }],
            groups: Vec::new(),
            effect: Effect::Seq(alloc::vec![
                Effect::Note(Box::new(Effect::PutInto {
                    what: ObjRef::Target(0),
                    to: CardDest::Battlefield { tapped: false },
                    shuffle: false,
                    controller: None,
                    counters: alloc::vec![(kind, 1)],
                    transformed: false,
                    below: 0,
                    entering: Vec::new(),
                })),
                Effect::GoadWhileCounter { kind, rules },
            ]),
        }
    }

    /// D-1831. The card must enter before receiving its ability.
    /// Retain the particular new object through entry replacements.
    pub fn return_attacking_with(grant: u16) -> Self {
        Self {
            targets: alloc::vec![TargetFilter::CardInGraveyard {
                cards: Selector {
                    types: alloc::vec![CardType::Creature],
                    ..Selector::default()
                },
                whose: Who::You,
            }],
            groups: Vec::new(),
            effect: Effect::Seq(alloc::vec![
                Effect::Note(Box::new(Effect::PutInto {
                    what: ObjRef::Target(0),
                    to: CardDest::BattlefieldAttacking {
                        fixed_defender: false
                    },
                    shuffle: false,
                    controller: None,
                    counters: Vec::new(),
                    transformed: false,
                    below: 0,
                    entering: Vec::new(),
                })),
                Effect::Apply {
                    what: ObjRef::Noted,
                    effects: alloc::vec![ContinuousEffect::GrantAbilities(alloc::vec![grant])],
                    until_end_of_turn: false,
                },
            ]),
        }
    }

    /// CR 508.4. The graveyard and the defender must refer to
    /// the same damage recipient. The attacking player controls
    /// the permanent, even though the defender owns it.
    pub fn returns_attacking_damaged_player(&self) -> bool {
        matches!(&self.effect,Effect::PutInto {
            what:ObjRef::Target(0),
            to:CardDest::BattlefieldAttacking {fixed_defender:true},
            shuffle:false, controller:Some(PlayerRef::You),
            counters, transformed:false, below:0, entering,
        } if counters.is_empty() && entering.is_empty())
            && matches!(self.targets.as_slice(),
                [TargetFilter::EventPlayersGraveyard { cards, defender:false }]
                if *cards == Selector { types:alloc::vec![CardType::Creature], ..Default::default() })
            && matches!(
                self.groups.as_slice(),
                [TargetGroup {
                    first: 0,
                    count: 1,
                    min: 0,
                    one_graveyard: false,
                    division: None,
                    variable: None,
                    pair: None
                }]
            )
    }

    pub fn returning_attacker_grant(&self) -> Option<u16> {
        if let Effect::Seq(steps) = &self.effect
            && let [Effect::Note(_), Effect::Apply { effects, .. }] = steps.as_slice()
            && let [ContinuousEffect::GrantAbilities(list)] = effects.as_slice()
            && let [grant] = list.as_slice()
            && *self == Self::return_attacking_with(*grant)
        {
            Some(*grant)
        } else {
            None
        }
    }

    /// D-1398. Both clauses target cards in your graveyard.
    /// An Aura need not be able to enchant the creature to be targeted.
    pub fn return_with_attachments(max: u8) -> Option<Self> {
        if max == 0 || max == u8::MAX {
            return None;
        }
        let mut targets = alloc::vec![TargetFilter::CardInGraveyard {
            cards: Selector {
                types: alloc::vec![CardType::Creature],
                ..Selector::default()
            },
            whose: Who::You,
        }];
        targets.resize(
            1 + usize::from(max),
            TargetFilter::CardInGraveyard {
                cards: Selector {
                    subtypes: alloc::vec!["Aura".into(), "Equipment".into()],
                    ..Selector::default()
                },
                whose: Who::You,
            },
        );
        Some(Self {
            targets,
            groups: alloc::vec![TargetGroup {
                first: 1,
                count: max,
                min: 0,
                one_graveyard: false,
                division: None,
                variable: None,
                pair: None
            }],
            effect: Effect::ReturnWithAttachments,
        })
    }

    /// CR 115, 611.2b. The ability is the only optional target.
    pub fn counter_and_suppress() -> Self {
        Self {
            targets: alloc::vec![TargetFilter::AbilityOnStack {
                activated: true,
                triggered: true,
                yours: false,
                from_cards: false,
            }],
            groups: alloc::vec![TargetGroup {
                first: 0,
                min: 0,
                count: 1,
                one_graveyard: false,
                division: None,
                variable: None,
                pair: None,
            }],
            effect: Effect::CounterAndSuppress,
        }
    }

    /// D-2181. These instructions refer to one group of cards in
    /// graveyards. The first instruction deals damage before any move.
    pub fn damage_before_graveyard_return(&self) -> bool {
        self.variable_targets() == Some(VariableTargets::AnyNumber)
            && matches!(self.targets.as_slice(),[TargetFilter::CardInGraveyard{cards,whose:Who::Any}]
                if !cards.types.is_empty() && cards.types.iter().all(|ty|matches!(ty,CardType::Creature|CardType::Planeswalker))
                && *cards==Selector{types:cards.types.clone(),..Selector::default()})
            && matches!(&self.effect,Effect::Seq(steps) if matches!(steps.as_slice(),[
                Effect::DealDamage{to:TargetRef::Players(PlayerRef::You),by:DamageBy::This,amount:Amount::TargetManaTotal},
                Effect::EachTarget(put)] if put.controlled_target_return()))
    }

    /// One variable group covering the entire mode. Use
    /// `variable_at` when a fixed target can precede the group.
    pub fn variable_targets(&self) -> Option<VariableTargets> {
        self.groups.first()?.variable
    }

    /// A repeated slot uses its group's filter, including during
    /// sequential announcements for individual seats.
    pub fn variable_at(&self, slot: usize) -> Option<(usize, VariableTargets)> {
        let g = self.groups.last()?;
        g.contains_slot(slot)
            .then_some((usize::from(g.first), g.variable?))
    }

    /// D-317. The second filter when slot `i` starts an ordered,
    /// mandatory pair with different target restrictions.
    pub fn distinct_partner(&self, i: usize) -> Option<&TargetFilter> {
        let g = self.group_of(i)?;
        if usize::from(g.first) != i
            || g.min != 2
            || g.count != 2
            || g.one_graveyard
            || g.variable.is_some()
            || g.division.is_some()
        {
            return None;
        }
        let pair = self.targets.get(i..i + 2)?;
        (g.pair == Some(TargetRelation::ControllersGraveyard)
            || pair[0] != pair[1]
                && matches!(pair[0], TargetFilter::Creature | TargetFilter::Permanent(_))
                // D-2045. The distinct recipient of a permanent's
                // damage can also be a player.
                && matches!(pair[1], TargetFilter::Creature | TargetFilter::Permanent(_) | TargetFilter::AnyTarget))
        .then_some(&pair[1])
    }

    /// The group slot `i` belongs to, if any.
    pub fn group_of(&self, i: usize) -> Option<&TargetGroup> {
        self.groups.iter().find(|g| g.contains_slot(i))
    }
}

/// What a single target may be (CR 115).
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum TargetFilter {
    /// CR 115.4: a creature, player, planeswalker or battle (M1: creature or player).
    AnyTarget,
    Creature,
    Player,
    Opponent,
    /// A spell on the stack.
    Spell,
    /// A permanent matching any one of the selectors: "target artifact or enchantment",
    /// "target nonartifact creature", "target artifact, enchantment, or creature with
    /// power 4 or greater". `controller` is relative to the spell or ability's controller;
    /// `other` isn't meaningful for a target.
    Permanent(Vec<Selector>),
    /// A card in a graveyard: "target creature card from your graveyard", "target Zombie
    /// card from your graveyard", "target creature card from a graveyard".
    /// `cards` tests characteristics such as types, subtypes and mana value.
    /// `whose` determines which player's graveyard qualifies.
    CardInGraveyard {
        cards: Selector,
        whose: Who,
    },
    /// A spell on the stack with these qualities: "target creature spell", "target
    /// noncreature spell", "target instant or sorcery spell". A mana
    /// value test includes X as announced on the stack (CR 202.3e).
    SpellMatching(Selector),
    /// A spell — or (`abilities`) a spell or an activated or triggered ability — on the
    /// stack; with `single_target`, one that has exactly one target ("target spell with a
    /// single target").
    OnStack {
        abilities: bool,
        single_target: bool,
    },
    /// CR 707.10. One instant or sorcery spell or one activated or triggered ability.
    InstantSorceryOrAbility,
    /// An activated or triggered ability you control with a source of this type.
    YourAbilityFrom(CardType),
    /// An activated and/or triggered ability on the stack ("target triggered ability you
    /// control"); `yours`: one the spell or ability's controller controls.
    AbilityOnStack {
        activated: bool,
        triggered: bool,
        yours: bool,
        /// Only abilities of cards (and tokens), not of emblems (Forge `ValidTgts$ Card`
        /// against `Card,Emblem`).
        #[serde(default)]
        from_cards: bool,
    },
    /// A player, or a permanent matching any one of the selectors: "target player or
    /// planeswalker", "target creature or player" (CR 115.1; what damage can be dealt to,
    /// CR 120.1). One slot, two kinds of target.
    PlayerOr(Vec<Selector>),
    /// One opponent or one permanent matching any of the selectors.
    /// "Opponent" does not restrict who controls that permanent.
    OpponentOr(Vec<Selector>),
    /// CR 115.9b. A stack object matching `base` that currently
    /// targets at least one of the specified players or permanents.
    Targeting {
        base: Box<TargetFilter>,
        targets: Vec<CastTarget>,
    },
    /// D-296. One choice from two zones. Only a spell on the
    /// stack or a permanent on the battlefield, never an ability.
    SpellOrPermanent {
        spell: Box<TargetFilter>,
        permanent: Box<TargetFilter>,
    },
    /// D-358. Enchant only the creature put onto the battlefield
    /// by this permanent. Never a spell's target restriction.
    ReanimatedCreature,
    /// CR 115.9a. A single occurrence of any target.
    SingleTargetInstantOrSorcery,
    /// CR 115.9c. All occurrences must target the same creature.
    TargetsOnlyOneCreature,
    /// CR 702.134. Compare with the source's power at selection
    /// and again at resolution.
    AttackingWithLesserPower,
    /// D-474. The player named by this damage event must own the
    /// nonland permanent card in the graveyard.
    DamagedPlayersCard,
    /// CR 607.2b. A face-up creature card still linked to this source.
    LinkedExiledCreature,
    /// D-769. The triggering spell's caster cannot be chosen.
    PlayerOtherThanCaster,
    /// CR 115.1c. This source dealt that player combat damage this turn.
    PlayerHitBySource,
    /// D-793. The Aura or Equipment in your graveyard could
    /// legally be attached to the permanent enchanted by this source.
    AttachableInGraveyard,
    /// CR 603.3, 608.2b. A creature currently controlled by
    /// the player dealt damage in this trigger's event.
    DamagedPlayersCreature,
    /// CR 508.3, 608.2b. A creature currently controlled by
    /// the player directly attacked in this declaration.
    AttackedPlayersCreature,
    /// CR 508.5, 608.2b. Current creature controlled by the
    /// defending player with less power than this trigger's source.
    DefendersCreatureWithLesserPower,
    /// D-988. The owner is the defender or damage recipient named
    /// by the trigger. Cards in a graveyard have no controller.
    EventPlayersGraveyard {
        cards: Selector,
        defender: bool,
    },
    /// D-989. The player selected in the first slot of this
    /// mode owns the card in the graveyard.
    TargetPlayersGraveyard,
    /// CR 702.62b. A permanent or a suspended card in exile.
    PermanentOrSuspended,
    /// CR 113.1c. Spell restrictions do not apply to the source
    /// of an ability on the stack.
    StackAlternatives {
        spells: Option<StackSpellKind>,
        activated: bool,
        triggered: bool,
        opposing: bool,
    },
    /// CR 115.4. Exclude only the source of this ability.
    AnyExceptSource,
    /// CR 115.4, 303.4m. Exclude the source's current or last host.
    AnyExceptHost,
    /// CR 107.3a, 602.2b. A creature on the battlefield or
    /// a creature card in the activating player's graveyard.
    CreaturePowerAtMostX {
        your_graveyard: bool,
    },
    /// CR 115.3. One target occurrence across the battlefield
    /// (excluding the source) and all graveyards.
    OtherCreatureOrGraveyardCreature,
    /// CR 201.2. A permanent you control sharing no name with
    /// another permanent you control.
    UniqueName(CardType),
    /// CR 115.9. A spell or ability with at least one actual target.
    WithTargets,
    /// CR 608.2h. Compare power with this ability's source.
    OpposingCreatureWithGreaterPower,
    /// CR 607.2a, 202.3. A face-up card on this ability's
    /// printed exile link with mana value exactly X.
    LinkedExiledAtX,
    /// CR 508.3, 608.2b. The event player is still being
    /// attacked directly by this nontoken creature.
    NontokenAttackingPlayer,
    /// CR 702.140a. Compare owners, not spell/creature controllers.
    Mutate,
    /// CR 115.9c. Repeated targets are one distinct subject.
    TargetsOnlyOnePermanentOrPlayer,
    /// CR 115.4. The individual permanent in the trigger event
    /// cannot be targeted by that trigger, including copies.
    AnyExceptSubject,
    /// D-1771. Activated or triggered ability of a source of either type.
    AbilityFromEitherType(CardType, CardType),
    /// D-1771. The ability's controller and source color are separate checks.
    YourAbilityFromColorless,
    /// CR 701.47c, 608.2h. The creature chosen while amassing
    /// supplies the power limit for this reflexive trigger.
    CreatureAtMostArmyPower {
        nonlegendary: bool,
        opposing: bool,
    },
    /// CR 606.2. Both the loyalty cost and the source's type matter.
    PlaneswalkerLoyalty,
    /// D-1798. Toughness at most the number of matching permanents.
    CreatureToughnessAtMostCount(Box<Selector>),
    /// D-1507. Exclude the creature that caused this trigger.
    YourCreatureExceptSubject,
    /// CR 603.12. The player from the parent combat damage event.
    DamagedPlayersArtifactOrEnchantment,
    /// D-2128. One creature card among the objects a reflexive
    /// trigger remembers in exile, including on a copy of it.
    CreatureExiledThisWay,
    /// D-1847. A face-up creature card on this permanent's printed
    /// exile link with mana value exactly X.
    LinkedCreatureAtX,
    /// CR 201.2a. A creature other than the source that shares
    /// at least one of its names.
    OtherCreatureSharingName,
    /// CR 406.3. Any owner's actual face-up card in exile.
    FaceUpExiledCard,
    /// CR 113.7, 903.3. The ability is yours and comes from
    /// a different legendary source without the commander designation.
    YourAbilityFromOtherLegendaryNoncommander,
    /// CR 608.2b,i. Use the permanent's current controller and
    /// the distinct creatures that dealt that player combat damage.
    NonlandOfCombatRecipient {
        kind: CreatureType,
        at_least: u32,
    },
    /// CR 115.4, 120.3. Any legal damage target that actually
    /// received damage this turn, whether or not any remains marked.
    DamagedThisTurn,
    /// CR 603.12. Restrict both types to the player dealt
    /// combat damage in the parent trigger.
    DamagedPlayersPlaneswalkerOrCreature,
    /// CR 601.2c, 702.34a. One owned card from either zone.
    GraveyardSpellOrExiledFlashback,
    /// CR 201.2a. The source itself can qualify if it has a name.
    CreatureSharingName,
    /// CR 603.6c, 608.2b. One other creature card in your graveyard,
    /// compared against the last toughness of the creature that died.
    OtherGraveyardCreatureWithLesserToughness,
    /// CR 115.1a. One object. The nonland test applies only to permanents.
    SpellNonlandPermanentOrGraveyardCard,
    /// CR 603.3d. Evaluate the permanent selectors relative to the
    /// ability's controller. The damaged player chooses this target.
    PermanentChosenByDamagedPlayer(Vec<Selector>),
    /// CR 115.3. One slot across the battlefield and graveyards.
    /// The source itself may also be the target.
    CreatureOrGraveyardCreature,
    /// D-2498. Another creature card in your graveyard, excluding
    /// a subtype and comparing against the dying source's power.
    OtherGraveyardCreatureAtMostDyingPower {
        excluded: CreatureType,
    },
    /// D-2805. A permanent another player controls that shares
    /// a card type with the entrant, chosen by the entrant's controller.
    EntrantsSharedTypeExchange,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum StackSpellKind {
    Legendary,
    NonCreature,
    Colorless,
    InstantOrSorcery,
}

impl TargetFilter {
    /// CR 601.2b–c. One mandatory object supplies a discrete set of X values.
    pub fn exact_mana_value_x(&self) -> bool {
        let selector = match self {
            Self::Permanent(sels) if sels.len() == 1 => &sels[0],
            Self::SpellMatching(s) | Self::CardInGraveyard { cards: s, .. } => s,
            _ => return false,
        };
        matches!(
            selector.mana_value_test.as_deref(),
            Some(ManaValueTest::Exactly(Amount::X))
        )
    }

    /// CR 601.2b–c. Invert the target's mana value to get its
    /// possible X. Subtract with checked arithmetic to exclude a
    /// mana value below the offset, including a zero-value card.
    pub fn mana_value_x_offset(&self) -> Option<u32> {
        if self.exact_mana_value_x() {
            return Some(0);
        }
        if let Self::CardInGraveyard { cards, .. } = self
            && matches!(cards.mana_value_test.as_deref(),Some(ManaValueTest::Exactly(Amount::Calc(base,Calc::Plus(1)))) if **base==Amount::X)
        {
            return Some(1);
        }
        None
    }

    /// D-1011, D-1111. The spell's announced X limits the mana
    /// value of each permanent or card in a graveyard.
    pub fn mana_ceiling_x(&self) -> bool {
        let selector = match self {
            Self::Permanent(sels) if sels.len() == 1 => &sels[0],
            Self::CardInGraveyard { cards, .. } => cards,
            _ => return false,
        };
        selector.mana_value_at_most.as_deref() == Some(&Amount::X)
    }

    pub fn ceiling_x(&self) -> bool {
        self.mana_ceiling_x() || matches!(self, Self::CreaturePowerAtMostX { .. })
    }

    /// D-552. A separate target for each opponent requires
    /// the named relationship on every branch of the filter.
    pub fn for_opponent(&self) -> bool {
        match self {
            Self::Permanent(v) => !v.is_empty() && v.iter().all(|s| s.controller == Who::Opponent),
            Self::CardInGraveyard {
                whose: Who::Opponent,
                ..
            } => true,
            _ => false,
        }
    }

    /// D-2143. Check the permanent type mandated by the target,
    /// even if it will also be a creature by a later instruction.
    pub fn requires_land(&self) -> bool {
        matches!(self,Self::Permanent(v) if !v.is_empty() && v.iter().all(|s|s.types==[CardType::Land]))
    }

    /// Every legal target for this slot must be a creature on the battlefield.
    pub fn requires_creature(&self) -> bool {
        match self {
            Self::Creature
            | Self::CreaturePowerAtMostX {
                your_graveyard: false,
            }
            | Self::AttackingWithLesserPower
            | Self::CreatureAtMostArmyPower { .. }
            | Self::CreatureToughnessAtMostCount(_)
            | Self::YourCreatureExceptSubject
            | Self::DefendersCreatureWithLesserPower
            | Self::AttackedPlayersCreature
            | Self::NontokenAttackingPlayer
            | Self::DamagedPlayersCreature
            | Self::OpposingCreatureWithGreaterPower
            | Self::OtherCreatureSharingName
            | Self::CreatureSharingName
            | Self::UniqueName(CardType::Creature) => true,
            Self::Permanent(filters) => {
                !filters.is_empty() && filters.iter().all(|s| s.types == [CardType::Creature])
            }
            _ => false,
        }
    }

    /// D-2182. The reflexive trigger remembers the amount paid.
    /// This is independent of X in the card being cast for free.
    pub fn paid_graveyard_spell() -> Self {
        Self::CardInGraveyard {
            cards: Selector {
                types: alloc::vec![CardType::Instant, CardType::Sorcery],
                mana_value_test: Some(Box::new(ManaValueTest::Exactly(Amount::TriggeringAmount))),
                ..Default::default()
            },
            whose: Who::Any,
        }
    }

    /// CR 603.3d, 608.2b,h. The attacker's power limits one
    /// graveyard card before its controller can cast it.
    pub fn attack_graveyard_spell() -> Self {
        Self::CardInGraveyard {
            cards: Selector {
                types: alloc::vec![CardType::Instant, CardType::Sorcery],
                mana_value_test: Some(Box::new(ManaValueTest::AtMostSourcePower)),
                ..Default::default()
            },
            whose: Who::You,
        }
    }

    pub fn graveyard_creature() -> Self {
        Self::CardInGraveyard {
            cards: Selector {
                types: alloc::vec![CardType::Creature],
                ..Default::default()
            },
            whose: Who::Any,
        }
    }

    /// Can an object effect (destroy, exile, return…) be pointed at this slot?
    pub fn allows_permanents(&self) -> bool {
        matches!(
            self,
            TargetFilter::AnyTarget
                | TargetFilter::DamagedThisTurn
                | TargetFilter::AnyExceptSource
                | TargetFilter::AnyExceptHost
                | TargetFilter::AnyExceptSubject
                | TargetFilter::Creature
                | TargetFilter::CreaturePowerAtMostX { .. }
                | TargetFilter::DamagedPlayersCreature
                | TargetFilter::DamagedPlayersArtifactOrEnchantment
                | TargetFilter::DamagedPlayersPlaneswalkerOrCreature
                | TargetFilter::NonlandOfCombatRecipient { .. }
                | TargetFilter::PermanentChosenByDamagedPlayer(_)
                | TargetFilter::EntrantsSharedTypeExchange
                | TargetFilter::AttackedPlayersCreature
                | TargetFilter::NontokenAttackingPlayer
                | TargetFilter::Mutate
                | TargetFilter::AttackingWithLesserPower
                | TargetFilter::CreatureAtMostArmyPower { .. }
                | TargetFilter::CreatureToughnessAtMostCount(_)
                | TargetFilter::YourCreatureExceptSubject
                | TargetFilter::DefendersCreatureWithLesserPower
                | TargetFilter::Permanent(_)
                | TargetFilter::PlayerOr(_)
                | TargetFilter::OpponentOr(_)
                | TargetFilter::LinkedExiledCreature
                | TargetFilter::CreatureExiledThisWay
                | TargetFilter::FaceUpExiledCard
                | TargetFilter::OtherGraveyardCreatureWithLesserToughness
                | TargetFilter::OtherGraveyardCreatureAtMostDyingPower { .. }
                | TargetFilter::GraveyardSpellOrExiledFlashback
                | TargetFilter::LinkedExiledAtX
                | TargetFilter::LinkedCreatureAtX
                | TargetFilter::CreatureOrGraveyardCreature
                | TargetFilter::OtherCreatureOrGraveyardCreature
                | TargetFilter::OtherCreatureSharingName
                | TargetFilter::CreatureSharingName
                | TargetFilter::UniqueName(_)
                | TargetFilter::OpposingCreatureWithGreaterPower
                | TargetFilter::EventPlayersGraveyard { .. }
                | TargetFilter::CardInGraveyard { .. }
        )
    }

    pub fn allows_players(&self) -> bool {
        matches!(
            self,
            TargetFilter::AnyTarget
                | TargetFilter::DamagedThisTurn
                | TargetFilter::AnyExceptSource
                | TargetFilter::AnyExceptHost
                | TargetFilter::AnyExceptSubject
                | TargetFilter::Player
                | TargetFilter::PlayerHitBySource
                | TargetFilter::PlayerOtherThanCaster
                | TargetFilter::Opponent
                | TargetFilter::PlayerOr(_)
                | TargetFilter::OpponentOr(_)
        )
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Hash, Deserialize)]
#[serde(default)]
pub struct Cost {
    pub mana: Option<ManaCost>,
    /// CR 118.7, 607.2d. Spend only mana of the chosen
    /// color on the generic cost left after reductions.
    pub spend_chosen: bool,
    /// D-2118. Spend this color on the generic X left after
    /// reductions. A separate target tax is still generic.
    pub spend_x_color: Option<Color>,
    /// `{T}`
    pub tap: bool,
    /// CR 701.43. A separate cost of activating this permanent.
    pub exert_self: bool,
    /// "Sacrifice this [permanent]" (CR 701.21: its controller moves it to its owner's
    /// graveyard; it can't be regenerated or otherwise saved, but the move is replaceable).
    pub sacrifice_self: bool,
    /// "Sacrifice N [permanents]": ones the player controls, chosen as the cost is paid
    /// (CR 601.2h, 701.21a).
    pub sacrifice: Option<CostChoice>,
    /// CR 201.2b. Every chosen permanent has at least one name,
    /// and the group shares no names.
    pub distinct_sacrifice_names: bool,
    /// CR 118.10. A separate sacrifice requirement paired
    /// with a different filter on a nonmana activation.
    pub paired_sacrifice: Option<Box<CostChoice>>,
    /// "Discard N [cards]" from the player's hand, chosen as the cost is paid.
    pub discard: Option<CostChoice>,
    /// "Pay N life" (CR 119.4: only a player with at least that much life can).
    pub life: u32,
    /// CR 119.7. Have one eligible opponent gain life as a cost.
    pub opponent_gains_life: u32,
    /// "Discard this card": for an ability activated from the hand (CR 113.6j).
    pub discard_self: bool,
    /// Exile this card from the activation zone (graveyard, or hand in D-1548).
    pub exile_self: bool,
    /// "Exile N [cards] from your hand", chosen as the cost is paid (never the card being
    /// cast: it is on the stack by then).
    pub exile_from_hand: Option<CostChoice>,
    /// CR 701.20a. Reveal one card throughout this casting.
    pub reveal_from_hand: Option<Box<CostChoice>>,
    /// CR 601.2h, 603.6c: cards in the payer's graveyard, or the specific
    /// card in a death trigger, possibly in someone else's graveyard.
    pub exile_from_graveyard: Option<GraveyardExile>,
    /// CR 607.2a. Move one face-up creature card exiled by the
    /// linked ability into its owner's graveyard as a cost.
    pub process_linked_creature: bool,
    /// "Exile this permanent" from the battlefield. Separate from `exile_self`
    /// (an ability of the card in the graveyard).
    pub exile_this_permanent: bool,
    /// CR 602.2b. Return this source to its owner's hand, with no choice.
    pub return_this_permanent: bool,
    /// CR 602.2b. Put this source on the bottom of its owner's library.
    pub bottom_this_permanent: bool,
    /// CR 701.3. Unattach this Equipment from the permanent it equips.
    pub unattach_self: bool,
    /// "Exile N [permanents] you control", chosen as the cost is paid.
    pub exile_permanents: Option<CostChoice>,
    /// "Return N [permanents] you control to their owner's hand", chosen as the cost is paid.
    pub return_to_hand: Option<CostChoice>,
    /// "Pay X life", X announced as the spell is cast (CR 107.3a): only in a spell's
    /// additional cost (card-db), on top of `life`.
    pub life_x: bool,
    /// CR 601.2f, 602.2b: a life payment fixed when the cost is determined.
    pub life_by: Option<LifePrice>,
    /// "Remove N [kind] counters from this permanent" (CR 118.3: only if it has them).
    pub remove_counters: Option<(CounterKind, u32)>,
    /// CR 118.3, 122.1. Payment with counters chosen from one
    /// or several permanents after producing mana.
    pub remove_any: Option<Box<CounterCost>>,
    /// "Put N [kind] counters on this permanent" (CR 122.6: replacement effects that
    /// modify putting counters apply).
    pub add_counters: Option<(CounterKind, u32)>,
    /// CR 701.68. Put this many -1/-1 counters on one
    /// creature the payer controls, chosen at payment.
    pub blight: Option<u32>,
    /// CR 701.4a, 607.2q. Exile one qualifying permanent
    /// or one revealed hand card as an additional spell cost.
    pub behold_exile: Option<CreatureType>,
    /// "Remove X [kind] counters from this permanent", X announced as the ability is
    /// activated (CR 107.3a; a planeswalker's "−X", CR 606.6: no more than it has).
    pub remove_x_counters: Option<CounterKind>,
    /// CR 107.3a. Announce X before targets and choose the
    /// corresponding objects when paying for this activation.
    pub choice_x: Option<Box<ActivationChoice>>,
    /// CR 107.3a, 601.2b, 602.2b. A positive lower bound on the
    /// activation or kicker's X, before applying cost reductions.
    pub positive_x: bool,
    /// "Tap N untapped [permanents] you control" (Forge's `tapXType`): chosen as the cost
    /// is paid (CR 601.2h). Not `{T}`: a creature tapped this way needn't have been under
    /// its controller's control since their turn began (CR 302.6 is about `{T}` abilities).
    pub tap_others: Option<CostChoice>,
    /// CR 702.122a: "Crew N" — tap any number of other untapped creatures you control with
    /// total power N or greater.
    pub crew: Option<u32>,
    /// CR 702.171a. The same tap payment as crew, with its own modifiers.
    pub saddle: Option<u32>,
    /// "Pay {E}{E}": remove that many energy counters from yourself (CR 107.14; only a
    /// player who has them can). Serialized only when not 0.
    pub energy: u32,
    /// CR 601.2h, 701.9b. The discard is random and follows ordinary
    /// payments. Only an unrestricted hand is supported.
    pub discard_random: bool,
    /// CR 118.9, 701.9. In addition to a matching card, discard
    /// one other card of any kind.
    pub discard_another: bool,
    /// CR 701.9. Discard every card in the payer's hand, even
    /// when that hand is empty. A single cost independent of size.
    pub discard_hand: bool,
    /// CR 701.17b, 605.1a. A fixed number of cards milled as
    /// an activation cost. The ability uses the stack.
    pub mill: u32,
    /// CR 701.67. An activation, payment on resolution or
    /// optional additional payment with its own waterbend amount.
    pub waterbend: bool,
    /// CR 701.61a. Choose a Food or three graveyard cards when paying.
    pub forage: bool,
    /// CR 107.6, 701.26b. Fixed nonmana activation payment.
    pub untap: Option<UntapCost>,
    /// CR 301.5, 701.21a. Sacrifice the specific Equipment
    /// granting the activated ability, rather than its host.
    pub sacrifice_grantor: bool,
    /// CR 601.2h, 701.4a. The battlefield branch of a printed
    /// choice between revealing a card and choosing a permanent.
    pub choose_permanent: Option<CreatureType>,
    /// D-2801. Remove every counter of one kind at activation.
    pub remove_all_counters: Option<CounterKind>,
}

crate::serialize_with_extensions!(Cost {
    fields: [
        mana, spend_chosen => *spend_chosen, spend_x_color => spend_x_color.is_some(), tap,
        exert_self => *exert_self, sacrifice_self, sacrifice,
        distinct_sacrifice_names => *distinct_sacrifice_names,
        paired_sacrifice => paired_sacrifice.is_some(), discard, life,
        opponent_gains_life => *opponent_gains_life != 0, discard_self, exile_self,
        exile_from_hand => exile_from_hand.is_some(),
        reveal_from_hand => reveal_from_hand.is_some(),
        exile_from_graveyard => exile_from_graveyard.is_some(),
        process_linked_creature => *process_linked_creature,
        exile_this_permanent => *exile_this_permanent,
        return_this_permanent => *return_this_permanent,
        bottom_this_permanent => *bottom_this_permanent, unattach_self => *unattach_self,
        exile_permanents => exile_permanents.is_some(),
        return_to_hand => return_to_hand.is_some(), life_x => *life_x,
        life_by => life_by.is_some(), remove_counters => remove_counters.is_some(),
        remove_any => remove_any.is_some(), add_counters => add_counters.is_some(),
        blight => blight.is_some(), behold_exile => behold_exile.is_some(),
        remove_x_counters => remove_x_counters.is_some(), choice_x => choice_x.is_some(),
        positive_x => *positive_x, tap_others => tap_others.is_some(), crew => crew.is_some(),
        saddle => saddle.is_some(), energy => *energy != 0, discard_random => *discard_random,
        discard_another => *discard_another, discard_hand => *discard_hand, mill => *mill != 0,
        waterbend => *waterbend, forage => *forage, untap => untap.is_some(),
    ],
    added: [sacrifice_grantor => *sacrifice_grantor, choose_permanent => choose_permanent.is_some(), remove_all_counters => remove_all_counters.is_some()],
});

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum UntapCost {
    /// CR 107.6. The untap symbol requires continuous control or haste.
    Symbol,
    /// A written instruction has no such restriction.
    Creatures(u32),
}

impl UntapCost {
    pub fn count(self) -> usize {
        match self {
            Self::Symbol => 1,
            Self::Creatures(n) => n as usize,
        }
    }
}

/// Determine a life price when activating an ability or offering a payment.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum LifePrice {
    CommanderColors,
    HalfRoundedUp,
    PerCounter { kind: CounterKind, each: u32 },
}

fn is_zero_u32(n: &u32) -> bool {
    *n == 0
}

/// Cards the payer must exile from their graveyard (CR 118.3, 601.2h).
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum GraveyardExile {
    Cards(CostChoice),
    /// CR 107.3a: X is announced as the spell is cast. An empty filter
    /// list is invalid, as in `CostChoice`.
    X(Vec<Selector>),
    /// All cards, even if the graveyard is empty.
    All,
    /// CR 400.7e, 603.6c: the card the source became upon dying, in
    /// its owner's graveyard (which need not be the payer's).
    DyingSource,
    /// CR 702.167a–b. One payment across your graveyard and
    /// the battlefield, excluding the source of the ability.
    Craft(CostChoice),
    /// CR 702.167a. The count is a minimum, independent of mana X.
    CraftAtLeast(CostChoice),
    /// CR 701.59a. Cards with total mana value at least this amount.
    Evidence(u32),
    /// CR 118.3, 700.6. Only historic cards can contribute
    /// to this threshold. This payment does not collect evidence.
    Historic(u32),
}

/// CR 601.2h. Remove this many counters in total. No specified kind
/// permits a mixture. No selector means this specific permanent.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct CounterCost {
    pub count: u32,
    pub kind: Option<CounterKind>,
    /// Match any of these alternatives among permanents you control.
    pub permanents: Option<Vec<Selector>>,
}

impl CounterCost {
    /// Any mix of counter kinds on creatures the payer controls.
    pub fn among_creatures(count: u32) -> Self {
        Self {
            count,
            kind: None,
            permanents: Some(alloc::vec![Selector {
                types: alloc::vec![CardType::Creature],
                ..Selector::default()
            }]),
        }
    }
}

impl Cost {
    /// CR 118.8. A life payment and one unrestricted card in hand.
    pub fn life_and_discard(life: u32) -> Self {
        Self {
            life,
            discard: Some(CostChoice {
                count: 1,
                what: alloc::vec![Selector::default()],
            }),
            ..Default::default()
        }
    }

    /// CR 118.8, 701.21a. One nonland permanent controlled by the payer.
    pub fn sacrifice_nonland() -> CostChoice {
        CostChoice {
            count: 1,
            what: alloc::vec![Selector {
                not_types: alloc::vec![CardType::Land],
                ..Selector::default()
            }],
        }
    }

    /// CR 702.188a. Web-slinging includes this return payment.
    pub fn return_tapped_creature() -> CostChoice {
        CostChoice {
            count: 1,
            what: alloc::vec![Selector {
                types: alloc::vec![CardType::Creature],
                tapped: Some(true),
                ..Selector::default()
            }],
        }
    }

    /// CR 702.49a, 702.190a. Both ninjutsu and sneak return
    /// one unblocked attacker controlled by the payer.
    pub fn return_unblocked_creature() -> CostChoice {
        CostChoice {
            count: 1,
            what: alloc::vec![Selector {
                types: alloc::vec![CardType::Creature],
                combat_relation: Some(CombatRelation::UnblockedAttacker),
                ..Selector::default()
            }],
        }
    }

    /// CR 702.167b. A group that can span two zones.
    pub fn craft_materials(&self) -> Option<&CostChoice> {
        match self.exile_from_graveyard.as_ref()? {
            GraveyardExile::Craft(materials) | GraveyardExile::CraftAtLeast(materials) => {
                Some(materials)
            }
            _ => None,
        }
    }

    pub fn craft_at_least(&self) -> bool {
        matches!(
            self.exile_from_graveyard,
            Some(GraveyardExile::CraftAtLeast(_))
        )
    }

    /// Reserve this permanent until its controller pays the cost.
    pub fn exiles_or_returns_source(&self) -> bool {
        self.exile_this_permanent || self.return_this_permanent || self.bottom_this_permanent
    }

    /// D-2037. Each player may pay this price on resolution to
    /// counter the spell that triggered the ability.
    pub fn counter_offer(&self) -> bool {
        self.only_life()
            || *self
                == Self {
                    life_by: Some(LifePrice::HalfRoundedUp),
                    ..Self::default()
                }
            || self.discard.as_ref().is_some_and(|d| {
                d.count > 0
                    && d.what == [Selector::default()]
                    && *self
                        == Self {
                            discard: self.discard.clone(),
                            ..Self::default()
                        }
            })
            || self.sacrifice.as_ref().is_some_and(|s| {
                s.count == 1
                    && s.what
                        == [Selector {
                            types: alloc::vec![CardType::Creature],
                            ..Default::default()
                        }]
                    && *self
                        == Self {
                            sacrifice: self.sacrifice.clone(),
                            ..Self::default()
                        }
            })
    }

    /// D-522. A fixed positive life price, with no other cost.
    pub fn only_life(&self) -> bool {
        self.life > 0
            && *self
                == Self {
                    life: self.life,
                    ..Self::default()
                }
    }

    /// CR 608.2c. One mana instruction sacrifices its source
    /// after producing mana if the counter payment emptied it.
    pub fn sacrifice_after_last_counter(&self, e: &Effect) -> bool {
        self.tap
            && matches!(e,Effect::If{
            test:Condition::Compare{amount:Amount::CountersOnThis(kind),cmp:Cmp::Exactly,n:0},
            then
        }if self.remove_counters.is_some_and(|(k,_)|k==*kind)&&matches!(**then,Effect::SacrificeIt{what:ObjRef::This}))
    }

    /// D-1484. A single colored input and a fixed life payment.
    pub fn colored_mana_and_life(&self) -> bool {
        self.life > 0
            && self
                .mana
                .as_ref()
                .is_some_and(|m| matches!(m.symbols.as_slice(), [ManaSymbol::Colored(_)]))
            && *self
                == Self {
                    mana: self.mana.clone(),
                    life: self.life,
                    ..Self::default()
                }
    }

    /// CR 702.24a. Pay the entire price at once. A fixed sacrifice
    /// of one creature or land scales to the same number of distinct
    /// permanents as there are counters on resolution.
    pub fn repeatable_per_counter(&self) -> bool {
        if let Some(choice) = &self.sacrifice {
            return choice.count == 1
                && matches!(choice.what.as_slice(),[s] if matches!(s.types.as_slice(),[CardType::Creature|CardType::Land])
                    && *s==(Selector{types:s.types.clone(),..Selector::default()}))
                && *self
                    == Self {
                        sacrifice: Some(choice.clone()),
                        ..Self::default()
                    };
        }
        *self
            == Self {
                mana: self.mana.clone(),
                life: self.life,
                ..Self::default()
            }
            && self.mana.as_ref().is_none_or(|m| !m.has_x())
    }

    /// D-252b. A mana payment with no other resource or tap symbol.
    pub fn only_mana(&self) -> bool {
        self.mana.is_some()
            && *self
                == Self {
                    mana: self.mana.clone(),
                    ..Self::default()
                }
    }

    /// CR 603.6c: this payment refers to the object *after* the death.
    pub fn exiles_dying_source(&self) -> bool {
        matches!(self.exile_from_graveyard, Some(GraveyardExile::DyingSource))
    }

    pub fn exile_x(&self) -> bool {
        matches!(self.exile_from_graveyard, Some(GraveyardExile::X(_)))
    }

    /// The non-mana parts of `self` and of `other` together: an alternative cost and the
    /// spell's additional cost are paid together (CR 118.9d, 601.2f). `None` when both
    /// choose the same kind of thing (card-db refuses such a card).
    pub fn with(&self, other: &Cost) -> Option<Cost> {
        // CR 701.67b. The original optional cost supplies
        // the waterbend cap separately from the total price.
        if self.waterbend
            || (other.waterbend && self.spend_chosen)
            || (self.process_linked_creature && other.process_linked_creature)
            || (self.sacrifice_grantor && (other.sacrifice_self || other.sacrifice_grantor))
            || (other.sacrifice_grantor && self.sacrifice_self)
            || (self.opponent_gains_life > 0 && other.opponent_gains_life > 0)
        {
            return None;
        }
        fn one<T: Clone>(a: &Option<T>, b: &Option<T>) -> Option<Option<T>> {
            match (a, b) {
                (Some(_), Some(_)) => None,
                (a, b) => Some(a.clone().or_else(|| b.clone())),
            }
        }
        Some(Cost {
            mana: self.mana.clone(),
            tap: self.tap || other.tap,
            spend_chosen: self.spend_chosen || other.spend_chosen,
            spend_x_color: one(&self.spend_x_color, &other.spend_x_color)?,
            waterbend: other.waterbend,
            forage: self.forage || other.forage,
            exert_self: self.exert_self || other.exert_self,
            sacrifice_self: self.sacrifice_self || other.sacrifice_self,
            unattach_self: self.unattach_self || other.unattach_self,
            sacrifice_grantor: self.sacrifice_grantor || other.sacrifice_grantor,
            sacrifice: one(&self.sacrifice, &other.sacrifice)?,
            paired_sacrifice: one(&self.paired_sacrifice, &other.paired_sacrifice)?,
            distinct_sacrifice_names: self.distinct_sacrifice_names
                || other.distinct_sacrifice_names,
            discard: one(&self.discard, &other.discard)?,
            discard_random: self.discard_random || other.discard_random,
            discard_another: self.discard_another || other.discard_another,
            discard_hand: self.discard_hand || other.discard_hand,
            mill: self.mill.checked_add(other.mill)?,
            untap: one(&self.untap, &other.untap)?,
            life: self.life + other.life,
            opponent_gains_life: self.opponent_gains_life.max(other.opponent_gains_life),
            discard_self: self.discard_self || other.discard_self,
            exile_self: self.exile_self || other.exile_self,
            exile_from_hand: one(&self.exile_from_hand, &other.exile_from_hand)?,
            reveal_from_hand: one(&self.reveal_from_hand, &other.reveal_from_hand)?,
            exile_from_graveyard: one(&self.exile_from_graveyard, &other.exile_from_graveyard)?,
            process_linked_creature: self.process_linked_creature || other.process_linked_creature,
            exile_this_permanent: self.exile_this_permanent || other.exile_this_permanent,
            return_this_permanent: self.return_this_permanent || other.return_this_permanent,
            bottom_this_permanent: self.bottom_this_permanent || other.bottom_this_permanent,
            exile_permanents: one(&self.exile_permanents, &other.exile_permanents)?,
            return_to_hand: one(&self.return_to_hand, &other.return_to_hand)?,
            life_x: self.life_x || other.life_x,
            life_by: one(&self.life_by, &other.life_by)?,
            remove_counters: one(&self.remove_counters, &other.remove_counters)?,
            remove_all_counters: one(&self.remove_all_counters, &other.remove_all_counters)?,
            remove_any: one(&self.remove_any, &other.remove_any)?,
            add_counters: one(&self.add_counters, &other.add_counters)?,
            blight: one(&self.blight, &other.blight)?,
            behold_exile: one(&self.behold_exile, &other.behold_exile)?,
            choose_permanent: one(&self.choose_permanent, &other.choose_permanent)?,
            remove_x_counters: one(&self.remove_x_counters, &other.remove_x_counters)?,
            choice_x: one(&self.choice_x, &other.choice_x)?,
            positive_x: self.positive_x || other.positive_x,
            tap_others: one(&self.tap_others, &other.tap_others)?,
            crew: one(&self.crew, &other.crew)?,
            saddle: one(&self.saddle, &other.saddle)?,
            energy: self.energy + other.energy,
        })
    }
}

/// A cost that may be paid rather than a spell's mana cost (CR 118.9), and what choosing it
/// means for the spell ([`AbilityDef::AlternativeCost`]).
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct AltCost {
    pub kind: AltKind,
    /// What is paid rather than the mana cost: `cost.mana` (none: "without paying its mana
    /// cost") and the other parts. The spell's additional costs, cost increases (commander
    /// tax) and reductions apply to it as well (CR 118.9d).
    pub cost: Cost,
    /// "If [condition], you may …": checked for the caster as casting begins.
    #[serde(default)]
    pub only_if: Option<Condition>,
    /// The mana part is the card's own mana cost ("the flashback cost is equal to that
    /// card's mana cost"); `cost.mana` is then unused. Serialized only when set.
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub own_mana: bool,
}

/// Which kind of alternative cost an [`AltCost`] is.
// Built once when the catalog loads, then only read (as `AbilityDef`).
#[allow(clippy::large_enum_variant)]
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum AltKind {
    /// "You may [cost] rather than pay this spell's mana cost" / "you may cast this spell
    /// without paying its mana cost" (CR 118.9): from wherever the card may be cast.
    Rather,
    /// CR 702.34a: "You may cast this card from your graveyard by paying [cost] rather than
    /// paying its mana cost" and "If the flashback cost was paid, exile this card instead
    /// of putting it anywhere else any time it would leave the stack."
    Flashback,
    /// CR 702.187b. Discarded into this graveyard this turn.
    Mayhem,
    /// CR 702.74a: "You may cast this card by paying [cost] rather than paying its mana
    /// cost"; the card's "when this enters, if its evoke cost was paid, its controller
    /// sacrifices it" is a triggered ability of its own (`Condition::CastFor`).
    Evoke,
    /// CR 702.96a: "You may choose to pay [cost] rather than pay this spell's mana cost"
    /// and, if you did, the spell's text with "target" changed to "each": `Body` is that
    /// text (no targets, CR 702.96b).
    Overload(Body),
    /// CR 702.148. The instructions after removing the bracketed text.
    Cleave(Body),
    /// CR 702.109a. Paying the alternative cost enables the printed
    /// haste ability. Resolution creates the delayed trigger at
    /// `end_step` in [`CardDef::granted`].
    Dash { end_step: u16 },
    /// CR 702.185a. Warp from hand. The two granted entries
    /// describe its delayed trigger and the permission it creates.
    Warp { end: u16, permission: u16 },
    /// CR 702.35a. A hand replacement effect. Only its exile
    /// trigger offers the alternative cost.
    Madness { trigger: u16 },
    /// CR 702.170a,d. Pay mana to plot. The alternative spell cost is free.
    Plot { mana: ManaCost },
    /// CR 702.143a. This cost is paid to cast, after the turn of foretelling.
    Foretell,
    /// CR 702.146a. Printed on the front face but casts the back face.
    Disturb,
    /// CR 118.9. A permanent lets its controller play the top
    /// card of their library. Casting it this way costs life equal to
    /// the spell's mana value. This is not a cost of the source card.
    LibraryTopLife,
    /// CR 702.138a. In addition to the mana price, exile this many
    /// other cards from your graveyard. Keep separate from any
    /// additional exile payment on the spell receiving the ability.
    Escape { others: u32 },
    /// CR 118.9, 601.3. A rule permitting other cards to be cast
    /// for no mana. This cost does not apply to its own source.
    WithoutManaCost(FreeCast),
    /// CR 702.180. A graveyard permission with an
    /// optional tap and generic cost reduction.
    Harmonize,
    /// CR 702.137a. A different cost after an opponent
    /// lost life this turn. No additional zone permission.
    Spectacle,
    /// CR 702.173. Combat damage to a player from an Assassin
    /// creature or commander controlled by the caster this turn.
    Freerunning,
    /// CR 702.103. The linked ability is enchant creature, gained only
    /// by the bestowed spell and the permanent it becomes.
    Bestow { enchant: u16 },
    /// D-577. A permanent permits playing linked exiled cards
    /// during its controller's turn. Spells cost life.
    LinkedExileLife,
    /// D-956. One permission per resolution, shared by its exiled
    /// cards. A land uses up the allowance without paying this price.
    ExileChoice(ExileChoice),
    /// CR 702.94a. Only its reveal trigger offers this cost.
    Miracle { trigger: u16 },
    /// CR 702.176a. Still a creature spell when this cost is chosen.
    Impending { time: u32 },
    /// D-517. Check a zone permission and an unused
    /// battlefield allowance before announcing this cost.
    LimitedPrice(LimitedPrice),
    /// CR 702.152. The spell creates the delayed sacrifice.
    /// Its permanent grants itself haste and a dies trigger.
    Blitz { end_step: u16, dies: u16 },
    /// CR 702.188a. Return a tapped creature as part of
    /// paying this alternative cost, after mana abilities.
    WebSlinging,
    /// CR 118.9. A battlefield permanent offers its controller a
    /// fixed mana price for any spell. No extra zone permission.
    FixedSpellPrice,
    /// CR 702.162a, 712.8d. A converted cast from any permitted
    /// zone. Printed on the front face.
    MoreThanMeetsTheEye,
    /// CR 702.190. Instant timing during your declare blockers step.
    Sneak,
    /// CR 702.76a. A printed price or one granted by a
    /// permanent to spells of the specified creature type.
    Prowl(Option<CreatureType>),
    /// CR 702.140a. Alternative price plus one target.
    Mutate,
    /// CR 118.9. This card authorizes its owner to cast it from
    /// their graveyard for mana and other cards. No keyword status.
    GraveyardExile { others: u32 },
    /// CR 702.94. A granted miracle price based on the mana cost
    /// of the spell being cast, with fewer generic symbols.
    ReducedMiracle { trigger: u16, reduction: u32 },
    /// D-2020. Only this instance of flashback reduces the cost by
    /// the greatest mana value of a commander in play or command.
    CommanderReducedFlashback,
    /// CR 702.119. Sacrifice one permanent of this type for a
    /// generic reduction equal to its mana value.
    Emerge(CardType),
    /// CR 608.2g, 118.9a. Only a resolving instruction can
    /// offer this price in place of the selected face's mana cost.
    ResolvingLife,
    /// CR 601.4, 702.152. The spell must meet the mana value
    /// floor with its chosen X. Only the battlefield ability
    /// persists if the grantor leaves before resolution.
    GrantedBlitz {
        minimum: u32,
        battlefield: u16,
        end_step: u16,
    },
    /// CR 107.14, 118.9. A battlefield source offers a fixed
    /// energy price for permanent spells, with no zone permission.
    PermanentEnergyPrice,
}

/// CR 118.9. A single play among cards exiled together.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ExileChoice {
    Life,
    Free,
    /// D-957. Consume one matching type when the spell has several.
    SpellType(CardType),
    /// CR 607.1c, 611.2c. Any spell from cards exiled with the source.
    LinkedSpell,
    /// CR 607.2a, 611.2c. One land or spell from the linked group.
    LinkedCard,
}

/// CR 118.9. Alternative prices offered by a permanent once per turn.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum LimitedPrice {
    TimeCounters,
    ColorlessInHand,
    NotOwned {
        max: u32,
    },
    Exile {
        creatures: bool,
        your_turn: bool,
    },
    HandOrTop,
    HandInstantOrSorcery,
    HandNoncreatureOr(CreatureType),
    LifeFromHand,
    LifeForEnchantment,
    /// D-1724. Grants the zone permission as well. The current
    /// number of permanents with either subtype limits mana value.
    LinkedThisTurn(CreatureType, CreatureType),
}

impl LimitedPrice {
    pub fn life(self) -> bool {
        matches!(self, Self::LifeFromHand | Self::LifeForEnchantment)
    }

    pub fn your_turn(self) -> bool {
        !matches!(
            self,
            Self::TimeCounters
                | Self::ColorlessInHand
                | Self::NotOwned { .. }
                | Self::LinkedThisTurn(..)
                | Self::Exile {
                    your_turn: false,
                    ..
                }
        )
    }
}

/// Where a permission to cast spells without paying their mana costs
/// applies, and whether playing a land is also allowed (CR 305.1).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum FreeCast {
    /// A continuous ability on a permanent, for its controller's hand.
    Hand,
    /// A lasting permission for specific cards in exile.
    Exile { lands: bool },
    /// CR 118.9. A price only. Check the casting permission separately.
    Subtype(CreatureType),
    /// CR 205.3m. A zero price only for a *creature spell*
    /// of this subtype. A kindred noncreature does not qualify.
    CreatureSubtype(CreatureType),
    /// CR 118.9, 601.2i. A price for the next creature spell
    /// of either color this turn. It grants no zone permission.
    NextCreature([Color; 2]),
    /// CR 601.3e. Specific exiled cards, only as instants or sorceries.
    ExileInstantSorcery,
    /// D-1673. The card you own and cards below its mana
    /// value, among cards exiled together by this effect.
    ExileOwnedOrLesser,
    /// D-1777. Check the artifact subtype of the proposed spell.
    ExileArtifactSubtype(ArtifactType),
}

/// CR 702.176a. Impending's entry replacement, layer four
/// effect and end-step trigger are separate abilities.
pub fn impending(time: u32) -> [AbilityDef; 3] {
    [
        AbilityDef::Replacement {
            replaces: Replaces::ThisEnters,
            with: ReplaceWith::EntersWithIf {
                test: EntryCondition::Impending,
                kind: CounterKind::TIME,
                n: time,
            },
        },
        AbilityDef::Static {
            affected: Affected::This,
            only_if: Some(Condition::Impending),
            effects: alloc::vec![ContinuousEffect::RemoveTypes(alloc::vec![
                CardType::Creature
            ])],
        },
        AbilityDef::Triggered {
            when: Trigger::BeginningOf {
                step: TriggerStep::EndStep,
                whose: Who::You,
            },
            intervening_if: Some(Condition::Impending),
            once_each_turn: false,
            body: Body::Effect(Mode {
                targets: Vec::new(),
                groups: Vec::new(),
                effect: Effect::RemoveCounters {
                    from: CounterSubject::Object(ObjRef::This),
                    kind: Some(CounterKind::TIME),
                    count: Some(Amount::Fixed(1)),
                    up_to: false,
                },
            }),
        },
    ]
}

/// CR 702.152. These abilities are gained on the battlefield.
pub fn blitz_grant(dies: u16) -> AbilityDef {
    blitz_battlefield_ability(dies, Some(Condition::CastFor(AltKindName::Blitz)))
}

/// CR 702.152b. Only the paid instance grants this ability.
pub fn paid_blitz_grant(dies: u16) -> AbilityDef {
    blitz_battlefield_ability(dies, None)
}

fn blitz_battlefield_ability(dies: u16, only_if: Option<Condition>) -> AbilityDef {
    AbilityDef::Static {
        affected: Affected::This,
        only_if,
        effects: alloc::vec![
            ContinuousEffect::AddKeywords(alloc::vec![Keyword::Haste]),
            ContinuousEffect::GrantAbilities(alloc::vec![dies]),
        ],
    }
}

/// CR 702.58. Each graft instance has an independent replacement
/// and a nontargeted counter transfer with an intervening condition.
pub fn graft(n: u32) -> [AbilityDef; 2] {
    let kind = CounterKind::PlusOne;
    [
        AbilityDef::Replacement {
            replaces: Replaces::ThisEnters,
            with: ReplaceWith::EntersWithCounters { kind, n },
        },
        AbilityDef::Triggered {
            when: Trigger::Enters(ObjFilter::Matching(Selector {
                types: alloc::vec![CardType::Creature],
                other: true,
                ..Selector::default()
            })),
            intervening_if: Some(Condition::Compare {
                amount: Amount::CountersOnThis(kind),
                cmp: Cmp::AtLeast,
                n: 1,
            }),
            body: Body::Effect(Mode {
                targets: Vec::new(),
                groups: Vec::new(),
                effect: Effect::May(Box::new(Effect::MoveCounters {
                    route: CounterRoute::Between {
                        from: ObjRef::This,
                        to: ObjRef::Triggering,
                    },
                    kind: Some(kind),
                    count: MoveCount::One,
                })),
            }),
            once_each_turn: false,
        },
    ]
}

/// CR 702.156a. The replacement and the trigger share the
/// spell's announced X but operate independently.
pub fn ravenous() -> [AbilityDef; 2] {
    [
        AbilityDef::Replacement {
            replaces: Replaces::ThisEnters,
            with: ReplaceWith::EntersWithCounted {
                kind: CounterKind::PlusOne,
                amount: Amount::X,
            },
        },
        AbilityDef::Triggered {
            when: Trigger::Enters(ObjFilter::This),
            intervening_if: Some(Condition::Compare {
                amount: Amount::X,
                cmp: Cmp::AtLeast,
                n: 5,
            }),
            body: Body::Effect(Mode {
                targets: Vec::new(),
                groups: Vec::new(),
                effect: Effect::Draw {
                    who: PlayerRef::You,
                    amount: Amount::Fixed(1),
                },
            }),
            once_each_turn: false,
        },
    ]
}

/// CR 702.135a–b. Each instance creates its own death trigger.
pub fn afterlife(n: u32) -> AbilityDef {
    on_death(Effect::CreateToken {
        token: AFTERLIFE_TOKEN.into(),
        who: PlayerRef::You,
        count: Amount::Fixed(n),
    })
}

/// CR 603.10a. Draw for the permanent's controller just before death.
pub fn draw_on_death() -> AbilityDef {
    on_death(Effect::Draw {
        who: PlayerRef::You,
        amount: Amount::Fixed(1),
    })
}

fn on_death(effect: Effect) -> AbilityDef {
    AbilityDef::Triggered {
        when: Trigger::Dies(ObjFilter::This),
        intervening_if: None,
        body: Body::Effect(Mode {
            targets: Vec::new(),
            groups: Vec::new(),
            effect,
        }),
        once_each_turn: false,
    }
}

/// CR 603.7, 608.3g, 701.21. The controller of the resolving
/// spell will sacrifice this permanent at the next end step.
pub fn sacrifice_at_end_step() -> AbilityDef {
    AbilityDef::Triggered {
        when: Trigger::BeginningOf {
            step: TriggerStep::EndStep,
            whose: Who::Any,
        },
        intervening_if: None,
        body: Body::Effect(Mode {
            targets: Vec::new(),
            groups: Vec::new(),
            effect: Effect::SacrificeIt {
                what: ObjRef::Noted,
            },
        }),
        once_each_turn: false,
    }
}

/// CR 603.2, 701.21. Each end step, from the battlefield.
pub fn sacrifice_self_each_end_step() -> AbilityDef {
    AbilityDef::Triggered {
        when: Trigger::BeginningOf {
            step: TriggerStep::EndStep,
            whose: Who::Any,
        },
        intervening_if: None,
        once_each_turn: false,
        body: Body::Effect(Mode {
            targets: Vec::new(),
            groups: Vec::new(),
            effect: Effect::SacrificeIt { what: ObjRef::This },
        }),
    }
}

/// CR 702.109a. The static ability applies on the battlefield only.
pub fn dash_haste() -> AbilityDef {
    AbilityDef::Static {
        affected: Affected::This,
        only_if: Some(Condition::CastFor(AltKindName::Dash)),
        effects: alloc::vec![ContinuousEffect::AddKeywords(alloc::vec![Keyword::Haste])],
    }
}

/// CR 603.7c. Use only the exile identities remembered when the
/// replacement applied, even if the spell's effect has since expired.
pub fn return_at_end_step() -> AbilityDef {
    AbilityDef::Triggered {
        when: Trigger::BeginningOf {
            step: TriggerStep::EndStep,
            whose: Who::Any,
        },
        intervening_if: None,
        body: Body::Effect(Mode {
            targets: Vec::new(),
            groups: Vec::new(),
            effect: Effect::PutInto {
                what: ObjRef::Noted,
                to: CardDest::Battlefield { tapped: false },
                shuffle: false,
                controller: None,
                counters: Vec::new(),
                transformed: false,
                entering: Vec::new(),
                below: 0,
            },
        }),
        once_each_turn: false,
    }
}

/// CR 702.109a, 603.7c. The resolving spell remembers the permanent
/// it becomes. Changing zones breaks that link.
pub fn dash_return() -> AbilityDef {
    return_to_hand_at_end_step()
}

/// CR 603.7c. Only the remembered object returns. A later zone
/// change cannot transfer the delayed trigger to its new identity.
pub fn return_to_hand_at_end_step() -> AbilityDef {
    AbilityDef::Triggered {
        when: Trigger::BeginningOf {
            step: TriggerStep::EndStep,
            whose: Who::Any,
        },
        intervening_if: None,
        body: Body::Effect(Mode {
            targets: Vec::new(),
            groups: Vec::new(),
            effect: Effect::ReturnToHand {
                what: ObjRef::Noted,
            },
        }),
        once_each_turn: false,
    }
}

/// Where the card with an activated ability must be for the ability to be activated
/// (CR 113.6: the battlefield unless the ability says or implies otherwise).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ActivationZone {
    #[default]
    Battlefield,
    /// The owner's hand: cycling (CR 702.29a), "[cost], discard this card: …".
    Hand,
    /// The owner's graveyard: "[cost]: Return this card from your graveyard to your hand".
    Graveyard,
    /// D-1082. The owner's command zone only.
    Command,
    /// CR 702.49d. Commander ninjutsu.
    HandOrCommand,
}

/// CR 601.2b,h. The objects are chosen from the same pool
/// as a fixed payment of that type.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ActivationChoice {
    /// CR 107.14. Remove X energy counters from the activating player.
    Energy,
    Sacrifice(Vec<Selector>),
    Discard(Vec<Selector>),
    Tap(Vec<Selector>),
    /// CR 202.3, 601.2h. Discard one card of mana value X,
    /// including one card when X is zero.
    DiscardManaValue,
    /// CR 122.1, 601.2h. Remove X counters of any kinds from a
    /// single permanent you control matching one of these selectors.
    RemoveFromOne(Vec<Selector>),
    /// D-2002. Announce X up to the greatest toughness among
    /// creatures you control. Blight X as an additional spell cost.
    BlightUpToToughness,
    /// CR 107.3a, 601.2h. One other creature of the announced
    /// mana value, including one permanent at X = 0.
    SacrificeOtherCreatureManaValue,
    /// CR 601.2h. Pool counters of one kind across matching
    /// permanents controlled by the activating player.
    RemoveAmong(CounterKind, Vec<Selector>),
}

impl Cost {
    pub fn blights_x(&self) -> bool {
        matches!(
            self.choice_x.as_deref(),
            Some(ActivationChoice::BlightUpToToughness)
        )
    }
    pub fn removes_x_from_permanents(&self) -> bool {
        matches!(
            self.choice_x.as_deref(),
            Some(ActivationChoice::RemoveFromOne(_) | ActivationChoice::RemoveAmong(..))
        )
    }

    pub fn removes_x_from_one(&self) -> bool {
        matches!(
            self.choice_x.as_deref(),
            Some(ActivationChoice::RemoveFromOne(_))
        )
    }

    pub fn pays_energy_x(&self) -> bool {
        matches!(self.choice_x.as_deref(), Some(ActivationChoice::Energy))
    }

    pub fn discards_mana_value_x(&self) -> bool {
        matches!(
            self.choice_x.as_deref(),
            Some(ActivationChoice::DiscardManaValue)
        )
    }

    /// D-806, D-1876. The payable values may be noncontiguous.
    pub fn pays_object_mana_value_x(&self) -> bool {
        matches!(
            self.choice_x.as_deref(),
            Some(
                ActivationChoice::DiscardManaValue
                    | ActivationChoice::SacrificeOtherCreatureManaValue
            )
        )
    }

    /// Materialize the announced cost for the ordinary payment planner.
    pub fn set_choice_count(&mut self, count: u32) {
        let chosen = |what: &[Selector]| {
            (count > 0).then(|| CostChoice {
                count,
                what: what.to_vec(),
            })
        };
        let counters = |kind, what: &[Selector]| {
            (count > 0).then(|| {
                Box::new(CounterCost {
                    count,
                    kind,
                    permanents: Some(what.to_vec()),
                })
            })
        };
        match self.choice_x.as_deref() {
            Some(ActivationChoice::Energy) => self.energy = count,
            Some(ActivationChoice::BlightUpToToughness) => self.blight = Some(count),
            Some(ActivationChoice::Sacrifice(what)) => self.sacrifice = chosen(what),
            Some(ActivationChoice::Discard(what)) => self.discard = chosen(what),
            Some(ActivationChoice::Tap(what)) => self.tap_others = chosen(what),
            Some(ActivationChoice::RemoveFromOne(what)) => self.remove_any = counters(None, what),
            Some(ActivationChoice::RemoveAmong(kind, what)) => {
                self.remove_any = counters(Some(*kind), what)
            }
            Some(ActivationChoice::SacrificeOtherCreatureManaValue) => {
                self.sacrifice = Some(CostChoice {
                    count: 1,
                    what: alloc::vec![Selector {
                        types: alloc::vec![CardType::Creature],
                        other: true,
                        mana_value_min: Some(count),
                        mana_value_max: Some(count),
                        ..Default::default()
                    }],
                });
            }
            Some(ActivationChoice::DiscardManaValue) => {
                self.discard = Some(CostChoice {
                    count: 1,
                    what: alloc::vec![Selector {
                        mana_value_min: Some(count),
                        mana_value_max: Some(count),
                        ..Default::default()
                    }],
                });
            }
            None => {}
        }
    }
}

/// D-538. The characteristic to compare and eligible permanents.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum RevealComparison {
    TargetPowerAtMost,
    CreatureOrPlaneswalkerManaValueLess,
}

/// Things chosen to pay a cost with: `count` of those matching any of `what`.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct CostChoice {
    pub count: u32,
    /// "an artifact or creature" is two selectors. `other` is relative to the ability's
    /// source ("sacrifice another creature").
    pub what: Vec<Selector>,
}

impl CostChoice {
    /// CR 602.2b. The payment names the Aura's current host and
    /// checks that creature's color, with no other qualifications.
    pub fn enchanted_creature_color(&self) -> Option<Color> {
        let [s] = self.what.as_slice() else {
            return None;
        };
        let [color] = s.colors.as_slice() else {
            return None;
        };
        (self.count == 1
            && *s
                == Selector {
                    types: alloc::vec![CardType::Creature],
                    attachment: Some(AttachmentFilter::Host),
                    colors: alloc::vec![*color],
                    ..Selector::default()
                })
        .then_some(*color)
    }
}

/// When an activated ability may be activated (CR 602.5d).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Timing {
    #[default]
    Instant,
    /// CR 602.2. The printed permission extends to any player with priority.
    AnyPlayer,
    /// "Activate only as a sorcery."
    Sorcery,
    /// A loyalty ability (CR 606.2: a loyalty symbol in its cost): only as a sorcery, and
    /// only if no loyalty ability of the same permanent has been activated this turn
    /// (CR 606.3).
    Loyalty,
    /// CR 602.5. Any time the player has priority during the indicated turns.
    DuringTurn { yours: bool },
    /// CR 506.8. With priority during this time. A turn
    /// restriction, if present, must hold as well.
    DuringPhase {
        phase: PhaseWindow,
        yours: Option<bool>,
    },
    /// CR 602.2, 307.5. Only an opponent of the current
    /// controller, and only at sorcery timing.
    OpponentSorcery,
}

/// CR 506.8. "Before …" refers to the first combat. A restriction
/// to a point "during combat" can be satisfied in any combat.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum PhaseWindow {
    Upkeep,
    EndStep,
    Combat,
    CombatBeforeBlockers,
    DeclareAttackers,
    DeclareBlockers,
    EndCombat,
    BeforeAttackers,
    BeforeBlockers,
    BeforeCombatDamage,
    /// CR 506.8b–d. Before the first combat, or during any
    /// combat before its declare blockers step starts.
    BeforeCombatOrBeforeBlockers,
}

/// The mana a mana ability adds (one mana in M1).
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ManaProduce {
    One(ManaType),
    /// CR 605.1a, 608.2d. The activator chooses the recipient during resolution.
    ForPlayer(ManaType),
    /// CR 106.5, 607. One unit of the type last noted by the linked activation.
    StoredType,
    /// CR 605.3b, 608.2c. Put one counter on the source, then add
    /// one color of mana equal to the total of that kind on it.
    CounterThenMana(CounterKind),
    /// CR 701.10f. Add the same amount of each type still in the pool.
    DoublePool,
    /// CR 605.3b, 701.20a. Choose any number of matching cards in hand.
    RevealForColorless {
        kind: CardType,
        each: u8,
    },
    /// "Add one mana of any color."
    AnyColor,
    /// "Add {W} or {U}": one mana of one of these types.
    OneOf(Vec<ManaType>),
    /// `count` mana of ONE type chosen from `of`: "Add {C}{C}" (`of` = colorless only),
    /// "Add three mana of any one color" (`of` = the five colors).
    Times {
        of: Vec<ManaType>,
        count: u32,
    },
    /// "Add one mana of any color in your commander's color identity" (CR 903.4; with no
    /// commander it adds nothing, CR 903.4f).
    CommanderIdentity,
    /// Exactly this mana, of at least two types: "Add {U}{B}", "Add {C}{C}{R}" (D-066).
    Fixed(Vec<ManaType>),
    /// `count` mana, each of any type in `of` independently: "Add two mana in any
    /// combination of colors", "Add two mana in any combination of {R} and/or {G}".
    Combination {
        of: Vec<ManaType>,
        count: u32,
    },
    /// `amount` mana of ONE type chosen from `of`, the amount counted as the ability
    /// resolves: "Add {G} for each creature you control", "Add X mana of any one color,
    /// where X is the number of enchantments you control".
    Counted {
        of: Vec<ManaType>,
        amount: Amount,
    },
    /// "Add one mana of any color (`types`: any type) that a [`from`] could produce"
    /// (CR 106.7): Exotic Orchard, Reflecting Pool. `from` is relative to the ability's
    /// controller.
    Reflected {
        from: Selector,
        types: bool,
    },
    /// "Add one mana of the chosen color" (`count` of it), or "Add {B} or one mana of the
    /// chosen color" (`also`): the color chosen as the permanent entered (CR 607.2d,
    /// `GameObject::chosen`; nothing chosen: only `also`, CR 607.5a). D-102.
    Chosen {
        also: Vec<ManaType>,
        count: u32,
    },
    /// `amount` mana, each of any type in `of` independently, the amount counted as the
    /// ability resolves (CR 605.3b): "Add X mana in any combination of colors, where X is …".
    /// D-102.
    CombinationCounted {
        of: Vec<ManaType>,
        amount: Amount,
    },
    /// "Add one mana of any color among [`from`]" — the colors the matching permanents have
    /// now (Mox Amber; not "could produce", CR 106.7). `from` is relative to the ability's
    /// controller. D-102.
    ColorAmong {
        from: Selector,
    },
    /// "For each color among [`from`], add one mana of that color" (Bloom Tender): one mana
    /// of each color the matching permanents have as it resolves (CR 605.3b); none: no mana.
    /// `from` is relative to the ability's controller. D-110.
    EachColorAmong {
        from: Selector,
    },
    /// CR 700.5. Choose one color for this activation. Add mana
    /// of that color equal to your devotion to it.
    Devotion,
    /// Add colorless, replaced by one mana of any color if this
    /// permanent has at least one counter of this kind.
    AnyColorIfCounter(CounterKind),
    /// CR 607.2a, 607.3. One color of the cards still in exile
    /// from this permanent's linked hand-exile instruction.
    ImprintedColor,
    /// CR 607.2a. Count once if any card remains in this
    /// permanent's linked set, even if the entry was copied.
    IfLinked {
        mana: ManaType,
        with: u8,
        without: u8,
    },
    /// CR 106.7, 605.3b. Add one chosen type the stated number
    /// of times, based on the source as the ability resolves.
    ReflectedCounted {
        from: Selector,
        types: bool,
        amount: Box<Amount>,
    },
    /// CR 105.2. The bearer of the ability, including when granted.
    SourceColor,
    /// CR 105.2, 400.3. One color among these cards in your graveyard.
    GraveyardColor {
        from: Selector,
    },
    /// CR 607.2a. One color of cards exiled by the linked
    /// graveyard-exile trigger of this permanent.
    ExiledColors,
    /// CR 109.2, 608.2h. Add one plus the exiled
    /// creature's last mana value, all of one color.
    ExiledCreaturePlusOne,
    /// D-527. One fixed type before playing a land this
    /// turn and a different fixed type afterward.
    LandPlayed {
        before: ManaType,
        after: ManaType,
    },
    /// CR 106.1a. Two mana, each of a different color.
    DifferentPair,
    /// CR 106.7, 608.2h. A type the land sacrificed as the
    /// activation cost could produce immediately before it left.
    SacrificedLand,
    /// CR 605.3b, 608.2d. The activator chooses who adds a mana.
    /// That player then chooses which color to add.
    AnyForPlayer,
}

/// What mana does as it is spent, besides paying (CR 106.6, D-110): "an additional effect
/// that affects the spell … that mana is spent on" and "a delayed triggered ability … that
/// triggers when that mana is spent". It goes with each unit of the mana (CR 106.6a: one
/// delayed ability, one effect, for each mana). Both are about spells only.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct ManaRiders {
    /// "That spell can't be countered": when the mana is spent to cast a spell matching
    /// this (`Selector::default()`: any spell), that spell can't be countered while it is on
    /// the stack (CR 101.2). A copy of the spell is not affected (CR 707.10).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub uncounterable: Option<Selector>,
    /// "When that mana is spent to cast [a spell], [effect]": index into
    /// [`CardDef::granted`] of an [`AbilityDef::Triggered`] whose trigger is
    /// [`Trigger::ManaSpent`] or [`Trigger::ManaSpentOnSpellOrAbility`].
    /// Its source is the mana ability's source (CR 603.7e), its
    /// controller the player who spent the mana; "that spell" is the spell.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub when_spent: Option<u16>,
    /// CR 106.6, 601.2i, 400.7a. Haste applies to the spell and
    /// continues to apply to the permanent it becomes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub haste: Option<Box<ManaHaste>>,
    /// CR 106.6. Create one entry replacement per unit spent
    /// casting a matching spell.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub counters: Option<Box<ManaCounters>>,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct ManaCounters {
    pub spells: Selector,
    /// Index of this entry replacement in the mana source's
    /// granted abilities.
    pub replacement: u16,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct ManaHaste {
    pub spells: Selector,
    pub until_end_of_turn: bool,
}

impl ManaRiders {
    pub fn is_none(&self) -> bool {
        self.uncounterable.is_none()
            && self.when_spent.is_none()
            && self.haste.is_none()
            && self.counters.is_none()
    }
}

/// "Spend this mana only to cast [spells] or activate abilities of [permanents]" (CR 106.6).
/// The mana can pay for a spell matching any of `spells`, or an ability of a permanent
/// matching any of `abilities` or of a source matching any of `sources`; the selectors are
/// relative to the player spending it.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash, Deserialize)]
pub struct ManaRestriction {
    #[serde(default)]
    pub spells: Vec<Selector>,
    #[serde(default)]
    pub abilities: Vec<Selector>,
    /// Abilities whose source matches any of these wherever it is ("activate abilities of
    /// artifact sources", "activate an ability": the empty selector). `abilities` is about
    /// permanents only (D-066).
    #[serde(default)]
    pub sources: Vec<Selector>,
    /// CR 106.6, 111.10h. Instead of positive filters, this excludes
    /// only casting a nonartifact spell. It can pay any other cost.
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub cant_cast_nonartifact: bool,
    /// CR 106.6. Any cost containing the mana symbol {X}.
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub cost_contains_x: bool,
    /// CR 106.6, 107.4b. Numeric and X requirements are excluded,
    /// even if mana may be spent as though it were any type.
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub cant_pay_generic: bool,
    /// CR 717.2. Activating a Class level ability, independently of
    /// the source filters for other activated abilities.
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub class_level_up: bool,
    /// CR 702.173a. The spell has freerunning, whatever price is being paid.
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub freerunning: bool,
    /// CR 106.6, 702.114a. The spell must have the keyword.
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub devoid: bool,
    /// CR 702.6. An equip activation, regardless of the other
    /// abilities the same Equipment has.
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub equip: bool,
    /// CR 106.6, 601.2a. Only to cast a spell from the specified zone.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cast_origin: Option<CastOrigin>,
    /// CR 116.2b. Payment for the special action of turning a
    /// permanent face up, including morph, disguise, manifest and cloak.
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub turn_face_up: bool,
}

// D-2369. Retain every historical skip marker when this filter is absent.
crate::serialize_with_extensions!(ManaRestriction {
    fields: [spells, abilities, sources, cant_cast_nonartifact => *cant_cast_nonartifact,
        cost_contains_x => *cost_contains_x, cant_pay_generic => *cant_pay_generic,
        class_level_up => *class_level_up, freerunning => *freerunning, devoid => *devoid,
        equip => *equip, cast_origin => cast_origin.is_some()],
    added: [turn_face_up => *turn_face_up],
});

impl ManaProduce {
    /// D-1455. Production depends on the permanent selected during payment.
    pub fn counts_sacrificed_value(&self) -> bool {
        matches!(
            self,
            Self::Counted {
                amount: Amount::PaidSacrifice(SacrificeMeasure::ManaValue),
                ..
            }
        )
    }

    /// The types the player chooses between (for [`ManaProduce::Fixed`], the types it
    /// makes). For [`ManaProduce::CommanderIdentity`] these are the five colors, and for
    /// [`ManaProduce::Reflected`] all it could ever be: the game narrows them.
    pub fn options(&self) -> Vec<ManaType> {
        match self {
            ManaProduce::One(t)
            | ManaProduce::ForPlayer(t)
            | ManaProduce::IfLinked { mana: t, .. } => alloc::vec![*t],
            ManaProduce::AnyColorIfCounter(_)
            | ManaProduce::StoredType
            | ManaProduce::SacrificedLand
            | ManaProduce::DoublePool => ManaType::ALL.to_vec(),
            ManaProduce::RevealForColorless { .. } => alloc::vec![ManaType::Colorless],
            ManaProduce::LandPlayed { before, after } => alloc::vec![*before, *after],
            ManaProduce::AnyColor
            | ManaProduce::AnyForPlayer
            | ManaProduce::CounterThenMana(_)
            | ManaProduce::CommanderIdentity
            | ManaProduce::Devotion
            | ManaProduce::SourceColor
            | ManaProduce::GraveyardColor { .. }
            | ManaProduce::ExiledColors
            | ManaProduce::ExiledCreaturePlusOne
            | ManaProduce::DifferentPair
            | ManaProduce::ImprintedColor => Color::ALL
                .iter()
                .map(|c| ManaType::from_color(*c))
                .collect(),
            ManaProduce::OneOf(of)
            | ManaProduce::Times { of, .. }
            | ManaProduce::Combination { of, .. }
            | ManaProduce::Counted { of, .. }
            | ManaProduce::CombinationCounted { of, .. } => of.clone(),
            // Its own types, and whichever color was chosen.
            ManaProduce::Chosen { also, .. } => {
                let mut out = also.clone();
                for c in Color::ALL {
                    let t = ManaType::from_color(c);
                    if !out.contains(&t) {
                        out.push(t);
                    }
                }
                out
            }
            ManaProduce::Fixed(v) => {
                let mut out: Vec<ManaType> = Vec::new();
                for t in v {
                    if !out.contains(t) {
                        out.push(*t);
                    }
                }
                out
            }
            ManaProduce::Reflected { types, .. } | ManaProduce::ReflectedCounted { types, .. } => {
                ManaType::ALL
                    .iter()
                    .copied()
                    .filter(|t| *types || *t != ManaType::Colorless)
                    .collect()
            }
            ManaProduce::ColorAmong { .. } | ManaProduce::EachColorAmong { .. } => Color::ALL
                .iter()
                .map(|c| ManaType::from_color(*c))
                .collect(),
        }
    }

    /// How many mana one activation adds, when that is fixed (not for
    /// [`ManaProduce::Counted`], which counts as it resolves).
    pub fn count(&self) -> u32 {
        match self {
            ManaProduce::Times { count, .. }
            | ManaProduce::Combination { count, .. }
            | ManaProduce::Chosen { count, .. } => *count,
            ManaProduce::DifferentPair => 2,
            ManaProduce::Fixed(v) => v.len() as u32,
            _ => 1,
        }
    }
}

/// CR 700.3, 701.20. A private look before forming a face-up and
/// a face-down pile. Exactly one opponent participates.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum PileSeparator {
    /// After the split choose an opponent to select the pile for your hand.
    You,
    /// Choose the opponent before the look, without targeting.
    Opponent,
    /// The legal opponent in the only target slot.
    TargetOpponent,
}

/// CR 405.3, 701.6. An untargeted set of objects on the stack.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum CounterGroup {
    OtherSpells,
    OtherAbilities,
    OpposingAbilities,
    OpposingSpellsAndAbilities,
    OpposingSpells,
}

/// A one-shot effect (CR 609). M1 vocabulary.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Effect {
    /// Instructions in the order written (CR 608.2c).
    Seq(Vec<Effect>),
    /// The spell or the ability's source deals damage (CR 120).
    DealDamage {
        to: TargetRef,
        amount: Amount,
        #[serde(default)]
        by: DamageBy,
    },
    Draw {
        who: PlayerRef,
        amount: Amount,
    },
    GainLife {
        who: PlayerRef,
        amount: Amount,
    },
    LoseLife {
        who: PlayerRef,
        amount: Amount,
    },
    /// CR 701.6
    Counter {
        what: TargetRef,
    },
    /// Each player, in APNAP order, makes the choice; then all actions happen at once (CR 101.4).
    EachPlayer(EachPlayerAction),
    /// CR 608.2d, 115.10. Choose on resolution, without targeting.
    ChooseOpponent(OpponentAction),
    /// The source deals `amount` damage to each player, simultaneously.
    DamageEachPlayer {
        amount: Amount,
    },
    /// CR 701.8: destroy.
    Destroy {
        what: ObjRef,
    },
    /// "Return [it] to its owner's hand."
    ReturnToHand {
        what: ObjRef,
    },
    /// CR 111: create `count` tokens (a token card in the catalog) under `who`'s control.
    CreateToken {
        token: String,
        count: Amount,
        who: PlayerRef,
    },
    /// CR 608.2c. Note the type spent on this activation on its source.
    NoteActivationMana,
    /// CR 122: put counters on a permanent.
    PutCounters {
        what: ObjRef,
        kind: CounterKind,
        count: Amount,
    },
    /// A continuous effect from a resolving spell/ability (CR 611.2): its affected object is
    /// locked in when it begins (611.2c).
    Apply {
        what: ObjRef,
        effects: Vec<ContinuousEffect>,
        #[serde(default)]
        until_end_of_turn: bool,
    },
    /// CR 615.7: "Prevent the next N damage that would be dealt to [target] this turn."
    PreventNext {
        to: TargetRef,
        amount: u32,
    },
    /// "Destroy all [selector]" — everything matching as it resolves, at once.
    DestroyAll(Selector),
    /// CR 201.2. Affect target 0 and each other permanent (or
    /// graveyard card) sharing a name and any specified type.
    RemoveWithSameName {
        other_type: Option<CardType>,
        action: SameNameAction,
    },
    /// "[Source] deals N damage to each [selector]" — at once (CR 120.3).
    DamageEach {
        each: Selector,
        amount: Amount,
    },
    /// CR 701.13: exile.
    Exile {
        what: ObjRef,
    },
    /// "Exile [player]'s graveyard": every card in it, at once.
    ExileGraveyard {
        who: PlayerRef,
    },
    /// CR 701.17: mill — put the top N cards of the library into the graveyard.
    Mill {
        who: PlayerRef,
        amount: Amount,
    },
    /// A continuous effect on every permanent matching the selector as this resolves; the
    /// set is locked in then (CR 611.2c): "creatures you control gain … until end of turn".
    ApplyAll {
        affected: Selector,
        effects: Vec<ContinuousEffect>,
        #[serde(default)]
        until_end_of_turn: bool,
    },
    /// "You may [effect]": the controller chooses as this resolves (CR 603.5 for triggers:
    /// the choice is made on resolution, targets are still chosen when it is put on the
    /// stack).
    May(Box<Effect>),
    /// "Return [it] to the battlefield" (a card from a graveyard under its owner's control).
    ReturnToBattlefield {
        what: ObjRef,
    },
    /// "…where X is [amount]": works X out once, now; later `Amount::X` in the same
    /// resolution uses it (CR 608.2h: determined once, when the effect is applied).
    SetX(Amount),
    /// CR 701.26a: tap the permanent (nothing happens if it is already tapped).
    Tap {
        what: ObjRef,
    },
    /// CR 701.26b: untap the permanent.
    Untap {
        what: ObjRef,
    },
    /// D-1053. One instruction on the set of legal targets.
    /// Untap those you control or tap those you don't control.
    TapTargetsByControl {
        untap_yours: bool,
    },
    /// CR 401.4. Owners choose the top or bottom of their
    /// libraries for each matching permanent.
    OwnersChooseLibraryEnds(Selector),
    /// "Tap all [selector]."
    TapAll(Selector),
    /// "Untap all [selector]."
    UntapAll(Selector),
    /// CR 701.9: the players each discard that many cards of their choice (all they have,
    /// if fewer). They choose in APNAP order, then discard at once (CR 101.4).
    Discard {
        who: PlayerRef,
        amount: Amount,
        /// Only cards matching one of these may be discarded ("a nonland card"); empty: any.
        /// With none in the hand, nothing is discarded. Serialized only when set.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        cards: Vec<Selector>,
        /// Who picks the cards (CR 701.9b, D-117): the discarding player, another player
        /// ("you choose a card from it"), or nobody ("at random"). Serialized only when set.
        #[serde(default, skip_serializing_if = "Picker::is_owner")]
        by: Picker,
        /// The hand is revealed, or looked at by the picker, first — every card of it,
        /// those that may not be chosen too (CR 701.20). Serialized only when set.
        #[serde(default, skip_serializing_if = "HandShown::is_no")]
        shown: HandShown,
        /// "Discard two cards unless you discard an artifact card" (D-117): each player
        /// may discard one card matching one of these instead of `amount` cards. Only for a
        /// plain discard of the player's choice. Serialized only when set.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        unless: Vec<Selector>,
    },
    /// The players each discard their hand — or, with `cards`, every card of it that
    /// matches one of them ("discards all nonland cards").
    DiscardHand {
        who: PlayerRef,
        /// Only these (empty: the whole hand). Serialized only when set.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        cards: Vec<Selector>,
        /// They reveal their hand first (CR 701.20a: every card of it, to every player).
        /// Serialized only when set.
        #[serde(default, skip_serializing_if = "is_false")]
        reveal: bool,
    },
    /// CR 701.21: the players each sacrifice that many permanents of their choice among
    /// those they control that match (all of them, if fewer). APNAP order as for discards.
    Sacrifice {
        who: PlayerRef,
        what: Selector,
        amount: Amount,
    },
    /// "Sacrifice this": only if it is still on the battlefield under the control of the
    /// ability's controller (CR 701.21a).
    SacrificeThis,
    /// "Attach this permanent to [it]" (CR 701.3; the body of equip, CR 702.6a).
    AttachThis {
        to: ObjRef,
    },
    /// The players each look through one of their own zones as this resolves and choose
    /// cards there, which are then put somewhere — not targets. From a library this is a
    /// search (CR 701.23): "search your library for up to two basic land cards, put them
    /// onto the battlefield tapped, then shuffle". From a hand: "you may put a creature
    /// card from your hand onto the battlefield". Several players choose in APNAP order,
    /// then every card moves at once (CR 701.23i, 101.4).
    ChooseCards {
        who: PlayerRef,
        from: CardZone,
        /// A card qualifies if it matches any of these. `controller` is the card's owner
        /// outside the battlefield. With SharesColorWithPermanent
        /// these selectors identify the permanents supplying colors.
        cards: Vec<Selector>,
        count: Amount,
        /// The player must choose `count` cards (all that qualify, if fewer). Otherwise
        /// any number up to `count`: CR 701.23b for a search with a stated quality, "you
        /// may" for the other zones.
        #[serde(default)]
        must: bool,
        to: CardDest,
        /// The chosen cards are revealed (CR 701.20a; 701.23e: only if the effect says so).
        #[serde(default)]
        reveal: bool,
        /// Then the player shuffles their library (CR 701.24). When the cards go on top
        /// of that library, it is shuffled first (CR 701.24b).
        #[serde(default)]
        shuffle: bool,
        /// Each of the players "may search": each decides for themselves, before looking,
        /// whether to (and one who doesn't, doesn't shuffle either).
        #[serde(default)]
        optional: bool,
        /// "… cards that share a land type" (CR 205.3i): every card chosen has a land type
        /// that every other chosen card has too. Chosen one at a time.
        #[serde(default, skip_serializing_if = "is_false")]
        share_land_type: bool,
        /// Applied across the entire selection before moving any cards.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        selection: Option<CardSelectionRule>,
        /// Who picks among each player's cards (D-117): that player (the default), another
        /// player — "search target player's library", "you choose a card from it" — or
        /// nobody ("at random"). Serialized only when set.
        #[serde(default, skip_serializing_if = "Picker::is_owner")]
        by: Picker,
        /// From a hand: it is revealed, or looked at by the picker, first (CR 701.20).
        /// Serialized only when set.
        #[serde(default, skip_serializing_if = "HandShown::is_no")]
        shown: HandShown,
        /// D-332. Choose a nonempty subset of the library and these
        /// other zones, then find one qualifying card across the set.
        /// D-1049. With Hand as the primary zone, directly choose
        /// from both hand and graveyard without a search.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        search_also: Vec<CardZone>,
        /// D-169. One choice among all graveyards or all
        /// permanents, instead of a choice in each named zone.
        #[serde(default, skip_serializing_if = "is_false")]
        from_all: bool,
        /// Enter under the spell or ability controller's control.
        #[serde(default, skip_serializing_if = "is_false")]
        gain_control: bool,
    },
    /// CR 701.22: scry N.
    Scry {
        who: PlayerRef,
        amount: Amount,
    },
    /// CR 701.25: surveil N.
    Surveil {
        who: PlayerRef,
        amount: Amount,
    },
    /// "Look at the top N cards of your library. Put [some of them] [somewhere] and the
    /// rest [somewhere else]."
    Dig {
        who: PlayerRef,
        count: Amount,
        /// The cards are revealed to everyone rather than looked at by the player.
        #[serde(default)]
        reveal: bool,
        take: Take,
        /// Which of the cards may be taken (empty = any of them).
        #[serde(default)]
        cards: Vec<Selector>,
        /// Where the taken cards go.
        to: CardDest,
        /// D-1376. An enclosing Note tracks both destinations of a
        /// public reveal instead of only the cards taken.
        #[serde(default, skip_serializing_if = "core::ops::Not::not")]
        note_revealed: bool,
        /// D-1048. If Equipment entered, offer one legal creature
        /// you control as its host before moving the remaining cards.
        #[serde(default, skip_serializing_if = "core::ops::Not::not")]
        attach_equipment: bool,
        /// D-1061. A selected creature card may enter with
        /// additional +1/+1 counters based on its mana value.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        entry_counters: Option<EntryCounterBonus>,
        /// The taken cards are revealed ("you may reveal a creature card from among them
        /// and put it into your hand").
        #[serde(default)]
        reveal_taken: bool,
        /// Where the rest go.
        rest: CardDest,
        /// The rest go there in a random order (otherwise the player orders cards that go
        /// to a library, CR 401.4).
        #[serde(default)]
        rest_random: bool,
    },
    /// Put a card or permanent somewhere: "put target creature on top of its owner's
    /// library", "shuffle it into its owner's library" (`shuffle`: the owner then shuffles,
    /// CR 701.24c — even if the object didn't get there).
    PutInto {
        what: ObjRef,
        to: CardDest,
        #[serde(default)]
        shuffle: bool,
        /// Onto the battlefield under this player's control ("return that card to the
        /// battlefield under your control"); `None`: under its owner's.
        #[serde(default)]
        controller: Option<PlayerRef>,
        /// Onto the battlefield with these counters ("return it to the battlefield with a
        /// +1/+1 counter on it", CR 122.6): part of the move, so replacement effects see
        /// them and doublers apply. A fixed number of each. Serialized only when set.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        counters: Vec<(CounterKind, u32)>,
        /// Onto the battlefield "transformed": a double-faced card enters with its back
        /// face up (CR 712.11a); a card that isn't double-faced stays where it is.
        /// Serialized only when set.
        #[serde(default, skip_serializing_if = "core::ops::Not::not")]
        transformed: bool,
        /// Into a library (`to`: `LibraryTop`) beneath this many cards: "second from the
        /// top" is 1 (CR 401.7). Serialized only when set.
        #[serde(default, skip_serializing_if = "is_zero_u32")]
        below: u32,
        /// CR 611.2e. Continuous effects applying as each
        /// nontoken permanent enters the battlefield.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        entering: Vec<ContinuousEffect>,
    },
    /// Everything in a zone that matches, at once: "return all creatures to their owners'
    /// hands", "exile all artifacts", "return all creature cards from your graveyard to
    /// the battlefield", "shuffle your graveyard into your library". `whose`: on the
    /// battlefield, permanents those players control; in graveyards, theirs.
    MoveAll {
        from: CardZone,
        whose: PlayerRef,
        cards: Vec<Selector>,
        to: CardDest,
        /// Then those players shuffle their libraries (CR 701.24d: even if nothing moved).
        #[serde(default)]
        shuffle: bool,
        /// CR 401.4. Randomize just the cards that reach the
        /// bottom, preserving the rest of the library.
        #[serde(default, skip_serializing_if = "core::ops::Not::not")]
        random_bottom: bool,
        /// "… onto the battlefield under your control" (CR 110.2a): who controls what
        /// enters; otherwise each card's owner. Serialized only when set.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        controller: Option<PlayerRef>,
        /// CR 608.2h. Compare power or toughness before moving any creature.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        stat: Option<Box<StatComparison>>,
    },
    /// A spell or a non-mana ability adds mana (CR 106.4, 605.5): "add {R} for each tapped
    /// land your opponents control", "add {G}{G}". `amount` mana of the one type.
    AddMana {
        who: PlayerRef,
        mana: ManaType,
        amount: Amount,
    },
    /// Several instructions that happen at the same time: "destroy two target creatures"
    /// is one event, not one after the other. Only for instructions that are a single
    /// event or change each (no choices, nothing done in steps).
    Together(Vec<Effect>),
    /// "Put N [kind] counters on each [permanent]" — all at once.
    PutCountersAll {
        /// CR 608.2h. Restrict recipients to permanents currently
        /// controlled by this mode's targeted player.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        controller: Option<u8>,
        /// D-1036. That player puts the counters on their own
        /// permanents, including for triggers and replacements.
        #[serde(default, skip_serializing_if = "core::ops::Not::not")]
        by_target: bool,
        what: Selector,
        kind: CounterKind,
        count: Amount,
    },
    /// "Exile [this spell]", "shuffle [this spell] into its owner's library", "return it
    /// to its owner's hand": where the resolving instant or sorcery goes as it finishes
    /// resolving, instead of its owner's graveyard (CR 608.2n).
    ThisSpellTo {
        to: CardDest,
        /// Then its owner shuffles their library.
        #[serde(default)]
        shuffle: bool,
    },
    /// A cost paid while the spell or ability resolves (CR 118.12): "[`unpaid`] unless
    /// [who] pays [cost]", or "[who] may pay [cost]. If they do, [`paid`]". The player is
    /// asked only if they can pay; one of the two instructions is usually empty.
    Pay {
        who: PlayerRef,
        cost: Cost,
        paid: Box<Effect>,
        unpaid: Box<Effect>,
    },
    /// CR 611.2: for a while, abilities work without being on any object — "target
    /// creature can't be blocked this turn", "prevent all combat damage that would be
    /// dealt this turn". `abilities` are indices into [`CardDef::granted`] of this card;
    /// in them "this" is the source of the spell or ability that made the effect, "you"
    /// its controller, and `Remembered` what the effect is `about`.
    Lasting {
        abilities: Vec<u16>,
        /// The object the effect is about; the effect ends when it leaves the battlefield.
        about: Option<ObjRef>,
        /// Ends at cleanup (CR 514.2); otherwise it lasts.
        until_end_of_turn: bool,
        /// Ends when its source leaves the battlefield ("for as long as …").
        while_source: bool,
        /// "Until the end of your next turn" (CR 611.2a): ends at the cleanup of its
        /// controller's next turn. Serialized only when set.
        #[serde(default, skip_serializing_if = "core::ops::Not::not")]
        until_your_next_turn: bool,
        /// "Until your next turn" (D-109; CR 500.4, 800.4m): ends as its controller's next
        /// turn begins — or would have begun, if they have left the game. Serialized only
        /// when set.
        #[serde(default, skip_serializing_if = "core::ops::Not::not")]
        until_your_turn_begins: bool,
        /// CR 500.4, 611.2a. Ends as the controller's next end step begins.
        #[serde(default, skip_serializing_if = "core::ops::Not::not")]
        until_your_next_end_step: bool,
    },
    /// "[Who] may [effect]": a player other than the controller decides as this resolves
    /// ("that creature's controller may draw a card"). `who` is one player; a player who
    /// has left the game decides nothing, and nothing happens. (With `who` = you this is
    /// [`Effect::May`], which is what the compiler writes then.)
    PlayerMay {
        who: PlayerRef,
        effect: Box<Effect>,
    },
    /// "[first]. If you do, [then]": `then` happens only if `first` did something (CR
    /// 608.2c, 614.6) — "you may exile it. If you do, return another target card…" does
    /// nothing more if the card to exile is already gone.
    IfDone {
        first: Box<Effect>,
        then: Box<Effect>,
    },
    /// A spell or a non-mana ability adds `amount` mana of ONE type its controller chooses
    /// from `of` as it resolves (CR 106.4, 605.5a): "add one mana of any color" (Lotus
    /// Cobra's landfall, which is not a mana ability), "add three mana of any one color".
    AddManaOf {
        who: PlayerRef,
        of: Vec<ManaType>,
        amount: Amount,
    },
    /// CR 701.27a: "transform [it]" — turn a double-faced permanent over so that its
    /// other face is up. It stays the same object (CR 701.27c).
    Transform {
        what: ObjRef,
    },
    /// Perform the instruction, and remember what it did for the rest of this resolution
    /// (CR 608.2c, 400.7j): the cards it moved — as the objects they became — and the
    /// tokens it created are "those cards" ([`ObjRef::Noted`], [`Selector::noted`],
    /// [`Amount::Noted`]). Of a [`Effect::Dig`], only the cards put in its first place.
    /// Forge's "remembered" cards of a chain that forgets them when it ends (D-069); not
    /// the same as what a lasting effect is about (`ObjFilter::Remembered`).
    Note(Box<Effect>),
    /// "If [condition], [instruction]": the condition is checked as this instruction is
    /// reached (CR 608.2c); amounts in it are counted then, and may count "those cards".
    If {
        test: Condition,
        then: Box<Effect>,
    },
    /// "Its controller sacrifices it" of the ability's source, whoever controls it now
    /// (CR 702.74a, evoke; 701.21a): unlike [`Effect::SacrificeThis`] not only by the
    /// ability's controller.
    ControllerSacrificesThis,
    /// Choose up to `count` (or as many as possible if required) tapped permanents
    /// matching `what` (anyone's, unless the selector says whose) as this resolves and
    /// untaps them (CR 701.26b). Not targets.
    UntapChosen {
        what: Selector,
        count: Amount,
        #[serde(default, skip_serializing_if = "is_false")]
        must: bool,
    },
    /// CR 701.34a. Choose any number of permanents and players with
    /// counters and give each another counter of each kind already there.
    Proliferate,
    /// CR 608.2h, 701.34a. Determine the number once and
    /// proliferate that many times, making independent choices.
    ProliferateTimes(Amount),
    /// CR 603.7: create a delayed triggered ability — "at the beginning of the next
    /// turn's upkeep, draw a card", "at the beginning of your next main phase, add {C}
    /// equal to that spell's mana value". `ability` indexes [`CardDef::granted`]: an
    /// [`AbilityDef::Triggered`] (so far only "at the beginning of [step]"). It triggers
    /// once (CR 603.7c) and is then gone; its controller is this spell or ability's
    /// controller (CR 603.7d) and its source this one's source (CR 603.7e).
    DelayedTrigger {
        ability: u16,
        window: DelayWindow,
        /// "That player" of the delayed ability, fixed now (CR 603.7c: it refers to
        /// what was determined as the delayed ability was created).
        #[serde(default)]
        player: Option<PlayerRef>,
        /// "That much" of the delayed ability, fixed now.
        #[serde(default)]
        amount: Option<Amount>,
        /// The objects the delayed ability is about ("return it", "sacrifice them"), fixed
        /// now (CR 603.7c): in it they are "those cards" ([`ObjRef::Noted`]), affected only
        /// while each is still the same object, where it was.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        objects: Option<ObjRef>,
        /// Those objects are one object: the text says "it" (CR 603.7c).
        #[serde(default, skip_serializing_if = "is_false")]
        one: bool,
        /// CR 603.7b: it has a stated duration ("until end of turn, whenever …", "whenever
        /// … this turn"; with [`DelayWindow::Next`], for the rest of the game): it triggers
        /// every time its event happens until then, not only once (D-106).
        #[serde(default, skip_serializing_if = "is_false")]
        every_time: bool,
    },
    /// "[Who] may draw up to N cards": the player who would draw chooses how many, from 0
    /// to N, as it resolves (CR 107.1c, 608.2d), then draws that many.
    DrawUpTo {
        who: PlayerRef,
        amount: Amount,
    },
    /// CR 701.24a: the players shuffle their libraries.
    Shuffle {
        who: PlayerRef,
    },
    /// "Choose a creature type / a color.": the controller chooses as this resolves (CR
    /// 608.2c); "the chosen type" in the instructions after it is that choice (CR 607.2d).
    Choose(ChoiceOf),
    /// CR 101.4, 608.2d. Each player names a creature type. Return
    /// every creature card of any of those types from all graveyards.
    ReturnChosenTypes,
    /// CR 701.19a: "regenerate [permanent]" — the next time it would be destroyed this
    /// turn, instead all damage is removed from it, its controller taps it, and it is
    /// removed from combat (a regeneration shield, CR 614.8).
    Regenerate {
        what: ObjRef,
    },
    /// CR 115.7: change the targets of the spell or ability in target slot `what`. `single`:
    /// "change the target of target spell with a single target" (CR 115.7a — to another
    /// legal target if there is one, else it stays); otherwise "you may choose new targets
    /// for target spell" (CR 115.7d — each target may be kept or changed to a legal one).
    /// The new targets are chosen by this spell's controller; legal is as for the changed
    /// spell or ability and its controller. Modes, X and divisions stay (CR 115.7f).
    ChangeTargets {
        what: TargetRef,
        single: bool,
    },
    /// "[Destroy …]. It can't be regenerated." (CR 701.19c): the destruction this
    /// instruction — a `Destroy` or `DestroyAll` — causes can't be replaced by
    /// regeneration.
    CantBeRegenerated(Box<Effect>),
    /// CR 707, 111.12: "create `count` tokens that are copies of [`what`][, except …]"
    /// under the controller's control. A copy of an object that is gone isn't made.
    CopyPermanent {
        what: CopyWhat,
        count: Amount,
        /// Part of the tokens' copiable values (CR 707.9).
        #[serde(default)]
        except: Vec<CopyExcept>,
        /// Not copiable: "that token gains haste" — for as long as it is on the
        /// battlefield (CR 611.2).
        #[serde(default)]
        gains: Vec<Keyword>,
        /// The tokens enter tapped.
        #[serde(default)]
        tapped: bool,
        /// The tokens enter attacking (CR 508.4).
        #[serde(default)]
        attacking: bool,
    },
    /// D-1055. All matching permanents copy a single model.
    /// For a choice during resolution the model is excluded.
    CopyMatching {
        affected: Selector,
        target: Option<u8>,
        /// CR 611.2c. “Each other” excludes the chosen target.
        #[serde(default, skip_serializing_if = "core::ops::Not::not")]
        exclude_target: bool,
        /// CR 707.9b. Only the changed permanents receive these.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        except: Vec<CopyExcept>,
        optional: bool,
        until_end_of_turn: bool,
    },
    /// CR 707.4. Become a copy without entering or leaving.
    BecomeCopy {
        /// D-1051. A distinct permanent target. Absent for the source.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        recipient: Option<u8>,
        what: ObjRef,
        #[serde(default)]
        except: Vec<CopyExcept>,
        /// CR 707.9a. Also copy the ability currently resolving.
        #[serde(default, skip_serializing_if = "core::ops::Not::not")]
        keep_ability: bool,
        #[serde(default, skip_serializing_if = "core::ops::Not::not")]
        until_end_of_turn: bool,
    },
    /// "Sacrifice it / them" (CR 701.21a): each of the objects, if it is still on the
    /// battlefield under the control of the ability's controller.
    SacrificeIt {
        what: ObjRef,
    },
    /// CR 707.10: "copy [`what`]" — `count` copies of a spell or ability on the stack (as
    /// it last was there, if it has left: CR 608.2h), each put on the stack under the
    /// controller's control with everything decided for the original. `new_targets`: "you
    /// may choose new targets for the copy" (CR 707.10c), chosen as each copy is made.
    /// `except`: part of a spell copy's copiable values ("except that the copy is red").
    CopySpell {
        /// D-1274. On a permanent spell copy, grant haste and
        /// this end-step sacrifice ability outside copiable values.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        haste_and_sacrifice: Option<u16>,
        /// CR 101.2. The activation containing this instruction
        /// cannot itself be copied on the stack.
        #[serde(default, skip_serializing_if = "core::ops::Not::not")]
        uncopyable: bool,
        /// D-477. Otherwise the resolving spell or ability's controller.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        copier: Option<PlayerRef>,
        what: ObjRef,
        count: Amount,
        new_targets: bool,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        except: Vec<CopyExcept>,
    },
    /// CR 114.2: "You get an emblem with [abilities]": the controller puts an emblem into the
    /// command zone, owned and controlled by them, whose only characteristics are these
    /// abilities (indices into [`CardDef::granted`] of this card; CR 114.3). Its abilities
    /// work from the command zone (CR 114.4); in them "this" is the emblem.
    Emblem {
        abilities: Vec<u16>,
    },
    /// CR 701.6a: "counter that spell or ability" — the spell or ability `what` names (a
    /// "becomes the target" trigger's), if it is still on the stack. A countered spell goes
    /// to its owner's graveyard; a countered ability is removed from the stack.
    CounterIt {
        what: ObjRef,
    },
    /// CR 701.20: "[who] reveals cards from the top of their library until they reveal
    /// `count` [cards matching `until`]. Put those cards `found_to` and the rest `rest_to`"
    /// (in a random order with `rest_random`), then (`shuffle`) shuffle. With fewer such
    /// cards, every card is revealed and the found ones go `found_to` all the same.
    DigUntil {
        who: PlayerRef,
        until: Vec<Selector>,
        /// D-634. Match a permanent card sharing any card type with
        /// the targeted permanent, using last known information.
        #[serde(default, skip_serializing_if = "core::ops::Not::not")]
        share_target_type: bool,
        /// D-1399. The last creature types of the dying permanent.
        #[serde(default, skip_serializing_if = "core::ops::Not::not")]
        share_dying_creature_type: bool,
        /// D-1804, D-2563. A card from the targeted or triggering
        /// player's library enters under the ability controller's control.
        #[serde(default, skip_serializing_if = "core::ops::Not::not")]
        gain_control: bool,
        count: Amount,
        found_to: CardDest,
        /// D-1364. The found cards may enter. Declining a single
        /// offer can send it to hand instead of with the remainder.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        on_decline: Option<CardDest>,
        rest_to: CardDest,
        #[serde(default, skip_serializing_if = "core::ops::Not::not")]
        rest_random: bool,
        #[serde(default, skip_serializing_if = "core::ops::Not::not")]
        shuffle: bool,
    },
    /// "Create `count` tapped … tokens": [`Effect::CreateToken`], the tokens entering the
    /// battlefield tapped (CR 110.5b, 614.1d; Forge `TokenTapped$ True`). They are not
    /// tapped by anything, so nothing triggers on it. (A separate variant, not a flag: a
    /// field added to `CreateToken` would change the hash of every catalog, D-097.)
    CreateTappedToken {
        token: String,
        count: Amount,
        who: PlayerRef,
    },
    /// CR 701.15a: "goad [creature]" — until the controller's next turn it attacks each
    /// combat if able and attacks a player other than the controller if able (701.15b).
    Goad {
        what: ObjRef,
    },
    /// CR 701.15a: "goad all [selector]" — each permanent that matches as it resolves.
    GoadAll(Selector),
    /// D-688. A fixed pair of permanents for one combat or this turn.
    RequireBlock {
        blocker: ObjRef,
        attacker: ObjRef,
        this_combat: bool,
    },
    /// CR 122.1: "[who] gets N [kind] counters" — counters on players: poison ("that player
    /// gets two poison counters", CR 122.1f), energy ("you get {E}{E}", CR 107.14),
    /// experience. Put through the replacement pipeline (CR 614.1a).
    PlayerCounters {
        who: PlayerRef,
        kind: CounterKind,
        count: Amount,
    },
    /// CR 608.2g: "[you may] cast [cards] [without paying their mana costs]" / "play it" as
    /// this resolves — the player casts each chosen card then (following 601.2a–i, timing
    /// ignored, no priority after it) or, for a land, plays it if they could play a land now
    /// (CR 305.2b, 305.3). D-103.
    PlayNow {
        from: PlaySource,
        /// "Cast": spells only, a land isn't played.
        cast_only: bool,
        /// What the spell must be ("with mana value 5 or less"); empty: anything.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        spells: Vec<Selector>,
        /// "Without paying its mana cost" (CR 118.9: an alternative cost; X is 0, 107.3b).
        free: bool,
        /// "You may".
        optional: bool,
        /// How many of them; `None`: any number of them.
        count: Option<u32>,
    },
    /// CR 120.9. The current top card of each library belonging
    /// to an opponent dealt damage in the triggering group.
    ExileDamagedTop,
    /// "[Who] exiles the top N cards of [their] library" (CR 406.3: face up, seen by every
    /// player as they arrive; nobody looks first). D-103.
    ExileTop {
        who: PlayerRef,
        count: Amount,
    },
    /// CR 400.7, 406.3. Put all matching permanent cards from
    /// the top of your library exiled by the preceding instruction
    /// onto the battlefield together.
    PutExiledPermanents(CardType),
    /// CR 406.3, 608.2d. Any number of land cards in exile
    /// owned by that player, under your control.
    PutExiledLands {
        owner: PlayerRef,
    },
    /// "Create `count` [tapped] … tokens that are attacking": [`Effect::CreateToken`], the
    /// tokens entering the battlefield attacking (CR 508.4; Forge `TokenAttacking$ True`)
    /// — and tapped, if `tapped`. Their controller chooses what they attack as they enter;
    /// they were never declared as attackers.
    CreateAttackingToken {
        token: String,
        count: Amount,
        who: PlayerRef,
        #[serde(default)]
        tapped: bool,
    },
    /// CR 701.10e: "double the number of [kind] counters on [object]" (every kind, if
    /// `kind` is `None`) — give it as many counters of each as it has as this resolves. A
    /// put like any other: replacement effects apply, "whenever counters are put" triggers.
    DoubleCounters {
        what: ObjRef,
        #[serde(default)]
        kind: Option<CounterKind>,
    },
    /// [`Effect::DoubleCounters`] on each permanent that matches as this resolves.
    DoubleCountersAll {
        what: Selector,
        #[serde(default)]
        kind: Option<CounterKind>,
    },
    /// CR 701.10e: "double the number of each kind of counter you have" — poison, energy,
    /// experience (CR 122.1) on these players.
    DoublePlayerCounters {
        who: PlayerRef,
        #[serde(default)]
        kind: Option<CounterKind>,
    },
    /// "If [test], [then]. Otherwise, [otherwise]" — the condition is counted once, as this
    /// instruction is reached (as for [`Effect::If`]), and exactly one of the two happens
    /// (Forge `Branch`: `BranchConditionSVar$`, `TrueSubAbility$`, `FalseSubAbility$`).
    IfElse {
        test: Condition,
        then: Box<Effect>,
        otherwise: Box<Effect>,
    },
    /// CR 702.26b: "[permanent] phases out" (with what is attached to it, 702.26g). It
    /// phases in during the untap step of the player who controlled it (702.26a).
    PhaseOut {
        what: ObjRef,
    },
    /// CR 702.26b: "all [permanents matching] phase out", at once — each permanent that
    /// matches as this resolves.
    PhaseOutAll(Selector),
    /// CR 709.5f–g. Choose a door on resolution. With no target,
    /// choose a Room you control with a locked door and unlock one.
    ChangeDoor {
        room: Option<ObjRef>,
        allow_lock: bool,
    },
    /// "[Player] chooses one: [option], or [option]" — a choice made as this resolves
    /// (CR 608.2d), not modes chosen as it is cast (700.2): one player (`who`) picks one of
    /// `options` now, and it happens; none of them has a target of its own (D-113).
    ChooseOne {
        who: PlayerRef,
        options: Vec<Effect>,
    },
    /// CR 702.24a (cumulative upkeep, D-113): "[if this permanent is on the battlefield,]
    /// you may pay [`cost`] for each [`kind`] counter on it. If you don't, [`unpaid`]" — the
    /// cost counted as it resolves (mana, life or one sacrifice), paid in full
    /// or not at all. Nothing happens once the permanent has left the battlefield.
    PayForEachCounter {
        kind: CounterKind,
        cost: Cost,
        unpaid: Box<Effect>,
    },
    /// CR 701.3 (D-114): "attach [`what`] to [`to`]" — each Aura or Equipment `what` names
    /// to the object `to` names (one of them, chosen by the attachment's controller, if it
    /// names several: CR 301.5c, 303.4d). Not targeting unless the ability targets (115.10a):
    /// an object it can't be attached to, it doesn't move (701.3b, 303.4j). ("Attach this
    /// permanent to …" is [`Effect::AttachThis`].)
    Attach {
        what: ObjRef,
        to: ObjRef,
    },
    /// CR 615.7 (2026-11-06): like `PreventNext`, with the size determined at resolution.
    /// The original fixed form keeps its RON and save-game representation.
    PreventNextCounted {
        to: TargetRef,
        amount: Amount,
    },
    /// CR 701.16a, 111.10f: investigate `count` times. `token` names the catalog's
    /// Clue token. Each investigation is a separate creation event.
    Investigate {
        token: String,
        count: Amount,
        who: PlayerRef,
    },
    /// CR 701.14 (2026-11-06): both creatures must still be present. They deal
    /// noncombat damage simultaneously, or one deals twice its power to itself.
    Fight {
        first: ObjRef,
        second: ObjRef,
    },
    /// CR 701.47 (2026-11-06): create a 0/0 black Army of the given
    /// subtype if necessary, then reinforce one Army creature you control.
    Amass {
        token: String,
        subtype: CreatureType,
        count: Amount,
    },
    /// CR 608.2c, 701.8a: a single destruction instruction with several
    /// alternatives, possibly restricted to attachments of a target.
    DestroyMatching {
        what: Vec<Selector>,
        attached_to_target: Option<u8>,
    },
    /// CR 726.1, 726.3. One player takes the designation.
    BecomeMonarch {
        who: PlayerRef,
    },
    /// CR 701.26a–b, 608.2d. At resolution exactly one is possible.
    /// Enclose in May if the player can decline.
    TapOrUntap {
        what: ObjRef,
    },
    /// CR 610.3b. Exile a targeted creature until an opponent of
    /// this trigger's controller becomes the monarch.
    ExileUntilOpponentMonarch,
    /// CR 610.3: exile a permanent until this source leaves the battlefield.
    ExileUntilSourceLeaves {
        what: ObjRef,
    },
    /// CR 122.1, 608.2d. No count means all counters, or any
    /// number when up_to. No kind permits any mixture.
    RemoveCounters {
        from: CounterSubject,
        kind: Option<CounterKind>,
        count: Option<Amount>,
        up_to: bool,
    },
    /// CR 701.44a–c: one permanent explores, possibly repeatedly.
    Explore {
        what: ObjRef,
        count: Amount,
    },
    /// CR 701.44d: each matching permanent explores once.
    ExploreAll(Selector),
    /// CR 701.50a, d: one permanent connives N (one action).
    Connive {
        what: ObjRef,
        count: Amount,
    },
    /// CR 702.85a, D-171. Only as the body of a trigger on casting this
    /// spell. The threshold is this spell's mana value on the stack.
    Cascade,
    /// The divided instruction on the target group starting at `first`.
    Divide {
        first: u8,
    },
    /// CR 701.21a. Each player sacrifices all their permanents that
    /// match any selector. An empty filter means all permanents.
    SacrificeAll(Vec<Selector>),
    /// CR 608.2e. You may sacrifice one of these types, then each
    /// opponent may sacrifice a permanent sharing a type with it.
    /// Each opponent who didn't loses life and you draw for each.
    MatchingSacrifices {
        types: Vec<CardType>,
        life_loss: u32,
        draw: u32,
    },
    /// A choice of permanents from a union of filters, optionally up to
    /// an amount. Each player chooses among their own permanents.
    SacrificeChoice {
        who: PlayerRef,
        cards: Vec<Selector>,
        /// None when any number may be sacrificed.
        amount: Option<Amount>,
        up_to: bool,
        /// Compare all eligible types together for each player.
        #[serde(default, skip_serializing_if = "core::ops::Not::not")]
        greatest_mana_value: bool,
    },
    /// "Its controller sacrifices it" even if control has changed.
    ControllerSacrifices {
        what: ObjRef,
    },
    /// CR 705.2. Perform the flips in order. Each nonempty group
    /// gives its branch the number of matching outcomes.
    FlipCoin {
        who: PlayerRef,
        /// None means until the first loss.
        count: Option<u32>,
        /// Heads/tails only. No one wins or loses these flips.
        no_call: bool,
        won_or_heads: Box<Effect>,
        lost_or_tails: Box<Effect>,
    },
    /// CR 702.184a. The highest printed station threshold is useful for
    /// display and decisions. It never restricts activation (CR 722.4).
    Station {
        threshold: u32,
    },
    /// CR 706. A single instruction by the ability's controller.
    RollDice(Box<DiceRoll>),
    /// CR 717.2a, 717.2c. Set this permanent's level on resolution.
    SetClassLevel(u8),
    /// CR 500.7. Insert after the current turn.
    ExtraTurns {
        who: PlayerRef,
        count: Amount,
        special: Option<ExtraTurnRule>,
    },
    /// CR 104.3e. All matching players lose simultaneously.
    LoseGame {
        who: PlayerRef,
        at_life: Option<i32>,
    },
    /// CR 702.101a. The hybrid symbol is in reminder text only
    /// (CR 903.4c). Expand its payment when resolving the trigger.
    Extort,
    /// CR 104.1, 104.2b. A single player wins immediately.
    WinGame {
        who: PlayerRef,
    },
    /// CR 118.3c, 118.12. A required mana payment. A player may
    /// decline to activate mana abilities, but must use available mana.
    PayOrLose(ManaCost),
    /// CR 115.3, 608.2b. Apply one instruction simultaneously to each
    /// legal member of the variable group, binding slot zero in turn.
    EachTarget(Box<Effect>),
    /// CR 500.8–10. Insert after the current phase if it matches.
    ExtraPhases {
        phase: AddedPhase,
        after: PhaseBoundary,
        count: Amount,
        followed_by_main: bool,
        /// CR 603.7. A granted ability for this combat alone.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        untap_trigger: Option<u16>,
    },
    /// CR 508.1k, 508.4. Matching permanents declared as attackers
    /// earlier in this turn, even if no longer attacking.
    UntapDeclared(Selector),
    /// Untap this permanent and every matching permanent.
    UntapIncludingSource(Selector),
    /// CR 701.57a. The controller discovers N.
    Discover(Amount),
    /// CR 701.57c. Create tapped tokens equal to the positive difference
    /// between the limit and the discovered card's mana value.
    DiscoverForTokens {
        limit: u32,
        token: String,
    },
    /// CR 702.62a. Remove a time counter or offer the suspended card.
    Suspend {
        last: bool,
    },
    /// CR 111.3. The creating effect defines the token's copiable
    /// power and toughness once, as it creates the token.
    CreateSizedToken {
        token: String,
        count: Amount,
        stats: Box<(Amount, Amount)>,
        who: PlayerRef,
        tapped: bool,
        attacking: bool,
    },
    /// CR 702.185a. Exile the remembered permanent. A permission
    /// for its owner follows that new object for the rest of its stay.
    WarpExile {
        permission: u16,
    },
    /// D-216. A change with a specified end other than cleanup.
    ApplyUntil {
        what: ObjRef,
        effects: Vec<ContinuousEffect>,
        until: EffectBoundary,
    },
    /// The set is locked in at resolution (CR 611.2c).
    ApplyAllUntil {
        affected: Selector,
        effects: Vec<ContinuousEffect>,
        until: EffectBoundary,
    },
    /// D-216, D-434. For this combat only. An object reference
    /// identifies a fixed set of permanents, None a global rule.
    CombatLasting {
        abilities: Vec<u16>,
        about: Option<ObjRef>,
    },
    /// CR 701.40, 701.58, 701.62. Hand choices take one card.
    /// A repeated dread instruction looks again between entries.
    Manifest {
        who: PlayerRef,
        how: ManifestMode,
        amount: Amount,
    },
    /// CR 303.4i. Create an Aura token already attached to a
    /// specific permanent, provided the attachment would be legal.
    CreateAuraToken {
        token: String,
        host: ObjRef,
    },
    /// CR 702.35a. Offer the madness cost or move the card to its graveyard.
    Madness,
    /// CR 708.8. Directly turn up a permanent. With reveal_creature,
    /// first reveal it and allow the turn only for a creature card.
    TurnFaceUp {
        what: ObjRef,
        reveal_creature: bool,
    },
    /// CR 608.2d. A choice during resolution, without targeting.
    ChooseTurnUp {
        what: Selector,
        optional: bool,
    },
    /// CR 701.53. One Incubator, entering with this many +1/+1 counters.
    Incubate {
        token: String,
        count: Amount,
        who: PlayerRef,
        /// CR 701.53a. Separate creations, not the number of tokens in one batch.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        times: Option<Box<Amount>>,
    },
    /// CR 701.27. Transform every matching permanent, or choose one
    /// as the effect resolves (without targeting).
    TransformMatching {
        what: Selector,
        choose_one: bool,
    },
    /// CR 702.116a. A single batch of tapped, attacking copies.
    /// The enclosing trigger remembers these for its delayed exile.
    Myriad,
    /// CR 723.3. Add or remove the designation of one permanent.
    Prepare {
        what: ObjRef,
        prepared: bool,
    },
    /// CR 702.49a–d. Enter tapped and attacking the paid-for defender.
    Ninjutsu,
    /// CR 702.141. Make one copy of the exiled card per opponent,
    /// each with haste and its own attack requirement this turn.
    Encore,
    /// CR 702.110a. As the trigger resolves the controller may
    /// sacrifice one creature, including the source itself.
    Exploit,
    /// D-473. Its controller mills one to three cards and may
    /// cast the first different-named nonland found in exile.
    CounterDifferent,
    /// CR 614.15, 701.6a. The counter instruction replaces its
    /// own graveyard move. Only a spell can have this destination.
    CounterTo {
        what: TargetRef,
        to: CardDest,
    },
    /// CR 508.4. Create a batch attacking specified defenders.
    CreateAttackersPerOpponent {
        token: String,
        count: u32,
        tapped: bool,
        #[serde(default, skip_serializing_if = "AttackAssignment::allows_walkers")]
        assignment: AttackAssignment,
    },
    /// CR 702.123a. Choose counters on the source or Servo tokens
    /// during resolution. Tokens are mandatory if the source is gone.
    Fabricate(u32),
    /// CR 702.95a. Pair this creature with an unpaired creature on resolution.
    Soulbond,
    /// CR 720.3b. Designate the resolving trigger's source as solved.
    SolveCase,
    /// CR 702.128. Create a white Zombie copy with no mana cost.
    Embalm,
    /// CR 702.129. Create a 4/4 black Zombie copy with no mana cost.
    Eternalize,
    /// CR 608.2h. Place +1/+1 counters simultaneously, with a
    /// quantity determined separately for each creature.
    PutCountersPerCreature {
        what: Selector,
        by: CounterQuantity,
    },
    /// CR 122.8. Put as many counters of each kind as the departed
    /// permanent had on another permanent. Nothing is removed.
    PutDepartedCounters {
        what: ObjRef,
    },
    /// CR 603.7c, 122.6. Return the remembered card with the
    /// number established by the death trigger, even if zero.
    ReturnWithFewerCounters(CounterKind),
    /// CR 701.20a/e. One card chosen uniformly without moving it.
    RandomHandCard {
        who: PlayerRef,
        private: bool,
    },
    /// CR 701.20e. The controller privately sees the specified player's
    /// hand or just the top card of that player's library.
    LookAt {
        who: PlayerRef,
        top: bool,
    },
    /// CR 122.5. Without a named kind, choose one counter or
    /// move any number (or all) across every available kind.
    MoveCounters {
        route: CounterRoute,
        kind: Option<CounterKind>,
        count: MoveCount,
    },
    /// CR 608.2d. Note an opponent-owned card in exile with a counter of this kind.
    /// The choice is made at resolution, without targeting or requiring a particular source.
    ChooseMarkedExile(CounterKind),
    /// CR 607.3. Note one current card exiled by this source's
    /// linked ability. If there is no such card, note nothing.
    ChooseLinkedCard,
    /// CR 701.17c. Put one qualifying card from the current mill
    /// onto the battlefield, if possible.
    PutMilledPermanent(Vec<Selector>),
    /// CR 701.17c. Pick from this resolution's milled cards in a public
    /// zone for their owners' hands. A nonmandatory pick permits taking none.
    RecoverMilled {
        cards: Vec<Selector>,
        must: bool,
        /// D-727. Absent for a single card, including older saves.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        up_to: Option<u8>,
    },
    /// D-338. Choose cards drawn this turn that are still in hand.
    /// Return each to the library top unless its owner pays life.
    PayForDrawn {
        count: u8,
        life: u32,
    },
    /// CR 120.1. A single damage event with one source per creature.
    EachCreatureDamagesController(u32),
    /// CR 608.2h, 400.7j. Use the targeted creature's current power
    /// and abilities. A graveyard slot refers to the permanent put
    /// onto the battlefield by the preceding noted return.
    CreatureDamagesOthers {
        source: u8,
        opponents: bool,
    },
    /// D-358. Permanently change the source's enchant ability, put
    /// the enchanted card (or a targeted one) onto the battlefield,
    /// attach and set up a delayed sacrifice of that exact object.
    ReanimateAura {
        targeted: bool,
        tapped: bool,
        enchant: u16,
        leave: u16,
    },
    /// CR 607.2a. Remember only the cards actually moved to exile
    /// by this instruction. Later abilities read them while in exile.
    Imprint(Box<Effect>),
    /// CR 701.21a. That player sacrifices that permanent, only
    /// if they still control it when the trigger resolves.
    TriggeringPlayerSacrifices,
    /// CR 611.2, 614.17. Protect your next matching spell this turn.
    /// An empty list accepts any spell. Otherwise any listed type matches.
    ProtectNextSpell {
        types: Vec<CardType>,
    },
    /// CR 702.75a. Look, exile one card face down and randomize the rest.
    Hideaway(u32),
    /// CR 106.4, 605.5, 608.2d. One player adds mana in
    /// any combination of the indicated types.
    AddManaCombination {
        who: PlayerRef,
        of: Vec<ManaType>,
        amount: Amount,
    },
    /// CR 115.10, 611.2c. The player is targeted. Choose the
    /// matching permanents they control when this resolves.
    ApplyControlled {
        target: u8,
        affected: Selector,
        effects: Vec<ContinuousEffect>,
        until_end_of_turn: bool,
    },
    /// CR 702.1c, 611.2c. Read all the listed abilities from
    /// your creatures or your creature cards in the graveyard.
    /// Grant the ones present for the rest of the turn.
    ShareKeywords {
        from_graveyard: bool,
        self_only: bool,
        listed: Vec<SharedKeyword>,
    },
    /// CR 118.12a. The player under whose control the permanent
    /// entered may tap it. Perform this instruction if they don't.
    UnlessTapEntrant(Box<Effect>),
    /// CR 611.2c, 702.34a. Until end of turn, grant the indexed
    /// flashback ability to one targeted card or to all instant
    /// and sorcery cards currently in your graveyard.
    GrantFlashback {
        ability: u16,
        target: Option<u8>,
    },
    /// CR 106.4, 500.5, 514.2. Only mana from this instruction
    /// persists through step and phase boundaries until cleanup.
    PersistentMana(Box<PersistentMana>),
    /// CR 406.3. Exile your top card face down without looking at it.
    ExileTopFaceDown,
    /// CR 611.2c, 707.2. A keyword instruction addressed to the
    /// tokens actually created, separate from their copiable values.
    GrantCreatedTokens {
        create: Box<Effect>,
        keywords: Vec<Keyword>,
        until_end_of_turn: bool,
    },
    /// CR 506.4. Stop this creature attacking or blocking.
    RemoveFromCombat {
        what: ObjRef,
    },
    /// D-430. Assign distinct cards from one private look to the
    /// listed places in sequence, stopping if they run out.
    DivideThree(ThreeDestinations),
    /// CR 701.34, 702.26. Then choose any number of permanents
    /// you control that received counters this way to phase out.
    ProliferateThenPhase,
    /// CR 400.3, 701.24d. Shuffle both complete zones into
    /// each affected player's own library in one instruction.
    ShuffleHandAndGraveyard {
        who: PlayerRef,
    },
    /// CR 613.1b. That player gains control of this permanent.
    GiveControlToTriggeringPlayer,
    /// CR 107.3f, 118.12. Choose X matching untapped permanents
    /// as a trigger resolves. X belongs to the paid instructions.
    TapForX {
        what: Vec<Selector>,
        paid: Box<Effect>,
    },
    /// CR 609.7a, 615.5, 615.8. Choose a source. Prevent its next
    /// damage to you and deal that much to the source's controller.
    ReflectNext,
    /// CR 115.7a-b. Change an existing target to this permanent.
    RedirectToSource {
        what: TargetRef,
        all: bool,
    },
    /// CR 701.64. Harness this permanent.
    Harness,
    /// CR 702.151a. Attach to another target creature you
    /// control, or unattach without a target.
    Reconfigure {
        target: Option<u8>,
    },
    /// CR 608.2c. Move the resolving spell before continuing.
    ThisSpellToLibrary {
        below: u32,
    },
    /// CR 121.2, 608.2h. Each opponent draws one, then the
    /// controller draws one per opponent who actually drew.
    DrawForEachDrawingOpponent,
    /// D-593. Choose a generic mana payment during resolution,
    /// no more than the triggering life gain. Draw that many cards.
    PayForLifeGainDraw,
    /// D-905. The payer chooses how much life when this resolves.
    PayLifeForDraw,
    /// D-472. Exile one top card at a time. The player can keep
    /// the most recent one only before a name is repeated.
    ExileUntilDuplicate,
    /// D-1066. Keep exiling the top card until the mana values
    /// of cards actually exiled this way reach this minimum.
    ExileToManaValue(u32),
    /// D-467. Repeat X simultaneous choices for the spell's opponents.
    RepeatedPayments {
        life: u32,
    },
    /// CR 701.50b-c. Each creature used for convoke connives.
    ConniveConvokers,
    /// CR 701.70. Draw, discard and create a token for a nonland.
    Recruit,
    /// CR 702.26. The player is the target. Their creatures
    /// phase out together with their attached permanents.
    PhaseOutCreatures(PlayerRef),
    /// D-470. One token per permanent that reached the named
    /// destination. Use each permanent's last controller.
    TokensForMoved {
        token: String,
        exiled: bool,
    },
    /// D-471. Reveal this many cards, have an opponent split them
    /// and choose a pile for your hand. Put the rest in your graveyard.
    RevealPiles(u32),
    /// D-1211. From the lands found by this search, put one
    /// onto the battlefield tapped and the others into your hand.
    AssignFoundLand,
    /// D-621. One private search, then a target opponent assigns
    /// a fixed number of the revealed cards to one destination.
    DivideSearch {
        limit: u32,
        different_names: bool,
        choose: u32,
        to_hand: bool,
    },
    /// CR 701.15. Each creature controlled by the targeted player.
    GoadCreatures(PlayerRef),
    /// CR 701.19. One shield on each matching permanent.
    RegenerateAll(Selector),
    /// CR 701.3, 613.7m. Any number of your Auras and Equipment
    /// to one target. Which to move is a resolution choice.
    AttachAny {
        target: u8,
        auras: bool,
        equipment: bool,
    },
    /// D-575. Pay to copy a creature this is attached to.
    /// If no token was created this way, create the named one.
    PayToCopyHost {
        mana: ManaCost,
        token: String,
    },
    /// CR 701.54. The Ring tempts this ability's controller.
    RingTempts,
    /// CR 601.2a,g–i. The next spell has convoke or improvise.
    NextTapPayment {
        convoke: bool,
    },
    /// CR 607.2a. Exile the entering ability's single target.
    ExileForOwnerToken,
    /// CR 607.3. When the source leaves, each owner of the
    /// linked cards creates an X/X token with X their combined mana value.
    LinkedOwnerTokens {
        token: String,
    },
    /// D-703. Choose all survivors first. Sacrifice the rest at once.
    KeepByType(KeepByType),
    /// CR 406.3, 608.2g, 702.166. Find one card, exile
    /// it face down and shuffle. If bargained, allow
    /// casting it free. Put it in hand if uncast.
    BargainSearch {
        max_mana_value: u32,
    },
    /// D-740. Each player exiles cards from their library up to and
    /// including the first nonland. You may cast any of those nonlands
    /// in any order without paying their mana costs.
    CastExiledNonlands,
    /// D-964. Each player exiles through a nonland. An opponent
    /// chooses a nonland. Cast up to this many spells for free from
    /// among all the other cards exiled this way (CR 608.2g).
    CastOtherExiled(u32),
    /// D-741. Simultaneous mills with each player ordering the
    /// resulting batch in their graveyard (CR 404.3).
    MillEach(u32),
    /// D-704. Each player places one counter, then sacrifices
    /// their other creatures. Keep the combat restriction separate.
    KeepCreatureWithVow {
        restriction: u16,
    },
    /// D-742. Search for a land, offer opponents the same search,
    /// repeat for each opponent who searched, then shuffle once each.
    OfferLandSearch,
    /// D-651. Gather public choices, share a simultaneous creation among
    /// accepting opponents, then reward the controller for each acceptance.
    OfferTokens {
        token: String,
        count: Amount,
        draw: bool,
    },
    /// CR 701.23h–i. Each last controller searches for a basic land
    /// per creature just exiled. Put them all onto the battlefield tapped.
    SearchForExiledCreatures,
    /// CR 608.2c, 701.23. Repeat the optional search once if
    /// still behind, then shuffle once for any completed searches.
    SearchWhileBehind(BasicLandType),
    /// CR 111.1, 701.17c. Each token made by this instruction
    /// gets one counter if a card of this color was milled.
    TokenThenMill {
        token: String,
        count: u32,
        color: Color,
        kind: CounterKind,
    },
    /// CR 400.7j, 603.7. The first departure returns the
    /// other cards still in exile from this activation cost.
    TokenForExileCost {
        token: String,
        departure: u16,
    },
    /// D-700. The card from the top of the library stays face
    /// down until a token made by this resolution leaves.
    ExileTopForToken {
        token: String,
        departure: u16,
    },
    /// D-701. Trade a private selection for the top cards,
    /// then order the selection on top of the library.
    ExchangeHandTop,
    /// D-743. Choose a name, exile this many top cards, then reveal
    /// through the first matching card. Only the match goes to hand.
    ExileThenRevealNamed(u32),
    /// D-705. One combined choice before removing the others.
    KeepSome(KeepSome),
    /// CR 118.12. Each controller may pay X life per matching
    /// permanent, then sacrifices all unpaid ones simultaneously.
    PayXLifeToKeep(CardType),
    /// D-706. Either put a land into play tapped or take one
    /// card into hand. Randomize the rest onto the bottom.
    PeekLandOrHand {
        count: u32,
    },
    /// D-706. Optional reveal and take, or optionally move to
    /// the graveyard. A declined card stays on top.
    PeekTakeOrLeave {
        cards: Vec<Selector>,
    },
    /// D-707. Cast one spell directly from a revealed or
    /// privately inspected group, then handle the uncast cards.
    LibraryCast(LibraryCast),
    /// CR 608.2f–g. A public search through one or more libraries.
    ExileForCast(ExileForCast),
    /// D-708. One optional card per represented type.
    RevealByType {
        count: u32,
    },
    /// D-708. The opponent and the controller lose life for
    /// the other's card and each take their own.
    RevealPair,
    /// D-709. Inspect first, then optionally sacrifice a
    /// creature to put a creature from that group into play.
    LookThenSacrifice {
        count: u32,
    },
    /// D-710. Each player reveals, count the nonland cards,
    /// perform the indicated reward, then each player draws.
    Parley(ParleyReward),
    /// CR 702.94. Offer the linked cost while the card is still in hand.
    Miracle,
    /// CR 701.65a. The owner of the resulting card in exile
    /// can cast it for two generic mana.
    Airbend {
        what: ObjRef,
    },
    /// CR 701.65a. Every creature except the one chosen
    /// target, or all creatures if the target was omitted.
    AirbendOtherCreatures {
        except: u8,
    },
    /// CR 702.11, 509.1b. One target and one color choice
    /// shared by the hexproof grant and this turn's evasion.
    ChooseColorEvasion {
        toxic: Option<u32>,
        restrictions: [u16; 5],
    },
    /// CR 608.2h. Compare all creatures against the target's
    /// power before any destruction can change it.
    DestroyStronger {
        than: u8,
    },
    /// CR 608.2c. Reveal and take the top card, lose life for
    /// its mana value, then choose whether to repeat.
    RepeatRevealLoss,
    /// D-1326. Shuffle, optionally exile one at a time, then check
    /// the total in exile before offering any number of casts.
    RepeatExileCast {
        limit: u16,
    },
    /// D-691. Repeatedly look, optionally pay to bottom the group,
    /// then shuffle the rest and order the last group on top.
    RepeatLook {
        count: u32,
        life: u32,
    },
    /// CR 701.42. Exile the matching pair, then check the physical cards.
    Meld {
        primary: String,
        partner: String,
        kind: CardType,
        result: String,
    },
    /// D-687. Create a token, mill a card and repeat with one additional
    /// loyalty counter if at least one card of the subtype was milled.
    RepeatTokenMill {
        token: String,
        subtype: CreatureType,
    },
    /// D-768. Limit destruction to permanents controlled by
    /// players dealt combat damage by this source this turn.
    DestroyByCombatHistory(Selector),
    /// D-770. Limit a generated noncreature casting restriction
    /// to target player until your next turn.
    RestrictDamagedPlayer {
        rule: u16,
    },
    /// CR 611.2a,c. Modify damage to the triggering player and
    /// their permanents until your next turn.
    ScaleDamageToRecipient {
        rule: u16,
    },
    /// CR 608.2d. Target first, then choose a player tied for
    /// the highest life total when this resolves.
    RestrictHighestLifeBlocks {
        rule: u16,
    },
    /// D-774. The player identified by the trigger puts a
    /// fixed number of counters on this same permanent.
    TriggeringPlayerPutsCounters {
        kind: CounterKind,
        count: u32,
    },
    /// D-775. The triggering player gets control of the
    /// equipped creature this turn. Then untap that creature.
    LendEquippedCreature,
    /// D-951. May unattach one Equipment from a creature you control,
    /// then tap that creature and grant the keyword until end of turn.
    UnattachAndGrant(Keyword),
    /// CR 608.2c. Create a token per opposing creature.
    /// Each fights a different one of those creatures.
    TokenFights {
        token: String,
    },
    /// CR 110.4a, 608.2h. Choose another permanent you control
    /// sharing a permanent type with the entering permanent.
    MayReturnSharingPermanentType,
    /// CR 608.2d. The spell controller chooses within an
    /// inclusive range before the creature instruction.
    ChooseSweepNumber {
        min: u8,
        max: u8,
        action: NumberedSweep,
    },
    /// D-777. Reveal secret choices together. Damage every
    /// highest chooser. All but the lowest discard and draw.
    SecretNumbers {
        draws: u32,
    },
    /// D-778. A private selection of zero or more cards in
    /// your hand. No limit means any number of cards.
    DiscardUpTo {
        limit: Option<u32>,
    },
    /// CR 608.2d, 611.2c. Choose a permanent as this resolves.
    /// It gains the listed keywords until end of turn.
    ChooseForKeywords {
        what: Selector,
        keywords: Vec<Keyword>,
    },
    /// CR 608.2d. Choose one permanent during resolution.
    ChooseCounterRecipient {
        what: Selector,
        kind: CounterKind,
        count: u32,
        optional: bool,
    },
    /// CR 702.179d. Resolve a player's inherent ability.
    IncreaseSpeed,
    /// CR 120.4. A subsequent gain equal to the damage actually dealt.
    DamageOpponentsAndGain(u32),
    /// CR 608.2h, 701.20. Compare against the single card revealed
    /// from hand to pay the spell's additional cost.
    ExileByReveal(RevealComparison),
    /// CR 303.4m. These targets enter attached to the
    /// current or last known host of the source.
    ReturnAttachedToHost,
    /// CR 701.24c–d. One shuffle per affected library.
    ShuffleSourceAndGraveyard,
    /// CR 602.2b, 613.1b. The targeted player gains control
    /// of the original source permanent without a duration.
    GiveControlToTarget(u8),
    /// CR 611.2c. Gain control of the creatures the targeted player controls.
    GainTargetPlayersCreatures(u8),
    /// CR 607.2a. On resolution choose one of the creature
    /// cards still in exile and put it under your control.
    PutLinkedCreature,
    /// CR 122.6, 607.2a. As above with additional entry counters.
    PutLinkedCreatureWithCounters {
        kind: CounterKind,
        number: u32,
    },
    /// CR 400.3, 607.2a. Only cards still exiled by the linked ability.
    LinkedToGraveyards,
    /// CR 118.12, 607.2a. Exclude the card just exiled by this trigger.
    LinkedOthersToGraveyards,
    /// CR 607.2a, 607.3. Resolve a separate leaves-the-battlefield
    /// trigger. All remaining cards return under their owners' control.
    LinkedToBattlefield {
        tapped: bool,
    },
    /// CR 400.3, 607.3. Return each object from this entry.
    LinkedToHands,
    /// CR 607.2a. Return the whole group linked by a discard trigger.
    LinkedGroupToHands,
    /// CR 118.12, 305.4. Offer another land placement after
    /// each draw until the player chooses none.
    RepeatLandDraw {
        tapped: bool,
        draws: u8,
    },
    /// CR 118.12. A player loses life unless they sacrifice a
    /// nonland permanent or discard a card.
    LossUnlessPayment {
        who: PlayerRef,
        life: u32,
    },
    /// CR 400.7j, 702.170c. The card just moved to exile becomes plotted.
    PlotNoted,
    /// CR 608.2b. If both targets are legal, simultaneously
    /// sacrifice the first and return the second.
    SacrificeAndReturn,
    /// D-869. CR 611.2a, c. Rule changes limited to one player until cleanup.
    /// For the triggering object's controller, apply the play permission
    /// to the cards exiled by the preceding instruction (D-2742).
    PlayerLasting {
        abilities: Vec<u16>,
        who: PlayerRef,
    },
    /// D-811. Collect each opponent's word before any actions.
    OpponentsChoose(OpponentChoices),
    /// D-966. CR 400.7j, 611.2a. Only the owner can cast the
    /// same card for as long as it remains exiled.
    OwnerCastNoted {
        rule: u16,
    },
    /// D-870. CR 608.2h. The owner's restriction uses target zero's
    /// last known battlefield name.
    RestrictReturnedName {
        rule: u16,
    },
    /// D-871. CR 112.2, 115.7d. Gain control first, then optionally
    /// choose new targets as that spell's controller.
    GainAndRetargetSpell {
        what: TargetRef,
    },
    /// CR 119.5. Set a life total by gaining or losing the difference.
    SetLife {
        who: PlayerRef,
        amount: Amount,
    },
    /// CR 701.12g. Exchange a player's life total with
    /// the source's power or toughness.
    ExchangeLifeWithStat {
        who: PlayerRef,
        stat: CreatureStat,
    },
    /// CR 701.12a–b. Exchange the current controllers if possible.
    ExchangeControl {
        first: ObjRef,
        second: ObjRef,
    },
    /// CR 101.1, 608.2b. Still resolves if the target is illegal.
    ExchangeOrSacrifice,
    /// D-873. Search one library, exile a card face down, shuffle,
    /// and let the searcher look at and play that card from exile.
    SearchExilePlay {
        library: PlayerRef,
    },
    /// CR 701.12, 107.14. After an exchange, receive energy
    /// and pay the acquired creature's mana value or sacrifice it.
    ExchangeForEnergy {
        grant: u32,
    },
    /// D-874. Exile the top cards face down. For a private look
    /// choose a fixed number, putting the rest on the bottom at random
    /// or into their owner's graveyard.
    PrivateDig {
        library: PlayerRef,
        /// D-875. The controller of the creature dealing damage
        /// looks, exiles and plays instead of the trigger's controller.
        #[serde(default, skip_serializing_if = "core::ops::Not::not")]
        source_controller: bool,
        count: Amount,
        choose_one: bool,
        /// D-2044. Only for groups of two or more. Keep the original
        /// one-card and whole-pile encodings for existing saves.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        choose_multiple: Option<u32>,
        /// D-974. One face-down exile, then a separate group move.
        #[serde(default, skip_serializing_if = "core::ops::Not::not")]
        rest_to_graveyard: bool,
        /// CR 401.4. The chooser orders the remainder on the bottom.
        #[serde(default, skip_serializing_if = "core::ops::Not::not")]
        ordered_bottom: bool,
        permission: ExilePlay,
    },
    /// CR 120.4, 608.2h. The sole target is a player. Damage each
    /// creature (optionally also planeswalker) they control.
    DamagePlayerAndPermanents {
        amount: u32,
        planeswalkers: bool,
        /// D-1793. The targeted player need not be dealt damage.
        #[serde(default, skip_serializing_if = "core::ops::Not::not")]
        only_permanents: bool,
    },
    /// D-984. Remove counters of one kind from one permanent.
    /// The continuation reads only what was removed by this effect.
    RemoveForResult {
        from: ObjRef,
        kind: CounterKind,
        /// None removes all of this kind.
        count: Option<u32>,
        then: Box<Effect>,
    },
    /// D-986. Choose one permanent after exiling a creature.
    /// Measure that creature as it last existed on the battlefield.
    ChooseCountersFromExile {
        what: Selector,
        kind: CounterKind,
        measure: Measure,
        optional: bool,
    },
    /// CR 603.7c. Return the same remembered permanent to the command zone.
    ReturnToCommand {
        what: ObjRef,
    },
    /// D-989. The first target shuffles the other legal targets,
    /// which can be zero cards, into their library.
    ShuffleTargetPlayersCards,
    /// D-990. Read counter kinds from the target on resolution.
    /// Add one of the chosen kind, or one of every kind.
    AddExistingCounter {
        each: bool,
    },
    /// D-995. CR 701.37. Test once on resolution. Retain
    /// the original number even if no counters are placed.
    Monstrosity(Amount),
    /// D-997. Remove or add one of a chosen kind,
    /// or choose separately for each kind on the object.
    AdjustCounters {
        each: bool,
    },
    /// D-998. Exile the resolving spell with this many time counters.
    ThisSpellToExileWithTime(u32),
    /// D-893. Choose one listed kind for this permanent at resolution.
    PutChosenCounter {
        what: ObjRef,
        /// D-2007. One counter of this kind is placed at the
        /// same time as the chosen counter.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        fixed: Option<CounterKind>,
        kinds: Vec<CounterKind>,
    },
    /// CR 303.4i, 400.7f, 603.7c. Return this Aura attached to
    /// the permanent the originating death trigger returned.
    ReturnDepartedAura,
    /// CR 614.6. Place one on target 0 or each matching permanent,
    /// noting only the objects that gained this kind of counter.
    MarkCounterRecipients {
        kind: CounterKind,
        each: Option<Selector>,
    },
    /// CR 702.62. Grant suspend in exile if the card lacks it.
    /// A countered spell must first be countered successfully.
    ExileWithSuspend {
        what: ObjRef,
        time: u32,
        counter: bool,
    },
    /// CR 120.10, 608.2c. This instruction sets the resolution's
    /// local X to excess damage after replacements. An optional
    /// target slot limits the count to one specific recipient.
    MeasureExcess {
        damage: Box<Effect>,
        only: Option<u8>,
    },
    /// D-1007. Choose any number of matching permanents at resolution.
    /// Remove one counter of this kind per chosen permanent.
    RemoveChosenForResult {
        what: Selector,
        /// D-1038. Instead choose up to one exiled card of this owner.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        exile_owner: Option<PlayerRef>,
        kind: CounterKind,
        then: Box<Effect>,
    },
    /// D-662, D-1306. A rule that ends when the ability's controller
    /// loses control of its source. Independent of the subject's abilities.
    SourceControlLasting {
        abilities: Vec<u16>,
        about: Option<ObjRef>,
    },
    /// CR 701.63. The enduring permanent's controller chooses.
    Endure {
        what: ObjRef,
        count: Amount,
    },
    /// D-663. Collect public choices before any hand is discarded.
    EachMayRedraw {
        draws: u32,
    },
    /// CR 724.1. Control the next turn the target actually starts.
    /// A separate bonus turn survives a later control instruction.
    ControlNextTurn {
        who: PlayerRef,
        extra: bool,
    },
    /// CR 101.4, 121.2. Each opponent of the spell's caster may draw one.
    EachMayDrawExceptCaster,
    /// D-672. One group draw, then reward each actual drawer once.
    EachMayDrawAndGain {
        life: u32,
    },
    /// CR 101.4. Rank all creatures separately for each opponent.
    OpponentsSacrificeStrongest,
    /// CR 608.2d. Keep only one of the face-up cards just exiled
    /// for the following permission to play a card (D-674).
    ChooseExiledForPlay,
    /// D-684. Reveal from hand or the top of your library.
    /// Only a creature card enters.
    RevealHandOrTop,
    /// CR 610.4. A second one-shot effect returns the permanent
    /// immediately after the source leaves the battlefield.
    PhaseUntilSourceLeaves {
        what: ObjRef,
        tap_on_return: bool,
    },
    /// CR 608.2c, 610.4. Untap one set, phase it out until the
    /// source leaves, then put a counter on the source for each.
    UntapAndPhaseUntilSourceLeaves {
        affected: Box<Selector>,
        counter: CounterKind,
    },
    /// CR 305.4. Optionally put one land from the cards
    /// just exiled onto the battlefield, retaining the set.
    PutOneExiledLand,
    /// CR 101.4, 701.21. Each legal targeted opponent chooses before
    /// anyone sacrifices, independently of the targets' order.
    TargetedSacrificeStrongest,
    /// CR 310.12b, 712.8. Offer the card just exiled back face up.
    CastDefeated,
    /// CR 122.8, 608.2h. Copy every kind and amount from the source
    /// (using its last battlefield information after a sacrifice).
    PutSourceCounters {
        what: ObjRef,
    },
    /// CR 301.5, 701.3. Choose one Equipment on resolution. The pool
    /// is the source's Equipment or Equipment the chooser controls.
    AttachOneEquipment {
        to: ObjRef,
        from_source: bool,
        optional: bool,
    },
    /// D-680. Count actual draws by anyone from the first instruction.
    DrawForCardsDrawn,
    /// D-971. Return each remembered exiled card. As it enters,
    /// give it a +1/+1 counter as a creature and a loyalty counter
    /// as a planeswalker. Both tests can apply.
    ReturnWithTypeCounters,
    /// D-1040. The exiled card returns. As it enters, apply the
    /// additional counter only if its prospective types qualify.
    ReturnWithCounterIf {
        as_type: CardType,
        kind: CounterKind,
    },
    /// D-1042, D-2121. Collect public choices, then apply their
    /// result simultaneously. The rule determines optionality.
    EachMayChoose(PermanentChoice),
    /// CR 101.4, 118.12. Collect all full discard payments
    /// before the loss of life by opponents who did not pay.
    OpponentsDiscardOrLose {
        cards: u32,
        life: u32,
    },
    /// CR 303.4j, 701.3. Random opponent other than the current host.
    AttachToAnotherOpponent,
    /// CR 701.3a, 608.2d. Choose a legal host on resolution. Does not target.
    AttachToControlledCreature,
    /// CR 611.2e. Graveyard targets return together, with
    /// creature type and base stats if X reached a threshold.
    ReturnAnimated {
        at_x: u32,
        power: i32,
        toughness: i32,
    },
    /// CR 608.2f. Each opponent exiles one card at a time
    /// until that player's total mana value reaches the minimum.
    OpponentsExileToManaValue(u32),
    /// CR 701.38. A public vote starting with this spell or ability's controller.
    Vote(VoteRule),
    /// CR 107.3i. Change X on the permanent spell that triggered this.
    DoubleSpellX,
    /// CR 608.2h. The player is targeted. The set of matching
    /// permanents under that player's control is not.
    TapControlled {
        player: u8,
        what: Selector,
        action: TapAction,
    },
    /// CR 725.1. The active player can be given the choice to do so.
    EndTurn {
        active_may: bool,
    },
    /// CR 701.6. Only a countered ability can suppress its source.
    CounterAndSuppress,
    /// CR 702.171b. A designation on this permanent.
    Saddle,
    /// CR 101.4, 118.12. Count the loss after optional sacrifices.
    OpponentsSacrificeOrLose {
        what: Selector,
        amount: Amount,
    },
    /// CR 701.46a. Check for counters at resolution.
    Adapt(u32),
    /// CR 609.4. Ignore existing counters for the next adapt this turn.
    AllowNextAdapt,
    /// CR 303.4f–g. Return Aura cards in your graveyard,
    /// enchanting creatures only.
    ReturnAurasOnCreatures,
    /// CR 608.2h, 611.2c. Exile one target, then give matching
    /// permanents protection from each of its battlefield colors.
    ExileThenProtect(Selector),
    /// D-1331. Each player gets all nonlands except this source
    /// from their neighbor in one chosen direction.
    TakeFromNeighbor,
    /// CR 109.5, 800.4. The player next to the ability's
    /// controller gains control of its source permanent.
    GiveControlToNeighbor {
        right: bool,
    },
    /// CR 702.165. Each instance is an independent entry trigger.
    /// Only another creature receives the listed non-backup abilities.
    Backup {
        count: u32,
        grants: Vec<ContinuousEffect>,
    },
    /// CR 706.4. Prevent this source from attacking each opponent
    /// who rolled the highest result or their planeswalkers this combat.
    AttackRolls {
        sides: u16,
        rule: u16,
    },
    /// CR 101.4, 118.12. An accepting opponent cannot attack
    /// you or permanents you control during their next turn.
    EachMayDrawWithRestriction {
        rule: u16,
    },
    /// CR 114.2. Each recipient owns and controls their own emblem.
    EachOpponentEmblem {
        abilities: Vec<u16>,
    },
    /// CR 508.7. Choose what the targeted attacking creature is attacking.
    ReselectAttack,
    /// D-1366. "Put up to N ... from among the milled cards
    /// onto the battlefield" in one simultaneous batch.
    PutMilledPermanents {
        cards: Vec<Selector>,
        up_to: u8,
    },
    /// D-1367. Reveal the top card. Only counter the triggering
    /// spell if its mana value equals the revealed card's.
    RevealAndCounterMatch,
    /// CR 509.4. The specified attacker is the one this creature blocked.
    CreateBlockingToken {
        token: String,
    },
    /// D-1239. Damage each opponent who chose the redraw.
    EachMayRedrawAndDamage {
        draws: u32,
        damage: u32,
    },
    /// CR 903.3. Choose one commander you own in the command
    /// zone or on the battlefield. Set X to its mana value.
    ChooseCommanderManaValue,
    /// CR 508.4. An independent attack destination, no tap instruction.
    ThisExiledCardAttacks,
    /// CR 700.3. Divide the target player's permanents. They sacrifice one pile.
    SacrificePile,
    /// CR 608.2e. Different players place counters, draw, then create tokens.
    DistributeBenefits {
        token: String,
    },
    /// CR 707.10d. Copy the triggering spell for each other
    /// eligible permanent. The filter is relative to the copier.
    CopySpellForEach {
        affected: Selector,
        by_caster: bool,
    },
    /// D-1377. Choose a creature you control independently for
    /// each of your Auras and Equipment, then move the chosen set.
    ReassignAttachments,
    /// CR 101.4. Choose one from hand or battlefield, then exile together.
    OpponentsExileHandOrPermanent,
    /// Each opponent controlling no permanent matching any alternative loses.
    OpponentsLoseWithout(Vec<Selector>),
    /// CR 400.7j, 713.8c. Check the new graveyard objects,
    /// including both fronts of a destroyed melded permanent.
    ReturnDestroyedCreatures {
        choose_one: bool,
        entering: Vec<ContinuousEffect>,
    },
    /// D-1385. One random graveyard card. Creatures enter, other cards go to hand.
    RecoverRandomGraveyard,
    /// CR 611.2a, 613.1b. That player gains control of
    /// this permanent until end of turn.
    LendToTriggeringPlayer,
    /// CR 701.68a. Each affected player chooses one creature
    /// they control to receive all the -1/-1 counters.
    Blight {
        who: PlayerRef,
        count: u32,
    },
    /// CR 119.7, 611.2a. Only players actually dealt the
    /// preceding damage can't gain life for the rest of the game.
    ForbidDamagedLifeGain {
        rule: u16,
    },
    /// D-1303. Read the counter count once as the repetitions start.
    PaymentsPerCounter {
        kind: CounterKind,
        life: u32,
    },
    /// CR 701.17c. Mill two and repeat for a pair sharing a color.
    RepeatMillForColor {
        nonland: bool,
    },
    /// CR 701.55. Each opponent separately offers a free spell
    /// or takes damage based on the mana value of the next cards.
    VillainousExile {
        count: u32,
    },
    /// D-1310. The targeted opponent chooses the permanent on resolution.
    ReturnThenShuffleNonlands,
    /// D-1398. Return a creature, then a group of Aura and/or
    /// Equipment cards attached to that creature.
    ReturnWithAttachments,
    /// CR 608.2c–d. Exile any number of your creatures, then
    /// return the cards to their owners. Repeat X more times.
    RepeatExileReturn,
    TakeInitiative {
        who: PlayerRef,
    },
    VentureUndercity,
    /// D-1317. Each player makes a public choice before one group leaves.
    ExileExceptChosenColors,
    /// D-1318. Return the card that just died as a face-down Forest.
    ReturnFaceDownForest {
        what: ObjRef,
    },
    /// CR 500.8, 506.4, 508.1. Remove and untap every attacker,
    /// then require those creatures to attack elsewhere in the
    /// additional combat this effect creates.
    RedirectCombat,
    /// CR 118.12. The targeted opponent can sacrifice a creature
    /// or pay the stated life to stop the controller's draw.
    DrawUnlessPayment {
        who: PlayerRef,
        life: u32,
    },
    /// CR 608.2g. Sum the mana voluntarily paid in turn order
    /// starting with the controller. Set X for the next instruction.
    JoinForces,
    /// D-1319. Only opponents who have lost life this turn choose.
    OpponentsWhoLostLifeSacrificeStrongest,
    /// CR 611.2c, 613.1b. Two independent groups determined
    /// together, including an empty group on either side.
    TradeControlForTurn {
        player: u8,
        what: Selector,
        haste: bool,
    },
    /// D-1320. A resolution sacrifice sets the credit for a library artifact.
    ExchangeArtifact,
    /// D-1321. One counter, then another placement per number drawn.
    DrawThenCountOnSource(CounterKind),
    /// CR 118.12. One optional payment for the same draw.
    DiscardOrSacrificeToDraw {
        what: CardType,
        count: u32,
    },
    /// CR 101.4. A single public choice per opponent, then one exile batch.
    OpponentsExileStrongest,
    /// CR 608.2h. A single damage event for each opponent who exiled
    /// a creature, using the power it had on the battlefield.
    DamageByExiledPower,
    /// CR 701.60c. The nonkeyword ability is a grant on this card.
    Suspect {
        cant_block: u16,
        what: ObjRef,
    },
    /// CR 701.15a. Determine the group after any preceding suspicions.
    GoadSuspected,
    /// CR 608.2h. You and the controllers of the creatures
    /// in the triggering damage group each draw this many cards.
    DrawWithDamageControllers(u32),
    /// CR 608.2h, 707.2. Each player except the last controller
    /// of the exiled permanent creates a copy of it.
    ExileThenCopies,
    /// CR 608.2h, 611.2c. This permanent and other creatures you
    /// control sharing a creature type with it, until end of turn.
    ApplyWithSharedType(Vec<ContinuousEffect>),
    /// CR 101.4, 202.3. Each opponent chooses among their own
    /// creatures, then all chosen creatures return to their owners.
    ReturnOpponentsGreatestManaCreatures,
    /// CR 105.4, 608.2d. Choose once per color, then count
    /// distinct Dragons that actually received counters.
    DragonCountersByColor,
    /// CR 603.12, 701.3. You may attach one of the Equipment
    /// that entered this way to a creature of this type you control.
    AttachNotedEquipment(String),
    /// CR 702.6e. Attach to target planeswalker you control as
    /// though that planeswalker were a creature.
    EquipPlaneswalker,
    /// CR 205.3m, 702.51c. Exile the creatures sharing no
    /// creature type with any convoker, plus these permanent types.
    ExileExceptConvokerTypes {
        also: Vec<CardType>,
    },
    /// CR 118.12, 608.2h. Sacrifice one of the remembered
    /// damage dealers to reveal until a shared creature type.
    SacrificeDealerForKin,
    /// CR 405.3, 707.10. Copy all spells you control, or all
    /// other activated and triggered abilities you control.
    CopyControlledStack {
        abilities: bool,
    },
    /// CR 611.2a, 614.1a. The triggering player's next draw this turn.
    ReplaceNextDraw {
        rule: u16,
    },
    /// CR 608.2h. Exile the triggering spell, then its caster
    /// may cast the first card exiled that shares a card type.
    ExileSpellForSharedType,
    /// CR 608.2h. Compare signed power against the caster's
    /// targeted creature before any destruction.
    DestroyWeaker,
    /// CR 608.2b. Divide X among all legal targets, rounding down.
    DivideXEvenly,
    /// CR 114.2, 608.2b. Target opponent gets this emblem.
    TargetOpponentEmblem {
        abilities: Vec<u16>,
    },
    /// CR 707.10. Each opponent may copy the targeted spell before
    /// you copy it once plus once per opponent who did.
    OfferSpellCopies,
    /// CR 603.5, 701.4. Optional payment on resolution.
    BeholdForToken {
        kind: CreatureType,
        token: String,
    },
    /// CR 608.2d, 611.2c. Choose an opposing creature and
    /// modify every creature except the source and this choice.
    ChooseCreatureAndModifyOthers {
        power: i32,
        toughness: i32,
    },
    /// CR 400.7j, 608.2c. All permanent cards put into
    /// graveyards by the preceding group of destructions.
    ReturnDestroyedTargets,
    /// D-1456. Each matching permanent is a separate source in
    /// one damage event. No recipient means itself. No fixed
    /// amount means that source's current power.
    DamageByEach {
        sources: Selector,
        recipient: Option<ObjRef>,
        fixed: Option<u32>,
    },
    /// CR 115.7e, 707.10. Gain control, copy and then reselect
    /// targets at random excluding yourself and your permanents.
    GainCopyAndReselectSpell,
    /// D-1753. Choose any number of eligible milled cards.
    PutAnyMilledTapped(Vec<Selector>),
    /// CR 706.7, 901.9. Only possible when a planar die exists.
    RollPlanarDie,
    /// CR 400.7j, 712.11. Exile the resolving spell, then
    /// return that object transformed with one counter.
    ThisSpellToTransformed {
        counter: CounterKind,
    },
    /// CR 608.2h, 701.57. The shuffled target's owner discovers
    /// using its last known battlefield mana value.
    TargetOwnerDiscovers,
    /// CR 612.2. Replace one creature type, chosen on resolution,
    /// in the text of the creature just gained (D-1689).
    ChangeTypeWord {
        to: CreatureType,
    },
    /// CR 608.2h. This card returns from exile with one +1/+1
    /// counter per marker, then draw using the same marker count.
    ReturnFromExileAndDraw(CounterKind),
    /// CR 111.2, 701.15, 707.2. Each opponent creates a copy of
    /// the source. Apply the lasting combat rule to the new tokens.
    OpponentsCreateCopies {
        goad: u16,
    },
    /// CR 608.2b, 611.2a. The player in target slot zero gains
    /// control of the permanent in target slot one indefinitely.
    GiveTargetPermanent,
    /// CR 601.3e, 609.4. The next spell of this card type, or of
    /// the linked chosen creature type if None, this turn.
    NextFlash {
        spell_type: Option<CardType>,
    },
    /// D-1635. The Equipment unattached as the activation cost
    /// deals damage, then returns to its owner's hand if still here.
    UnattachedDamageAndReturn(u32),
    /// CR 608.2f, 611.2e. All creature cards from your graveyard
    /// (or all graveyards) enter under your control with these changes.
    ReturnAllWithChanges {
        all_graveyards: bool,
        entering: Vec<ContinuousEffect>,
        counters: Option<(CounterKind, u32)>,
    },
    /// D-1769. Pay any amount of mana during resolution, then
    /// look that deep and take one card if possible.
    PayToLook,
    /// CR 700.3. One public pile and one represented only by size.
    PrivatePiles {
        count: u32,
        separator: PileSeparator,
    },
    /// CR 610.3a. Exile target zero until target one leaves.
    ExileUntilTargetLeaves,
    /// D-1770. Pay one or more energy during resolution to create
    /// a single token of that size, or decline.
    PayEnergyForToken {
        token: String,
    },
    /// D-1771. Destroy the source only after successfully countering
    /// a permanent's ability.
    CounterAndDestroySource {
        what: TargetRef,
    },
    /// D-1775. Look at one card, optionally reveal for mana
    /// of its colors, and put the same card into hand either way.
    RevealForMana {
        symbols: u32,
        count: u32,
    },
    /// CR 708.2a. Change the status of a permanent without moving it.
    TurnFaceDown {
        what: ObjRef,
        how: FaceDown,
    },
    /// CR 708.3. From the damaged player's library, under your control.
    FaceDownLibraryEntry {
        count: u32,
        how: FaceDown,
    },
    /// D-1801. After entry, choose zero through max for each
    /// resulting token that is currently a Saga.
    AddLoreToCopies {
        max: u32,
    },
    /// CR 107.14. Pay during resolution using the energy now available.
    SpendEnergy(EnergyUse),
    /// CR 608.2d. Roll for the opponent, then choose that player
    /// or one of their planeswalkers without targeting.
    DamageRandomOpponentOrWalker(Amount),
    /// CR 605.5a, 608.2d. The controller chooses one color and
    /// the targeted player receives all the mana of that color.
    ChooseManaFor {
        who: PlayerRef,
        amount: Amount,
    },
    /// CR 707.2, 707.4. A single targeted permanent becomes a
    /// copy of the triggering permanent spell until end of turn.
    BecomeCastSpell,
    /// CR 700.3. Each opponent divides their own creatures.
    /// You choose a pile for each opponent to sacrifice.
    OpponentsDivideCreatures,
    /// CR 608.2d, 614.9. Choose the redirection recipient on
    /// resolution. The granted rule lasts for the rest of this turn.
    ChooseDamageRedirect {
        what: Selector,
        rule: u16,
    },
    /// CR 701.3d. End only the specified permanent's attachment.
    Unattach {
        what: ObjRef,
    },
    /// CR 118.12. One optional permanent target. Its controller
    /// chooses whether to sacrifice that permanent at resolution.
    SacrificeTargetOrDamage {
        amount: u32,
    },
    /// CR 101.2, 611.2. Only the targeted spell cannot be countered.
    ProtectSpell {
        what: TargetRef,
    },
    /// CR 121.6c. Reveal the card only if the draw was not replaced.
    /// Its mana value boosts the triggering attacker and costs that much life.
    RevealDrawForAttacker,
    /// CR 701.6. Optionally bind X to successful counters only.
    CounterStack {
        group: CounterGroup,
        count: bool,
    },
    /// CR 701.13. Direct exile ignores counter restrictions.
    ExileOtherSpells,
    /// CR 608.2d, 603.10a. Divide the departed object's count
    /// without targeting. Positive shares go to your creatures.
    DistributeDepartedCounters(CounterKind),
    /// CR 701.17c. Zero or more qualifying public cards from this mill.
    RecoverAnyMilled(Vec<Selector>),
    /// CR 608.2h. All matches that player controls on resolution.
    TapTriggeringPlayersGroup(Selector),
    /// CR 608.2d, 701.13. One mandatory creature of their choice
    /// and the contents of their graveyard leave together.
    ExileCreatureAndGraveyard {
        who: PlayerRef,
    },
    /// CR 401.4, 406.3. The bottom card of each indicated library.
    /// A play permission means face down, with a private look.
    ExileBottom {
        who: PlayerRef,
        permission: Option<ExilePlay>,
    },
    /// D-1511. Only opponents exile cards. The caster chooses spells.
    CastOpponentsExiledNonlands,
    /// CR 701.12a. Exchange this permanent and the triggering
    /// spell, then allow new targets only on success.
    ExchangeAndRetargetSpell,
    /// D-1742. Leave the bottom N cards in place in each affected
    /// library. No one may look at the rest once exiled.
    ExileLibrariesFaceDown {
        opponents_only: bool,
        keep: u32,
    },
    /// CR 701.4. Behold to untap the land just found.
    BeholdUntapFound(CreatureType),
    /// CR 701.23d, 401.4. One compulsory search of your library
    /// and graveyard. Exile the rest, then order the found cards.
    SearchExileRest {
        count: u32,
    },
    /// CR 608.2d, 707.2. Choose a permanent satisfying the
    /// TargetsAnotherYouControl condition and copy it as a token.
    CopyOtherSpellTarget,
    /// D-1515. Remove up to X counters of any kinds from target
    /// permanent. This source gets +1/+0 per removal until end of turn.
    RemoveCountersForPower,
    /// CR 201.2, 510.2. Each opponent dealt combat damage
    /// this game by a creature with the stated name.
    NamedCombatLifeLoss {
        name: String,
        amount: Amount,
    },
    /// D-1522. Copy each legal spell of the selected group once,
    /// ordering the copies and choosing new targets on resolution.
    CopyTargetedSpells,
    /// CR 611.2c, 702.85a. Target player grants cascade to the
    /// next spell they cast this turn, after receiving mana.
    NextCascade {
        trigger: u16,
    },
    /// CR 101.4, 118.12. Any number of opponents may sacrifice
    /// one permanent each. Tap, gain and draw once if any did.
    SacrificeToTap {
        what: CardType,
        gain: u32,
        draw: u32,
    },
    /// CR 611.2c. Gain control of all creatures with either
    /// designation until end of turn. Note the union just once.
    GainGoadedOrSuspected,
    /// CR 611.2c. Each creature card currently in your graveyard
    /// gains its own casting permission until end of turn.
    GrantCreatureGraveyardCasts(u16),
    /// CR 601.2i, 611.2a. Tap a land for two colorless mana
    /// until the exiled payment card is cast. Permit casting it.
    UntilCastLandMana {
        grant: u16,
        permission: u16,
    },
    /// CR 101.4. Each player may put a land from hand onto the
    /// battlefield. Afterward each opponent who didn't draws a card.
    EachMayPutLand,
    /// CR 701.20a. Reveal the top card, then draw a card if it
    /// has this card type. The draw can be replaced as usual.
    RevealTopForDraw(CardType),
    /// CR 115.10, 608.2d,h. Choose on resolution and count this source's counters.
    DamageChosenCreatureOrPlayer(CounterKind),
    /// D-2139. Additional uses of this particular loyalty ability this turn.
    ExtraLoyaltyUses(u32),
    /// D-1538. Each opponent with three or more poison counters
    /// exiles their top card face down for the controller to play.
    ExileCorruptedTops,
    /// CR 701.39a. Choose a creature you control with the
    /// least toughness. Put this many +1/+1 counters on it.
    Bolster(Amount),
    /// D-2142. Opponents may exile their own targets together.
    /// Search for up to one tapped land per remaining target.
    OfferTargetExileForLands,
    /// D-2143. Change your creatures with power at most the sole
    /// target's power until end of turn. The comparison is signed.
    ApplyWithinTargetPower(Vec<ContinuousEffect>),
    /// CR 406.3, 607.2a. The damaged player's top card. Only the
    /// trigger controller can look, independently of a later permission.
    ExileLinkedPrivateTop,
    /// D-2151. Put one counter of a random listed kind this
    /// permanent doesn't have on it, if any.
    RandomMissingCounter(Vec<CounterKind>),
    /// D-2157. Exile the triggering spell. Only its successful exile
    /// lets its caster cast a different card linked to this source.
    ExileSpellForLinkedCast,
    /// CR 101.4, 701.21a. The second instruction applies
    /// only to opponents unable to sacrifice a matching permanent.
    OpponentsSacrificeOrDiscard(Vec<Selector>),
    /// CR 201.4, 701.23a. Search target opponent's graveyard,
    /// hand and library for up to this many cards of the chosen name.
    SearchNamedCards(u32),
    /// D-2159. The top library card and one card at random from
    /// each of the targeted player's hand and graveyard.
    ExileTopAndRandom,
    /// CR 602.5, 701.6. Prohibit activations of the permanent
    /// whose ability this successfully countered for the rest of the turn.
    CounterAndPreventActivations {
        rule: u16,
    },
    /// CR 701.49a–c. Advance the current dungeon or choose one.
    Venture,
    /// D-1900. Only available on the built-in dungeon definitions.
    DungeonAction(DungeonAction),
    /// D-1901. Opponents may sacrifice a creature. The ability
    /// controller creates a token for each opponent who declines.
    TokenUnlessSacrifice {
        token: String,
    },
    /// CR 702.100a–b. Place one +1/+1 counter from an instance of evolve.
    EvolveCounter,
    /// CR 707.10e. Copy the triggering spell with every target
    /// occurrence changed to this permanent. All must be legal.
    CopySpellTargetingSource,
    /// CR 115.9, 903.3d. Check a spell's current targets before
    /// countering it. A commander you control enables both bonuses.
    CounterWithCommanderBonus {
        scry: u32,
        draw: u32,
    },
    /// D-2506. One maximum across three zones, then draw for hand exiles.
    SearchNamedAndDraw(u32),
    /// Search for any number of cards sharing the targeted graveyard card's name.
    SearchGraveyardName,
    /// CR 701.10. Recalculate the target's power before each doubling.
    RepeatDoublePower,
    /// CR 122.8. Create a token, then put the departed permanent's
    /// counters on each token actually created.
    TokenWithDepartedCounters {
        token: String,
    },
    /// CR 107.14, 118.12. Receive energy even if no target
    /// was chosen. Optionally spend it to return that card.
    ReturnForEnergy {
        grant: u32,
    },
    /// D-2314. For each opposing spell and ability, its controller
    /// may include it in one payment for that player's chosen group.
    CounterUnlessEachPaid(u32),
    /// CR 701.3. Mandatory attachments to this source, without targets.
    AttachAllControlledEquipment,
    /// CR 110.2a, 607.2a. Choose one remaining linked card
    /// at random and put it onto the battlefield tapped.
    RandomLinkedEntry,
    /// D-2186. Optional choice of several distinct recipients.
    ChooseCounterRecipients {
        what: Selector,
        kind: CounterKind,
        count: u32,
        limit: u8,
    },
    /// CR 732.1. Apply the change when this instruction resolves.
    ChangeDayNight(DayNightChange),
    /// CR 608.2d, 701.27. Choose any number while resolving.
    TransformAny(Selector),
    /// CR 118.12a, 603.7c, 608.2h. One energy payment for the
    /// group of tokens made by the attack trigger.
    SacrificeUnlessEnergy,
    /// CR 705.2. One uncalled coin per matching permanent,
    /// followed by one destruction event for all tails.
    DestroyOnTails(Selector),
    /// CR 705.2. After each win the controller can stop to earn
    /// one more cumulative instruction per win. Any loss ends the
    /// sequence without any of these instructions.
    FlipUntilStop(Vec<Effect>),
    /// CR 608.2d, 705.2. Public count on resolution, then one
    /// batch of called coins. Each nonempty branch gets its own tally.
    ChooseCoinCount {
        min: u8,
        max: u8,
        won: Box<Effect>,
        lost: Box<Effect>,
    },
    /// CR 608.2d. Choose one match per opponent, then destroy
    /// one of the chosen permanents at random.
    DestroyRandomFromOpponents(Selector),
    /// CR 607.2a, 608.2d. Choose on resolution, after announcing X.
    ChooseLinkedCreatureForX,
    /// CR 608.2d. Assign every player, then finish all friend
    /// instructions before any foe instruction.
    FriendOrFoe(FriendOrFoe),
    /// CR 608.2h. Use the delayed trigger's snapshot of the card
    /// in the graveyard. The spell need no longer be on the stack.
    GainCastActivations,
    /// CR 121.6c. Remove counters from this permanent equal to
    /// the mana value of one revealed, unreplaced draw.
    RevealDrawRemoveCounters(CounterKind),
    /// CR 701.12, 115.7d. Exchange two targets if possible.
    /// The legal spell's controller may then change its targets.
    ExchangeSpellAndCreature,
    /// CR 406.3. No player may look at the exiled hands.
    ExileHandsFaceDown,
    /// CR 119.5, 701.12. Two players exchange life totals, then
    /// measure the result for any dependent instruction.
    ExchangeLifeTotals(LifeExchange),
    /// CR 608.2c,h, 701.20a. If the revealed top card is a creature,
    /// gain for toughness and lose for power before taking it.
    RevealCreatureForLife,
    /// CR 406.3, 700.3. Exile two successive groups face down, then
    /// turn one face up before an opponent chooses a pile for hand.
    ExilePiles {
        first: u32,
        second: u32,
    },
    /// CR 701.55. The chooser may select either option even if
    /// some or all of its actions are impossible.
    VillainousChoice(VillainousChoice),
    /// CR 608.2e, 701.58. Each controller whose permanent was
    /// exiled by the preceding per-player batch cloaks their top card.
    CloakForExiled,
    /// CR 406.3, 608.2c. Exile until X permanent cards arrive,
    /// then put those permanent cards onto the battlefield together.
    ExileToPermanents,
    /// CR 508.1d, 608.2i. Choose an opponent this creature did not
    /// attack during your last combat. Tap it if there is none.
    AttackRandomNewOpponent,
    /// CR 702.112a. Put counters on the source, then it becomes renowned.
    Renown(u32),
    /// CR 115.9b, 601.2i. Gain control of each permanent a spell
    /// targeted at the cast event, for no specified duration.
    GainControlOfCastTargets,
    /// CR 508.4, 701.42. Both pieces must still be attacking.
    MeldAttacking(MeldPair),
    /// CR 608.2c,m. Exile the resolving spell at this point in
    /// its instructions. Remaining instructions continue normally.
    ExileResolvingSpell,
    /// CR 101.4, 121.2c, 903.3. Use each participant's own commanders.
    EachMayRedrawByCommanderValue,
    /// CR 701.56. Choose additions and removals for the same batch.
    TimeTravel,
    /// CR 607.2a, 607.3. One simultaneous return, even if the
    /// source has left or the original exile ability was copied.
    ReturnWithLinkedCards,
    /// CR 607.2e, 608.2c. Draw if at or above the previous note,
    /// then note the current total even if the comparison failed.
    DrawIfMaintainedLife,
    /// CR 123.3, 123.6. Optional placement on this permanent,
    /// followed by an instruction that counts the new slot's vowels.
    NameSticker(NameStickerReward),
    /// CR 701.7, 701.15b. Each player creates a tapped token.
    /// The actual results remain goaded for the rest of the game.
    CreateGoadedTokens {
        token: String,
        goad: u16,
    },
    /// CR 401.7, 706.2. Put this target into its owner's
    /// library beneath a number of cards equal to the result.
    PutBelowByRoll(ObjRef),
    /// CR 608.2f, 701.24. Shuffle each owner's permanents into
    /// their library. Reveal that many cards and put artifacts,
    /// creatures and lands onto the battlefield before enchantments.
    ShuffleOwnedPermanents,
    /// CR 101.4, 701.9c. Simultaneous optional discards. Each actual
    /// discarder draws a card before either type-dependent instruction.
    EachMayDiscardToDraw {
        kind: CardType,
        on_match: Box<Effect>,
        on_other: Box<Effect>,
    },
    /// CR 608.2h, 701.8. Take one snapshot before any creature leaves.
    DestroyCreaturesByStat(Box<StatComparison>),
    /// CR 701.71a. Create only if needed, then choose a token.
    EmpowerJace {
        token: String,
        count: Amount,
    },
    /// CR 701.50c. The legal targets connive one by one before
    /// their caster chooses which of them to phase out.
    ConniveThenPhase,
    /// CR 119.4, 608.2c. Starting with you, repeat rounds of life
    /// payments. Create all players' tokens together after an empty round.
    LifeRoundsForTokens {
        token: String,
    },
    /// CR 609.3. Leave up to this many counters of one kind on
    /// this permanent. The continuation reads only actual removals.
    RemoveAllButForResult {
        kind: CounterKind,
        keep: u32,
        then: Box<Effect>,
    },
    /// CR 608.2e,h–i. Exile all creatures. Each player creates
    /// a token, then puts +1/+1 counters on each token they created
    /// equal to the total power of their creatures actually exiled.
    ExileForPowerTokens {
        token: String,
    },
    /// CR 701.17c. All qualifying cards still in the first public
    /// zone reached by the preceding mill return to their owners' hands.
    RecoverAllMilled(Vec<Selector>),
    /// CR 701.30. Without a specified player, choose an opponent on resolution.
    Clash {
        with: Option<PlayerRef>,
        won: Box<Effect>,
        otherwise: Box<Effect>,
    },
    /// CR 708.2a, 708.3. The same card must still be in its
    /// graveyard. Enter as a face-down creature without manifest.
    ReturnThisCardFaceDown,
    /// CR 107.3f, 118.12. Choose X during resolution, pay one
    /// X and fixed mana symbols, then draw that many cards.
    PayManaForDraw(ManaCost),
    /// CR 608.2d. Choose at resolution whether to put a counter of
    /// this kind on the targeted permanent or remove one from it.
    AdjustTargetCounter(CounterKind),
    /// CR 607.2a, 728. The two other loyalty abilities exile
    /// cards for this source. Keep its non-Aura permanent cards.
    RestartWithLinkedPermanents,
    /// CR 707.10c, 400.7a. Copy the triggering spell, allowing
    /// new targets. A permanent spell copy gains haste.
    CopySpellWithHaste,
    /// CR 701.15. Goad up to one creature per opponent, then
    /// put counters on the source equal to their total power.
    GoadForPower,
    /// CR 705.2. Flip for one life against target opponent. The
    /// winner decides whether to repeat for double the amount.
    FlipForLife,
    /// CR 608.2d, 611.2c. Choose any number as the instruction
    /// resolves. Apply a combat requirement to each this turn.
    ChooseForCombat {
        what: Selector,
        rule: u16,
    },
    /// CR 614.15, 701.6. Counter any spell. A card with one of
    /// these spell types goes directly onto the battlefield under
    /// your control instead of into its owner's graveyard.
    CounterToBattlefieldIf(Vec<CardType>),
    /// CR 406.3, 607.2a, 701.20e. Privately look at each opponent's
    /// top card, then exile the cards face down, linked to this source.
    ExileOpponentsTopPrivately,
    /// CR 303.4i. Return this Aura from your graveyard
    /// attached to the permanent that triggered the ability.
    ReturnAuraOnEntrant,
    /// CR 700.3. An opponent divides the public group. Take one
    /// pile into hand, put the rest on the bottom or in the graveyard.
    DivideRevealed {
        count: Amount,
        rest_to_bottom: bool,
    },
    /// CR 119.4, 608.2c, 701.20a. Each opponent may pay life
    /// equal to the current top card's mana value to exile it.
    OpponentsPayLifeToExileTop,
    /// CR 508.5, 608.2h. Compare all the defending player's
    /// creatures before excluding prohibited sacrifices.
    DefendingPlayerSacrificesWeakest,
    /// D-2472. Choose any number per qualifying permanent and kind.
    /// The continuation reads the total actually removed.
    RemoveAmongForResult {
        what: Selector,
        kind: Option<CounterKind>,
        then: Box<Effect>,
    },
    /// CR 607.3, 701.62. Once per distinct owner of linked cards.
    LinkedOwnersManifestDread,
    /// CR 121.5, 508.5, 608.2h. Draw the positive difference
    /// between the defender's hand and yours. Only if you drew
    /// nothing this way, offer one creature card from your hand.
    MatchDefenderHandOrPutCreature,
    /// D-2474. Exile until a nonland, put it into hand and
    /// repeat at or above this mana value. One damage event at the end.
    ExileToHandDamage {
        repeat_at: u32,
    },
    /// CR 611.2c. Take and untap a fixed group with haste, then
    /// restrict sacrifices of those objects and attacks on the opponent.
    BorrowOpponentCreatures {
        attack: u16,
        sacrifice: u16,
    },
    /// D-2477. Surveil for the controller, then use the size of
    /// the retained group in a local continuation.
    SurveilForResult {
        count: u32,
        then: Box<Effect>,
    },
    /// CR 608.2c, 701.13a. Exile one top card at a time from the
    /// targeted opponent's library through the first match.
    ExileThroughType(CardType),
    /// CR 611.2a, 707.4. Copy the optional target until the
    /// beginning of this ability controller's next turn.
    BecomeCopyUntilYourTurn {
        except: Vec<CopyExcept>,
    },
    /// CR 611.2c. Cards of this supertype currently in your
    /// graveyard gain a land-inclusive permission until end of turn.
    GrantGraveyardPlays {
        kind: Supertype,
        ability: u16,
    },
    /// D-2482. Offer energy equal to the mana value of the sole
    /// permanent target. Payment can create a reflexive trigger
    /// or change control during the same resolution (D-2741).
    PayTargetEnergy(Box<Effect>),
    /// CR 724, 614.10a. Control one player's next actual combat.
    ControlNextCombat {
        who: PlayerRef,
    },
    /// CR 611.2b, 701.15. The permanent just returned is goaded
    /// and restricted for as long as it has the specified counter.
    GoadWhileCounter {
        kind: CounterKind,
        rules: [u16; 3],
    },
    /// D-2485. Ask each opponent in turn order about the same
    /// revealed card. The first acceptance ends the offers.
    OfferTopForDamage,
    /// CR 611.2c. Snapshot the target creature's activated
    /// abilities and give them to this permanent until end of turn.
    GainTargetActivations,
    /// CR 118.12. Return one of this recipient's combat damage
    /// sources to its owner's hand as an optional cost.
    ReturnOneDealer(Box<Effect>),
    /// CR 725.2. Only during a combat phase.
    EndCombatPhase,
    /// D-2491. The creature chosen by amass deals damage equal
    /// to its current power to each matching creature.
    AmassedPowerDamage(Selector),
    /// CR 608.2d. Choose how to divide the full amount among
    /// creatures you control during resolution, without targets.
    DistributeCounters {
        kind: CounterKind,
        count: Amount,
    },
    /// CR 701.31a, 702.85. The ability controller's next spell
    /// gets cascade. The immediate optional action is Planechase-only.
    NextCascadeAndMayPlaneswalk {
        trigger: u16,
    },
    /// CR 701.26a. Tap target player's creatures, pay any
    /// amount of energy and optionally stun up to that many
    /// creatures tapped this way.
    TapThenPayEnergyToStun,
    /// CR 702.128. The granted activation costs the recipient's
    /// mana cost in addition to exiling that card.
    EmbalmAtManaCost,
    /// CR 608.2d. Optionally exile one of the creatures
    /// from the triggering set of blocking relationships.
    MayExileCombatPartner,
    /// CR 608.2f. For each legal target in player groups, exile the
    /// next top card and deal damage equal to that card's mana value.
    ExileTopForTargetDamage,
    /// CR 101.4, 508.5. Both players must choose a legal action
    /// when possible. Resolve all choices together.
    DiscardOrSacrificeWithDefender,
    /// D-2810. CR 608.2d,h. Choose another attacker of strictly lower
    /// power than the targeted attacker and grant keywords this turn.
    ChooseWeakerAttackerForKeywords(Vec<Keyword>),
    /// D-2812. Return one target from your graveyard. CR 614.12:
    /// place the extra counter only if the entering type qualifies.
    ReturnTargetWithCounterIf {
        as_type: CardType,
        kind: CounterKind,
    },
    /// CR 303.4i. Return this Aura from your graveyard
    /// to the battlefield attached to target creature.
    ReturnAuraOnTarget,
    /// CR 608.2c,h. Each exiled creature's last controller reveals
    /// to a creature, puts it onto the battlefield, then shuffles.
    RevealCreaturePerExile,
    /// CR 608.2d, 701.3. Choose a host of one controlled subtype
    /// as this resolves, then attach any number of your Equipment.
    AttachEquipmentToChosen(Selector),
}

/// CR 123.6e. These instructions count distinct vowels on the
/// sticker, independently of any X on the source or on the stack.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum NameStickerReward {
    Mana(ManaType),
    Life,
    PlusOneCounters,
    LookAndTakeOne,
}

impl NameStickerReward {
    pub fn trigger(self) -> AbilityDef {
        AbilityDef::Triggered {
            when: Trigger::Enters(ObjFilter::This),
            intervening_if: None,
            once_each_turn: false,
            body: Body::Effect(Mode {
                targets: alloc::vec![],
                groups: alloc::vec![],
                effect: Effect::NameSticker(self),
            }),
        }
    }
    /// Use the ordinary mana, life, counter, and library instructions.
    pub fn instruction(self, vowels: u32) -> Effect {
        let count = Amount::Fixed(vowels);
        match self {
            Self::Mana(mana) => Effect::AddMana {
                who: PlayerRef::You,
                mana,
                amount: count,
            },
            Self::Life => Effect::GainLife {
                who: PlayerRef::You,
                amount: count,
            },
            Self::PlusOneCounters => Effect::PutCounters {
                what: ObjRef::This,
                kind: CounterKind::PlusOne,
                count,
            },
            Self::LookAndTakeOne => Effect::Dig {
                who: PlayerRef::You,
                count,
                reveal: false,
                take: Take::Exactly(1),
                cards: alloc::vec![],
                to: CardDest::Hand,
                note_revealed: false,
                attach_equipment: false,
                entry_counters: None,
                reveal_taken: false,
                rest: CardDest::LibraryBottom,
                rest_random: false,
            },
        }
    }
}

/// The names of both physical fronts and their common meld result.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct MeldPair {
    pub primary: String,
    pub partner: String,
    pub result: String,
}

impl MeldPair {
    /// CR 508.3, 608.2c,h. Only the final instruction requires
    /// the pair to be attacking. The life changes share a single X.
    pub fn attack_trigger(self) -> AbilityDef {
        AbilityDef::Triggered {
            when: Trigger::PlayerAttacks {
                by: Who::You,
                with: None,
                at_least: 1,
            },
            intervening_if: None,
            once_each_turn: false,
            body: Body::Effect(Mode {
                targets: alloc::vec![],
                groups: alloc::vec![],
                effect: Effect::Seq(alloc::vec![
                    Effect::SetX(Amount::Count(Selector {
                        types: alloc::vec![CardType::Creature],
                        controller: Who::You,
                        attacking: Some(true),
                        ..Default::default()
                    })),
                    Effect::LoseLife {
                        who: PlayerRef::EachOpponent,
                        amount: Amount::X
                    },
                    Effect::GainLife {
                        who: PlayerRef::You,
                        amount: Amount::X
                    },
                    Effect::MeldAttacking(self),
                ]),
            }),
        }
    }
}

/// CR 113.6, 601.3. This card can be cast from its owner's graveyard.
pub fn graveyard_cast_grant() -> AbilityDef {
    AbilityDef::PlayerRule {
        who: Who::You,
        rule: PlayerRule::PlayThisFrom(alloc::vec![PlayZone::Graveyard]),
        only_if: None,
    }
}

/// CR 113.6f, 305.2, 601.3. Normal spell or land play from the graveyard.
pub fn graveyard_play_grant() -> AbilityDef {
    AbilityDef::PlayerRule {
        who: Who::You,
        rule: PlayerRule::PlayThisGraveyardCard,
        only_if: None,
    }
}

/// D-1482. Instructions whose magnitude is the amount of energy paid.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum EnergyUse {
    DamageCreature,
    DamageCreatureOrPlaneswalker,
    Weaken,
    Grow,
    DestroyThroughManaValue,
    CounterUnlessPaid,
}

impl EnergyUse {
    /// The spell's target is announced before any energy is granted.
    pub fn target(self) -> Option<TargetFilter> {
        match self {
            Self::DamageCreature | Self::Weaken => Some(TargetFilter::Creature),
            Self::DamageCreatureOrPlaneswalker => {
                Some(TargetFilter::Permanent(alloc::vec![Selector {
                    types: alloc::vec![CardType::Creature, CardType::Planeswalker],
                    ..Default::default()
                }]))
            }
            Self::CounterUnlessPaid => Some(TargetFilter::Spell),
            Self::Grow | Self::DestroyThroughManaValue => None,
        }
    }
}

/// CR 301.5f, 602.2b. The equipped creature taps to activate.
/// The Equipment that granted the ability pays the detachment cost.
pub fn unattach_damage(mana: Option<ManaCost>, amount: u32) -> AbilityDef {
    equipment_damage(
        Cost {
            tap: true,
            unattach_self: true,
            mana,
            ..Cost::default()
        },
        Effect::UnattachedDamageAndReturn(amount),
    )
}

/// CR 301.5, 602.2b. The creature pays the tap cost and deals
/// the damage. Its controller sacrifices the granting Equipment.
pub fn sacrifice_grantor_damage(mana: Option<ManaCost>, amount: u32) -> AbilityDef {
    equipment_damage(
        Cost {
            tap: true,
            sacrifice_grantor: true,
            mana,
            ..Cost::default()
        },
        Effect::DealDamage {
            to: TargetRef::Target(0),
            amount: Amount::Fixed(amount),
            by: DamageBy::This,
        },
    )
}

fn equipment_damage(cost: Cost, effect: Effect) -> AbilityDef {
    AbilityDef::Activated {
        cost,
        from: ActivationZone::Battlefield,
        timing: Timing::Instant,
        cycling: false,
        equip: false,
        only_if: None,
        reduce: None,
        limit: None,
        body: Body::Effect(Mode {
            targets: alloc::vec![TargetFilter::AnyTarget],
            groups: Vec::new(),
            effect,
        }),
    }
}

/// CR 701.26. Who performs the action on a group of permanents.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum TapAction {
    Tap,
    Untap,
    ControllerUntaps,
    /// CR 701.26b. Include your own matching permanents too.
    UntapBoth,
}

/// CR 701.38b. The ballot and how the result is applied.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum VoteRule {
    /// Grant one turn for each time vote and choose a permanent owned by each money voter.
    TimeOrMoney,
    /// Exile each nonland permanent you don't control with the most votes.
    ExileNonland,
    /// Take a turn on a strict time majority, otherwise draw the specified number.
    TimeOrKnowledge(u32),
    /// Both instructions happen with their own count, in ballot order.
    Counted(CountedVote),
    /// CR 701.38, 701.31, 311.7. The votes still happen without planes.
    PlaneswalkOrChaos,
    /// CR 701.38. Secretly vote for another player. Damage opponents
    /// and their creatures, then draw for votes you received.
    SecretDamageAndDraw { per_vote: u32 },
    /// CR 701.38. Counter an instant or sorcery on a strict
    /// majority for denial. Otherwise copy it with new targets.
    DenyOrDuplicate,
}

impl VoteRule {
    pub fn is_secret(self) -> bool {
        matches!(self, Self::SecretDamageAndDraw { .. })
    }
}

/// D-698. The complete pairs of public vote outcomes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum CountedVote {
    EvidenceOrBribery,
    StrengthOrNumbers,
    ProfitOrSecurity,
    SproutOrHarvest,
    DeathOrTaxes,
    WildOrFree,
}

impl CountedVote {
    /// Token definitions needed by the ordinary token and investigate actions.
    pub fn tokens(self) -> &'static [&'static str] {
        match self {
            Self::EvidenceOrBribery => &["c_a_clue_draw", "c_a_treasure_sac"],
            Self::StrengthOrNumbers => &["w_1_1_soldier"],
            Self::ProfitOrSecurity => &["c_a_treasure_sac"],
            Self::SproutOrHarvest | Self::DeathOrTaxes | Self::WildOrFree => &[],
        }
    }
}

/// CR 101.4, 608.2d. Public choices on resolution.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum PermanentChoice {
    /// Starting with you, each chooses from the same set of permanents
    /// you don't control. Destroy each distinct choice once.
    DestroyOthers(Vec<CardType>),
    /// Each may put counters on one creature they control.
    /// Note only the actual recipients for a following instruction.
    PutCounters { kind: CounterKind, count: u32 },
    /// CR 118.12. Track the players who pay, even if replaced.
    CountersWithAttackRestriction {
        kind: CounterKind,
        count: u32,
        rule: u16,
    },
    /// D-1415. Starting with you, each chooses at most one qualifying
    /// permanent an opponent of yours controls. Exile the group together.
    ExileOpposing { min_mana_value: u32 },
    /// CR 118.12, 702.16k. Protection from each opponent who pays.
    CountersWithProtection {
        kind: CounterKind,
        count: u32,
        rule: u16,
    },
    /// Each player must choose one if possible, starting with
    /// the next opponent in turn order. Destroy the union.
    MustDestroyOthers(Vec<CardType>),
}

/// CR 406.3, 601.2, 609.4b. One object, one beneficiary.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Deserialize)]
pub struct ExilePlay {
    pub cast_only: bool,
    pub spend: ExileSpend,
    /// CR 601.3e. Check the spell as proposed, including its face.
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub creature_only: bool,
    /// CR 110.4b, 601.3. Only a proposed permanent spell.
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub permanent_only: bool,
    /// CR 406.3, 601.2e. Recheck the subtype for each play. It
    /// never limits the original player's permission to look.
    #[serde(default)]
    pub requires_control: Option<CreatureType>,
}

// D-2238, D-2524. Neither historical skip marker may disappear.
crate::serialize_with_extensions!(ExilePlay {
    fields: [cast_only, spend, creature_only => *creature_only, permanent_only => *permanent_only],
    added: [requires_control => requires_control.is_some()],
});

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ExileSpend {
    #[default]
    Normal,
    AnyColor,
    AnyType,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum OpponentChoices {
    /// Resolve each group in instruction order.
    Public(Vec<(String, GroupReward)>),
    /// Reveal together. The split amount applies to the first
    /// group only when neither group was unanimous.
    SecretDamage {
        words: [String; 2],
        unanimous: [u32; 2],
        split: u32,
    },
}

impl OpponentChoices {
    pub fn words(&self) -> Vec<&str> {
        match self {
            Self::Public(options) => options.iter().map(|(name, _)| name.as_str()).collect(),
            Self::SecretDamage { words, .. } => words.iter().map(String::as_str).collect(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum GroupReward {
    /// Take, untap and grant haste to one creature from
    /// each player's battlefield for the rest of the turn.
    BorrowCreatures,
    DrawAndToken(String),
    SharedToken(String),
    SharedDraw,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ParleyReward {
    ManaAndLife(ManaType),
    Counter(CounterKind),
    Token { token: String, tapped: bool },
    Investigate { token: String },
}

impl ParleyReward {
    /// Apply the count once even if an earlier part of the
    /// instruction changes the top cards of any libraries.
    pub fn for_count(&self, n: u32) -> Effect {
        let count = Amount::Fixed(n);
        let who = PlayerRef::You;
        match self {
            Self::ManaAndLife(mana) => Effect::Seq(alloc::vec![
                Effect::AddMana {
                    who,
                    mana: *mana,
                    amount: count.clone(),
                },
                Effect::GainLife { who, amount: count },
            ]),
            Self::Counter(kind) => Effect::PutCounters {
                what: ObjRef::This,
                kind: *kind,
                count,
            },
            Self::Investigate { token } => Effect::Investigate {
                token: token.clone(),
                count,
                who,
            },
            Self::Token {
                token,
                tapped: true,
            } => Effect::CreateTappedToken {
                token: token.clone(),
                count,
                who,
            },
            Self::Token {
                token,
                tapped: false,
            } => Effect::CreateToken {
                token: token.clone(),
                count,
                who,
            },
        }
    }
}

/// D-1205. Exile one card at a time until the first match in
/// each library. Cast while resolving unless a later instruction
/// supplies an explicit casting window.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ExileForCast {
    /// An instant or sorcery from target opponent's library.
    TargetOpponent,
    /// An instant or sorcery from the damaged player's library.
    DamagedPlayer,
    /// A nonland legendary card cheaper than the triggering spell.
    LowerLegendary,
    /// Find an instant or sorcery from each opponent. Shuffle the
    /// rest back before casting at most this many matching spells.
    EachOpponent(u32),
    /// D-1228. The first nonland goes to hand if no spell is cast.
    /// Earlier exiled cards stay in exile.
    FirstNonland(ExiledSpellLimit),
    /// CR 608.2e–g. Shuffle the legal permanents by owner, then each
    /// of their controllers may cast their own first nonland.
    ShuffleEachThenNonland,
    /// D-1803. Leave the exiled cards there. The following instruction
    /// grants a casting permission on just the first nonland.
    OpponentNonland,
    /// D-1789. Only the first nonland may be cast now, for a discard.
    DiscardForNonland,
    /// CR 608.2g. Only the first nonland may be cast now,
    /// for free. All cards not cast stay in exile.
    FreeFirstNonland,
    /// CR 400.7j, 702.62. Give the first nonland exiled this way
    /// this many time counters, then suspend if necessary.
    SuspendNonland(u32),
    /// CR 118.9, 608.2g. The damaged player's first nonland.
    /// Its cast uses the linked price based on the spell's mana value.
    DamagedPlayerNonlandForLife { price: u16 },
}

/// The mana value ceiling applies to the proposed spell (CR 601.3e).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ExiledSpellLimit {
    Fixed(u32),
    LifeGainedThisTurn,
    /// D-2240. Strictly less than the number of permanents
    /// with this land subtype the caster currently controls.
    BelowControlledLands(BasicLandType),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum LibraryCast {
    /// Look privately, optionally limiting by power.
    Look { count: u32, by_attackers: bool },
    /// X revealed cards, mana value at most X, rest to bottom.
    UpToTrigger,
    /// One revealed card, equal mana value, otherwise leave it.
    EqualTrigger,
    /// One revealed card, lesser mana value, otherwise take it.
    BelowTrigger,
    /// One revealed creature card sharing a creature type.
    SharedType,
    /// CR 702.60a. Any number of revealed cards sharing a
    /// name with the spell. Order the remainder on the bottom.
    Ripple(u32),
    /// CR 608.2g. Look privately at one card. Leave it on top if not cast.
    LookTop,
    /// Private look at one card per permanent of this subtype you
    /// control, allowing a spell with mana value at most max.
    CountedLook { subtype: ArtifactType, max: u32 },
    /// CR 608.2g–h. Privately look for an instant or sorcery
    /// spell with mana value at most the source's power.
    InstantOrSorceryByPower { count: u32 },
    /// D-2739. The revealed card must have an odd mana value.
    /// Draw a card unless the revealed card was cast.
    OddOrDraw,
}

impl LibraryCast {
    pub fn private(self) -> bool {
        matches!(
            self,
            Self::Look { .. }
                | Self::LookTop
                | Self::CountedLook { .. }
                | Self::InstantOrSorceryByPower { .. }
        )
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct KeepSome {
    pub cards: SurvivorPool,
    /// The number of permanents or, for CreaturesByPower, the
    /// maximum combined power of any number of creatures.
    pub count: u8,
    pub each: bool,
    pub up_to: bool,
    pub rest: RemainingAction,
}

/// CR 701.55a–d. Bind each pair of actions to its participants.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum VillainousChoice {
    /// Target opponent discards, or the spell's controller may
    /// cast a spell from hand without paying its mana cost.
    DiscardOrCast { count: u32 },
    /// Each opponent who lost enough life this turn chooses whether
    /// the controller draws a card or that opponent discards one.
    DrawOrDiscardAfterLoss { at_least: u32 },
}

/// CR 701.12c. Two targets, or the controller and one opponent.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum LifeExchange {
    Players,
    Opponent,
    /// Create a token sized by the two targets' final difference.
    TokenForDifference {
        token: String,
    },
    /// Draw for the controller's actual loss to this exchange.
    DrawForLoss,
}

/// CR 101.4. Each half is a separate group of simultaneous actions.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum FriendOrFoe {
    /// Find a land to enter tapped, or sacrifice an artifact or enchantment.
    SearchOrSacrifice,
    /// Return a creature card from the graveyard, or sacrifice a creature.
    RecoverOrSacrifice,
    /// Discard and draw one more, or take damage equal to hand size.
    RedrawOrDamage,
    /// Put a counter on each creature, or leave one untapped.
    GrowOrTap,
    /// Copy a creature, or return one to its owner's hand.
    CopyOrReturn,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum NumberedSweep {
    /// Destroy every creature with at least this much power.
    DestroyByPower,
    /// Each player sacrifices this many creatures.
    Sacrifice,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum SurvivorPool {
    Creatures,
    CreaturesOrPlaneswalkers,
    Lands,
    NonlandPermanents,
    /// CR 107.1b. Negative powers contribute to the total.
    CreaturesByPower,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum SameNameAction {
    Destroy,
    ReturnToHand,
    Exile,
    /// D-2135. Return all peers from your graveyard to your hand.
    Recover,
    /// D-2170. The target and its controller's same-name tokens.
    ExileWithControllersTokens,
    /// D-2267. Return the target and its namesakes in your
    /// graveyard to the battlefield together, tapped.
    ReanimateTapped,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum RemainingAction {
    Destroy,
    Sacrifice,
    ReturnToHand,
    /// D-725. Only the player in the trigger chooses and sacrifices.
    EventPlayerSacrifice,
}

impl SurvivorPool {
    pub fn includes(self, mut has: impl FnMut(CardType) -> bool) -> bool {
        match self {
            Self::Creatures | Self::CreaturesByPower => has(CardType::Creature),
            Self::CreaturesOrPlaneswalkers => {
                has(CardType::Creature) || has(CardType::Planeswalker)
            }
            Self::Lands => has(CardType::Land),
            Self::NonlandPermanents => !has(CardType::Land),
        }
    }
}

/// CR 509.1b. A rule about the target, independent of
/// abilities the affected creature may later lose.
pub fn haste_evasion() -> AbilityDef {
    AbilityDef::CombatRule {
        affected: Affected::Remembered,
        rule: CombatRule::CantBeBlocked {
            by: Some(Selector {
                types: alloc::vec![CardType::Creature],
                not_keywords: alloc::vec![Keyword::Haste],
                ..Default::default()
            }),
        },
    }
}

/// CR 509.1b. A rule about the target, independent of
/// abilities the affected creature may later lose.
pub fn color_evasion(color: Color) -> AbilityDef {
    AbilityDef::CombatRule {
        affected: Affected::Remembered,
        rule: CombatRule::CantBeBlocked {
            by: Some(Selector {
                types: alloc::vec![CardType::Creature],
                colors: alloc::vec![color],
                ..Selector::default()
            }),
        },
    }
}

/// CR 509.1b. The lasting effect records the chosen player
/// whose creatures cannot block this particular creature.
pub fn chosen_block_restriction() -> AbilityDef {
    AbilityDef::CombatRule {
        affected: Affected::Remembered,
        rule: CombatRule::CantBeBlocked { by: None },
    }
}

/// CR 702.16k. Bind the other player separately in each lasting effect.
pub fn chosen_player_protection() -> AbilityDef {
    AbilityDef::PlayerRule {
        who: Who::You,
        rule: PlayerRule::Protection(Quality::Player(None)),
        only_if: None,
    }
}

/// CR 508.1c–d, 509.1b. All three rules refer to the spell
/// controller and the same permanent, independent of later control.
pub fn counter_goad_rules() -> [AbilityDef; 3] {
    [
        CombatRule::Goad,
        CombatRule::CantBlockAttackers(Selector {
            controller: Who::You,
            types: alloc::vec![CardType::Creature],
            ..Selector::default()
        }),
        CombatRule::CantAttackYouOrYourPermanents,
    ]
    .map(|rule| AbilityDef::CombatRule {
        affected: Affected::Remembered,
        rule,
    })
}

/// CR 611.2c. A separate lasting effect remembers each restricted player.
/// Their creatures are checked when attackers are declared.
pub fn chosen_attack_restriction() -> AbilityDef {
    AbilityDef::CombatRule {
        affected: Affected::All(Selector {
            types: alloc::vec![CardType::Creature],
            ..Default::default()
        }),
        rule: CombatRule::CantAttackAt {
            on: Taxed::YouOrYourPlaneswalkers,
            unless: None,
        },
    }
}

/// CR 611.2c. The accepting opponent's creatures are determined
/// during their next turn. The protected player is stored separately.
pub fn draw_attack_restriction() -> AbilityDef {
    restrict_your_attackers(CombatRule::CantAttackPlayerOrPermanents)
}

/// CR 508.1c. The protected player is fixed at resolution. The
/// controller's creatures are determined at each declaration.
pub fn player_attack_restriction() -> AbilityDef {
    restrict_your_attackers(CombatRule::CantAttackPlayer)
}

fn restrict_your_attackers(rule: CombatRule) -> AbilityDef {
    AbilityDef::CombatRule {
        affected: Affected::All(Selector {
            types: alloc::vec![CardType::Creature],
            controller: Who::You,
            ..Default::default()
        }),
        rule,
    }
}

/// D-1330. Attach a separate restriction for each opponent tied for highest.
pub fn highest_roll_restriction() -> AbilityDef {
    AbilityDef::CombatRule {
        affected: Affected::This,
        rule: CombatRule::CantAttackPlayerOrWalkers,
    }
}

/// CR 508.1c. Applies only to the original chosen creature.
pub fn vow_restriction() -> AbilityDef {
    AbilityDef::CombatRule {
        affected: Affected::Remembered,
        rule: CombatRule::CantAttackAt {
            on: Taxed::YouOrYourPlaneswalkers,
            unless: None,
        },
    }
}

/// CR 101.4, 205.2, 701.21. Which permanents may be chosen
/// and which are sacrificed can differ for lands.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct KeepByType {
    pub kinds: Vec<CardType>,
    pub opponents_only: bool,
    pub choose_for_all: bool,
    pub nonland_choices: bool,
    pub spare_lands: bool,
    /// CR 608.2c. Sacrifice only unchosen permanents of this type.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sacrifice_only: Option<CardType>,
    /// D-1873. Share a creature type with the one chosen for
    /// the same controller before any sacrifices take place.
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub spare_shared_creatures: bool,
}

impl KeepByType {
    pub fn one_creature_each(spare_shared_creatures: bool) -> Self {
        Self {
            kinds: alloc::vec![CardType::Creature],
            opponents_only: false,
            choose_for_all: true,
            nonland_choices: false,
            spare_lands: false,
            sacrifice_only: Some(CardType::Creature),
            spare_shared_creatures,
        }
    }

    /// Only represented types lead to decisions (CR 609.3).
    pub const PERMANENT_TYPES: [CardType; 6] = [
        CardType::Artifact,
        CardType::Battle,
        CardType::Creature,
        CardType::Enchantment,
        CardType::Land,
        CardType::Planeswalker,
    ];
}

/// CR 400.7. This instance of the permanent entered this turn.
pub fn entered_this_turn() -> Condition {
    Condition::SourceMatches {
        what: Selector {
            entered: Some(Entered::ThisTurn),
            ..Selector::default()
        },
        or_control: None,
    }
}

/// CR 301.5d. A creature hosting the Equipment can be
/// controlled by any player after the attachment.
pub fn attached_to_creature() -> Condition {
    Condition::SourceMatches {
        what: Selector {
            attachment: Some(AttachmentFilter::OnType(CardType::Creature, Who::Any)),
            ..Selector::default()
        },
        or_control: None,
    }
}

/// CR 702.151a. These are two activations. Neither is equip.
pub fn reconfigure(mana: ManaCost) -> [AbilityDef; 2] {
    reconfigure_with_energy(mana, 0)
}

/// CR 702.151a. A positive energy price offers a second payment for
/// each ability. The attachment and detachment each keep one identity.
pub fn reconfigure_with_energy(mana: ManaCost, energy: u32) -> [AbilityDef; 2] {
    [true, false].map(|attach| AbilityDef::Activated {
        cost: Cost {
            mana: Some(mana.clone()),
            ..Cost::default()
        },
        timing: Timing::Sorcery,
        only_if: (!attach).then(attached_to_creature),
        body: Body::Effect(Mode {
            targets: if attach {
                alloc::vec![TargetFilter::Permanent(alloc::vec![Selector {
                    types: alloc::vec![CardType::Creature],
                    controller: Who::You,
                    other: true,
                    ..Selector::default()
                }])]
            } else {
                Vec::new()
            },
            groups: Vec::new(),
            effect: Effect::Reconfigure {
                target: attach.then_some(0),
            },
        }),
        from: ActivationZone::Battlefield,
        cycling: false,
        equip: false,
        reduce: (energy > 0).then(|| {
            ActivationCut::EnergyAlternative(Box::new(Cost {
                energy,
                ..Cost::default()
            }))
        }),
        limit: None,
    })
}

/// CR 608.2c. For a look at the top three, one card for each place.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ThreeDestinations {
    HandTopBottom,
    HandGraveyardBottom,
    HandBottomExile,
}

impl ThreeDestinations {
    pub fn places(self) -> [CardDest; 3] {
        use CardDest::*;
        match self {
            Self::HandTopBottom => [Hand, LibraryTop, LibraryBottom],
            Self::HandGraveyardBottom => [Hand, Graveyard, LibraryBottom],
            Self::HandBottomExile => [Hand, LibraryBottom, Exile],
        }
    }

    pub fn prompt(self) -> &'static str {
        match self {
            Self::HandTopBottom => "Order the cards for your hand, top of library, then bottom",
            Self::HandGraveyardBottom => {
                "Order the cards for your hand, graveyard, then bottom of library"
            }
            Self::HandBottomExile => "Order the cards for your hand, bottom of library, then exile",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct PersistentMana {
    /// CR 106.6. Some units have only a spending restriction.
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub empties_normally: bool,
    /// CR 702.189a. Retention expires with this combat instead of at cleanup.
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub until_combat_end: bool,
    /// The complete mana-producing instruction on the stack.
    pub add: Effect,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub spend: Option<ManaRestriction>,
}

/// D-358. The card is targeted either by the original Aura
/// spell or by the trigger making an enchantment into an Aura.
pub fn reanimation_aura(targeted: bool, tapped: bool, enchant: u16, leave: u16) -> AbilityDef {
    AbilityDef::Triggered {
        when: Trigger::Enters(ObjFilter::This),
        intervening_if: Some(Condition::SourceOnBattlefield),
        once_each_turn: false,
        body: Body::Effect(Mode {
            targets: if targeted {
                alloc::vec![TargetFilter::graveyard_creature()]
            } else {
                Vec::new()
            },
            groups: Vec::new(),
            effect: Effect::ReanimateAura {
                targeted,
                tapped,
                enchant,
                leave,
            },
        }),
    }
}

/// CR 603.7c, 701.21. Watch the source's departure, remembering
/// only the permanent the resolving ability returned.
pub fn reanimation_departure() -> AbilityDef {
    AbilityDef::Triggered {
        when: Trigger::Leaves(ObjFilter::This),
        intervening_if: None,
        once_each_turn: false,
        body: Body::Effect(Mode {
            targets: Vec::new(),
            groups: Vec::new(),
            effect: Effect::ControllerSacrifices {
                what: ObjRef::Noted,
            },
        }),
    }
}

/// CR 702.175a. Shared by printed and acquired instances.
pub fn offspring_trigger() -> AbilityDef {
    AbilityDef::Triggered {
        when: Trigger::EntersOffspring,
        intervening_if: None,
        body: Body::Effect(Mode {
            targets: Vec::new(),
            effect: Effect::CopyPermanent {
                what: CopyWhat::Obj(ObjRef::This),
                count: Amount::Fixed(1),
                except: alloc::vec![CopyExcept::SetPT {
                    power: 1,
                    toughness: 1
                }],
                gains: Vec::new(),
                tapped: false,
                attacking: false,
            },
            groups: Vec::new(),
        }),
        once_each_turn: false,
    }
}

impl AbilityDef {
    /// CR 208.2a, 604.3 and 707.9d. Which of (power, toughness)
    /// does this ability define? Base-setting effects in layer 7b
    /// don't replace printed stars.
    pub fn defined_pt(&self) -> (bool, bool) {
        let Self::Static {
            affected: Affected::This,
            effects,
            ..
        } = self
        else {
            return (false, false);
        };
        let mut defined = (false, false);
        for effect in effects {
            match effect {
                ContinuousEffect::SetPTBy { power, toughness } => {
                    defined.0 |= power.is_some();
                    defined.1 |= toughness.is_some();
                }
                ContinuousEffect::SetCraftPower => return (true, true),
                _ => {}
            }
        }
        defined
    }

    /// CR 702.155, 715.3b. Printed and externally granted instances use
    /// the same entry and chapter rules.
    pub fn is_read_ahead(&self) -> bool {
        matches!(
            self,
            Self::Replacement {
                replaces: Replaces::ThisEnters,
                with: ReplaceWith::ReadAhead,
            }
        )
    }

    pub fn grant_sagas_read_ahead(index: u16) -> Self {
        Self::Static {
            affected: Affected::All(Selector {
                controller: Who::You,
                subtypes: alloc::vec!["Saga".into()],
                ..Default::default()
            }),
            effects: alloc::vec![ContinuousEffect::GrantAbilities(alloc::vec![index])],
            only_if: None,
        }
    }

    /// The exact link matters. A different effect on the same permanent
    /// does not make a grant to a non-Saga valid.
    pub fn read_ahead_grant(&self, card: &CardDef) -> Option<u16> {
        let Self::Static { effects, .. } = self else {
            return None;
        };
        let [ContinuousEffect::GrantAbilities(indices)] = effects.as_slice() else {
            return None;
        };
        let &[index] = indices.as_slice() else {
            return None;
        };
        (card.granted.get(usize::from(index))?.is_read_ahead()
            && *self == Self::grant_sagas_read_ahead(index))
        .then_some(index)
    }

    /// CR 607, 702.175b. Locate the price for this exact trigger.
    pub fn offspring_grant(&self, index: u16) -> Option<&ManaCost> {
        match self {
            Self::PlayerRule {
                who: Who::You,
                rule: PlayerRule::CreatureOffspring { cost, trigger },
                only_if: None,
            } if *trigger == index => Some(cost),
            _ => None,
        }
    }
}

/// CR 702.157. The event supplies the number of payments
/// of this ability's linked squad cost.
pub fn squad_trigger() -> AbilityDef {
    AbilityDef::Triggered {
        when: Trigger::EntersSquad,
        intervening_if: None,
        body: Body::Effect(Mode {
            targets: Vec::new(),
            effect: Effect::CopyPermanent {
                what: CopyWhat::Obj(ObjRef::This),
                count: Amount::TriggeringAmount,
                except: Vec::new(),
                gains: Vec::new(),
                tapped: false,
                attacking: false,
            },
            groups: Vec::new(),
        }),
        once_each_turn: false,
    }
}

/// CR 603.7b–c. Only the first of the token departures triggers
/// the return, and only the face-down card is returned.
pub fn token_departure_return() -> AbilityDef {
    token_departure(Effect::ReturnToHand {
        what: ObjRef::Noted,
    })
}

/// CR 400.7j, 603.7c. Return the other cards exiled as payment.
pub fn token_departure_battlefield() -> AbilityDef {
    token_departure(Effect::PutInto {
        what: ObjRef::Noted,
        to: CardDest::Battlefield { tapped: true },
        shuffle: false,
        controller: None,
        counters: Vec::new(),
        transformed: false,
        below: 0,
        entering: Vec::new(),
    })
}

fn token_departure(effect: Effect) -> AbilityDef {
    AbilityDef::Triggered {
        when: Trigger::Leaves(ObjFilter::Remembered),
        intervening_if: None,
        once_each_turn: false,
        body: Body::Effect(Mode {
            targets: Vec::new(),
            groups: Vec::new(),
            effect,
        }),
    }
}

/// Both ends must be battlefield objects. A matching set is
/// determined at resolution and does not target its members.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum CounterRoute {
    Between { from: ObjRef, to: ObjRef },
    Gather { from: Box<Selector>, to: ObjRef },
    Distribute { from: ObjRef, to: Box<Selector> },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum MoveCount {
    One,
    Any,
    All,
    /// CR 122.5. Exactly one of each kind absent at the destination.
    EachMissing,
    /// CR 608.2d. At least one across all movable kinds.
    OneOrMore,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum CounterQuantity {
    PowerAboveBase,
    Power,
    Toughness,
}

/// CR 111.11. Distinguish a token defined by a card's name from
/// that card's own key and from ordinary token script filenames.
pub const NAMED_TOKEN_PREFIX: &str = "card/";

/// CR 702.135a. The white and black 1/1 flying Spirit.
pub const AFTERLIFE_TOKEN: &str = "wb_1_1_spirit_flying";

/// The ordinary 1/1 colorless Servo artifact creature token.
pub const SERVO_TOKEN: &str = "c_1_1_a_servo";

/// CR 701.70a. The 1/1 white Human Soldier created by recruit.
pub const RECRUIT_TOKEN: &str = "w_1_1_human_soldier";

/// CR 701.63a. The creating effect supplies both base values.
pub const ENDURE_TOKEN: &str = "w_x_x_spirit";

/// CR 500.11, 505.1a. A draw step or an entire phase, including added instances.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum TurnPart {
    Draw,
    Main,
    Combat,
}

/// CR 500.8–10. An inserted phase, including a beginning phase
/// consisting of an upkeep step alone.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum AddedPhase {
    Beginning,
    Combat,
    Main,
    Upkeep,
    /// D-1058. An additional end step in this ending phase.
    End,
    /// D-1313. Only land creatures can be declared as attackers.
    LandCombat,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum PhaseBoundary {
    Main,
    Combat,
    FirstCombat,
    Upkeep,
    FirstEnd,
    /// CR 505.1b. This turn's second main phase, even if still ahead.
    SecondMain,
    /// CR 502.4. The step in this beginning phase where the
    /// untap trigger resolves, usually upkeep but possibly draw.
    CurrentBeginningStep,
}

/// D-189. Apply a granted ability only when its extra turn arrives.
/// Its index is in CardDef::granted.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ExtraTurnRule {
    SkipUntap(u16),
    LoseAtEnd(u16),
}

/// CR 603.7a, d. The spell creating the extra turn creates this
/// ability for the beginning of that turn's end step.
pub fn extra_turn_loss() -> AbilityDef {
    AbilityDef::Triggered {
        when: Trigger::BeginningOf {
            step: TriggerStep::EndStep,
            whose: Who::Any,
        },
        body: Body::Effect(Mode {
            effect: Effect::LoseGame {
                who: PlayerRef::You,
                at_life: None,
            },
            targets: Vec::new(),
            groups: Vec::new(),
        }),
        intervening_if: None,
        once_each_turn: false,
    }
}

/// D-583. Only the combat created by this instruction.
pub fn added_combat_untap() -> AbilityDef {
    combat_untap(
        Who::You,
        Selector {
            types: alloc::vec![CardType::Creature],
            controller: Who::You,
            ..Default::default()
        },
    )
}

/// D-1296. At this combat only, find all attackers from this turn.
pub fn added_combat_untap_attackers() -> AbilityDef {
    combat_untap(
        Who::Any,
        Selector {
            types: alloc::vec![CardType::Creature],
            declared: Some(DeclarationTest::Attacked(true)),
            ..Default::default()
        },
    )
}

fn combat_untap(whose: Who, creatures: Selector) -> AbilityDef {
    AbilityDef::Triggered {
        when: Trigger::BeginningOf {
            step: TriggerStep::BeginCombat,
            whose,
        },
        body: Body::Effect(Mode {
            effect: Effect::UntapAll(creatures),
            targets: Vec::new(),
            groups: Vec::new(),
        }),
        intervening_if: None,
        once_each_turn: false,
    }
}

/// The rules for one roll and its result table (CR 706.3).
#[derive(Clone, Debug, PartialEq, Eq, Hash, Deserialize)]
pub struct DiceRoll {
    pub count: u8,
    /// CR 706.2. With count zero, roll this many dice and bind
    /// the individual tallies if there are following instructions.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tally: Option<Box<Amount>>,
    pub sides: u16,
    /// The amount added to each natural result unless subtracted.
    pub modifier: Amount,
    /// CR 706.2. Subtract this amount before consulting the table.
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub subtract: bool,
    /// For two dice, use the difference instead of the sum.
    pub difference: bool,
    /// CR 706.4. Choose one of two results, binding each separately.
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub choose: bool,
    pub rows: Vec<DieRow>,
    /// Only for values outside all the table's ranges.
    pub otherwise: Option<Box<Effect>>,
    /// A continuation using the result, after any matching row.
    pub then: Option<Box<Effect>>,
    /// CR 706.6. Consult the table with just the highest remaining die.
    #[serde(default)]
    pub highest_only: bool,
    /// CR 706.5. Consult the rows separately for each retained
    /// result. Run the continuation once, only on doubles.
    #[serde(default)]
    pub each_with_doubles: bool,
}

crate::serialize_with_extensions!(DiceRoll {
    fields: [
        count, tally => tally.is_some(), sides, modifier, subtract => *subtract,
        difference, choose => *choose, rows, otherwise, then,
    ],
    added: [highest_only => *highest_only, each_with_doubles => *each_with_doubles],
});

impl DiceRoll {
    /// D-2203. Base dice and one additional die per qualifying mana.
    pub fn activation_dice(&self) -> Option<(PaidSource, u32)> {
        if let Some(Amount::Calc(amount, Calc::Plus(base @ 1..))) = self.tally.as_deref()
            && let Amount::ActivationManaFrom(source) = amount.as_ref()
        {
            return Some((*source, *base));
        }
        None
    }
    pub fn instructions(&self) -> impl Iterator<Item = &Effect> {
        self.rows
            .iter()
            .map(|r| &r.effect)
            .chain(self.otherwise.as_deref())
            .chain(self.then.as_deref())
    }
}

/// A nonoverlapping inclusive range in a results table.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct DieRow {
    pub low: u32,
    pub high: u32,
    pub effect: Effect,
    /// After this row, its controller may roll again on the same table.
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub may_roll_again: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum DieFilter {
    Highest,
    Compare(Cmp, u32),
}

impl AbilityDef {
    /// CR 607.2a. The consuming end of this printed set of links.
    pub fn restarts_game(&self) -> bool {
        matches!(
            self,
            Self::Activated {
                timing: Timing::Loyalty,
                body: Body::Effect(Mode {
                    effect: Effect::RestartWithLinkedPermanents,
                    ..
                }),
                ..
            }
        )
    }

    /// The count is history of this permanent, not a copiable value.
    /// Preserve it only for an ability that reads it on resolution.
    pub fn reads_source_mutations(&self) -> bool {
        let body = match self {
            Self::Triggered {
                body,
                when: Trigger::Mutates,
                ..
            }
            | Self::Activated { body, .. } => body,
            _ => return false,
        };
        matches!(body, Body::Effect(Mode {effect:Effect::Seq(steps), ..})
            if steps.contains(&Effect::SetX(Amount::TimesMutated)))
    }

    /// D-2411. Only an attack instruction reading this designation
    /// needs it recorded on the ability's departing source.
    pub fn reads_source_saddle(&self) -> bool {
        fn reads(e: &Effect) -> bool {
            match e {
                Effect::Seq(steps) => steps.iter().any(reads),
                Effect::If {
                    test: Condition::SourceSaddled(_),
                    ..
                }
                | Effect::IfElse {
                    test: Condition::SourceSaddled(_),
                    ..
                } => true,
                _ => false,
            }
        }
        matches!(self, Self::Triggered {
            when: Trigger::Attacks(ObjFilter::This),
            body: Body::Effect(mode),
            intervening_if: None, ..
        } if mode.targets.is_empty() && mode.groups.is_empty() && reads(&mode.effect))
    }

    /// CR 608.2h. This trigger reads the whole library-to-graveyard
    /// group at resolution. It needs a separate set for each event.
    pub fn drains_for_library_group(&self) -> bool {
        matches!(self, Self::Triggered {
            when,
            intervening_if: None,
            once_each_turn: false,
            body: Body::Effect(Mode {
                targets, groups,
                effect: Effect::LoseLife {
                    who: PlayerRef::EachOpponent,
                    amount: Amount::GraveyardArrivalTypes,
                },
            }),
        } if targets.is_empty() && groups.is_empty() && when.your_library_arrival_group())
    }

    /// CR 615.1a. Damage from the remembered object only.
    pub fn prevent_remembered_damage() -> Self {
        Self::Replacement {
            replaces: Replaces::Damage {
                by: Some(ObjFilter::Remembered),
                by_zone: None,
                unblocked: false,
                untapped: false,
                to: DamageTo::Anything,
                combat: None,
                your_turn: None,
                delirium: false,
            },
            with: ReplaceWith::Prevent,
        }
    }

    /// CR 113.8, 608.2c. The controller of the trigger loses life
    /// even when the source is no longer theirs to sacrifice.
    pub fn granting_caster_damage(life: u32) -> Self {
        Self::Triggered {
            when: Trigger::Damage {
                by: Some(ObjFilter::This),
                to: DamageTo::GrantingCaster,
                combat: None,
                per: DamagePer::Each,
            },
            intervening_if: None,
            once_each_turn: false,
            body: Body::Effect(Mode {
                targets: Vec::new(),
                groups: Vec::new(),
                effect: Effect::Seq(alloc::vec![
                    Effect::SacrificeThis,
                    Effect::LoseLife {
                        who: PlayerRef::You,
                        amount: Amount::Fixed(life)
                    },
                ]),
            }),
        }
    }

    pub fn watches_granting_caster(&self) -> bool {
        matches!(
            self,
            Self::Triggered {
                when: Trigger::Damage {
                    to: DamageTo::GrantingCaster,
                    ..
                },
                ..
            }
        )
    }

    /// CR 201.5a, 508.3a. This is an ability of the attacker.
    pub fn attack_fight_grant() -> Self {
        Self::Triggered {
            when: Trigger::Attacks(ObjFilter::This),
            intervening_if: None,
            once_each_turn: false,
            body: Body::Effect(Mode {
                targets: Vec::new(),
                groups: Vec::new(),
                effect: Effect::May(Box::new(Effect::Fight {
                    first: ObjRef::This,
                    second: ObjRef::Grantor,
                })),
            }),
        }
    }

    /// CR 603.10a. Each player's count comes from the same departure.
    pub fn draw_for_damage_on_departure() -> Self {
        Self::Triggered {
            when: Trigger::Leaves(ObjFilter::This),
            intervening_if: None,
            once_each_turn: false,
            body: Body::Effect(Mode {
                targets: Vec::new(),
                groups: Vec::new(),
                effect: Effect::Draw {
                    who: PlayerRef::Each,
                    amount: Amount::PerPlayer(Box::new(Amount::SourceDamageByYouThisTurn)),
                },
            }),
        }
    }

    /// CR 603.4, 607.2e. The comparison applies to the draw
    /// alone. This ability always triggers and updates the note.
    pub fn noted_life_upkeep() -> Self {
        Self::Triggered {
            when: Trigger::BeginningOf {
                step: TriggerStep::Upkeep,
                whose: Who::You,
            },
            intervening_if: None,
            once_each_turn: false,
            body: Body::Effect(Mode {
                targets: Vec::new(),
                groups: Vec::new(),
                effect: Effect::DrawIfMaintainedLife,
            }),
        }
    }

    /// CR 603.7c, 702.26. One trigger for the entire remembered
    /// group, including when no optional targets were chosen.
    pub fn phase_group_at_end() -> Self {
        Self::Triggered {
            when: Trigger::BeginningOf {
                step: TriggerStep::EndStep,
                whose: Who::Any,
            },
            intervening_if: None,
            once_each_turn: false,
            body: Body::Effect(Mode {
                targets: Vec::new(),
                groups: Vec::new(),
                effect: Effect::PhaseOut {
                    what: ObjRef::Noted,
                },
            }),
        }
    }

    /// CR 603.7e, 608.2h. A delayed trigger tied to a specific
    /// graveyard object, independent of the resulting spell.
    pub fn graveyard_cast_watch() -> Self {
        Self::Triggered {
            when: Trigger::CastRememberedCard,
            intervening_if: None,
            once_each_turn: false,
            body: Body::Effect(Mode {
                targets: Vec::new(),
                groups: Vec::new(),
                effect: Effect::GainCastActivations,
            }),
        }
    }

    /// D-2410. A token's own layer-four effect. A nontoken
    /// copying it still has the printed legendary supertype.
    pub fn nonlegendary_if_token() -> Self {
        Self::Static {
            affected: Affected::Qualified {
                host: false,
                filter: Selector {
                    token: Some(true),
                    ..Selector::default()
                },
                attachment: None,
            },
            effects: alloc::vec![ContinuousEffect::LoseLegendary],
            only_if: None,
        }
    }
    /// D-2243. This end-step discard is unconditional, including
    /// when there were no cards to exile in the first place.
    pub fn discards_then_returns_hands(&self) -> bool {
        let Self::Triggered {
            when:
                Trigger::BeginningOf {
                    step: TriggerStep::EndStep,
                    whose: Who::Any,
                },
            intervening_if: None,
            once_each_turn: false,
            body: Body::Effect(mode),
        } = self
        else {
            return false;
        };
        let Effect::Seq(parts) = &mode.effect else {
            return false;
        };
        mode.targets.is_empty()
            && mode.groups.is_empty()
            && matches!(parts.as_slice(), [
            Effect::DiscardHand { who: PlayerRef::Each, cards, reveal: false },
            Effect::ReturnToHand { what: ObjRef::Noted }
        ] if cards.is_empty())
    }

    /// D-2241. A graveyard model creates an independent reflexive
    /// ability, separate from the copy's copiable values.
    pub fn exile_copied_card() -> Self {
        Self::Triggered {
            when: Trigger::Reflexive,
            intervening_if: None,
            once_each_turn: false,
            body: Body::Effect(Mode {
                targets: Vec::new(),
                groups: Vec::new(),
                effect: Effect::Exile {
                    what: ObjRef::Noted,
                },
            }),
        }
    }

    /// D-1879. The trigger remembers the original permanent. It
    /// taps even when the copy is no longer under your control.
    pub fn tap_copied_permanent(restriction: u16) -> Self {
        Self::Triggered {
            when: Trigger::Reflexive,
            intervening_if: None,
            once_each_turn: false,
            body: Body::Effect(Mode {
                targets: Vec::new(),
                groups: Vec::new(),
                effect: Effect::Seq(alloc::vec![
                    Effect::Tap {
                        what: ObjRef::Noted
                    },
                    Effect::SourceControlLasting {
                        abilities: alloc::vec![restriction],
                        about: Some(ObjRef::Noted)
                    }
                ]),
            }),
        }
    }

    /// D-1876. A sacrifice of one other creature with mana value
    /// X and a target in your graveyard of mana value X plus one.
    pub fn sacrifice_for_larger_creature() -> Self {
        Self::Activated {
            cost: Cost {
                tap: true,
                choice_x: Some(Box::new(ActivationChoice::SacrificeOtherCreatureManaValue)),
                ..Default::default()
            },
            body: Body::Effect(Mode {
                targets: alloc::vec![TargetFilter::CardInGraveyard {
                    cards: Selector {
                        types: alloc::vec![CardType::Creature],
                        mana_value_test: Some(Box::new(ManaValueTest::Exactly(Amount::Calc(
                            Box::new(Amount::X),
                            Calc::Plus(1)
                        )))),
                        ..Default::default()
                    },
                    whose: Who::You
                }],
                groups: Vec::new(),
                effect: Effect::ReturnToBattlefield {
                    what: ObjRef::Target(0),
                },
            }),
            timing: Timing::Sorcery,
            from: ActivationZone::Battlefield,
            only_if: None,
            cycling: false,
            equip: false,
            reduce: None,
            limit: None,
        }
    }

    /// CR 103.6. Only the remaining cards of a kept hand can be used.
    pub fn opening_action(&self) -> bool {
        matches!(
            self,
            Self::BeginOnBattlefield { .. } | Self::RevealOpening { .. }
        )
    }

    /// D-1539. A one-shot step trigger with no other condition,
    /// target or dependence on the source remaining in the hand.
    pub fn opening_trigger(&self) -> Option<(&Trigger, &Mode)> {
        let Self::Triggered {
            when,
            intervening_if: None,
            once_each_turn: false,
            body: Body::Effect(m),
        } = self
        else {
            return None;
        };
        if !m.targets.is_empty() || !m.groups.is_empty() {
            return None;
        }
        let supported = match when {
            Trigger::BeginningOf {
                step: TriggerStep::Upkeep,
                whose: Who::You,
            } => {
                matches!(
                    &m.effect,
                    Effect::Scry {
                        who: PlayerRef::You,
                        amount: Amount::Fixed(1..)
                    }
                ) || matches!(&m.effect,
                Effect::Dig{who:PlayerRef::You,count:Amount::Fixed(1..),reveal:false,
                    take:Take::UpTo(1),cards,to:CardDest::LibraryTop,note_revealed:false,
                    attach_equipment:false,entry_counters:None,reveal_taken:false,
                    rest:CardDest::Exile,rest_random:false} if cards.is_empty())
            }
            Trigger::BeginningOf {
                step: TriggerStep::PrecombatMain,
                whose: Who::You,
            } => matches!(
                m.effect,
                Effect::AddMana {
                    who: PlayerRef::You,
                    amount: Amount::Fixed(1),
                    ..
                }
            ),
            Trigger::BeginningOf {
                step: TriggerStep::Upkeep,
                whose: Who::Any,
            } => match &m.effect {
                Effect::Mill {
                    who: PlayerRef::EachOpponent,
                    amount: Amount::Fixed(1..),
                }
                | Effect::SetLife {
                    who: PlayerRef::You,
                    amount: Amount::Fixed(_),
                }
                | Effect::CreateToken {
                    who: PlayerRef::You,
                    count: Amount::Fixed(1),
                    ..
                } => true,
                Effect::Seq(v) => matches!(
                    v.as_slice(),
                    [
                        Effect::LoseLife {
                            who: PlayerRef::EachOpponent,
                            amount: Amount::Fixed(1..)
                        },
                        Effect::GainLife {
                            who: PlayerRef::You,
                            amount: Amount::LifeLostThisWay
                        }
                    ]
                ),
                _ => false,
            },
            _ => false,
        };
        supported.then_some((when, m))
    }

    /// D-1526. A resolved life-gain reduction is fixed when the
    /// effect begins. Match the spell's colors at cost determination.
    pub fn resolved_life_discount(&self) -> Option<&[Color]> {
        match self {
            Self::CountedReduction {
                spells,
                count,
                your_turn: false,
            } if matches!(
                count.as_ref(),
                Amount::LifeThisTurn {
                    players: Who::You,
                    gained: true
                }
            ) =>
            {
                Some(&spells.colors)
            }
            _ => None,
        }
    }

    /// CR 608.2i. Observe all declarations even before this ability
    /// appears on a permanent. A creature can later gain this text.
    pub fn watches_last_combat(&self) -> bool {
        matches!(self, Self::Triggered {
            when:Trigger::BeginningOf { step:TriggerStep::BeginCombat, whose:Who::You },
            intervening_if: None, once_each_turn:false,
            body: Body::Effect(Mode{effect:Effect::AttackRandomNewOpponent,targets,groups})
        } if targets.is_empty() && groups.is_empty())
    }

    /// D-1836. The name to track from the start of the game,
    /// even before this ability can trigger.
    pub fn watched_combat_name(&self) -> Option<&str> {
        match self {
            Self::Triggered {
                when:
                    Trigger::BeginningOf {
                        step: TriggerStep::EndStep,
                        whose: Who::You,
                    },
                body:
                    Body::Effect(Mode {
                        targets,
                        groups,
                        effect: Effect::NamedCombatLifeLoss { name, amount },
                    }),
                intervening_if: None,
                once_each_turn: false,
            } if !name.is_empty()
                && targets.is_empty()
                && groups.is_empty()
                && matches!(
                    amount,
                    Amount::Fixed(1..)
                        | Amount::LifeThisTurn {
                            players: Who::You,
                            gained: true
                        }
                ) =>
            {
                Some(name)
            }
            _ => None,
        }
    }

    /// D-1806. Return only the printed alternative, independently
    /// of effects offering to pay zero for the first activation.
    pub fn equip_alternative(&self) -> Option<&Cost> {
        match self {
            Self::Activated {
                equip: true,
                reduce: Some(ActivationCut::EquipAlternative(c)),
                ..
            } => Some(c),
            _ => None,
        }
    }

    /// CR 702.128a. The activation is granted with a price in
    /// mana symbols, independent of the granting card's cost.
    pub fn embalm_at_mana_cost(&self) -> bool {
        matches!(
            self,
            Self::Activated {
                from: ActivationZone::Graveyard,
                timing: Timing::Sorcery,
                cost: Cost {
                    mana: None,
                    exile_self: true,
                    ..
                },
                body: Body::Effect(Mode {
                    effect: Effect::EmbalmAtManaCost,
                    ..
                }),
                ..
            }
        )
    }

    /// D-2316, CR 107.3, 702.141a. In this grant X is defined
    /// by the mana value of the card receiving the activation.
    pub fn encore_at_mana_value(&self) -> bool {
        matches!(self, Self::Activated {
            from:ActivationZone::Graveyard,timing:Timing::Sorcery,
            cost:Cost{mana:Some(mana),exile_self:true,..},
            body:Body::Effect(Mode {effect:Effect::Seq(steps),..}),..
        } if mana.symbols==[ManaSymbol::X]
            && matches!(steps.as_slice(),[Effect::Note(e), Effect::DelayedTrigger{..}]
                 if matches!(**e,Effect::Encore)))
    }

    /// CR 602.2b. Both prices belong to a single ability.
    pub fn activation_alternative(&self) -> Option<&Cost> {
        match self {
            Self::Activated {
                equip: false,
                reduce: Some(ActivationCut::TapAlternative(c) | ActivationCut::EnergyAlternative(c)),
                ..
            } => Some(c),
            _ => self.equip_alternative(),
        }
    }

    /// D-1014. A restriction on this activation only, independent
    /// of the source or the object it will copy.
    pub fn uncopyable_activation(&self) -> bool {
        matches!(
            self,
            Self::Activated {
                body: Body::Effect(Mode {
                    effect: Effect::CopySpell {
                        uncopyable: true,
                        ..
                    },
                    ..
                }),
                ..
            }
        )
    }

    /// CR 400.7j. Exactly this card was discarded to pay the
    /// activation cost, and the instructions refer to that card.
    pub fn shuffles_discarded_source(&self) -> bool {
        let Self::Activated {
            from: ActivationZone::Hand,
            cost,
            body: Body::Effect(Mode { effect, .. }),
            ..
        } = self
        else {
            return false;
        };
        let shuffle = |e: &Effect| {
            matches!(
                e,
                Effect::PutInto {
                    what: ObjRef::DiscardedCard,
                    to: CardDest::LibraryTop,
                    shuffle: true,
                    below: 0,
                    ..
                }
            )
        };
        cost.discard_self
            && cost.discard.is_none()
            && !cost.discard_hand
            && !cost.discard_random
            && (shuffle(effect) || matches!(effect,Effect::Seq(parts) if parts.iter().any(shuffle)))
    }

    /// CR 701.24c. The specific object determines whose
    /// library to shuffle even if it leaves before resolution.
    pub fn shuffles_source_and_graveyard(&self) -> bool {
        matches!(self,Self::Activated{from:ActivationZone::Battlefield,
            body:Body::Effect(Mode{targets,groups,effect:Effect::Seq(parts)}),..}
            if targets.is_empty() && groups.is_empty()
                && matches!(parts.as_slice(),[Effect::GainLife{who:PlayerRef::You,amount:Amount::Fixed(1..)},Effect::ShuffleSourceAndGraveyard]))
    }

    /// CR 108.3, 608.2c. Separate draws and private choices
    /// in sequence, even when the controller is also the owner.
    pub fn owner_draws_after_controller(&self) -> bool {
        let Self::Activated {
            from: ActivationZone::Battlefield,
            body:
                Body::Effect(Mode {
                    targets,
                    groups,
                    effect: Effect::Seq(parts),
                }),
            ..
        } = self
        else {
            return false;
        };
        let [
            Effect::Draw {
                who: PlayerRef::You,
                amount: Amount::Fixed(1..),
            },
            first,
            Effect::Draw {
                who: PlayerRef::SourceOwner,
                amount: Amount::Fixed(1..),
            },
            last,
        ] = parts.as_slice()
        else {
            return false;
        };
        let put = |e: &Effect, player: PlayerRef| {
            matches!(e,Effect::ChooseCards{
            who,from:CardZone::Hand,by:Picker::Owner,shown:HandShown::No,
            count:Amount::Fixed(1),cards,to:CardDest::Battlefield{..},
            must:false,gain_control:false,from_all:false,optional:false,
            selection:None,search_also,..}
            if *who==player && search_also.is_empty() && matches!(cards.as_slice(),[s] if *s==(Selector{types:alloc::vec![CardType::Land],..Selector::default()})))
        };
        targets.is_empty()
            && groups.is_empty()
            && put(first, PlayerRef::You)
            && put(last, PlayerRef::SourceOwner)
    }

    /// CR 702.29a,e. Discard the card as a cost, then draw or
    /// search for another card of the specified type on resolution.
    pub fn hand_cycling(mana: ManaCost, kind: Option<CreatureType>) -> Self {
        let effect = if let Some(kind) = kind {
            Effect::ChooseCards {
                who: PlayerRef::You,
                from: CardZone::Library,
                cards: alloc::vec![Selector {
                    subtypes: alloc::vec![kind.name().into()],
                    ..Default::default()
                }],
                count: Amount::Fixed(1),
                must: false,
                to: CardDest::Hand,
                reveal: true,
                shuffle: true,
                optional: false,
                share_land_type: false,
                selection: None,
                search_also: Vec::new(),
                from_all: false,
                gain_control: false,
                by: Picker::Owner,
                shown: HandShown::No,
            }
        } else {
            Effect::Draw {
                who: PlayerRef::You,
                amount: Amount::Fixed(1),
            }
        };
        Self::Activated {
            cost: Cost {
                mana: Some(mana),
                discard_self: true,
                ..Default::default()
            },
            timing: Timing::Instant,
            only_if: None,
            body: Body::Effect(Mode {
                targets: Vec::new(),
                effect,
                groups: Vec::new(),
            }),
            from: ActivationZone::Hand,
            cycling: true,
            equip: false,
            reduce: None,
            limit: None,
        }
    }

    /// CR 613.1f, 702.29. A permanent grants ordinary cycling
    /// in your hand, or typecycling to that type in every hand.
    pub fn hand_cycling_grant<'a>(
        &self,
        def: &'a CardDef,
    ) -> Option<(u16, &'a ManaCost, Option<CreatureType>)> {
        let Self::Static {
            affected: Affected::InZones { zones, cards },
            effects,
            only_if: None,
        } = self
        else {
            return None;
        };
        let [ContinuousEffect::GrantAbilities(indices)] = effects.as_slice() else {
            return None;
        };
        let [index] = indices.as_slice() else {
            return None;
        };
        if zones != &[AffectZone::Hand] {
            return None;
        }
        let kind = match (cards.controller, cards.subtypes.as_slice()) {
            (Who::You, [])
                if (cards.types.len() == 1 && cards.historic.is_none()
                    || cards.types.is_empty() && cards.historic == Some(true))
                    && *cards
                        == Selector {
                            controller: Who::You,
                            types: cards.types.clone(),
                            historic: cards.historic,
                            ..Default::default()
                        } =>
            {
                None
            }
            (Who::Any, [name])
                if *cards
                    == Selector {
                        subtypes: cards.subtypes.clone(),
                        ..Default::default()
                    } =>
            {
                Some(CreatureType::named(name)?)
            }
            _ => return None,
        };
        let action = def.granted.get(usize::from(*index))?;
        let Self::Activated {
            cost: Cost {
                mana: Some(mana), ..
            },
            cycling: true,
            ..
        } = action
        else {
            return None;
        };
        (!mana.symbols.is_empty()
            && !mana.has_x()
            && *action == Self::hand_cycling(mana.clone(), kind))
        .then_some((*index, mana, kind))
    }

    /// CR 601.3e, 611.3d. The proposed face must be a permanent spell.
    /// The grant at index is the price, followed by its entry trigger.
    pub fn hand_evoke(kind: CreatureType, index: u16) -> Self {
        Self::Static {
            affected: Affected::InZones {
                zones: alloc::vec![AffectZone::Hand],
                cards: Selector {
                    controller: Who::You,
                    types: alloc::vec![
                        CardType::Artifact,
                        CardType::Battle,
                        CardType::Creature,
                        CardType::Enchantment,
                        CardType::Planeswalker
                    ],
                    subtypes: alloc::vec![kind.name().into()],
                    ..Selector::default()
                },
            },
            effects: alloc::vec![ContinuousEffect::GrantAbilities(alloc::vec![index])],
            only_if: None,
        }
    }

    /// CR 702.94a. Only the alternative cost is granted in hand.
    /// That cost identifies its own linked reveal trigger.
    pub fn hand_miracle(kind: CardType, index: u16) -> Self {
        Self::Static {
            affected: Affected::InZones {
                zones: alloc::vec![AffectZone::Hand],
                cards: Selector {
                    controller: Who::You,
                    types: alloc::vec![kind],
                    ..Selector::default()
                },
            },
            effects: alloc::vec![ContinuousEffect::GrantAbilities(alloc::vec![index])],
            only_if: None,
        }
    }

    pub fn hand_miracle_grant(&self) -> Option<(CardType, u16)> {
        let Self::Static {
            affected: Affected::InZones { cards, .. },
            effects,
            ..
        } = self
        else {
            return None;
        };
        let [kind] = cards.types.as_slice() else {
            return None;
        };
        let [ContinuousEffect::GrantAbilities(ids)] = effects.as_slice() else {
            return None;
        };
        let [index] = ids.as_slice() else { return None };
        (*self == Self::hand_miracle(*kind, *index)).then_some((*kind, *index))
    }

    /// D-2155. A fixed miracle price for nonland cards or for
    /// instant and sorcery cards in the controller's hand.
    pub fn fixed_miracle_grant(&self) -> Option<(&Selector, u16)> {
        let Self::Static {
            affected: Affected::InZones { zones, cards },
            effects,
            only_if: None,
        } = self
        else {
            return None;
        };
        let [ContinuousEffect::GrantAbilities(ids)] = effects.as_slice() else {
            return None;
        };
        let [index] = ids.as_slice() else {
            return None;
        };
        (zones == &[AffectZone::Hand]
            && matches!(
                (cards.types.as_slice(), cards.not_types.as_slice()),
                ([], [CardType::Land]) | ([CardType::Instant, CardType::Sorcery], [])
            )
            && *cards
                == Selector {
                    controller: Who::You,
                    types: cards.types.clone(),
                    not_types: cards.not_types.clone(),
                    ..Selector::default()
                })
        .then_some((cards, *index))
    }

    pub fn hand_evoke_grant(&self) -> Option<(CreatureType, u16)> {
        let Self::Static {
            affected: Affected::InZones { cards, .. },
            effects,
            ..
        } = self
        else {
            return None;
        };
        let [ContinuousEffect::GrantAbilities(ids)] = effects.as_slice() else {
            return None;
        };
        let [index] = ids.as_slice() else { return None };
        let [name] = cards.subtypes.as_slice() else {
            return None;
        };
        let kind = CreatureType::named(name)?;
        (*self == Self::hand_evoke(kind, *index)).then_some((kind, *index))
    }

    /// D-1599. A single grant to permanent cards in your hand,
    /// with one or more type and optional color alternatives.
    pub fn hand_warp_grant(&self) -> Option<u16> {
        let Self::Static {
            affected: Affected::InZones { zones, cards },
            effects,
            only_if: None,
        } = self
        else {
            return None;
        };
        let [ContinuousEffect::GrantAbilities(indices)] = effects.as_slice() else {
            return None;
        };
        let [index] = indices.as_slice() else {
            return None;
        };
        (zones == &[AffectZone::Hand]
            && !cards.one_of.is_empty()
            && *cards
                == Selector {
                    controller: Who::You,
                    one_of: cards.one_of.clone(),
                    ..Selector::default()
                }
            && cards.one_of.iter().all(|s| {
                matches!(
                    s.types.as_slice(),
                    [CardType::Artifact
                        | CardType::Creature
                        | CardType::Enchantment
                        | CardType::Planeswalker
                        | CardType::Battle]
                ) && s.colors.len() <= 1
                    && *s
                        == Selector {
                            types: s.types.clone(),
                            colors: s.colors.clone(),
                            ..Selector::default()
                        }
            }))
        .then_some(*index)
    }

    /// CR 613.1f, 702.190. The spell gains an alternative cost,
    /// independently of the player's permission to use that cost.
    pub fn graveyard_creature_grant(index: u16) -> Self {
        Self::Static {
            affected: Affected::InZones {
                zones: alloc::vec![AffectZone::Graveyard],
                cards: Selector {
                    types: alloc::vec![CardType::Creature],
                    owner: Who::You,
                    ..Default::default()
                },
            },
            effects: alloc::vec![ContinuousEffect::GrantAbilities(alloc::vec![index])],
            only_if: Some(Condition::ClassLevel {
                level: 3,
                at_least: true,
            }),
        }
    }

    pub fn graveyard_sneak_permission() -> Self {
        Self::PlayerRule {
            who: Who::You,
            rule: PlayerRule::GraveyardSneak,
            only_if: Some(Condition::ClassLevel {
                level: 3,
                at_least: true,
            }),
        }
    }

    /// CR 613.1f, 702.49. An unconditional grant to the
    /// creature cards in this permanent's controller's hand.
    pub fn hand_creature_grant(&self) -> Option<u16> {
        let Self::Static {
            affected: Affected::InZones { zones, cards },
            effects,
            only_if: None,
        } = self
        else {
            return None;
        };
        let [ContinuousEffect::GrantAbilities(indices)] = effects.as_slice() else {
            return None;
        };
        let [index] = indices.as_slice() else {
            return None;
        };
        (zones.as_slice() == [AffectZone::Hand]
            && *cards
                == Selector {
                    controller: Who::You,
                    types: alloc::vec![CardType::Creature],
                    ..Default::default()
                })
        .then_some(*index)
    }

    /// CR 702.51, 702.126. A permanent grants a spell
    /// a payment method only while on the stack.
    pub fn tap_payment_grant(&self) -> Option<(&Selector, Keyword)> {
        let Self::Static {
            affected: Affected::InZones { zones, cards },
            effects,
            only_if: None,
        } = self
        else {
            return None;
        };
        if zones.as_slice() != [AffectZone::Stack] {
            return None;
        }
        let [ContinuousEffect::AddKeywords(ks)] = effects.as_slice() else {
            return None;
        };
        let [k @ (Keyword::Convoke | Keyword::Improvise)] = ks.as_slice() else {
            return None;
        };
        Some((cards, *k))
    }

    /// CR 611.3b. The grant uses the current source controller and
    /// payment of the original cast, even after spell control changes.
    pub fn artifact_mana_grant(&self) -> bool {
        matches!(self, Self::Static {
            affected: Affected::InZones { cards, zones },
            effects,
            only_if: None,
        } if zones.as_slice() == [AffectZone::Stack]
            && cards.cast.is_some_and(|t| t.artifact_mana)
            && *cards == Selector::artifact_paid_spells()
            && matches!(effects.as_slice(), [ContinuousEffect::AddKeywords(ks)] if ks.as_slice()==[Keyword::SplitSecond]))
    }

    /// CR 601.2i. A stack grant keyed to the first spell
    /// this caster paid for with mana from a Treasure.
    pub fn first_treasure_grant(&self) -> Option<u16> {
        match self.cascade_grant()? {
            (CascadeGrant::FirstTreasure, i) => Some(i),
            _ => None,
        }
    }

    /// CR 702.85. Each next-cast permission owns one cascade
    /// trigger. The attack ability grants it to its controller.
    /// The activation grants it to the target receiving mana.
    pub fn next_cascade_trigger(&self) -> Option<u16> {
        if let Self::Triggered {
            when: Trigger::Attacks(ObjFilter::This),
            intervening_if: Some(Condition::Control { at_least: 1, .. }),
            once_each_turn: false,
            body:
                Body::Effect(Mode {
                    targets,
                    groups,
                    effect: Effect::NextCascadeAndMayPlaneswalk { trigger },
                }),
        } = self
        {
            return (targets.is_empty() && groups.is_empty()).then_some(*trigger);
        }
        let Self::Activated {
            from: ActivationZone::Battlefield,
            body:
                Body::Effect(Mode {
                    targets,
                    groups,
                    effect: Effect::Seq(steps),
                }),
            ..
        } = self
        else {
            return None;
        };
        let [
            Effect::AddManaOf {
                who: PlayerRef::Target(0),
                ..
            },
            Effect::NextCascade { trigger },
        ] = steps.as_slice()
        else {
            return None;
        };
        (targets == &[TargetFilter::Player] && groups.is_empty()).then_some(*trigger)
    }

    fn stack_grant(&self) -> Option<(&Selector, u16)> {
        let (cards, [index]) = self.stack_grants()? else {
            return None;
        };
        Some((cards, *index))
    }

    fn stack_grants(&self) -> Option<(&Selector, &[u16])> {
        let Self::Static {
            affected: Affected::InZones { cards, zones },
            effects,
            only_if: None,
        } = self
        else {
            return None;
        };
        if zones.as_slice() != [AffectZone::Stack] {
            return None;
        }
        let [ContinuousEffect::GrantAbilities(v)] = effects.as_slice() else {
            return None;
        };
        Some((cards, v))
    }

    /// CR 601.2a–b. A battlefield source supplies a price only on
    /// the stack. Match its scope to the corresponding alternative.
    pub fn stack_price_grant(&self, def: &CardDef) -> Option<u16> {
        let (spells, index) = self.stack_grant()?;
        let Self::AlternativeCost(alt) = def.granted.get(usize::from(index))? else {
            return None;
        };
        let scope = match alt.kind {
            AltKind::Freerunning => return spells.spell_subtype_grant().map(|_| index),
            AltKind::WebSlinging => Selector::colored_legends_cast_by_you(),
            AltKind::GrantedBlitz {
                minimum: minimum @ 1..,
                ..
            } => Selector {
                mana_value_min: Some(minimum),
                ..Selector::spells_cast_by_you(alloc::vec![CardType::Creature])
            },
            AltKind::Emerge(CardType::Creature) => {
                Selector::spells_cast_by_you(alloc::vec![CardType::Creature])
            }
            _ => return None,
        };
        (*spells == scope).then_some(index)
    }

    /// CR 702.41a. One actual ability on a spell cast by this
    /// controller. Restrict both selectors to positive card types
    /// or subtypes so the announced face determines eligibility.
    pub fn affinity_grant<'a>(
        &'a self,
        def: &'a CardDef,
    ) -> Option<(&'a Selector, &'a Selector, u16)> {
        let (spells, index) = self.stack_grant()?;
        let Self::SelfCostReduction(Amount::Count(count)) = def.granted.get(index as usize)? else {
            return None;
        };
        let mut scope = Selector::spells_cast_by_you(spells.types.clone());
        scope.all_types.clone_from(&spells.all_types);
        if *spells != scope
            || (count.types.is_empty() && count.subtypes.is_empty())
            || *count
                != (Selector {
                    controller: Who::You,
                    types: count.types.clone(),
                    subtypes: count.subtypes.clone(),
                    ..Default::default()
                })
        {
            return None;
        }
        Some((spells, count, index))
    }

    pub fn cascade_grant(&self) -> Option<(CascadeGrant<'_>, u16)> {
        let (kind, [index]) = self.cascade_grants()? else {
            return None;
        };
        Some((kind, *index))
    }
    /// D-937. Each instance has a separate ability index. Keep
    /// unrelated grant shapes restricted to one ability.
    pub fn cascade_grants(&self) -> Option<(CascadeGrant<'_>, &[u16])> {
        let (cards, ids) = self.stack_grants()?;
        let kind = cards.cascade_filter()?;
        let valid = match kind {
            CascadeGrant::ColorlessFromHandAtLeast(_) => matches!(ids,[a,b] if a!=b),
            _ => ids.len() == 1,
        };
        valid.then_some((kind, ids))
    }

    /// D-2374. Grant casualty 1 to each instant and sorcery
    /// spell the controller casts. Every grant has its own trigger.
    pub fn casualty_grant(&self, def: &CardDef) -> Option<u16> {
        let (spells, index) = self.stack_grant()?;
        (*spells == Selector::spells_cast_by_you(alloc::vec![CardType::Instant, CardType::Sorcery])
            && def.granted.get(usize::from(index)) == Some(&casualty_trigger()))
        .then_some(index)
    }

    /// CR 702.56. A creature type qualifies each spell. Its own
    /// mana cost supplies the price for this particular instance.
    pub fn replicate_grant(&self) -> Option<(CreatureType, u16)> {
        let (spells, index) = self.stack_grant()?;
        Some((spells.spell_subtype_grant()?, index))
    }

    pub fn ripple_grant(&self) -> Option<u16> {
        let (cards, i) = self.stack_grant()?;
        (*cards == Selector::spells_cast_by_you(Vec::new())).then_some(i)
    }

    pub fn ripple_count(&self) -> Option<u32> {
        let Self::Triggered {
            when: Trigger::CastThis,
            intervening_if: None,
            once_each_turn: false,
            body:
                Body::Effect(Mode {
                    targets,
                    groups,
                    effect: Effect::May(inner),
                }),
        } = self
        else {
            return None;
        };
        let Effect::LibraryCast(LibraryCast::Ripple(n)) = **inner else {
            return None;
        };
        (n > 0 && targets.is_empty() && groups.is_empty()).then_some(n)
    }

    /// CR 702.88. Rebound is granted to instant or sorcery spells
    /// on the stack, either continuously or by a cast trigger.
    pub fn rebound_grant(&self, def: &CardDef) -> Option<u16> {
        let i = if let Some((cards, i)) = self.stack_grant() {
            if cards
                != &(Selector {
                    controller: Who::You,
                    types: alloc::vec![CardType::Instant, CardType::Sorcery],
                    ..Selector::default()
                })
            {
                return None;
            }
            i
        } else if let Self::Triggered {
            when:
                Trigger::Cast {
                    by: Who::You,
                    types,
                    spells,
                    nth: None,
                    copies: false,
                },
            intervening_if: None,
            once_each_turn: false,
            body:
                Body::Effect(Mode {
                    targets,
                    groups,
                    effect:
                        Effect::Apply {
                            what: ObjRef::Triggering,
                            effects,
                            until_end_of_turn: false,
                        },
                }),
        } = self
            && targets.is_empty()
            && groups.is_empty()
            && types.is_empty()
            && !spells.is_empty()
            && spells.iter().all(|s| {
                matches!(s.types.as_slice(), [CardType::Instant | CardType::Sorcery])
                    && s.cast.is_some_and(|c| {
                        c.from == Some(AffectZone::Hand) && !c.negated && !c.any_owner
                    })
            })
            && let [ContinuousEffect::GrantAbilities(indices)] = effects.as_slice()
            && let [index] = indices.as_slice()
        {
            *index
        } else {
            return None;
        };
        matches!(def.granted.get(usize::from(i)), Some(Self::Rebound { .. })).then_some(i)
    }

    /// CR 702.144a. The first cast in the selected history
    /// window gains its own separate instance of demonstrate.
    pub fn demonstrate_grant(&self) -> Option<(CastOrigin, u16)> {
        let (cards, index) = self.stack_grant()?;
        let origin = cards.cast?.first_from?;
        (*cards == Selector::first_cast_from(origin)).then_some((origin, index))
    }

    pub fn storm_grant(&self) -> Option<u16> {
        let (cards, i) = self.stack_grant()?;
        (*cards == Selector::spells_cast_by_you(alloc::vec![CardType::Instant, CardType::Sorcery]))
            .then_some(i)
    }

    /// CR 603.7b, 605.1b. A delayed ability with a duration
    /// has no attachment or permanent choice to refer to.
    pub fn supports_delayed_mana(&self) -> bool {
        matches!(self,Self::ManaTrigger{tapped:Affected::All(sel),adds,..}
            if sel.chosen.is_none() && !sel.other && !matches!(adds,ManaExtra::Chosen|ManaExtra::MatchingChosen|ManaExtra::SameTypeIfLinkedName))
    }

    /// CR 603.7c. One delayed death trigger supplies the
    /// departed permanent's owner as its event player.
    pub fn departed_owner_loses_game(&self) -> bool {
        matches!(self, Self::Triggered{
            when: Trigger::Dies(ObjFilter::Remembered),
            intervening_if:None,
            once_each_turn:false,
            body:Body::Effect(Mode{targets,groups,effect:Effect::LoseGame{
                who:PlayerRef::DepartedOwner,
                at_life:None,
            }}),
        } if targets.is_empty() && groups.is_empty())
    }

    /// CR 400.7e, 713.8c, 731.3c. All physical cards from
    /// the same death can be placed in the owner's library.
    pub fn puts_death_components_in_library(&self) -> bool {
        if self.departed_owner_shuffles() {
            return true;
        }
        let Self::Triggered {
            when: Trigger::Dies(_),
            body: Body::Effect(mode),
            ..
        } = self
        else {
            return false;
        };
        let first = match &mode.effect {
            Effect::Seq(parts) => parts.first(),
            e => Some(e),
        };
        mode.targets.is_empty()
            && mode.groups.is_empty()
            && matches!(
                first,
                Some(Effect::PutInto {
                    what: ObjRef::TriggeringCard,
                    to: CardDest::LibraryBottom,
                    shuffle: false,
                    ..
                })
            )
    }

    /// CR 701.24c. The library owner remains identifiable when a
    /// specific card is no longer in the graveyard at resolution.
    pub fn departed_owner_shuffles(&self) -> bool {
        let Self::Triggered {
            when:
                Trigger::Dies(ObjFilter::This | ObjFilter::ThisMatching(_))
                | Trigger::DiesWithCounters {
                    what: ObjFilter::This | ObjFilter::ThisMatching(_),
                    ..
                },
            body: Body::Effect(Mode { effect, .. }),
            ..
        } = self
        else {
            return false;
        };
        let shuffle = |effect: &Effect| {
            matches!(
                effect,
                Effect::PutInto {
                    what: ObjRef::TriggeringCard,
                    to: CardDest::LibraryTop,
                    shuffle: true,
                    ..
                }
            )
        };
        let effect = match effect {
            Effect::May(inner) => inner.as_ref(),
            e => e,
        };
        shuffle(effect) || matches!(effect,Effect::Seq(parts) if parts.iter().any(shuffle))
    }

    /// CR 108.3, 603.10a. The same pre-death counter count
    /// is applied to the owner and then to everyone else.
    pub fn departed_owner_draws(&self) -> bool {
        matches!(self, Self::Triggered {
            when: Trigger::DiesWithCounters{ what:ObjFilter::This, test },
            body:Body::Effect(Mode {targets, groups, effect:Effect::Seq(parts)}), ..
        } if targets.is_empty() && groups.is_empty()
            && matches!(parts.as_slice(),[
                Effect::Draw { who:PlayerRef::DepartedOwner,amount:Amount::DepartedCounters(Some(first)) },
                Effect::LoseLife { who:PlayerRef::ExceptDepartedOwner,amount:Amount::DepartedCounters(Some(second)) },
            ] if *first==test.kind && first==second))
    }

    /// D-1794. A single death supplies an owner for its own
    /// life loss, even if the card later leaves the graveyard.
    pub fn departed_owner_loses_life(&self) -> bool {
        let Self::Triggered {
            when: Trigger::Dies(ObjFilter::Matching(_)),
            intervening_if: None,
            body:
                Body::Effect(Mode {
                    targets,
                    groups,
                    effect,
                }),
            ..
        } = self
        else {
            return false;
        };
        let loses = |e: &Effect| {
            matches!(
                e,
                Effect::LoseLife {
                    who: PlayerRef::DepartedOwner,
                    amount: Amount::Fixed(1..)
                }
            )
        };
        targets.is_empty()
            && groups.is_empty()
            && (loses(effect)
                || matches!(effect,Effect::Seq(v) if matches!(v.as_slice(),[first, Effect::GainLife {who:PlayerRef::You,amount:Amount::Fixed(1..)}] if loses(first))))
    }

    /// D-1562. A permanent's owner creates the tokens, even
    /// when another player controlled it as it left.
    pub fn departed_owner_creates_tokens(&self) -> bool {
        matches!(self, Self::Triggered {
            when:Trigger::Leaves(ObjFilter::This),
            intervening_if:None,once_each_turn:false,
            body:Body::Effect(Mode{targets,groups,effect:Effect::CreateTappedToken{
                who:PlayerRef::DepartedOwner,count:Amount::DepartedCounters(Some(_)),..
            }}),
        } if targets.is_empty() && groups.is_empty())
    }

    /// D-876. This single entry trigger uses the event player
    /// for ownership, independent of control on the battlefield.
    pub fn entrant_owner_loses_life(&self) -> bool {
        matches!(self,Self::Triggered{
            when: Trigger::Enters(ObjFilter::Matching(_)) | Trigger::EntersNotByThisAbility(ObjFilter::Matching(_)),
            intervening_if:None,
            body:Body::Effect(Mode{targets,groups,effect:Effect::LoseLife{
                who:PlayerRef::EnteringOwner,
                amount:Amount::EnteringManaValue | Amount::Fixed(_),
            }}),
            ..
        } if targets.is_empty() && groups.is_empty())
    }

    /// CR 603.7, 608.2h. Only this delayed ability needs the original
    /// trigger's subject snapshot, independent of the trigger source.
    pub fn copies_delayed_departure(&self) -> bool {
        matches!(self, Self::Triggered {
            when: Trigger::BeginningOf { step: TriggerStep::EndStep, whose: Who::Any },
            intervening_if: None,
            once_each_turn: false,
            body: Body::Effect(Mode { targets, groups, effect: Effect::CopyPermanent {
                what: CopyWhat::DelayedDeparture { .. }, count: Amount::Fixed(1),
                tapped: false, attacking: false, except, gains,
            }}),
        } if targets.is_empty() && groups.is_empty() && except.is_empty() && gains.is_empty())
    }

    /// D-1667. The payment must identify exactly one permanent.
    pub fn copies_sacrificed_permanent(&self) -> bool {
        matches!(self, Self::Activated {
            from:ActivationZone::Battlefield,cost,
            body:Body::Effect(Mode { targets,groups,effect:Effect::CopyPermanent {
                what:CopyWhat::SacrificedPermanent,count:Amount::Fixed(1..),
                tapped:false,attacking:false,except,gains,
            }}),..
        } if targets.is_empty() && groups.is_empty() && except.is_empty() && gains.is_empty()
            && !cost.sacrifice_self && cost.paired_sacrifice.is_none()
            && cost.choice_x.is_none()
            && matches!(cost.sacrifice.as_ref(),Some(CostChoice{count:1,..})))
    }

    /// D-1351. Only a per-card discard trigger supplies this model.
    pub fn copies_discarded_creature(&self) -> bool {
        let Self::Triggered {
            when:
                Trigger::DiscardsMatching {
                    who: Who::You,
                    one_or_more: false,
                    first: false,
                    types,
                    not_types,
                    subtypes,
                    other: false,
                },
            body: Body::Effect(mode),
            ..
        } = self
        else {
            return false;
        };
        let effect = match &mode.effect {
            Effect::Pay {
                who: PlayerRef::You,
                paid,
                ..
            } => paid.as_ref(),
            effect => effect,
        };
        types == &[CardType::Creature]
            && not_types.is_empty()
            && subtypes.is_empty()
            && mode.targets.is_empty()
            && mode.groups.is_empty()
            && matches!(
                effect,
                Effect::CopyPermanent {
                    what: CopyWhat::DiscardedCreature,
                    count: Amount::Fixed(1),
                    attacking: false,
                    ..
                }
            )
    }

    /// CR 608.2h, 707.2. A step trigger has no event object.
    /// Follow its host as subject when copying at resolution.
    pub fn step_copies_host(&self) -> bool {
        let Self::Triggered {
            when: Trigger::BeginningOf { .. },
            body: Body::Effect(mode),
            ..
        } = self
        else {
            return false;
        };
        let first = match &mode.effect {
            Effect::Seq(parts) => parts.first(),
            effect => Some(effect),
        };
        matches!(
            first,
            Some(Effect::CopyPermanent {
                what: CopyWhat::Obj(ObjRef::Host),
                ..
            })
        )
    }

    /// CR 702.54. Fixed bloodthirst has a condition. Variable
    /// bloodthirst takes the total damage as its counter count.
    pub fn bloodthirst(&self) -> Option<Amount> {
        let Self::Replacement {
            replaces: Replaces::ThisEnters,
            with,
        } = self
        else {
            return None;
        };
        match with {
            ReplaceWith::EntersWithIf {
                kind: CounterKind::PlusOne,
                n: n @ 1..,
                test: EntryCondition::Check(test),
            } if matches!(
                test.as_ref(),
                Condition::Compare {
                    amount: Amount::DamageToOpponents,
                    cmp: Cmp::AtLeast,
                    n: 1
                }
            ) =>
            {
                Some(Amount::Fixed(*n))
            }
            ReplaceWith::EntersWithCounted {
                kind: CounterKind::PlusOne,
                amount: Amount::DamageToOpponents,
            } => Some(Amount::DamageToOpponents),
            _ => None,
        }
    }

    /// CR 303.4m, 608.2h. This entry trigger uses its subject
    /// exclusively for the host, including the host's LKI.
    pub fn host_deals_damage(&self) -> bool {
        matches!(self, Self::Triggered {
            when: Trigger::Enters(ObjFilter::This),
            intervening_if: None,
            body: Body::Effect(Mode {
                targets, groups, effect: Effect::DealDamage {
                    to: TargetRef::Target(0),
                    amount: Amount::TriggeringPower,
                    by: DamageBy::Triggering,
                }
            }),
            ..
        } if targets == &[TargetFilter::AnyExceptHost] && groups.is_empty())
    }

    /// CR 601.2i. One cast-time measure supplies the spell's
    /// first binding. Arithmetic is still applied on resolution.
    pub fn cast_measure(&self) -> Option<&Amount> {
        let Self::Spell(Body::Effect(Mode {
            effect: Effect::Seq(parts),
            ..
        })) = self
        else {
            return None;
        };
        let Effect::SetX(expr) = parts.first()? else {
            return None;
        };
        let mut value = expr;
        while let Amount::Calc(base, _) | Amount::IfAtLeast { test: base, .. } = value {
            value = base;
        }
        if let Amount::AtCast(base) = value
            && matches!(**base, Amount::Count(_) | Amount::Greatest { .. })
        {
            Some(base)
        } else {
            None
        }
    }

    /// D-2805. CR 603.3a,d. Keep the entering permanent's controller
    /// as the original chooser even after the exchange changes control.
    pub fn entrant_chooses_exchange(&self) -> bool {
        matches!(self,Self::Triggered{
            when:Trigger::Enters(_),
            body:Body::Effect(Mode{targets,groups,effect:Effect::ExchangeControl{first:ObjRef::Triggering,second:ObjRef::Target(0)}}),
            ..
        } if groups.is_empty() && targets==&[TargetFilter::EntrantsSharedTypeExchange])
    }

    /// D-388. The controller as the permanent entered decides
    /// whether to tap that specific object on resolution.
    pub fn asks_entrant_to_tap(&self) -> bool {
        matches!(self, Self::Triggered {
            when: Trigger::Enters(ObjFilter::Matching(s)),
            body: Body::Effect(Mode { effect: Effect::UnlessTapEntrant(_), targets, .. }),
            ..
        } if targets.is_empty() && s.controller == Who::Opponent && s.tapped == Some(false))
    }

    /// D-1488. This non-targeted declaration trigger needs the
    /// identities of its qualifying attackers through resolution.
    pub fn measures_declared_attackers(&self) -> bool {
        let Self::Triggered {
            when: Trigger::PlayerAttacks { .. },
            body:
                Body::Effect(Mode {
                    targets,
                    groups,
                    effect,
                }),
            ..
        } = self
        else {
            return false;
        };
        targets.is_empty()
            && groups.is_empty()
            && match effect {
                Effect::UntapChosen {
                    count: Amount::DeclaredGroupPower { .. },
                    ..
                }
                | Effect::Discover(Amount::DeclaredGroupPower { .. }) => true,
                Effect::Seq(parts) => match parts.first() {
                    Some(Effect::SetX(Amount::DeclaredGroupPower { .. })) => parts.len() > 1,
                    Some(Effect::Note(what)) => matches!(
                        &**what,
                        Effect::ExileTop {
                            count: Amount::DeclaredGroupPower { .. },
                            ..
                        }
                    ),
                    _ => false,
                },
                _ => false,
            }
    }

    /// D-1087. The sole instruction applies to the creatures in the
    /// triggering declaration, not the attackers at resolution.
    pub fn declared_attackers_bonus(&self) -> Option<&[ContinuousEffect]> {
        match self {
            Self::Triggered {
                when,
                body:
                    Body::Effect(Mode {
                        targets,
                        groups,
                        effect:
                            Effect::Apply {
                                what: ObjRef::Noted,
                                effects,
                                until_end_of_turn: true,
                            },
                    }),
                ..
            } if when.identifies_declared_group()
                && targets.is_empty()
                && groups.is_empty()
                && !effects.is_empty()
                && effects.iter().all(|e| {
                    matches!(
                        e,
                        ContinuousEffect::ModifyPT(..) | ContinuousEffect::AddKeywords(_)
                    )
                }) =>
            {
                Some(effects)
            }
            _ => None,
        }
    }

    /// D-2492. Both the sacrificed permanent and the card that
    /// arrived from a hidden zone identify a new public object.
    pub fn delays_sacrifice_or_arrival(&self) -> bool {
        let Self::Triggered {
            when: Trigger::Any(events),
            body:
                Body::Effect(Mode {
                    targets,
                    groups,
                    effect:
                        Effect::DelayedTrigger {
                            objects: Some(ObjRef::TriggeringCard),
                            one: true,
                            player: None,
                            amount: None,
                            window: DelayWindow::Next,
                            every_time: false,
                            ..
                        },
                }),
            intervening_if: None,
            once_each_turn: false,
        } = self
        else {
            return false;
        };
        let [
            Trigger::Sacrifices {
                who: Who::You,
                what: ObjFilter::Matching(old),
            },
            Trigger::ChangesZone {
                from,
                to,
                what: ObjFilter::Matching(new),
                one_or_more: false,
            },
        ] = events.as_slice()
        else {
            return false;
        };
        targets.is_empty()
            && groups.is_empty()
            && from == &[AffectZone::Hand, AffectZone::Library]
            && to == &[AffectZone::Graveyard]
            && old.subtypes == new.subtypes
            && new.owner == Who::You
    }

    /// D-2117. Optional or mandatory return of this single
    /// graveyard arrival to its owner's hand.
    pub fn returns_graveyard_card(&self) -> bool {
        let Self::Triggered {
            when,
            body:
                Body::Effect(Mode {
                    targets,
                    groups,
                    effect,
                }),
            ..
        } = self
        else {
            return false;
        };
        if !when.graveyard_card_from_anywhere() || !targets.is_empty() || !groups.is_empty() {
            return false;
        }
        let action = match effect {
            Effect::May(inner) => inner.as_ref(),
            e => e,
        };
        matches!(
            action,
            Effect::ReturnToHand {
                what: ObjRef::TriggeringCard
            }
        )
    }

    /// CR 603.6c, 608.2h. The copy model is the creature card as
    /// it exists in the graveyard, even for a battlefield departure.
    pub fn copies_graveyard_card(&self) -> bool {
        matches!(self, Self::Triggered {
            when, body:Body::Effect(Mode{targets,groups,effect:Effect::May(action)}), ..
        } if when.graveyard_card_from_anywhere()
            && matches!(when, Trigger::ChangesZone{what:ObjFilter::Matching(s),..}
                if s.types == [CardType::Creature] && s.one_of.is_empty())
            && targets.is_empty() && groups.is_empty()
            && matches!(action.as_ref(),Effect::BecomeCopy{
                recipient: None, what:ObjRef::TriggeringCard, keep_ability:true, until_end_of_turn:false, ..
            }))
    }

    /// D-2500. A single departure can supply multiple physical cards
    /// to one hand return (CR 713.8c, 731.3c).
    pub fn returns_departure_to_hand(&self) -> bool {
        let Self::Triggered {
            when,
            body: Body::Effect(m),
            ..
        } = self
        else {
            return false;
        };
        let first = match &m.effect {
            Effect::Seq(steps) => steps.first(),
            e => Some(e),
        };
        when.died_or_exiled()
            && m.targets.is_empty()
            && m.groups.is_empty()
            && matches!(
                first,
                Some(Effect::ReturnToHand {
                    what: ObjRef::TriggeringCard
                })
            )
    }

    /// CR 707.9a. A copy can turn itself face down each upkeep.
    /// Whether it can turn face up again depends on its own face.
    pub fn upkeep_turn_down() -> Self {
        Self::Triggered {
            when: Trigger::BeginningOf {
                step: TriggerStep::Upkeep,
                whose: Who::You,
            },
            intervening_if: None,
            once_each_turn: false,
            body: Body::Effect(Mode {
                targets: Vec::new(),
                groups: Vec::new(),
                effect: Effect::May(alloc::boxed::Box::new(Effect::TurnFaceDown {
                    what: ObjRef::This,
                    how: FaceDown::Turned,
                })),
            }),
        }
    }

    /// CR 607.1d, 707.9a. The token has this ability even when
    /// copied again, but the later copy has no linked exile.
    pub fn token_exile_return() -> Self {
        Self::Triggered {
            when: Trigger::Leaves(ObjFilter::This),
            intervening_if: None,
            once_each_turn: false,
            body: Body::Effect(Mode {
                targets: Vec::new(),
                groups: Vec::new(),
                effect: Effect::PutInto {
                    what: ObjRef::Noted,
                    to: CardDest::Graveyard,
                    shuffle: false,
                    controller: None,
                    counters: Vec::new(),
                    transformed: false,
                    below: 0,
                    entering: Vec::new(),
                },
            }),
        }
    }

    /// D-2242. Exile the graveyard objects, then use the single
    /// permanent's last battlefield values as the copy model.
    pub fn linked_death_copy(kind: CreatureType, slot: u16) -> Self {
        Self::Triggered {
            when: Trigger::Dies(ObjFilter::Matching(Selector {
                types: alloc::vec![CardType::Creature],
                other: true,
                token: Some(false),
                controller: Who::You,
                ..Selector::default()
            })),
            intervening_if: None,
            once_each_turn: false,
            body: Body::Effect(Mode {
                targets: Vec::new(),
                groups: Vec::new(),
                effect: Effect::Seq(alloc::vec![
                    Effect::Note(Box::new(Effect::Exile {
                        what: ObjRef::EventGraveyardCard,
                    })),
                    Effect::CopyPermanent {
                        what: CopyWhat::DeadForLinkedReturn,
                        count: Amount::Fixed(1),
                        except: alloc::vec![
                            CopyExcept::AddTypes {
                                card_types: Vec::new(),
                                subtypes: alloc::vec![String::from(kind.name())],
                            },
                            CopyExcept::HasAbilities(alloc::vec![slot]),
                        ],
                        gains: Vec::new(),
                        tapped: false,
                        attacking: false,
                    }
                ]),
            }),
        }
    }

    /// D-2242. Identify the added type and granted trigger slot.
    /// Card validation also checks the complete enclosing sequence.
    pub fn death_copy_link(&self) -> Option<(CreatureType, u16)> {
        let Self::Triggered {
            when: Trigger::Dies(_),
            body:
                Body::Effect(Mode {
                    effect: Effect::Seq(seq),
                    ..
                }),
            ..
        } = self
        else {
            return None;
        };
        let [
            _,
            Effect::CopyPermanent {
                what: CopyWhat::DeadForLinkedReturn,
                except,
                ..
            },
        ] = seq.as_slice()
        else {
            return None;
        };
        let [
            CopyExcept::AddTypes { subtypes, .. },
            CopyExcept::HasAbilities(indices),
        ] = except.as_slice()
        else {
            return None;
        };
        let ([kind], [slot]) = (subtypes.as_slice(), indices.as_slice()) else {
            return None;
        };
        Some((CreatureType::named(kind)?, *slot))
    }

    /// CR 608.2c. The token follows even when the exile is impossible.
    pub fn exiles_before_creating_token(&self) -> bool {
        let Self::Triggered {
            when: Trigger::Dies(filter),
            body: Body::Effect(mode),
            intervening_if: None,
            once_each_turn: false,
        } = self
        else {
            return false;
        };
        filter.enchanted_player_controls()
            && matches!(filter, ObjFilter::Matching(s)
                if s.types == [CardType::Creature] && s.token == Some(false))
            && mode.targets.is_empty()
            && mode.groups.is_empty()
            && matches!(mode.effect,Effect::Seq(ref steps) if matches!(steps.as_slice(), [
                Effect::Exile { what: ObjRef::EventGraveyardCard },
                Effect::CreateToken { who: PlayerRef::You, count: Amount::Fixed(1), .. },
            ]))
    }

    /// CR 713.8c, 731.3c. All cards resulting from one death
    /// belong to the same exile instruction, with or without a link.
    pub fn tracks_cards_for_death_exile(&self) -> bool {
        self.exiles_death_components()
            || self.death_copy_link().is_some()
            || self.exiles_before_creating_token()
    }

    /// D-1847, D-2244. A single death can supply multiple physical
    /// cards to the same linked exile group (CR 713.8c, 731.3c).
    pub fn exiles_death_components(&self) -> bool {
        let Self::Triggered {
            when: Trigger::Dies(ObjFilter::Matching(sel)),
            body: Body::Effect(mode),
            intervening_if: None,
            once_each_turn: false,
        } = self
        else {
            return false;
        };
        let link = match &mode.effect {
            Effect::May(choice)
                if sel.owner == Who::You && matches!(sel.toughness_min, Some(1..)) =>
            {
                choice.as_ref()
            }
            effect @ Effect::Imprint(_) if sel.token == Some(false) => effect,
            _ => return false,
        };
        mode.targets.is_empty()
            && mode.groups.is_empty()
            && sel.types == [CardType::Creature]
            && matches!(link, Effect::Imprint(inner)
                if matches!(inner.as_ref(), Effect::Exile { what: ObjRef::EventGraveyardCard }))
    }

    /// D-2275. A single dying creature supplies both the toughness
    /// limit and the exclusion of the cards it became.
    pub fn targets_lesser_graveyard_creature(&self) -> bool {
        matches!(self, Self::Triggered {
            when: Trigger::Dies(_),
            intervening_if: None,
            once_each_turn: false,
            body: Body::Effect(Mode {
                targets, groups, effect: Effect::ReturnToHand { what: ObjRef::Target(0) }
            }),
        } if targets == &[TargetFilter::OtherGraveyardCreatureWithLesserToughness]
            && matches!(groups.as_slice(), [TargetGroup {
                first: 0, count: 1, min: 0, one_graveyard: false, division: None,
                variable: None, pair: None
            }]))
    }

    /// D-2498. The same death supplies the power and the exclusion.
    pub fn targets_by_dying_power(&self) -> bool {
        matches!(self, Self::Triggered {
            when: Trigger::Dies(ObjFilter::This),
            intervening_if: None,
            once_each_turn: false,
            body: Body::Effect(Mode {
                targets, groups, effect: Effect::ReturnToBattlefield { what: ObjRef::Target(0) }
            }),
        } if matches!(targets.as_slice(), [TargetFilter::OtherGraveyardCreatureAtMostDyingPower { .. }])
            && groups.is_empty())
    }

    /// D-1739. One death can supply multiple physical cards to a
    /// direct return. Keep any additional cards on the same trigger.
    pub fn returns_death_components(&self) -> bool {
        self.once_death_return()
            || matches!(
                self,
                Self::Triggered {
                    when: Trigger::RememberedToYourGraveyard,
                    ..
                }
            )
            || matches!(self,Self::Triggered {
            when: Trigger::Dies(filter),
            body: Body::Effect(Mode {
                targets, groups, effect: Effect::PutInto {
                    what:ObjRef::TriggeringCard,
                    to:CardDest::Battlefield{..},
                    controller:Some(PlayerRef::You),
                    transformed:false,
                    ..
                }
            }),
            ..
        } if filter.requires_host() && targets.is_empty() && groups.is_empty())
    }

    /// CR 603.7c, 713.8c, 731.3c. Watch the particular object,
    /// even if its type changes. The return sees every component.
    pub fn return_from_your_graveyard() -> Self {
        Self::Triggered {
            when: Trigger::RememberedToYourGraveyard,
            intervening_if: None,
            once_each_turn: false,
            body: Body::Effect(Mode {
                targets: Vec::new(),
                groups: Vec::new(),
                effect: Effect::ReturnToBattlefield {
                    what: ObjRef::TriggeringCard,
                },
            }),
        }
    }

    /// D-1449. One optional return of the cards a dying permanent
    /// became. This trigger's remembered objects hold any additional
    /// component cards when it was merged or melded.
    pub fn once_death_return(&self) -> bool {
        let Self::Triggered {
            when: Trigger::UntilActionTaken(event),
            body: Body::Effect(m),
            ..
        } = self
        else {
            return false;
        };
        matches!(event.as_ref(), Trigger::Dies(ObjFilter::Matching(_)))
            && m.groups.is_empty()
            && m.targets.is_empty()
            && matches!(&m.effect,Effect::May(e) if matches!(e.as_ref(),Effect::PutInto{
                what:ObjRef::TriggeringCard,
                to:CardDest::Battlefield{..},
                controller:Some(PlayerRef::You),
                transformed:false,
                ..
            }))
    }

    /// D-2123. The only decision in this trigger is the optional
    /// payment itself. A zero payment is still a choice.
    pub fn once_life_token(&self) -> bool {
        matches!(self,Self::Triggered{when:Trigger::UntilActionTaken(event),body:Body::Effect(m),..}
            if matches!(event.as_ref(), Trigger::Cast{copies:false,..})
                && m.targets.is_empty() && m.groups.is_empty()
                && m.effect.life_token().is_some())
    }

    /// D-346. A limit on choosing the instruction as it resolves.
    pub fn action_once_each_turn(&self) -> bool {
        matches!(
            self,
            Self::Triggered {
                when: Trigger::UntilActionTaken(_),
                ..
            }
        )
    }
    /// CR 106.3, 602.2b. Which type the activation payment needs
    /// to preserve through resolution, including a sacrificed source.
    pub fn activation_dice_source(&self) -> Option<PaidSource> {
        let Self::Activated {
            body: Body::Effect(mode),
            ..
        } = self
        else {
            return None;
        };
        let Effect::RollDice(roll) = &mode.effect else {
            return None;
        };
        roll.activation_dice().map(|(source, _)| source)
    }

    /// D-1417. Only the public rules catalog determines whether
    /// payment needs to distinguish units from snow sources.
    pub fn snow_mana_amounts(&self) -> usize {
        fn count(effect: &Effect) -> usize {
            match effect {
                Effect::Seq(steps) => steps.iter().map(count).sum(),
                Effect::PersistentMana(m) => count(&m.add),
                Effect::ChooseCards { .. } => effect.snow_return_bounds(),
                Effect::GainLife {
                    amount: Amount::CastSnowMana,
                    ..
                }
                | Effect::Scry {
                    amount: Amount::CastSnowMana,
                    ..
                }
                | Effect::AddMana {
                    amount: Amount::CastSnowMana,
                    ..
                } => 1,
                _ => 0,
            }
        }
        match self {
            Self::Spell(Body::Effect(mode)) => count(&mode.effect),
            Self::Spell(Body::Modal { modes, .. }) => modes.iter().map(|m| count(&m.effect)).sum(),
            _ => 0,
        }
    }

    /// CR 702.189a. Only the bearer's own attack trigger supplies
    /// firebending. Other sources can also grant combat mana.
    pub fn is_firebending(&self) -> bool {
        matches!(self, Self::Triggered {
            when: Trigger::Attacks(ObjFilter::This),
            body: Body::Effect(Mode { effect: Effect::PersistentMana(m), .. }),
            ..
        } if m.until_combat_end && matches!(m.add,Effect::AddMana {
            who: PlayerRef::You, mana: ManaType::Red, ..
        }))
    }

    /// The resolving ability's ID identifies the units
    /// in the pool. Only one instruction can produce them.
    pub fn persistent_mana(&self) -> Option<&PersistentMana> {
        match self {
            // D-998. An optional final self-exile instruction
            // produces no mana of its own.
            Self::Spell(Body::Effect(mode)) => match &mode.effect {
                Effect::PersistentMana(m) => Some(m),
                Effect::Seq(parts) => match parts.as_slice() {
                    [
                        Effect::PersistentMana(m),
                        Effect::ThisSpellToExileWithTime(_),
                    ] => Some(m),
                    [
                        Effect::DamageEach { .. } | Effect::SetX(_),
                        Effect::PersistentMana(m),
                    ] if m.empties_normally => Some(m),
                    [Effect::DealDamage { .. }, Effect::PersistentMana(m)]
                        if matches!(
                            &m.add,
                            Effect::AddMana {
                                who: PlayerRef::You,
                                amount: Amount::CastSnowMana,
                                ..
                            }
                        ) =>
                    {
                        Some(m)
                    }
                    _ => None,
                },
                _ => None,
            },
            Self::Activated {
                timing: Timing::Loyalty,
                body: Body::Effect(mode),
                ..
            } => match &mode.effect {
                Effect::PersistentMana(m) if m.empties_normally => Some(m),
                // D-2352. Gaining life cannot add other mana to which
                // this single spending restriction would also apply.
                Effect::Seq(parts) if mode.targets.is_empty() && mode.groups.is_empty() => {
                    match parts.as_slice() {
                        [
                            Effect::GainLife {
                                who: PlayerRef::You,
                                amount: Amount::Fixed(1..),
                            },
                            Effect::PersistentMana(m),
                        ] if m.empties_normally => Some(m),
                        _ => None,
                    }
                }
                _ => None,
            },
            // D-778. Only the last instruction adds mana, and
            // it uses the same discard count as the draw.
            Self::Triggered {
                body:
                    Body::Effect(Mode {
                        effect: Effect::May(inner),
                        ..
                    }),
                ..
            } => {
                let (first, rest) = match inner.as_ref() {
                    Effect::Seq(v) => v.split_first()?,
                    Effect::IfDone { first, then } => {
                        let (Effect::Seq(start), Effect::Seq(end)) =
                            (first.as_ref(), then.as_ref())
                        else {
                            return None;
                        };
                        let [one] = start.as_slice() else { return None };
                        (one, end.as_slice())
                    }
                    _ => return None,
                };
                let Effect::Note(cards) = first else {
                    return None;
                };
                match rest {
                    [
                        Effect::Draw {
                            who: PlayerRef::You,
                            amount: Amount::Noted(draw),
                        },
                        Effect::PersistentMana(m),
                    ] if matches!(cards.as_ref(), Effect::DiscardUpTo { limit: None })
                        && draw.is_empty()
                        && matches!(&m.add,Effect::AddMana{who:PlayerRef::You,amount:Amount::Noted(n),..} if n.is_empty()) =>
                    {
                        Some(m)
                    }
                    _ => None,
                }
            }

            Self::Triggered {
                body:
                    Body::Effect(Mode {
                        effect: Effect::PersistentMana(m),
                        ..
                    }),
                ..
            } => Some(m),
            Self::Triggered {
                body:
                    Body::Effect(Mode {
                        effect: Effect::Seq(effects),
                        ..
                    }),
                ..
            } => match effects.as_slice() {
                [Effect::SetX(_), Effect::PersistentMana(m)] => Some(m),
                _ => None,
            },
            _ => None,
        }
    }

    /// CR 607.2a. Identify the printed cast trigger supplying a
    /// replacement on the spell, so only that trigger's source can
    /// later access the card moved by the replacement.
    pub fn spell_resolution_rule(&self) -> Option<u16> {
        if let Self::Triggered {
            when: Trigger::Cast { copies: false, .. },
            intervening_if: None,
            once_each_turn: false,
            body:
                Body::Effect(Mode {
                    targets,
                    groups,
                    effect:
                        Effect::Lasting {
                            abilities,
                            about: Some(ObjRef::Triggering),
                            until_end_of_turn: false,
                            while_source: false,
                            until_your_next_turn: false,
                            until_your_turn_begins: false,
                            until_your_next_end_step: false,
                        },
                }),
        } = self
            && targets.is_empty()
            && groups.is_empty()
            && let [rule] = abilities.as_slice()
        {
            return Some(*rule);
        }
        None
    }

    /// D-1236, D-1848. An external entry replacement for the exact
    /// spell cast with this permission.
    pub fn zone_entry_replacement(&self) -> Option<u16> {
        match self {
            Self::PlayerRule {
                rule:
                    PlayerRule::ZoneSpell(
                        ZoneSpell::GraveyardCreatureFinality { replacement, .. }
                        | ZoneSpell::GraveyardCreatureForage { replacement }
                        | ZoneSpell::LinkedCreatureFinality { replacement, .. },
                    ),
                ..
            } => Some(*replacement),
            _ => None,
        }
    }

    /// D-883. One source's paired spell and land permission.
    pub fn permanent_allowance(&self) -> Option<(u32, u16)> {
        if let Self::PlayerRule {
            rule:
                PlayerRule::ZoneSpell(ZoneSpell::GraveyardPermanent {
                    max_mana_value,
                    grant,
                }),
            ..
        } = self
        {
            Some((*max_mana_value, *grant))
        } else {
            None
        }
    }

    /// D-2228. A resolved permission to play one's own exiled cards.
    /// The number is a generic cost increase only for opposing casters.
    pub fn owner_exile_increase(&self) -> Option<u32> {
        match self {
            Self::PlayerRule {
                who: Who::Any,
                only_if: None,
                rule: PlayerRule::ZoneSpell(ZoneSpell::OwnedExile { opponent_more }),
            } => Some(*opponent_more),
            _ => None,
        }
    }

    pub fn shared_exile(&self) -> bool {
        matches!(
            self,
            Self::PlayerRule {
                who: Who::Any,
                only_if: None,
                rule: PlayerRule::ZoneSpell(ZoneSpell::SharedExile),
            }
        )
    }

    /// CR 305.9, 601.3e. Any spell from the exiled cards, excluding
    /// land plays. Test the proposed face at casting.
    pub fn cast_exiled_spells() -> Self {
        Self::PlayerRule {
            who: Who::You,
            only_if: None,
            rule: PlayerRule::PlayThose {
                zone: PlayZone::Exile,
                or_exile: false,
                any_type: false,
                any_color: false,
                colorless_as_color: false,
                cards: alloc::vec![Selector {
                    not_types: alloc::vec![CardType::Land],
                    ..Default::default()
                }],
            },
        }
    }

    /// CR 508.3d, 611.2d. The same X fixes a turn-wide cost
    /// reduction and a separate group of playable exiled cards.
    pub fn exile_for_attacked_players(reduction: u16, permission: u16) -> Self {
        let grant = |ability, about| Effect::Lasting {
            abilities: alloc::vec![ability],
            about,
            until_end_of_turn: true,
            while_source: false,
            until_your_next_turn: false,
            until_your_turn_begins: false,
            until_your_next_end_step: false,
        };
        Self::Triggered {
            when: Trigger::PlayerAttacks {
                by: Who::You,
                with: None,
                at_least: 1,
            },
            intervening_if: None,
            once_each_turn: false,
            body: Body::Effect(Mode {
                targets: Vec::new(),
                groups: Vec::new(),
                effect: Effect::Seq(alloc::vec![
                    Effect::SetX(Amount::PlayersBeingAttacked(AttackCount::Players)),
                    grant(reduction, None),
                    Effect::Note(Box::new(Effect::ExileTop {
                        who: PlayerRef::You,
                        count: Amount::X
                    })),
                    grant(permission, Some(ObjRef::Noted)),
                ]),
            }),
        }
    }

    /// CR 702.41a. The reduction belongs to the spell and counts
    /// the caster's artifacts at cost calculation.
    pub fn artifact_affinity() -> Self {
        Self::SelfCostReduction(Amount::Count(Selector {
            types: alloc::vec![CardType::Artifact],
            controller: Who::You,
            ..Selector::default()
        }))
    }

    pub fn exile_affinity_grant(&self) -> Option<u16> {
        match self {
            Self::PlayerRule {
                who: Who::You,
                only_if: None,
                rule: PlayerRule::ZoneSpell(ZoneSpell::ExiledArtifactWithAffinity { affinity }),
            } => Some(*affinity),
            _ => None,
        }
    }

    /// CR 400.7h. Both the mana exception and the replacement
    /// for this route last only for the turn.
    pub fn cast_exiled_this_turn(&self) -> bool {
        matches!(
            self,
            Self::PlayerRule {
                rule: PlayerRule::ZoneSpell(ZoneSpell::ExiledThisTurn { .. }),
                ..
            }
        )
    }

    /// D-469, D-867, D-975. Bind the replacement only to spells
    /// cast using the specified permission.
    pub fn recast_exile(&self) -> Option<u16> {
        if let Self::Triggered {
            body: Body::Effect(mode),
            ..
        } = self
            && let Some(index) = mode.paid_graveyard_cast()
        {
            return Some(index);
        }
        if let Self::Triggered {
            when: Trigger::Reflexive,
            body: Body::Effect(mode),
            intervening_if: None,
            once_each_turn: false,
        } = self
            && mode.targets == [TargetFilter::paid_graveyard_spell()]
            && mode.groups.is_empty()
            && let Effect::PlayNow {
                from: PlaySource::GraveyardTargets { exile },
                cast_only: true,
                free: true,
                optional: true,
                count: Some(1),
                ..
            } = &mode.effect
        {
            return Some(*exile);
        }

        if let Self::Spell(Body::Effect(mode)) = self
            && let Effect::PlayNow {
                from: PlaySource::GraveyardPair { exile },
                ..
            } = mode.effect
            && *mode == Mode::graveyard_pair(exile)
        {
            return Some(exile);
        }
        if let Self::Spell(Body::Effect(Mode {
            targets,
            groups,
            effect: Effect::Seq(parts),
        })) = self
            && targets.as_slice() == [TargetFilter::Opponent]
            && groups.is_empty()
            && let [
                Effect::Mill {
                    who: PlayerRef::Target(0),
                    amount: Amount::Fixed(1..),
                },
                Effect::PlayNow {
                    from: PlaySource::TargetGraveyardSpell { exile },
                    cast_only: true,
                    free: true,
                    optional: true,
                    count: Some(1),
                    ..
                },
            ] = parts.as_slice()
        {
            return Some(*exile);
        }
        // D-2008, D-2198, D-2706. One free cast with a linked
        // replacement. The plain filter is exact about both the
        // card types and the graveyard the ability may target.
        let graveyard_spell = |targets: &[TargetFilter], owner: Who| {
            matches!(targets, [TargetFilter::CardInGraveyard { cards, whose }]
            if *whose == owner && *cards == Selector {
                types: alloc::vec![CardType::Instant, CardType::Sorcery],
                ..Selector::default()
            })
        };
        if let Self::Triggered {
            when,
            body:
                Body::Effect(Mode {
                    effect:
                        Effect::PlayNow {
                            from: PlaySource::GraveyardTargets { exile },
                            cast_only: true,
                            free: true,
                            optional: true,
                            count: Some(1),
                            spells,
                        },
                    targets,
                    groups,
                }),
            ..
        } = self
            && groups.is_empty()
            && spells.is_empty()
            && match when {
                Trigger::Damage {
                    to: DamageTo::Player(_),
                    combat: Some(true),
                    per: DamagePer::Each,
                    ..
                } => {
                    matches!(targets.as_slice(),[TargetFilter::EventPlayersGraveyard{cards,defender:false}]
                        if *cards==Selector{types:alloc::vec![CardType::Instant,CardType::Sorcery],..Selector::default()})
                }
                Trigger::Attacks(ObjFilter::This) => {
                    graveyard_spell(targets, Who::You)
                        || targets == &[TargetFilter::attack_graveyard_spell()]
                }
                _ => false,
            }
        {
            return Some(*exile);
        }
        if let Self::Activated {
            timing: Timing::Loyalty,
            from: ActivationZone::Battlefield,
            body: Body::Effect(mode),
            ..
        } = self
        {
            return mode.paid_loyalty_recast();
        }
        // CR 608.2g. An independent spell permission, including
        // a copy cast via cipher, can grant one immediate free cast.
        if let Self::Spell(Body::Effect(Mode {
            targets,
            groups,
            effect:
                Effect::PlayNow {
                    from: PlaySource::GraveyardTargets { exile },
                    cast_only: true,
                    free: true,
                    optional: true,
                    count: Some(1),
                    spells,
                },
        })) = self
            && groups.is_empty()
            && spells.is_empty()
            && graveyard_spell(targets, Who::Opponent)
        {
            return Some(*exile);
        }
        if let Self::Triggered {
            body:
                Body::Effect(Mode {
                    effect: Effect::Seq(parts),
                    ..
                }),
            ..
        } = self
            && let [
                Effect::Surveil {
                    who: PlayerRef::You,
                    ..
                }
                | Effect::Mill {
                    who: PlayerRef::You,
                    ..
                },
                Effect::PlayNow {
                    from: PlaySource::GraveyardSpell { exile },
                    cast_only: true,
                    free: true,
                    optional: true,
                    count: Some(1),
                    ..
                },
            ] = parts.as_slice()
        {
            return Some(*exile);
        }
        if let Self::Spell(Body::Effect(Mode {
            effect: Effect::Seq(parts),
            ..
        })) = self
            && let [
                Effect::PlayNow {
                    from: PlaySource::HandOrGraveyardSpells { exile, .. },
                    ..
                },
                Effect::ThisSpellTo {
                    to: CardDest::Exile,
                    shuffle: false,
                },
            ] = parts.as_slice()
        {
            return Some(*exile);
        }
        if let Self::PlayerRule {
            rule:
                PlayerRule::ZoneSpell(
                    ZoneSpell::GraveyardInstantOrSorcery { exile }
                    | ZoneSpell::AnyGraveyardSpellsThisTurn { exile }
                    | ZoneSpell::GraveyardTargetThisTurn { exile }
                    | ZoneSpell::ExiledThisTurn { exile },
                ),
            ..
        } = self
        {
            return Some(*exile);
        }
        if let Self::Triggered {
            when:
                Trigger::Cast {
                    by: Who::You,
                    copies: false,
                    ..
                },
            body: Body::Effect(mode),
            ..
        } = self
            && let Effect::PlayNow {
                from: PlaySource::GraveyardTargets { exile },
                cast_only: true,
                free: false,
                optional: true,
                count: Some(1),
                ..
            } = &mode.effect
            && TargetGroup::optional_graveyard_spell(&mode.targets, &mode.groups)
        {
            return Some(*exile);
        }
        if let Self::Triggered {
            when,
            body:
                Body::Effect(Mode {
                    effect:
                        Effect::PlayNow {
                            from: PlaySource::GraveyardTargets { exile },
                            cast_only: true,
                            free,
                            optional: true,
                            count,
                            ..
                        },
                    groups,
                    ..
                }),
            ..
        } = self
            && ((*free && matches!(when, Trigger::Enters(ObjFilter::This)))
                || (groups.is_empty()
                    && *count == Some(1)
                    && matches!(when, Trigger::UntilActionTaken(event)
                    if matches!(event.as_ref(), Trigger::OpponentsLoseLife | Trigger::OpponentsLoseExactly(_)))))
        {
            Some(*exile)
        } else {
            None
        }
    }

    /// CR 702.94a. The printed cost identifies the trigger
    /// generated by revealing this card.
    pub fn miracle_trigger_index(&self) -> Option<u16> {
        match self {
            Self::AlternativeCost(AltCost {
                kind: AltKind::Miracle { trigger } | AltKind::ReducedMiracle { trigger, .. },
                ..
            }) => Some(*trigger),
            _ => None,
        }
    }

    /// CR 702.35a. A static hand replacement and alternative cost
    /// share the granted index of the trigger they create.
    pub fn madness_trigger_index(&self) -> Option<u16> {
        match self {
            Self::AlternativeCost(AltCost {
                kind: AltKind::Madness { trigger },
                ..
            }) => Some(*trigger),
            _ => None,
        }
    }

    /// CR 114.4, 602.2. A granted emblem activation pays with
    /// permanents the player controls. The emblem cannot pay itself.
    pub fn emblem_activation(&self) -> bool {
        let Self::Activated {
            cost,
            timing: Timing::Instant,
            from: ActivationZone::Command,
            cycling: false,
            equip: false,
            only_if: None,
            reduce: None,
            limit: None,
            body:
                Body::Effect(Mode {
                    targets,
                    groups,
                    effect,
                }),
        } = self
        else {
            return false;
        };
        if !groups.is_empty() || cost.mana.as_ref().is_some_and(ManaCost::has_x) {
            return false;
        }
        let mut expected = Cost {
            mana: cost.mana.clone(),
            ..Cost::default()
        };
        let one_type = |kind| {
            alloc::vec![Selector {
                types: alloc::vec![kind],
                ..Selector::default()
            }]
        };
        match effect {
            Effect::DealDamage {
                by: DamageBy::This,
                to: TargetRef::Target(0),
                amount: Amount::Fixed(1..),
            } if targets == &[TargetFilter::AnyTarget] => {
                let Some(tap) = &cost.tap_others else {
                    return false;
                };
                if tap.count == 0 || tap.what != one_type(CardType::Artifact) {
                    return false;
                }
                expected.tap_others = Some(tap.clone());
            }
            Effect::Seq(parts)
                if targets.is_empty()
                    && matches!(
                        parts.as_slice(),
                        [
                            Effect::GainLife {
                                who: PlayerRef::You,
                                amount: Amount::SacrificedPower
                            },
                            Effect::Draw {
                                who: PlayerRef::You,
                                amount: Amount::SacrificedPower
                            }
                        ]
                    ) =>
            {
                expected.sacrifice = Some(CostChoice {
                    count: 1,
                    what: one_type(CardType::Creature),
                })
            }
            _ => return false,
        }
        *cost == expected
    }

    /// CR 602.2, 903.8. The card stays in the command zone until resolution.
    pub fn command_entry(mana: ManaCost) -> Self {
        Self::Activated {
            cost: Cost {
                mana: Some(mana),
                ..Cost::default()
            },
            timing: Timing::Instant,
            only_if: None,
            body: Body::Effect(Mode {
                targets: Vec::new(),
                groups: Vec::new(),
                effect: Effect::PutInto {
                    what: ObjRef::ThisCard,
                    to: CardDest::Battlefield { tapped: false },
                    controller: Some(PlayerRef::You),
                    shuffle: false,
                    counters: Vec::new(),
                    transformed: false,
                    below: 0,
                    entering: Vec::new(),
                },
            }),
            from: ActivationZone::Command,
            cycling: false,
            equip: false,
            reduce: None,
            limit: None,
        }
    }

    /// CR 702.49a–d. An activated ability. The unblocked attacker
    /// is returned as a cost, before players can respond.
    pub fn ninjutsu(mana: ManaCost, commander: bool) -> Self {
        Self::Activated {
            cost: Cost {
                mana: Some(mana),
                return_to_hand: Some(Cost::return_unblocked_creature()),
                ..Cost::default()
            },
            timing: Timing::Instant,
            only_if: None,
            body: Body::Effect(Mode {
                targets: Vec::new(),
                effect: Effect::Ninjutsu,
                groups: Vec::new(),
            }),
            from: if commander {
                ActivationZone::HandOrCommand
            } else {
                ActivationZone::Hand
            },
            cycling: false,
            equip: false,
            reduce: None,
            limit: None,
        }
    }

    pub fn is_ninjutsu(&self) -> bool {
        matches!(
            self,
            Self::Activated {
                body: Body::Effect(Mode {
                    effect: Effect::Ninjutsu,
                    ..
                }),
                ..
            }
        )
    }

    /// CR 702.167a. Only the source is followed by this return.
    /// The materials are a separate component of the same payment.
    pub fn craft(mana: ManaCost, materials: CostChoice) -> Self {
        Self::craft_cost(mana, GraveyardExile::Craft(materials))
    }

    /// D-2527. The printed minimum is not an X-cost.
    pub fn craft_at_least(mana: ManaCost, materials: CostChoice) -> Self {
        Self::craft_cost(mana, GraveyardExile::CraftAtLeast(materials))
    }

    fn craft_cost(mana: ManaCost, materials: GraveyardExile) -> Self {
        Self::Activated {
            cost: Cost {
                mana: Some(mana),
                exile_this_permanent: true,
                exile_from_graveyard: Some(materials),
                ..Cost::default()
            },
            timing: Timing::Sorcery,
            only_if: None,
            body: Body::Effect(Mode {
                targets: Vec::new(),
                groups: Vec::new(),
                effect: Effect::PutInto {
                    what: ObjRef::Noted,
                    to: CardDest::Battlefield { tapped: false },
                    controller: None,
                    transformed: true,
                    shuffle: false,
                    counters: Vec::new(),
                    entering: Vec::new(),
                    below: 0,
                },
            }),
            from: ActivationZone::Battlefield,
            cycling: false,
            equip: false,
            reduce: None,
            limit: None,
        }
    }

    /// CR 702.171a. The activation need not be on an untapped Mount.
    pub fn saddle(power: u32) -> Self {
        Self::Activated {
            cost: Cost {
                saddle: Some(power),
                ..Cost::default()
            },
            timing: Timing::Sorcery,
            only_if: None,
            body: Body::Effect(Mode {
                targets: Vec::new(),
                groups: Vec::new(),
                effect: Effect::Saddle,
            }),
            from: ActivationZone::Battlefield,
            cycling: false,
            equip: false,
            reduce: None,
            limit: None,
        }
    }

    /// CR 702.87a, 711.4. Each activation adds one level
    /// counter, regardless of the current level.
    pub fn level_up(mana: ManaCost) -> Self {
        Self::Activated {
            cost: Cost {
                mana: Some(mana),
                ..Cost::default()
            },
            timing: Timing::Sorcery,
            only_if: None,
            body: Body::Effect(Mode {
                targets: Vec::new(),
                groups: Vec::new(),
                effect: Effect::PutCounters {
                    what: ObjRef::This,
                    kind: CounterKind::LEVEL,
                    count: Amount::Fixed(1),
                },
            }),
            from: ActivationZone::Battlefield,
            cycling: false,
            equip: false,
            reduce: None,
            limit: None,
        }
    }

    /// CR 702.184a. Tapping another creature is a cost, not a target
    /// or the tap symbol. The station permanent can itself be tapped.
    pub fn station(threshold: u32) -> Self {
        Self::Activated {
            cost: Cost {
                tap_others: Some(CostChoice {
                    count: 1,
                    what: alloc::vec![Selector {
                        types: alloc::vec![CardType::Creature],
                        other: true,
                        ..Selector::default()
                    }],
                }),
                ..Cost::default()
            },
            timing: Timing::Sorcery,
            only_if: None,
            body: Body::Effect(Mode {
                targets: Vec::new(),
                effect: Effect::Station { threshold },
                groups: Vec::new(),
            }),
            from: ActivationZone::Battlefield,
            cycling: false,
            equip: false,
            reduce: None,
            limit: None,
        }
    }

    /// A static ability that applies to this permanent as long as it
    /// has at least N charge counters, with no other qualifications.
    pub fn charge_threshold(&self) -> Option<u32> {
        let Self::Static {
            affected:
                Affected::Qualified {
                    host: false,
                    filter,
                    attachment: None,
                },
            only_if: None,
            ..
        } = self
        else {
            return None;
        };
        let [test] = filter.counters.as_slice() else {
            return None;
        };
        (test.kind == CounterKind::CHARGE
            && test.min > 0
            && test.max.is_none()
            && *filter
                == (Selector {
                    counters: alloc::vec![*test],
                    ..Selector::default()
                }))
        .then_some(test.min)
    }

    pub fn station_threshold(&self) -> Option<u32> {
        match self {
            Self::Activated {
                body:
                    Body::Effect(Mode {
                        effect: Effect::Station { threshold },
                        ..
                    }),
                ..
            } => Some(*threshold),
            _ => None,
        }
    }
}

/// The recipients of a counter-removal instruction.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum CounterSubject {
    Object(ObjRef),
    /// The chosen target may be either a player or a permanent.
    Target(u8),
    /// Remove the specified counters from each matching permanent.
    Each(Box<Selector>),
    /// A deterministic removal from the indicated players.
    Players(PlayerRef),
}

/// The cards a [`Effect::PlayNow`] chooses among.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum PlaySource {
    /// "Those cards", "it": objects the instruction names.
    Objects(ObjRef),
    /// The cards of the player's own `zone` that match one of `cards` ("a spell with mana
    /// value 5 or less from your hand").
    Zone {
        zone: CardZone,
        cards: Vec<Selector>,
    },
    /// CR 607.2a. Cards still linked to this hideaway trigger.
    Hideaway,
    /// D-469. All legal targets of this trigger. The index points
    /// to the replacement applied to each spell actually cast.
    GraveyardTargets { exile: u16 },
    /// CR 608.2g, 707.10. Cast in either order. At X >= 10,
    /// copy each actual spell twice after the cast decisions.
    GraveyardPair { exile: u16 },
    /// D-474. Pay for the targeted card with mana of any type.
    GraveyardAnyMana,
    /// CR 607.3, 707.12. Copies of cards exiled by the linked entry ability.
    ImprintedCopies,
    /// CR 707.12a. Copies of the cards exiled by the previous instruction.
    ExiledCopies,
    /// CR 702.192a. A fresh copy of the object that resolved,
    /// even after its card has left exile.
    ParadigmCopy,
    /// CR 400.7j. The card discarded by the previous instruction.
    Discarded,
    /// CR 608.2g. The card just exiled from the top of the library.
    /// If it isn't cast, deal this much damage to each opponent.
    ExiledOrDamage(u32),
    /// CR 707.12a. Make this many copies of the single card just exiled,
    /// then allow the controller to cast each of them independently.
    RepeatedExiledCopy(u8),
    /// CR 608.2g. Instant and sorcery spells in the controller's
    /// hand or graveyard. All casts share one mana value limit.
    HandOrGraveyardSpells { total: u32, exile: u16 },
    /// CR 305.4, 608.2g. A land may enter under your control
    /// instead of offering a spell from the card just exiled.
    ExiledSpellOrPutLand,
    /// D-1229. After the free casts, each spell's owner loses
    /// life equal to that spell's mana value on the stack.
    ExiledOwnerLoss,
    /// CR 402.3, 608.2g. Look at a player's hand and cast from it directly.
    LookAtHand(PlayerRef),
    /// CR 406.3, 608.2g. A spell from among the face-up
    /// cards in exile with a counter of the given kind.
    MarkedExile(CounterKind),
    /// CR 702.99, 707.12. A single copy from the grant's donor.
    EncodedCopy,
    /// CR 707.12. A single copy of the card just exiled.
    ExiledCopy,
    /// CR 603.7c, 707.12. The delayed ability carries the original
    /// exile identity through each trigger this turn.
    DelayedExiledCopy,
    /// CR 608.2c,g. A spell chosen from your graveyard during
    /// resolution. Bind the linked replacement only to that spell.
    GraveyardSpell { exile: u16 },
    /// CR 305.4, 608.2g–h. Cast a permanent from hand up to
    /// the triggering spell's mana value. Otherwise offer a land.
    HandPermanentOrLand,
    /// CR 607.2a, 608.2g. A spell from an earlier chapter's exile
    /// group. Only this cast can spend mana as mana of any type.
    LinkedChapterSpells,
    /// D-1546. A spell from the entire graveyard of the sole
    /// targeted opponent, chosen after that opponent mills.
    TargetGraveyardSpell { exile: u16 },
    /// D-2500. Hand, graveyard and owned cards in exile. The filter
    /// applies to the proposed spell, including a legal back face.
    OwnedSpellZones,
    /// CR 707.12, 608.2g. Copy the card just exiled and offer
    /// to cast the copy. A completed cast causes life loss.
    ExiledCopyThenLoss(u32),
    /// CR 608.2g. One spell from hand or graveyard at a mandatory
    /// alternative price. The index identifies that price on the grant.
    HandOrGraveyardLife { price: u16 },
    /// CR 118.12, 608.2g. Offer a spell from the card just exiled.
    /// Create a token if the offer does not result in a cast.
    ExiledOrToken { token: String },
    /// CR 607.2a. Select from the entire remaining group before
    /// determining whether the chosen card can be cast.
    RandomLinkedSpell,
    /// CR 406.3, 608.2g. Face-up cards owned by any opponent.
    OpponentsExile,
    /// CR 607.2a, 607.3. Offer each card that remains in exile
    /// from the linked entry trigger, including copied instances.
    LinkedSpellCards,
    /// CR 707.12, 118.9. The copy may be cast only for the fixed
    /// generic price at this index in the granting card's abilities.
    ExiledCopyForPrice { price: u16, generic: u32 },
    /// CR 608.2g–h. A spell from hand that's cheaper than the
    /// triggering spell and shares a card type. If no cast results,
    /// create a token and give it haste until end of turn.
    HandSharedTypeOrToken { token: String },
}

/// When a delayed triggered ability ([`Effect::DelayedTrigger`]) can trigger.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum DelayWindow {
    /// The next time its event happens, whenever that is.
    Next,
    /// Only this turn ("… this turn"): it ends at cleanup (CR 514.2).
    ThisTurn,
    /// Only during the next turn ("at the beginning of the next turn's upkeep").
    NextTurn,
    /// CR 603.12: a reflexive triggered ability — "when you do, …". It is checked as it
    /// is created, against what happened earlier in the resolution: it is created only
    /// where that happened, and triggers at once (once; 603.12a).
    Reflexive,
    /// CR 107.3f, 603.12. Pay a variable amount first,
    /// then pass the payment to the reflexive trigger.
    PaidX(Option<Color>),
    /// CR 603.12a. Put one counter on this permanent, then trigger
    /// once per counter that placement put on it after replacements.
    ReflexiveCounter(CounterKind),
    /// CR 603.12a. Create these tokens and trigger once per
    /// complete group of this kind created after replacements.
    ReflexiveTokens { token: String, count: u32 },
    /// CR 603.7b. Repeatedly until your next turn begins.
    UntilYourTurn,
    /// CR 603.12, 701.23a. Only if the preceding search actually happened.
    ReflexiveSearch,
    /// CR 511.3, 603.7b. End with the current combat phase.
    ThisCombat,
    /// CR 603.12. One or more Equipment entered this way.
    ReflexiveEquipment,
    /// CR 603.7b. Through the end of the remembered player's
    /// next turn, or your next turn if no player was specified.
    ThroughNextTurn,
    /// CR 603.12a. Pay a single symbol up to max times now,
    /// then choose the modes of a single reflexive trigger.
    PaidModes { color: Color, max: u8 },
    /// CR 603.12, 701.59. Collect evidence for a chosen X, then
    /// pass X to the reflexive trigger, even when it is zero.
    CollectEvidenceX,
}

fn is_false(b: &bool) -> bool {
    !*b
}

/// CR 500.4, 511.3. A boundary ending an effect of a resolution.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum EffectBoundary {
    YourNextTurn,
    EndOfCombat,
    /// CR 514.2. Cleanup of the controller's next actual turn.
    EndOfYourNextTurn,
    /// CR 611.2b. Requires continuous control of this source.
    WhileYouControlSource,
    /// CR 611.2b. A change of control alone does not end this.
    WhileSourceOnBattlefield,
    /// CR 611.2b. Track the affected permanent, independently
    /// of the source of the resolving spell or ability.
    WhileCounter(CounterKind),
}

impl EffectBoundary {
    pub fn text(self) -> alloc::borrow::Cow<'static, str> {
        match self {
            Self::YourNextTurn => "until your next turn",
            Self::EndOfCombat => "until end of combat",
            Self::EndOfYourNextTurn => "until the end of your next turn",
            Self::WhileYouControlSource => "for as long as you control this permanent",
            Self::WhileSourceOnBattlefield => {
                "for as long as this permanent remains on the battlefield"
            }
            Self::WhileCounter(kind) => {
                return alloc::format!(
                    "for as long as it has {} counter on it",
                    describe::with_article(&describe::counter(kind))
                )
                .into();
            }
        }
        .into()
    }
}

impl Effect {
    /// CR 707.10. One copy of the spell or ability that caused
    /// the trigger, with its controller free to change targets.
    pub fn copy_triggering_spell_or_ability() -> Self {
        Self::copy_with_new_targets(ObjRef::Triggering)
    }

    /// CR 405.3 and 707.10c. Each noncaster gets an independent
    /// copy of the spell, with permission to change its targets.
    pub fn copies_for_other_players(&self) -> bool {
        matches!(self,Self::CopySpell{
            haste_and_sacrifice:None,uncopyable:false,
            copier:Some(PlayerRef::ExceptCaster),what:ObjRef::Triggering,
            count:Amount::Fixed(1),new_targets:true,except,
        } if except.is_empty())
    }

    /// CR 707.10c. The controller may choose new targets for a single copy.
    pub fn copy_with_new_targets(what: ObjRef) -> Self {
        Self::copies_with_new_targets(what, 1)
    }

    /// CR 707.10c. Targets can change independently for each copy.
    pub fn copies_with_new_targets(what: ObjRef, count: u32) -> Self {
        Self::CopySpell {
            haste_and_sacrifice: None,
            uncopyable: false,
            copier: None,
            what,
            count: Amount::Fixed(count),
            new_targets: true,
            except: Vec::new(),
        }
    }

    /// CR 608.2c. A resolving energy grant immediately precedes
    /// payment to take control of the spell's single target.
    pub fn control_after_energy(&self, first: &Self) -> bool {
        matches!(
            first,
            Self::PlayerCounters {
                who: PlayerRef::You,
                kind: CounterKind::ENERGY,
                count: Amount::Fixed(1..),
            }
        ) && self.takes_target_control()
    }

    /// A control change with no other effects or time limit.
    pub fn takes_target_control(&self) -> bool {
        matches!(self, Self::Apply {
            what: ObjRef::Target(0), effects, until_end_of_turn: false,
        } if effects.as_slice()==[ContinuousEffect::GainControl])
    }

    /// D-2740. Count the mana-value bounds computed from this spell's
    /// payment. Every alternative in the graveyard choice must share it.
    pub fn snow_return_bounds(&self) -> usize {
        if let Self::ChooseCards {
            who: PlayerRef::You,
            from: CardZone::Graveyard,
            to: CardDest::Battlefield { .. },
            by: Picker::Owner,
            count: Amount::Fixed(1),
            cards,
            ..
        } = self
            && cards
                .iter()
                .all(|s| s.mana_value_at_most.as_deref() == Some(&Amount::CastSnowMana))
        {
            cards.len()
        } else {
            0
        }
    }

    /// CR 608.2d. One resolving choice between both ways to
    /// return this card. Declining is handled by the outer May.
    pub fn return_face_choice(&self) -> bool {
        matches!(self, Self::ChooseOne { who: PlayerRef::You, options }
        if matches!(options.as_slice(), [
            Self::ReturnToBattlefield { what: ObjRef::ThisCard },
            Self::ReturnThisCardFaceDown,
        ]))
    }

    /// CR 608.2c, 701.3b. This Equipment returns even if it can
    /// no longer be attached. Only its actual entry is remembered.
    pub fn return_equipment_to_entrant() -> Self {
        Self::Seq(alloc::vec![
            Self::Note(Box::new(Self::PutInto {
                what: ObjRef::ThisCard,
                to: CardDest::Battlefield { tapped: false },
                shuffle: false,
                controller: None,
                counters: Vec::new(),
                transformed: false,
                entering: Vec::new(),
                below: 0,
            })),
            Self::Attach {
                what: ObjRef::Noted,
                to: ObjRef::Triggering
            },
        ])
    }

    pub fn returns_equipment_to_entrant(&self) -> bool {
        matches!(self, Self::Seq(steps) if matches!(steps.as_slice(), [
            Self::Note(_),Self::Attach { what: ObjRef::Noted, to: ObjRef::Triggering }
        ])) && self == &Self::return_equipment_to_entrant()
    }

    /// D-1864. Evaluate the subtype of the permanent actually exiled
    /// before the return can replace its last-known characteristics.
    /// Returning is unconditional, drawing follows the return.
    pub fn return_and_draw_for_subtype(kind: CreatureType) -> Self {
        use alloc::vec;
        let put = Self::PutInto {
            what: ObjRef::Noted,
            to: CardDest::Battlefield { tapped: false },
            shuffle: false,
            controller: None,
            counters: Vec::new(),
            transformed: false,
            entering: Vec::new(),
            below: 0,
        };
        Self::Seq(vec![
            Self::Note(Box::new(Self::Exile {
                what: ObjRef::Target(0),
            })),
            Self::IfElse {
                test: Condition::Compare {
                    amount: Amount::Noted(vec![Selector {
                        subtypes: vec![kind.name().into()],
                        ..Default::default()
                    }]),
                    cmp: Cmp::AtLeast,
                    n: 1,
                },
                then: Box::new(Self::Seq(vec![
                    put.clone(),
                    Self::Draw {
                        who: PlayerRef::You,
                        amount: Amount::Fixed(1),
                    },
                ])),
                otherwise: Box::new(put),
            },
        ])
    }

    /// D-2123. One life payment for token creation and counters,
    /// with X fixed by the spell that triggered the ability.
    pub fn life_token(&self) -> Option<(&Self, CounterKind)> {
        let Self::Seq(v) = self else {
            return None;
        };
        let [
            Self::SetX(Amount::TriggeringSpellManaValue),
            Self::Pay {
                who: PlayerRef::You,
                cost,
                paid,
                unpaid,
            },
        ] = v.as_slice()
        else {
            return None;
        };
        let Self::Seq(steps) = paid.as_ref() else {
            return None;
        };
        let [
            Self::Note(create),
            Self::PutCounters {
                what: ObjRef::Noted,
                count: Amount::X,
                kind,
            },
        ] = steps.as_slice()
        else {
            return None;
        };
        (*cost
            == (Cost {
                life_x: true,
                ..Default::default()
            })
            && matches!(unpaid.as_ref(),Self::Seq(n) if n.is_empty())
            && matches!(
                create.as_ref(),
                Self::CreateToken {
                    who: PlayerRef::You,
                    count: Amount::Fixed(1),
                    ..
                }
            ))
        .then_some((create.as_ref(), *kind))
    }

    /// D-1849. Both groups of commanders move as one instruction.
    pub fn returns_own_commanders(v: &[Self]) -> bool {
        matches!(
            v,
            [
                Effect::MoveAll {
                    from: CardZone::Command,
                    ..
                },
                Effect::MoveAll {
                    from: CardZone::Graveyard,
                    ..
                }
            ]
        ) && v.iter().all(|e| {
            matches!(e, Effect::MoveAll{
                whose:PlayerRef::You, cards,to:CardDest::Hand, shuffle:false,random_bottom:false,
                controller:None,stat:None,..
            } if cards.as_slice()==[Selector{commander:Some(true),..Selector::default()}])
        })
    }

    /// D-1640. A single placement of one counter of each kind on this
    /// permanent and one target. If the objects coincide, replacement
    /// effects need the combined amount.
    pub fn source_and_target_counters(
        parts: &[Self],
    ) -> Option<(CounterKind, Option<CounterKind>)> {
        fn pair(parts: &[Effect; 2]) -> Option<CounterKind> {
            match parts {
                [
                    Effect::PutCounters {
                        what: ObjRef::This,
                        kind: a,
                        count: Amount::Fixed(1),
                    },
                    Effect::PutCounters {
                        what: ObjRef::Target(0),
                        kind: b,
                        count: Amount::Fixed(1),
                    },
                ] if a == b => Some(*a),
                _ => None,
            }
        }
        match parts.as_chunks::<2>() {
            ([one], []) => Some((pair(one)?, None)),
            ([one, two], []) => {
                let (first, second) = (pair(one)?, pair(two)?);
                (first != second).then_some((first, Some(second)))
            }
            _ => None,
        }
    }

    /// CR 701.20a, 610.3. The controller chooses a creature from
    /// each opponent's revealed hand. Each move lasts until departure.
    pub fn temporary_hand_exile() -> Self {
        Self::temporary_hand_choice(
            Selector {
                types: alloc::vec![CardType::Creature],
                ..Selector::default()
            },
            Picker::Player(PlayerRef::You),
            HandShown::Revealed,
        )
    }

    /// CR 101.4a, 610.3. Each player chooses a card from
    /// their own hand without revealing the rest.
    pub fn opponents_exile_from_hand() -> Self {
        Self::temporary_hand_choice(Selector::default(), Picker::Owner, HandShown::No)
    }

    fn temporary_hand_choice(what: Selector, by: Picker, shown: HandShown) -> Self {
        Self::ChooseCards {
            who: PlayerRef::EachOpponent,
            from: CardZone::Hand,
            cards: alloc::vec![what],
            count: Amount::Fixed(1),
            must: true,
            to: CardDest::Exile,
            reveal: false,
            shuffle: false,
            optional: false,
            share_land_type: false,
            selection: Some(CardSelectionRule::ExileUntilSourceLeaves),
            by,
            shown,
            search_also: Vec::new(),
            from_all: false,
            gain_control: false,
        }
    }

    /// D-2298. CR 205.3m, 506.3a. A matching Kindred permanent
    /// can enter tapped even when it cannot be an attacker.
    pub fn attacking_subtype_from_hand(subtype: CreatureType) -> Self {
        Self::attacker_from_hand(
            Selector {
                subtypes: alloc::vec![subtype.name().into()],
                not_types: alloc::vec![CardType::Instant, CardType::Sorcery],
                ..Selector::default()
            },
            None,
        )
    }

    /// CR 508.4. The entry instruction tests the selected card's
    /// types without narrowing the initial creature choice.
    pub fn conditional_hand_attacker(kind: CardType) -> Self {
        Self::attacker_from_hand(
            Selector {
                types: alloc::vec![CardType::Creature],
                ..Selector::default()
            },
            Some(CardSelectionRule::AttackIfType(kind)),
        )
    }

    fn attacker_from_hand(what: Selector, selection: Option<CardSelectionRule>) -> Self {
        Self::ChooseCards {
            who: PlayerRef::You,
            from: CardZone::Hand,
            cards: alloc::vec![what],
            count: Amount::Fixed(1),
            must: false,
            to: CardDest::BattlefieldAttacking {
                fixed_defender: false,
            },
            reveal: false,
            shuffle: false,
            optional: false,
            share_land_type: false,
            selection,
            by: Picker::Owner,
            shown: HandShown::No,
            search_also: Vec::new(),
            from_all: false,
            gain_control: false,
        }
    }

    pub fn attacking_hand_subtype(&self) -> Option<CreatureType> {
        if let Self::ChooseCards { cards, .. } = self
            && let [card] = cards.as_slice()
            && let [name] = card.subtypes.as_slice()
            && let Some(subtype) = CreatureType::named(name)
            && *self == Self::attacking_subtype_from_hand(subtype)
        {
            return Some(subtype);
        }
        None
    }

    /// CR 508.4, 701.20. The controller sees the defending player's
    /// whole hand and can put a creature card into combat.
    pub fn borrow_attacker() -> Self {
        Self::ChooseCards {
            who: PlayerRef::TriggeringPlayer,
            from: CardZone::Hand,
            cards: alloc::vec![Selector {
                types: alloc::vec![CardType::Creature],
                ..Selector::default()
            }],
            count: Amount::Fixed(1),
            must: false,
            to: CardDest::AttackDefenderOrWalker,
            reveal: false,
            shuffle: false,
            optional: false,
            share_land_type: false,
            selection: None,
            by: Picker::Player(PlayerRef::You),
            shown: HandShown::LookedAt,
            search_also: Vec::new(),
            from_all: false,
            gain_control: true,
        }
    }

    /// CR 508.5 and 608.2h. The defender chooses a card from the
    /// controller's graveyard. Its mana value is read before it moves.
    pub fn defender_return(cards: Selector) -> Self {
        let choice = Self::defender_choice(cards, CardDest::Hand);
        let signed = |amount| {
            Box::new(Signed {
                negative: false,
                amount,
            })
        };
        Self::Seq(alloc::vec![
            Self::Note(Box::new(choice)),
            Self::Apply {
                what: ObjRef::This,
                effects: alloc::vec![ContinuousEffect::ModifyPTBy {
                    power: signed(Amount::NotedTotal(Measure::ManaValue)),
                    toughness: signed(Amount::Fixed(0)),
                }],
                until_end_of_turn: true,
            },
        ])
    }

    /// CR 608.2d, 701.23. The first choice is public and mandatory.
    /// The second is a restricted search of the controller's library.
    pub fn matching_land_search(limit: u32, tapped: bool) -> Self {
        let land = Selector {
            types: alloc::vec![CardType::Land],
            ..Selector::default()
        };
        let search = Self::ChooseCards {
            who: PlayerRef::You,
            from: CardZone::Library,
            cards: alloc::vec![Selector {
                supertypes: alloc::vec![Supertype::Basic],
                ..land.clone()
            }],
            count: Amount::Fixed(limit),
            must: false,
            to: CardDest::Battlefield { tapped },
            reveal: false,
            shuffle: true,
            optional: false,
            share_land_type: false,
            selection: Some(CardSelectionRule::SharesNameWithChosen),
            by: Picker::Owner,
            shown: HandShown::No,
            search_also: Vec::new(),
            from_all: false,
            gain_control: false,
        };
        let choose = Self::ChooseCards {
            who: PlayerRef::You,
            from: CardZone::Battlefield,
            cards: alloc::vec![land],
            count: Amount::Fixed(1),
            must: true,
            to: CardDest::Stay,
            reveal: false,
            shuffle: false,
            optional: false,
            share_land_type: false,
            selection: None,
            by: Picker::Owner,
            shown: HandShown::No,
            search_also: Vec::new(),
            from_all: false,
            gain_control: false,
        };
        Self::Seq(alloc::vec![Self::Note(Box::new(choose)), search])
    }

    pub fn matching_land_search_details(&self) -> Option<(u32, bool)> {
        if let Self::Seq(steps) = self
            && let [
                Self::Note(_),
                Self::ChooseCards {
                    count: Amount::Fixed(limit @ 1..),
                    to: CardDest::Battlefield { tapped },
                    selection: Some(CardSelectionRule::SharesNameWithChosen),
                    ..
                },
            ] = steps.as_slice()
            && *self == Self::matching_land_search(*limit, *tapped)
        {
            Some((*limit, *tapped))
        } else {
            None
        }
    }

    fn defender_choice(cards: Selector, to: CardDest) -> Self {
        Self::ChooseCards {
            who: PlayerRef::You,
            from: CardZone::Graveyard,
            cards: alloc::vec![cards],
            count: Amount::Fixed(1),
            must: true,
            to,
            reveal: false,
            shuffle: false,
            optional: false,
            share_land_type: false,
            selection: None,
            by: Picker::DefendingPlayer,
            shown: HandShown::No,
            search_also: Vec::new(),
            from_all: false,
            gain_control: false,
        }
    }

    /// CR 508.5, 611.2e. Let the defender choose one nonlegendary
    /// creature, then apply both changes during the battlefield move.
    pub fn defender_reanimate(subtype: CreatureType) -> Self {
        let cards = Selector {
            types: alloc::vec![CardType::Creature],
            not_supertypes: alloc::vec![Supertype::Legendary],
            ..Selector::default()
        };
        Self::Seq(alloc::vec![
            Self::Note(Box::new(Self::defender_choice(cards, CardDest::Stay))),
            Self::PutInto {
                what: ObjRef::Noted,
                to: CardDest::Battlefield { tapped: false },
                controller: None,
                counters: alloc::vec![(CounterKind::PlusOne, 1)],
                entering: alloc::vec![ContinuousEffect::AddTypes {
                    card_types: Vec::new(),
                    land_types: Vec::new(),
                    subtypes: alloc::vec![subtype.name().into()],
                }],
                transformed: false,
                below: 0,
                shuffle: false,
            }
        ])
    }

    pub fn defender_reanimate_type(&self) -> Option<CreatureType> {
        if let Self::Seq(steps) = self
            && let [Self::Note(_), Self::PutInto { entering, .. }] = steps.as_slice()
            && let [ContinuousEffect::AddTypes { subtypes, .. }] = entering.as_slice()
            && let [name] = subtypes.as_slice()
            && let Some(subtype) = CreatureType::named(name)
            && *self == Self::defender_reanimate(subtype)
        {
            return Some(subtype);
        }
        None
    }

    /// CR 118.12, 508.5. The defending player decides whether the
    /// ability's controller draws before this attacker leaves combat.
    pub fn defender_draw_offer(&self) -> Option<u32> {
        if let Self::PlayerMay {
            who: PlayerRef::DefendingPlayer,
            effect,
        } = self
            && let Self::Seq(steps) = effect.as_ref()
            && let [
                Self::Draw {
                    who: PlayerRef::You,
                    amount: Amount::Fixed(n @ 1..),
                },
                Self::Untap { what: ObjRef::This },
                Self::RemoveFromCombat { what: ObjRef::This },
            ] = steps.as_slice()
        {
            return Some(*n);
        }
        None
    }

    pub fn defender_return_filter(&self) -> Option<&Selector> {
        if let Self::Seq(steps) = self
            && let [Self::Note(choice), _] = steps.as_slice()
            && let Self::ChooseCards {
                by: Picker::DefendingPlayer,
                cards,
                ..
            } = choice.as_ref()
            && let [filter] = cards.as_slice()
            && *self == Self::defender_return(filter.clone())
        {
            return Some(filter);
        }
        None
    }

    /// D-1616. Note one instant or sorcery without moving it.
    pub fn graveyard_spell_choice() -> Self {
        Self::ChooseCards {
            who: PlayerRef::You,
            from: CardZone::Graveyard,
            cards: alloc::vec![Selector {
                types: alloc::vec![CardType::Instant, CardType::Sorcery],
                ..Selector::default()
            }],
            count: Amount::Fixed(1),
            must: true,
            to: CardDest::Stay,
            reveal: false,
            shuffle: false,
            optional: false,
            share_land_type: false,
            selection: None,
            by: Picker::Owner,
            shown: HandShown::No,
            search_also: Vec::new(),
            from_all: false,
            gain_control: false,
        }
    }

    /// D-1845. Scry before the optional public reveal. Only an actual
    /// entrant can receive the subsequent conditional grants (CR 614.6).
    pub fn scry_attack(n: u32, grants: &[(CreatureType, Keyword)]) -> Self {
        let mut reveal = alloc::vec![Self::Note(Box::new(Self::Dig {
            who: PlayerRef::You,
            count: Amount::Fixed(1),
            reveal: true,
            take: Take::All,
            cards: alloc::vec![Selector {
                types: alloc::vec![CardType::Creature],
                ..Default::default()
            }],
            to: CardDest::BattlefieldAttacking {
                fixed_defender: false
            },
            rest: CardDest::Stay,
            rest_random: false,
            note_revealed: false,
            reveal_taken: false,
            attach_equipment: false,
            entry_counters: None,
        }))];
        reveal.extend(grants.iter().map(|(kind, keyword)| Self::If {
            test: Condition::Control {
                what: Selector {
                    controller: Who::You,
                    subtypes: alloc::vec![kind.name().into()],
                    ..Default::default()
                },
                at_least: 1,
            },
            then: Box::new(Self::ApplyUntil {
                what: ObjRef::Noted,
                effects: alloc::vec![ContinuousEffect::AddKeywords(alloc::vec![*keyword])],
                until: EffectBoundary::YourNextTurn,
            }),
        }));
        Self::Seq(alloc::vec![
            Self::Scry {
                who: PlayerRef::You,
                amount: Amount::Fixed(n)
            },
            Self::May(Box::new(Self::Seq(reveal))),
        ])
    }

    /// Recognize the whole sequence before allowing the attacking
    /// destination or describing an optional reveal.
    pub fn scry_attack_grants(&self) -> Option<(u32, Vec<(CreatureType, Keyword)>)> {
        let Self::Seq(parts) = self else { return None };
        let [
            Self::Scry {
                amount: Amount::Fixed(n @ 1..),
                ..
            },
            Self::May(inner),
        ] = parts.as_slice()
        else {
            return None;
        };
        let Self::Seq(seq) = inner.as_ref() else {
            return None;
        };
        let [Self::Note(_), bonuses @ ..] = seq.as_slice() else {
            return None;
        };
        let mut grants = Vec::new();
        for grant in bonuses {
            let Self::If {
                test: Condition::Control { what, .. },
                then,
            } = grant
            else {
                return None;
            };
            let [kind] = what.subtypes.as_slice() else {
                return None;
            };
            let Self::ApplyUntil { effects, .. } = then.as_ref() else {
                return None;
            };
            let [ContinuousEffect::AddKeywords(words)] = effects.as_slice() else {
                return None;
            };
            let [
                word
                @ (Keyword::Trample | Keyword::Hexproof | Keyword::Flying | Keyword::Vigilance),
            ] = words.as_slice()
            else {
                return None;
            };
            grants.push((CreatureType::named(kind)?, *word));
        }
        (!grants.is_empty() && *self == Self::scry_attack(*n, &grants)).then_some((*n, grants))
    }

    /// CR 508.4, 608.2c. An attacking entrant gets any indicated
    /// keywords before the rest are put on the bottom (D-1250).
    pub fn attacking_look(&self) -> Option<(u32, &[Selector], &[Keyword])> {
        let (dig, grant): (&Self, &[Keyword]) = if let Self::Seq(parts) = self {
            let [
                Self::Note(dig),
                Self::Apply {
                    what: ObjRef::Noted,
                    effects,
                    until_end_of_turn: true,
                },
            ] = parts.as_slice()
            else {
                return None;
            };
            let [ContinuousEffect::AddKeywords(grant)] = effects.as_slice() else {
                return None;
            };
            if grant.is_empty() {
                return None;
            }
            (dig.as_ref(), grant)
        } else {
            (self, &[])
        };
        let Self::Dig {
            who: PlayerRef::You,
            count: Amount::Fixed(count @ 1..),
            take: Take::UpTo(1),
            cards,
            to: CardDest::BattlefieldAttacking { .. },
            rest: CardDest::LibraryBottom,
            rest_random: true,
            note_revealed: false,
            reveal: false,
            reveal_taken: false,
            attach_equipment: false,
            entry_counters: None,
        } = dig
        else {
            return None;
        };
        (!cards.is_empty() && cards.iter().all(|s| s.types == [CardType::Creature]))
            .then_some((*count, cards, grant))
    }

    /// CR 701.66a. Animate the land before putting counters on it.
    /// The granted ability watches that same permanent leave.
    pub fn earthbend(what: ObjRef, count: Amount, ability: u16) -> Self {
        Effect::Seq(alloc::vec![
            Effect::Apply {
                what,
                effects: alloc::vec![
                    ContinuousEffect::AddTypes {
                        card_types: alloc::vec![CardType::Creature, CardType::Land],
                        subtypes: Vec::new(),
                        land_types: Vec::new(),
                    },
                    ContinuousEffect::AddKeywords(alloc::vec![Keyword::Haste]),
                    ContinuousEffect::SetPT(0, 0),
                ],
                until_end_of_turn: false,
            },
            Effect::PutCounters {
                what,
                kind: CounterKind::PlusOne,
                count,
            },
            Effect::DelayedTrigger {
                ability,
                window: DelayWindow::Next,
                player: None,
                amount: None,
                objects: Some(what),
                one: true,
                every_time: false,
            },
        ])
    }

    /// D-299. Keep the complete earthbend sequence identifiable
    /// when its instructions are queued separately by the resolver.
    pub fn earthbend_parts(steps: &[Self]) -> Option<(ObjRef, &Amount, u16)> {
        let [
            Self::Apply {
                what: what @ ObjRef::Target(_),
                ..
            },
            Self::PutCounters { count, .. },
            Self::DelayedTrigger { ability, .. },
        ] = steps
        else {
            return None;
        };
        let Self::Seq(expected) = Self::earthbend(*what, count.clone(), *ability) else {
            unreachable!("earthbend is a sequence")
        };
        (steps == expected).then_some((*what, count, *ability))
    }

    /// D-1534. This delayed instruction applies to the tokens
    /// created from an exiled card and never to the card itself.
    pub fn exile_tokens_unless_bearer(&self) -> bool {
        matches!(self,Self::If{
            test:Condition::Compare{amount:Amount::TemptationsAsBearer,cmp:Cmp::Exactly,n:0},
            then,
        } if matches!(then.as_ref(),Self::Exile{what:ObjRef::Noted}))
    }

    /// CR 608.2b. These cards enter together under your control.
    pub fn controlled_target_return(&self) -> bool {
        self.controlled_return_entry().is_some_and(<[_]>::is_empty)
    }

    /// D-1234. A simultaneous controlled return, optionally
    /// adding creature types as the cards enter (CR 611.2e).
    pub fn controlled_return_entry(&self) -> Option<&[ContinuousEffect]> {
        let Self::PutInto {
            what: ObjRef::Target(0),
            to: CardDest::Battlefield { tapped: false },
            controller: Some(PlayerRef::You),
            shuffle: false,
            below: 0,
            transformed: false,
            counters,
            entering,
        } = self
        else {
            return None;
        };
        if !counters.is_empty() {
            return None;
        }
        match entering.as_slice() {
            [] => Some(entering),
            [
                ContinuousEffect::AddTypes {
                    card_types,
                    land_types,
                    subtypes,
                },
            ] if card_types.is_empty()
                && land_types.is_empty()
                && !subtypes.is_empty()
                && subtypes.iter().all(|s| is_creature_type(s)) =>
            {
                Some(entering)
            }
            _ => None,
        }
    }

    /// D-636, D-2489. All surviving cards go into the same library
    /// before one shuffle or one private ordering decision.
    pub fn grouped_library_target(&self) -> bool {
        matches!(
            self,
            Self::PutInto {
                what: ObjRef::Target(0),
                to: CardDest::LibraryTop,
                controller: None,
                shuffle: _,
                below: 0,
                transformed: false,
                counters,
                entering,
            } if counters.is_empty() && entering.is_empty()
        )
    }

    pub fn shuffled_target(&self) -> bool {
        self.grouped_library_target() && matches!(self, Self::PutInto { shuffle: true, .. })
    }

    /// D-1561. A single timestamp for adding the creature type and
    /// setting fixed base power and toughness on a set of targets.
    pub fn fixed_creature_animation(&self) -> Option<(i32, i32)> {
        let (types, p, t) = self.creature_animation()?;
        types.is_empty().then_some((p, t))
    }

    /// CR 205.1b, 613.1d,f, 613.4b. An indefinite animation
    /// or a temporary animation granting keywords to the group.
    pub fn creature_animation(&self) -> Option<(&[String], i32, i32)> {
        if let Self::Apply {
            what: ObjRef::Target(0),
            effects,
            until_end_of_turn,
        } = self
            && let [
                ContinuousEffect::AddTypes {
                    card_types,
                    land_types,
                    subtypes,
                },
                middle @ ..,
                ContinuousEffect::SetPT(p, t),
            ] = effects.as_slice()
            && card_types.as_slice() == [CardType::Creature]
            && land_types.is_empty()
            && (if *until_end_of_turn {
                !subtypes.is_empty()
                    && matches!(middle,[ContinuousEffect::AddKeywords(keys)] if !keys.is_empty())
            } else {
                middle.is_empty()
            })
        {
            Some((subtypes, *p, *t))
        } else {
            None
        }
    }

    /// D-2313. One bound target and an immediate, fixed placement
    /// conditional on its current controller. No target can suspend.
    pub fn target_counters_by_control(&self) -> Option<(bool, CounterKind, u32)> {
        if let Self::If {
            test:
                Condition::Is {
                    what: ObjRef::Target(0),
                    matches,
                    negated,
                },
            then,
        } = self
            && matches.as_slice()
                == [Selector {
                    controller: Who::You,
                    ..Selector::default()
                }]
            && let Self::PutCounters {
                what: ObjRef::Target(0),
                kind,
                count: Amount::Fixed(n @ 1..),
            } = then.as_ref()
        {
            return Some((!*negated, *kind, *n));
        }
        None
    }

    /// D-2196. Which printed slot is rebound by EachTarget.
    /// Only a direct counter instruction accepts a preceding slot.
    pub fn repeated_slot(&self) -> Option<usize> {
        match self {
            Self::DoubleCounters {
                what: ObjRef::Target(1),
                ..
            } => Some(1),
            _ if self.per_target_instruction() => Some(0),
            _ => None,
        }
    }

    /// D-2479. CR 608.2d. The controller chooses one permanent
    /// per opponent. Only this instruction consumes that public group.
    pub fn opposing_destruction_choices(&self) -> Option<&[CardType]> {
        let Self::Seq(parts) = self else {
            return None;
        };
        let [Self::Note(group), Self::DestroyAll(what)] = parts.as_slice() else {
            return None;
        };
        let Self::ChooseCards {
            who: PlayerRef::EachOpponent,
            from: CardZone::Battlefield,
            cards,
            count: Amount::Fixed(1),
            must: true,
            to: CardDest::Stay,
            reveal: false,
            shuffle: false,
            optional: false,
            share_land_type: false,
            selection: None,
            by: Picker::Player(PlayerRef::You),
            shown: HandShown::No,
            search_also,
            from_all: false,
            gain_control: false,
        } = group.as_ref()
        else {
            return None;
        };
        let [s] = cards.as_slice() else {
            return None;
        };
        if !search_also.is_empty()
            || s.types.is_empty()
            || !s
                .types
                .iter()
                .all(|kind| KeepByType::PERMANENT_TYPES.contains(kind))
            || *s
                != (Selector {
                    types: s.types.clone(),
                    ..Selector::default()
                })
            || *what
                != (Selector {
                    noted: Some(true),
                    ..Selector::default()
                })
        {
            return None;
        }
        Some(&s.types)
    }

    /// D-2813. One token per permanent for its last controller.
    /// A merged permanent can account for several cards (CR 731.3c).
    pub fn token_per_noted_permanent(&self) -> Option<&str> {
        if let Self::CreateToken {
            token,
            who: PlayerRef::NotedControllers,
            count: Amount::PerPlayer(n),
        } = self
            && let Amount::Noted(group) = n.as_ref()
            && group.as_slice()
                == [Selector {
                    controller: Who::You,
                    ..Selector::default()
                }]
        {
            Some(token)
        } else {
            None
        }
    }

    /// D-2460. The two notes have different subjects. The copy
    /// instruction consumes destruction records before the delayed
    /// trigger receives only the created tokens (CR 603.7c).
    pub fn copies_destroyed_group(&self) -> bool {
        let Self::If {
            test:
                Condition::Compare {
                    amount: Amount::X,
                    cmp: Cmp::AtLeast,
                    n: 1..,
                },
            then,
        } = self
        else {
            return false;
        };
        let Self::Seq(parts) = then.as_ref() else {
            return false;
        };
        let [
            Self::Note(copy),
            Self::DelayedTrigger {
                window: DelayWindow::Next,
                objects: Some(ObjRef::Noted),
                player: None,
                amount: None,
                one: false,
                every_time: false,
                ..
            },
        ] = parts.as_slice()
        else {
            return false;
        };
        matches!(copy.as_ref(), Self::CopyPermanent {
            what: CopyWhat::DestroyedThisWay, count: Amount::Fixed(1),
            gains, except, tapped: false, attacking: false,
        } if gains.as_slice() == [Keyword::Haste] && except.is_empty())
    }

    /// D-192. These instructions read one bound target directly. No
    /// suspended choice can refer back to the temporary binding.
    pub fn per_target_instruction(&self) -> bool {
        use ObjRef::Target;
        if self.grouped_library_target()
            || self.target_counters_by_control().is_some()
            // D-1469. Resolve a fixed draw count for the group in
            // turn order, with no reference to an individual slot.
            || matches!(self, Self::Draw { who: PlayerRef::Target(0), amount: Amount::Fixed(1..) })
            // D-1409. Only a plain discard with choices by
            // those targeted can share the simultaneous batch.
            || matches!(self, Self::Discard{
                who:PlayerRef::Target(0), amount: Amount::Fixed(1..), cards,
                by: Picker::Owner, shown: HandShown::No, unless,
            } if cards.is_empty() && unless.is_empty())
            || self.controlled_return_entry().is_some()
            || matches!(self, Self::May(put) if put.controlled_target_return())
        {
            return true;
        }
        matches!(
            self,
            Self::PutInto {
                what: Target(0),
                to: CardDest::LibraryTop,
                shuffle: false,
                below: 1..,
                ..
            } | Self::PutInto {
                what: Target(0),
                to: CardDest::Exile,
                shuffle: false,
                below: 0,
                transformed: false,
                controller: None,
                ..
            } | Self::Destroy { what: Target(0) }
                | Self::Exile { what: Target(0) }
                | Self::Airbend { what: Target(0) }
                | Self::ExileUntilSourceLeaves { what: Target(0) }
                | Self::ReturnToHand { what: Target(0) }
                | Self::ReturnToBattlefield { what: Target(0) }
                | Self::Tap { what: Target(0) }
                | Self::TurnFaceDown {
                    what: Target(0),
                    how: FaceDown::Horror
                }
                | Self::Untap { what: Target(0) }
                | Self::PhaseOut { what: Target(0) }
                | Self::Goad { what: Target(0) }
                | Self::DoubleCounters {
                    what: Target(0),
                    ..
                }
                | Self::Attach {
                    what: Target(0),
                    to: ObjRef::This
                }
                | Self::Apply {
                    what: Target(0),
                    ..
                }
                | Self::ApplyUntil {
                    what: Target(0),
                    until: EffectBoundary::WhileSourceOnBattlefield
                        | EffectBoundary::WhileYouControlSource,
                    ..
                }
                | Self::SourceControlLasting {
                    about: Some(Target(0)),
                    ..
                }
                | Self::Lasting {
                    about: Some(Target(0)),
                    ..
                }
                | Self::PutCounters {
                    what: Target(0),
                    ..
                }
                | Self::DealDamage {
                    to: TargetRef::Target(0),
                    ..
                }
                | Self::GainLife {
                    who: PlayerRef::Target(0),
                    ..
                }
                | Self::LoseLife {
                    who: PlayerRef::Target(0),
                    amount: Amount::Fixed(_)
                }
                | Self::Sacrifice {
                    who: PlayerRef::Target(0),
                    amount: Amount::Fixed(_),
                    ..
                }
                | Self::ExileGraveyard {
                    who: PlayerRef::Target(0)
                }
                | Self::Mill {
                    who: PlayerRef::Target(0),
                    ..
                }
        )
    }

    /// Every selector in the instruction — what it acts on, what it counts — for `f` to
    /// look at or change ("of the chosen type" is filled in as a spell resolves).
    pub fn selectors_mut(&mut self, f: &mut dyn FnMut(&mut Selector)) {
        let cost = |c: &mut Cost, f: &mut dyn FnMut(&mut Selector)| {
            if let Some(reveal) = &mut c.reveal_from_hand {
                reveal.what.iter_mut().for_each(&mut *f);
            }
            if let Some(
                GraveyardExile::Cards(CostChoice { what, .. })
                | GraveyardExile::Craft(CostChoice { what, .. })
                | GraveyardExile::CraftAtLeast(CostChoice { what, .. })
                | GraveyardExile::X(what),
            ) = &mut c.exile_from_graveyard
            {
                what.iter_mut().for_each(&mut *f);
            }
            if let Some(
                ActivationChoice::Sacrifice(what)
                | ActivationChoice::Discard(what)
                | ActivationChoice::Tap(what)
                | ActivationChoice::RemoveFromOne(what)
                | ActivationChoice::RemoveAmong(_, what),
            ) = c.choice_x.as_deref_mut()
            {
                what.iter_mut().for_each(&mut *f);
            }
            if let Some(other) = &mut c.paired_sacrifice {
                other.what.iter_mut().for_each(&mut *f);
            }
            for choice in [
                &mut c.sacrifice,
                &mut c.discard,
                &mut c.exile_permanents,
                &mut c.exile_from_hand,
                &mut c.return_to_hand,
                &mut c.tap_others,
            ]
            .into_iter()
            .flatten()
            {
                choice.what.iter_mut().for_each(&mut *f);
            }
        };
        let parts = |es: &mut Vec<ContinuousEffect>, f: &mut dyn FnMut(&mut Selector)| {
            for e in es {
                e.selectors_mut(f);
            }
        };
        match self {
            Effect::TapForX { what, paid } => {
                what.iter_mut().for_each(&mut *f);
                paid.selectors_mut(f);
            }
            Effect::MeasureExcess { damage, .. } => damage.selectors_mut(f),
            Effect::RemoveAmongForResult { what, then, .. }
            | Effect::RemoveChosenForResult { what, then, .. } => {
                f(what);
                then.selectors_mut(f);
            }
            Effect::PersistentMana(m) => m.add.selectors_mut(f),
            Effect::Seq(v) | Effect::Together(v) => v.iter_mut().for_each(|e| e.selectors_mut(f)),
            Effect::ReturnOneDealer(e)
            | Effect::PayTargetEnergy(e)
            | Effect::May(e)
            | Effect::SurveilForResult { then: e, .. }
            | Effect::RemoveForResult { then: e, .. }
            | Effect::RemoveAllButForResult { then: e, .. }
            | Effect::PlayerMay { effect: e, .. }
            | Effect::Imprint(e)
            | Effect::UnlessTapEntrant(e)
            | Effect::Note(e)
            | Effect::GrantCreatedTokens { create: e, .. }
            | Effect::EachTarget(e)
            | Effect::CantBeRegenerated(e) => e.selectors_mut(f),
            Effect::If { test, then } => {
                test.selectors_mut(f);
                then.selectors_mut(f);
            }
            Effect::Clash { won, otherwise, .. } => {
                won.selectors_mut(f);
                otherwise.selectors_mut(f);
            }
            Effect::IfElse {
                test,
                then,
                otherwise,
            } => {
                test.selectors_mut(f);
                then.selectors_mut(f);
                otherwise.selectors_mut(f);
            }
            Effect::RollDice(roll) => {
                if let Some(count) = &mut roll.tally {
                    count.selectors_mut(f);
                }
                roll.modifier.selectors_mut(f);
                for e in roll
                    .rows
                    .iter_mut()
                    .map(|r| &mut r.effect)
                    .chain(roll.otherwise.as_deref_mut())
                    .chain(roll.then.as_deref_mut())
                {
                    e.selectors_mut(f);
                }
            }
            Effect::ChooseCoinCount {
                won: won_or_heads,
                lost: lost_or_tails,
                ..
            }
            | Effect::FlipCoin {
                won_or_heads,
                lost_or_tails,
                ..
            } => {
                won_or_heads.selectors_mut(f);
                lost_or_tails.selectors_mut(f);
            }
            Effect::FlipUntilStop(options) | Effect::ChooseOne { options, .. } => {
                options.iter_mut().for_each(|e| e.selectors_mut(f))
            }
            Effect::PayForEachCounter {
                cost: c, unpaid, ..
            } => {
                cost(c, f);
                unpaid.selectors_mut(f);
            }
            Effect::EachMayDiscardToDraw {
                on_match: first,
                on_other: then,
                ..
            }
            | Effect::IfDone { first, then } => {
                first.selectors_mut(f);
                then.selectors_mut(f);
            }
            Effect::Pay {
                cost: c,
                paid,
                unpaid,
                ..
            } => {
                cost(c, f);
                paid.selectors_mut(f);
                unpaid.selectors_mut(f);
            }
            Effect::DealDamage { amount, .. }
            | Effect::DamageRandomOpponentOrWalker(amount)
            | Effect::PreventNextCounted { amount, .. }
            | Effect::Draw { amount, .. }
            | Effect::GainLife { amount, .. }
            | Effect::NamedCombatLifeLoss { amount, .. }
            | Effect::LoseLife { amount, .. }
            | Effect::SetLife { amount, .. }
            | Effect::DamageEachPlayer { amount }
            | Effect::Mill { amount, .. }
            | Effect::SetX(amount)
            | Effect::Discover(amount)
            | Effect::ProliferateTimes(amount)
            | Effect::Scry { amount, .. }
            | Effect::Surveil { amount, .. }
            | Effect::Manifest { amount, .. }
            | Effect::AddMana { amount, .. }
            | Effect::ChooseManaFor { amount, .. }
            | Effect::AddManaOf { amount, .. }
            | Effect::AddManaCombination { amount, .. }
            | Effect::DrawUpTo { amount, .. }
            | Effect::ExtraPhases { count: amount, .. }
            | Effect::ExtraTurns { count: amount, .. }
            | Effect::Incubate { count: amount, .. }
            | Effect::Investigate { count: amount, .. }
            | Effect::Explore { count: amount, .. }
            | Effect::Connive { count: amount, .. }
            | Effect::Amass { count: amount, .. }
            | Effect::EmpowerJace { count: amount, .. }
            | Effect::OfferTokens { count: amount, .. }
            | Effect::CreateToken { count: amount, .. }
            | Effect::CreateTappedToken { count: amount, .. }
            | Effect::CreateAttackingToken { count: amount, .. }
            | Effect::Monstrosity(amount)
            | Effect::DistributeCounters { count: amount, .. }
            | Effect::Bolster(amount)
            | Effect::Endure { count: amount, .. }
            | Effect::PutCounters { count: amount, .. }
            | Effect::PlayerCounters { count: amount, .. } => amount.selectors_mut(f),
            Effect::ChooseOpponent(OpponentAction::ShareTokens(make)) => make.selectors_mut(f),
            Effect::CreateSizedToken { count, stats, .. } => {
                count.selectors_mut(f);
                stats.0.selectors_mut(f);
                stats.1.selectors_mut(f);
            }
            Effect::DivideRevealed { count, .. } | Effect::ExileTop { count, .. } => {
                count.selectors_mut(f)
            }
            Effect::PlayNow { from, spells, .. } => {
                spells.iter_mut().for_each(&mut *f);
                if let PlaySource::Zone { cards, .. } = from {
                    cards.iter_mut().for_each(f);
                }
            }
            Effect::DestroyMatching { what, .. } => what.iter_mut().for_each(f),
            Effect::MatchingSacrifices { .. } => {}
            Effect::SacrificeAll(cards)
            | Effect::OpponentsSacrificeOrDiscard(cards)
            | Effect::OpponentsLoseWithout(cards) => cards.iter_mut().for_each(f),
            Effect::SacrificeChoice { cards, amount, .. } => {
                cards.iter_mut().for_each(&mut *f);
                if let Some(a) = amount {
                    a.selectors_mut(f);
                }
            }
            Effect::DestroyRandomFromOpponents(s)
            | Effect::DestroyOnTails(s)
            | Effect::DestroyAll(s)
            | Effect::DestroyByCombatHistory(s)
            | Effect::ChooseForKeywords { what: s, .. }
            | Effect::ChooseForCombat { what: s, .. }
            | Effect::ChooseDamageRedirect { what: s, .. }
            | Effect::ChooseCounterRecipient { what: s, .. }
            | Effect::ChooseCounterRecipients { what: s, .. }
            | Effect::ChooseCountersFromExile { what: s, .. }
            | Effect::ChooseTurnUp { what: s, .. }
            | Effect::TransformMatching { what: s, .. }
            | Effect::TransformAny(s)
            | Effect::ExploreAll(s)
            | Effect::AttachEquipmentToChosen(s)
            | Effect::CopyMatching { affected: s, .. }
            | Effect::OwnersChooseLibraryEnds(s)
            | Effect::TapAll(s)
            | Effect::TapTriggeringPlayersGroup(s)
            | Effect::ExileThenProtect(s)
            | Effect::TradeControlForTurn { what: s, .. }
            | Effect::TapControlled { what: s, .. }
            | Effect::UntapAll(s)
            | Effect::AmassedPowerDamage(s)
            | Effect::UntapDeclared(s)
            | Effect::UntapIncludingSource(s)
            | Effect::RegenerateAll(s)
            | Effect::GoadAll(s)
            | Effect::PhaseOutAll(s) => f(s),
            Effect::UntapAndPhaseUntilSourceLeaves { affected, .. } => f(affected),
            Effect::DamageByEach { sources, .. } => f(sources),
            Effect::DamageEach { each, amount } => {
                f(each);
                amount.selectors_mut(f);
            }
            Effect::Sacrifice { what, amount, .. }
            | Effect::OpponentsSacrificeOrLose { what, amount }
            | Effect::UntapChosen {
                what,
                count: amount,
                ..
            }
            | Effect::PutCountersAll {
                what,
                count: amount,
                ..
            } => {
                f(what);
                amount.selectors_mut(f);
            }
            Effect::MarkCounterRecipients { each, .. } => {
                if let Some(what) = each {
                    f(what);
                }
            }
            Effect::PutCountersPerCreature { what, .. }
            | Effect::DoubleCountersAll { what, .. } => f(what),
            Effect::MoveCounters { route, .. } => match route {
                CounterRoute::Between { .. } => {}
                CounterRoute::Gather { from, .. } => f(from),
                CounterRoute::Distribute { to, .. } => f(to),
            },
            Effect::RemoveCounters { from, count, .. } => {
                if let CounterSubject::Each(s) = from {
                    f(s);
                }
                if let Some(a) = count {
                    a.selectors_mut(f);
                }
            }
            Effect::Discard {
                amount,
                cards,
                unless,
                ..
            } => {
                unless.iter_mut().for_each(&mut *f);
                cards.iter_mut().for_each(&mut *f);
                amount.selectors_mut(f);
            }
            Effect::PutMilledPermanent(cards)
            | Effect::PutMilledPermanents { cards, .. }
            | Effect::PutAnyMilledTapped(cards)
            | Effect::RecoverAnyMilled(cards)
            | Effect::RecoverAllMilled(cards)
            | Effect::RecoverMilled { cards, .. }
            | Effect::DiscardHand { cards, .. } => cards.iter_mut().for_each(&mut *f),
            Effect::PrivateDig { count, .. } => count.selectors_mut(f),
            Effect::Dig {
                cards,
                count,
                take: Take::Variable { number, .. },
                ..
            } => {
                cards.iter_mut().for_each(&mut *f);
                count.selectors_mut(f);
                number.selectors_mut(f);
            }
            Effect::ChooseCards { cards, count, .. } | Effect::Dig { cards, count, .. } => {
                cards.iter_mut().for_each(&mut *f);
                count.selectors_mut(f);
            }
            Effect::DestroyCreaturesByStat(test) => test.count.selectors_mut(f),
            Effect::MoveAll { cards, stat, .. } => {
                cards.iter_mut().for_each(&mut *f);
                if let Some(test) = stat {
                    test.count.selectors_mut(f);
                }
            }
            Effect::CopyPermanent { what, count, .. } => {
                if let CopyWhat::Each(s)
                | CopyWhat::ChooseDifferentNames(s)
                | CopyWhat::Choose(s)
                | CopyWhat::EachOfPlayer { what: s, .. } = what
                {
                    f(s);
                }
                count.selectors_mut(f);
            }
            // (The delayed ability's own text is an ability of the card: not here.)
            Effect::DelayedTrigger { amount, .. } => {
                if let Some(a) = amount {
                    a.selectors_mut(f);
                }
            }
            Effect::Backup {
                grants: effects, ..
            }
            | Effect::Apply { effects, .. }
            | Effect::ApplyWithSharedType(effects)
            | Effect::ApplyWithinTargetPower(effects)
            | Effect::ApplyUntil { effects, .. } => parts(effects, f),
            Effect::ApplyAllUntil {
                affected, effects, ..
            }
            | Effect::ApplyAll {
                affected, effects, ..
            }
            | Effect::ApplyControlled {
                affected, effects, ..
            } => {
                f(affected);
                parts(effects, f);
            }
            Effect::DoubleCounters { .. }
            | Effect::ReturnWithFewerCounters(_)
            | Effect::ReturnWithTypeCounters
            | Effect::ReturnWithCounterIf { .. }
            | Effect::ReturnTargetWithCounterIf { .. }
            | Effect::PutDepartedCounters { .. }
            | Effect::DistributeDepartedCounters(_)
            | Effect::PutSourceCounters { .. }
            | Effect::AttachOneEquipment { .. }
            | Effect::AttachNotedEquipment(_)
            | Effect::AttachToControlledCreature
            | Effect::AttachToAnotherOpponent
            | Effect::ReturnAurasOnCreatures
            | Effect::ReturnAnimated { .. }
            | Effect::DoublePlayerCounters { .. }
            | Effect::Counter { .. }
            | Effect::ExileSpellForLinkedCast
            | Effect::ExileSpellForSharedType
            | Effect::CounterWithCommanderBonus { .. }
            | Effect::CounterDifferent
            | Effect::CounterAndDestroySource { .. }
            | Effect::CounterAndSuppress
            | Effect::CounterToBattlefieldIf(_)
            | Effect::CounterAndPreventActivations { .. }
            | Effect::CounterTo { .. }
            | Effect::GiveControlToTriggeringPlayer
            | Effect::LendToTriggeringPlayer
            | Effect::DragonCountersByColor
            | Effect::TakeFromNeighbor
            | Effect::GiveControlToNeighbor { .. }
            | Effect::BorrowOpponentCreatures { .. }
            | Effect::GainTargetPlayersCreatures(_)
            | Effect::GiveTargetPermanent
            | Effect::GiveControlToTarget(_)
            | Effect::ReturnAttachedToHost
            | Effect::ReturnWithAttachments
            | Effect::ReturnAuraOnEntrant
            | Effect::ReturnAuraOnTarget
            | Effect::ReturnDepartedAura
            | Effect::ExileWithSuspend { .. }
            | Effect::UnattachAndGrant(_)
            | Effect::LendEquippedCreature
            | Effect::TriggeringPlayerPutsCounters { .. }
            | Effect::ChooseOpponent(_)
            | Effect::EachPlayer(_)
            | Effect::Destroy { .. }
            | Effect::RemoveWithSameName { .. }
            | Effect::ReturnToCommand { .. }
            | Effect::ReturnToHand { .. }
            | Effect::Exploit
            | Effect::Extort
            | Effect::Encore
            | Effect::Myriad
            | Effect::CreateAttackersPerOpponent { .. }
            | Effect::Fabricate(_)
            | Effect::Soulbond
            | Effect::SolveCase
            | Effect::Embalm
            | Effect::EmbalmAtManaCost
            | Effect::Eternalize
            | Effect::ChooseMarkedExile(_)
            | Effect::ChooseLinkedCard
            | Effect::ChooseLinkedCreatureForX
            | Effect::ChooseExiledForPlay
            | Effect::RevealHandOrTop
            | Effect::PutOneExiledLand
            | Effect::PutExiledPermanents(_)
            | Effect::PutExiledLands { .. }
            | Effect::PayForDrawn { .. }
            | Effect::GoadCreatures(_)
            | Effect::PhaseOutCreatures(_)
            | Effect::ExileExceptConvokerTypes { .. }
            | Effect::ConniveConvokers
            | Effect::ChooseWeakerAttackerForKeywords(_)
            | Effect::ConniveThenPhase
            | Effect::Recruit
            | Effect::OpponentsSacrificeStrongest
            | Effect::ReturnOpponentsGreatestManaCreatures
            | Effect::OpponentsExileStrongest
            | Effect::DamageByExiledPower
            | Effect::OpponentsWhoLostLifeSacrificeStrongest
            | Effect::MatchDefenderHandOrPutCreature
            | Effect::DefendingPlayerSacrificesWeakest
            | Effect::TargetedSacrificeStrongest
            | Effect::DrawForEachDrawingOpponent
            | Effect::DrawForCardsDrawn
            | Effect::DrawWithDamageControllers(_)
            | Effect::RevealDrawForAttacker
            | Effect::RevealDrawRemoveCounters(_)
            | Effect::DrawThenCountOnSource(_)
            | Effect::SacrificePile
            | Effect::OpponentsDivideCreatures
            | Effect::RevealPiles(_)
            | Effect::ExilePiles { .. }
            | Effect::PrivatePiles { .. }
            | Effect::AssignFoundLand
            | Effect::DivideSearch { .. }
            | Effect::TapThenPayEnergyToStun
            | Effect::SpendEnergy(_)
            | Effect::LifeRoundsForTokens { .. }
            | Effect::PayEnergyForToken { .. }
            | Effect::AddLoreToCopies { .. }
            | Effect::PayToLook
            | Effect::PayForLifeGainDraw
            | Effect::PayManaForDraw(_)
            | Effect::OfferTopForDamage
            | Effect::OpponentsPayLifeToExileTop
            | Effect::PayLifeForDraw
            | Effect::DamagePlayerAndPermanents { .. }
            | Effect::RollPlanarDie
            | Effect::EachCreatureDamagesController(_)
            | Effect::DestroyStronger { .. }
            | Effect::ChooseCreatureAndModifyOthers { .. }
            | Effect::DestroyWeaker
            | Effect::ChooseColorEvasion { .. }
            | Effect::AirbendOtherCreatures { .. }
            | Effect::CreatureDamagesOthers { .. }
            | Effect::RecoverRandomGraveyard
            | Effect::RandomHandCard { .. }
            | Effect::LookAt { .. }
            | Effect::Ninjutsu
            | Effect::SetClassLevel(_)
            | Effect::Saddle
            | Effect::Adapt(_)
            | Effect::AllowNextAdapt
            | Effect::Station { .. }
            | Effect::Divide { .. }
            | Effect::Fight { .. }
            | Effect::ExchangeControl { .. }
            | Effect::SacrificeTargetOrDamage { .. }
            | Effect::ExchangeOrSacrifice
            | Effect::ExchangeForEnergy { .. }
            | Effect::ReturnForEnergy { .. }
            | Effect::PreventNext { .. }
            | Effect::Airbend { .. }
            | Effect::ExileByReveal(_)
            | Effect::Exile { .. }
            | Effect::ExileUntilTargetLeaves
            | Effect::ExileUntilOpponentMonarch
            | Effect::ExileUntilSourceLeaves { .. }
            | Effect::ExileGraveyard { .. }
            | Effect::ExileTopAndRandom
            | Effect::ExileTopForTargetDamage
            | Effect::ExileCreatureAndGraveyard { .. }
            | Effect::ReanimateAura { .. }
            | Effect::ReturnToBattlefield { .. }
            | Effect::SacrificeAndReturn
            | Effect::TakeInitiative { .. }
            | Effect::GainTargetActivations
            | Effect::GainCastActivations
            | Effect::SacrificeUnlessEnergy
            | Effect::ChangeDayNight(_)
            | Effect::VentureUndercity
            | Effect::Venture
            | Effect::DungeonAction(_)
            | Effect::ExileExceptChosenColors
            | Effect::ReturnFaceDownForest { .. }
            | Effect::ReturnThisCardFaceDown
            | Effect::ReturnThenShuffleNonlands
            | Effect::ShuffleTargetPlayersCards
            | Effect::RandomMissingCounter(_)
            | Effect::PutChosenCounter { .. }
            | Effect::AddExistingCounter { .. }
            | Effect::CreateGoadedTokens { .. }
            | Effect::DrawIfMaintainedLife
            | Effect::TimeTravel
            | Effect::ShuffleOwnedPermanents
            | Effect::NameSticker(_)
            | Effect::AdjustCounters { .. }
            | Effect::AdjustTargetCounter(_)
            | Effect::ExchangeLifeWithStat { .. }
            | Effect::ExchangeLifeTotals(_)
            | Effect::OpponentsChoose(_)
            | Effect::Tap { .. }
            | Effect::Untap { .. }
            | Effect::TapOrUntap { .. }
            | Effect::TapTargetsByControl { .. }
            | Effect::SacrificeThis
            | Effect::ReturnAllWithChanges { .. }
            | Effect::ReturnDestroyedCreatures { .. }
            | Effect::ReturnDestroyedTargets
            | Effect::OpponentsExileHandOrPermanent
            | Effect::DiscardOrSacrificeWithDefender
            | Effect::AttachAllControlledEquipment
            | Effect::ReassignAttachments
            | Effect::AttachAny { .. }
            | Effect::AttachThis { .. }
            | Effect::EquipPlaneswalker
            | Effect::SacrificeDealerForKin
            | Effect::PayToCopyHost { .. }
            | Effect::ReselectAttack
            | Effect::ThisExiledCardAttacks
            | Effect::ExileThenCopies
            | Effect::MayExileCombatPartner
            | Effect::ExileForOwnerToken
            | Effect::GoadWhileCounter { .. }
            | Effect::KeepCreatureWithVow { .. }
            | Effect::KeepByType(_)
            | Effect::TokenUnlessSacrifice { .. }
            | Effect::LinkedOwnersManifestDread
            | Effect::LinkedOwnerTokens { .. }
            | Effect::ExileForPowerTokens { .. }
            | Effect::RevealByType { .. }
            | Effect::LookThenSacrifice { .. }
            | Effect::Parley(_)
            | Effect::RevealPair
            | Effect::LibraryCast(_)
            | Effect::ExileForCast(_)
            | Effect::PeekLandOrHand { .. }
            | Effect::PeekTakeOrLeave { .. }
            | Effect::RevealForMana { .. }
            | Effect::EachMayChoose(_)
            | Effect::KeepSome(_)
            | Effect::PayXLifeToKeep(_)
            | Effect::ExchangeHandTop
            | Effect::TokenWithDepartedCounters { .. }
            | Effect::TokenThenMill { .. }
            | Effect::TokenForExileCost { .. }
            | Effect::BeholdForToken { .. }
            | Effect::RemoveCountersForPower
            | Effect::BeholdUntapFound(_)
            | Effect::ExileTopForToken { .. }
            | Effect::CloakForExiled
            | Effect::AttackRandomNewOpponent
            | Effect::TokensForMoved { .. }
            | Effect::DistributeBenefits { .. }
            | Effect::CreateBlockingToken { .. }
            | Effect::TokenFights { .. }
            | Effect::CreateAuraToken { .. }
            | Effect::Attach { .. }
            | Effect::PutInto { .. }
            | Effect::PutBelowByRoll(_)
            | Effect::ThisSpellTo { .. }
            | Effect::ExileResolvingSpell
            | Effect::ThisSpellToLibrary { .. }
            | Effect::ThisSpellToTransformed { .. }
            | Effect::ThisSpellToExileWithTime(_)
            | Effect::RingTempts
            | Effect::ExileToHandDamage { .. }
            | Effect::ExileUntilDuplicate
            | Effect::ExileToPermanents
            | Effect::ExileThroughType(_)
            | Effect::ExileToManaValue(_)
            | Effect::OpponentsExileToManaValue(_)
            | Effect::RestrictHighestLifeBlocks { .. }
            | Effect::RestrictDamagedPlayer { .. }
            | Effect::ForbidDamagedLifeGain { .. }
            | Effect::ScaleDamageToRecipient { .. }
            | Effect::DamageOpponentsAndGain(_)
            | Effect::ControlNextCombat { .. }
            | Effect::ControlNextTurn { .. }
            | Effect::EachMayDrawExceptCaster
            | Effect::AttackRolls { .. }
            | Effect::EachMayDrawWithRestriction { .. }
            | Effect::EachMayDrawAndGain { .. }
            | Effect::EachMayRedrawByCommanderValue
            | Effect::EachMayRedraw { .. }
            | Effect::EachMayRedrawAndDamage { .. }
            | Effect::MayReturnSharingPermanentType
            | Effect::ChooseSweepNumber { .. }
            | Effect::FriendOrFoe(_)
            | Effect::SecretNumbers { .. }
            | Effect::DiscardUpTo { .. }
            | Effect::IncreaseSpeed
            | Effect::MeldAttacking(_)
            | Effect::Meld { .. }
            | Effect::RepeatMillForColor { .. }
            | Effect::RepeatTokenMill { .. }
            | Effect::RepeatDoublePower
            | Effect::RepeatExileReturn
            | Effect::ExchangeArtifact
            | Effect::RepeatLandDraw { .. }
            | Effect::RepeatLook { .. }
            | Effect::RepeatExileCast { .. }
            | Effect::RepeatRevealLoss
            | Effect::ExileThenRevealNamed(_)
            | Effect::SearchNamedCards(_)
            | Effect::SearchNamedAndDraw(_)
            | Effect::SearchGraveyardName
            | Effect::DiscoverForTokens { .. }
            | Effect::TargetOwnerDiscovers
            | Effect::ReturnFromExileAndDraw(_)
            | Effect::OfferLandSearch
            | Effect::SearchForExiledCreatures
            | Effect::RevealCreaturePerExile
            | Effect::SearchWhileBehind(_)
            | Effect::MillEach(_)
            | Effect::CastDefeated
            | Effect::VillainousExile { .. }
            | Effect::VillainousChoice(_)
            | Effect::CastExiledNonlands
            | Effect::CastOpponentsExiledNonlands
            | Effect::CastOtherExiled(_)
            | Effect::PaymentsPerCounter { .. }
            | Effect::RepeatedPayments { .. }
            | Effect::DoubleSpellX
            | Effect::Vote(_)
            | Effect::OpponentsDiscardOrLose { .. }
            | Effect::LossUnlessPayment { .. }
            | Effect::DrawUnlessPayment { .. }
            | Effect::SacrificeToTap { .. }
            | Effect::DiscardOrSacrificeToDraw { .. }
            | Effect::GainControlOfCastTargets
            | Effect::Renown(_)
            | Effect::TurnFaceUp { .. }
            | Effect::TurnFaceDown { .. }
            | Effect::FaceDownLibraryEntry { .. }
            | Effect::OpponentsCreateCopies { .. }
            | Effect::UnattachedDamageAndReturn(_)
            | Effect::ChangeTypeWord { .. }
            | Effect::Unattach { .. }
            | Effect::Transform { .. }
            | Effect::ControllerSacrificesThis
            | Effect::ControllerSacrifices { .. }
            | Effect::Proliferate
            | Effect::ProliferateThenPhase
            | Effect::Harness
            | Effect::Reconfigure { .. }
            | Effect::SearchExilePlay { .. }
            | Effect::BargainSearch { .. }
            | Effect::NextFlash { .. }
            | Effect::NextCascade { .. }
            | Effect::NextCascadeAndMayPlaneswalk { .. }
            | Effect::NextTapPayment { .. }
            | Effect::ProtectNextSpell { .. }
            | Effect::ProtectSpell { .. }
            | Effect::Blight { .. }
            | Effect::Shuffle { .. }
            | Effect::PutLinkedCreature
            | Effect::PutLinkedCreatureWithCounters { .. }
            | Effect::LinkedOthersToGraveyards
            | Effect::LinkedToGraveyards
            | Effect::LinkedToHands
            | Effect::ReturnWithLinkedCards
            | Effect::LinkedGroupToHands
            | Effect::RandomLinkedEntry
            | Effect::LinkedToBattlefield { .. }
            | Effect::ShuffleSourceAndGraveyard
            | Effect::ShuffleHandAndGraveyard { .. }
            | Effect::Regenerate { .. }
            | Effect::DivideThree(_)
            | Effect::RedirectCombat
            | Effect::RemoveFromCombat { .. }
            | Effect::RequireBlock { .. }
            | Effect::Goad { .. }
            | Effect::Suspect { .. }
            | Effect::GoadSuspected
            | Effect::GainGoadedOrSuspected
            | Effect::EachMayPutLand
            | Effect::ExileOpponentsTopPrivately
            | Effect::ExileLinkedPrivateTop
            | Effect::OfferTargetExileForLands
            | Effect::DamageChosenCreatureOrPlayer(_)
            | Effect::ExtraLoyaltyUses(_)
            | Effect::PhaseUntilSourceLeaves { .. }
            | Effect::PhaseOut { .. }
            | Effect::ChangeDoor { .. }
            | Effect::ChangeTargets { .. }
            | Effect::ReflectNext
            | Effect::RedirectToSource { .. }
            | Effect::SourceControlLasting { .. }
            | Effect::CombatLasting { .. }
            | Effect::Lasting { .. }
            | Effect::Emblem { .. }
            | Effect::EachOpponentEmblem { .. }
            | Effect::TargetOpponentEmblem { .. }
            | Effect::BecomeMonarch { .. }
            | Effect::Madness
            | Effect::Miracle
            | Effect::Prepare { .. }
            | Effect::WarpExile { .. }
            | Effect::UntilCastLandMana { .. }
            | Effect::GrantCreatureGraveyardCasts(_)
            | Effect::GrantGraveyardPlays { .. }
            | Effect::GrantFlashback { .. }
            | Effect::Hideaway(_)
            | Effect::SearchExileRest { .. }
            | Effect::ExileBottom { .. }
            | Effect::ExileCorruptedTops
            | Effect::ExileHandsFaceDown
            | Effect::ExileTopFaceDown
            | Effect::ExileDamagedTop
            | Effect::CopyOtherSpellTarget
            | Effect::ExileLibrariesFaceDown { .. }
            | Effect::ExchangeAndRetargetSpell
            | Effect::ExchangeSpellAndCreature
            | Effect::GainAndRetargetSpell { .. }
            | Effect::GainCopyAndReselectSpell
            | Effect::OwnerCastNoted { .. }
            | Effect::RestrictReturnedName { .. }
            | Effect::DivideXEvenly
            | Effect::ReplaceNextDraw { .. }
            | Effect::PlayerLasting { .. }
            | Effect::PlotNoted
            | Effect::Suspend { .. }
            | Effect::Cascade
            | Effect::LoseGame { .. }
            | Effect::WinGame { .. }
            | Effect::GoadForPower
            | Effect::FlipForLife
            | Effect::RestartWithLinkedPermanents
            | Effect::EndCombatPhase
            | Effect::EndTurn { .. }
            | Effect::PayOrLose(_)
            | Effect::Choose(_)
            | Effect::ReturnChosenTypes
            | Effect::BecomeCastSpell
            | Effect::BecomeCopyUntilYourTurn { .. }
            | Effect::BecomeCopy { .. }
            | Effect::ShareKeywords { .. }
            | Effect::TriggeringPlayerSacrifices
            | Effect::EvolveCounter
            | Effect::NoteActivationMana
            | Effect::OfferSpellCopies
            | Effect::CounterStack { .. }
            | Effect::CounterUnlessEachPaid(_)
            | Effect::ExileOtherSpells
            | Effect::CopyControlledStack { .. }
            | Effect::CopySpellTargetingSource
            | Effect::CopySpellWithHaste
            | Effect::CopyTargetedSpells
            | Effect::SacrificeIt { .. } => {}
            Effect::CopySpellForEach { affected, .. } => f(affected),
            Effect::CopySpell { count, .. } => count.selectors_mut(f),
            Effect::CounterIt { .. }
            | Effect::RevealAndCounterMatch
            | Effect::RevealTopForDraw(_)
            | Effect::RevealCreatureForLife
            | Effect::ChooseCommanderManaValue
            | Effect::JoinForces => {}
            Effect::DigUntil { until, count, .. } => {
                for s in until {
                    f(s);
                }
                count.selectors_mut(f);
            }
        }
    }

    /// Does any selector of the instruction refer to a choice ("of the chosen type")?
    pub fn refers_to_chosen(&self) -> bool {
        let mut found = false;
        self.clone()
            .selectors_mut(&mut |s| found |= s.chosen.is_some());
        found
    }
}

impl ContinuousEffect {
    /// CR 608.2h. Every target gets the same stat change,
    /// computed once when the continuous effect begins.
    pub fn shared_stat_change(&self) -> bool {
        match self {
            Self::ModifyPT(..) => true,
            Self::ModifyPTBy { power, toughness } => [power, toughness]
                .iter()
                .all(|s| matches!(s.amount, Amount::X | Amount::HandSize | Amount::Fixed(_))),
            _ => false,
        }
    }

    /// CR 205.3, 301.5. A Treasure is already an artifact. A static
    /// ability can add just Equipment before granting a host bonus.
    pub fn equips_group(&self, affected: &Affected) -> bool {
        matches!(affected, Affected::All(s) if s.types==[CardType::Artifact] || s.subtypes==["Treasure"])
            && matches!(self, Self::AddTypes{card_types,subtypes,land_types}
                if card_types.is_empty() && land_types.is_empty() && subtypes==&["Equipment"])
    }

    /// CR 301.5. This type change supplies both the card type and subtype.
    pub fn makes_equipment(&self) -> bool {
        matches!(self,
            Self::AddTypes { card_types, subtypes, .. } | Self::SetTypes { card_types, subtypes }
                if card_types.contains(&CardType::Artifact) && subtypes.iter().any(|s| s == "Equipment"))
    }

    /// The selectors of the amounts in it ("+1/+1 for each Elf you control").
    pub fn selectors_mut(&mut self, f: &mut dyn FnMut(&mut Selector)) {
        match self {
            ContinuousEffect::ModifyPTBy { power, toughness } => {
                power.amount.selectors_mut(f);
                toughness.amount.selectors_mut(f);
            }
            ContinuousEffect::SetPTBy { power, toughness }
            | ContinuousEffect::SetBasePT { power, toughness } => {
                for a in [power, toughness].into_iter().flatten() {
                    a.selectors_mut(f);
                }
            }
            _ => {}
        }
    }
}

impl Amount {
    /// CR 107.1b, 301.5a,d. At most one creature is equipped.
    /// The ordinary power total clamps negatives and an empty
    /// set to zero and works regardless of who controls the host.
    pub fn equipped_power() -> Self {
        Self::TotalPower(Selector {
            types: alloc::vec![CardType::Creature],
            attachment: Some(AttachmentFilter::Host),
            ..Selector::default()
        })
    }

    /// CR 400.3, 608.2i. Owner determines whose zones these are.
    /// The origins are disjoint, so one entry satisfies at most one
    /// alternative, and an additional entry counts independently.
    pub fn graveyard_from_hand_or_library() -> Self {
        Self::EnteredThisTurn {
            to: AffectZone::Graveyard,
            from: None,
            what: [AffectZone::Hand, AffectZone::Library]
                .into_iter()
                .map(|from| Selector {
                    owner: Who::You,
                    token: Some(false),
                    entered: Some(Entered::ThisTurnFrom(from)),
                    ..Selector::default()
                })
                .collect(),
        }
    }

    /// D-1020. Every alternative must refer exclusively to the
    /// reference player's permanents or graveyard cards.
    pub fn is_target_player_count(&self) -> bool {
        let ours = |s: &Selector| {
            s.controller == Who::You
                && s.owner == Who::Any
                && s.one_of.is_empty()
                && s.noted.is_none()
        };
        let count = match self {
            Amount::Calc(base, Calc::Times(1..)) => base.as_ref(),
            other => other,
        };
        match count {
            Amount::Count(s) => ours(s),
            Amount::CardsIn {
                zone: CardZone::Graveyard,
                cards,
            } => !cards.is_empty() && cards.iter().all(ours),
            _ => false,
        }
    }

    /// The selectors of what it counts.
    pub fn selectors_mut(&mut self, f: &mut dyn FnMut(&mut Selector)) {
        match self {
            Amount::Count(s)
            | Amount::CreaturesRelativeToTrigger { of: s, .. }
            | Amount::TotalPower(s)
            | Amount::Among { of: s, .. }
            | Amount::FewestControlled { of: s, .. }
            | Amount::MostControlled { of: s, .. }
            | Amount::BattlefieldAndGraveyards(s)
            | Amount::Greatest { of: s, .. } => f(s),
            Amount::CountPair { filters, .. } | Amount::ExtremeCountPair { filters, .. } => {
                filters.iter_mut().for_each(f)
            }
            Amount::CardsIn { cards, .. }
            | Amount::InGraveyards { cards, .. }
            | Amount::TriggeringMatches { matches: cards, .. }
            | Amount::Noted(cards) => cards.iter_mut().for_each(f),
            Amount::EnteredThisTurn { what, .. } | Amount::CastThisTurn { spells: what, .. } => {
                what.iter_mut().for_each(f)
            }
            Amount::Calc(base, _)
            | Amount::PerPlayer(base)
            | Amount::AtCast(base)
            | Amount::ForTargetedPlayer(base) => base.selectors_mut(f),
            Amount::IfAtLeast { test, .. } | Amount::IfCastFrom { then: test, .. } => {
                test.selectors_mut(f)
            }
            Amount::Fixed(_)
            | Amount::TriggeringPower
            | Amount::AmassedPower
            | Amount::TriggeringToughness
            | Amount::EnteringStatDifference
            | Amount::EnteringManaValue
            | Amount::DeclaredGroupPower { .. }
            | Amount::DyingGroupPower
            | Amount::TargetLands(_)
            | Amount::TappedByHostController(_)
            | Amount::ControlledByTargets(_)
            | Amount::X
            | Amount::RingBearerPower
            | Amount::SourcePower
            | Amount::TimesMutated
            | Amount::PaidDiscard(_)
            | Amount::PaidCounterGroups(_)
            | Amount::YourSacrificedToughness
            | Amount::SacrificedPower
            | Amount::PaidSacrifice(_)
            | Amount::SourceToughness
            | Amount::GraveyardArrivalTypes
            | Amount::OtherEntrantsThisTurn(_)
            | Amount::SourceDamageByYouThisTurn
            | Amount::SourceDamageReceivedThisTurn
            | Amount::Domain
            | Amount::Party
            | Amount::ControlsLands(_)
            | Amount::GreatestCommanderManaValue
            | Amount::GreatestCommanderInPlayOrCommand
            | Amount::GreatestExileManaValue
            | Amount::Devotion(_)
            | Amount::HandSize
            | Amount::LifeTotal
            | Amount::AllUnspentMana
            | Amount::UnspentMana(_)
            | Amount::TriggeringAmount
            | Amount::DepartedAurasYouControlled
            | Amount::DepartedCounters(_)
            | Amount::TriggeringPlayerSpellCount
            | Amount::TriggeringSpellManaSpent
            | Amount::TriggeringPlayerLifeShortfall(_)
            | Amount::TriggeringPlayerCounters(_)
            | Amount::TriggeringSpellManaShortfall
            | Amount::TriggeringSpellConverge
            | Amount::TriggeringCommanderCasts
            | Amount::TriggeringSpellManaValue
            | Amount::TriggeringSpellX
            | Amount::TriggeringSpellColors
            | Amount::Players(_)
            | Amount::LifeAmong { .. }
            | Amount::ActivationManaFrom(_)
            | Amount::CastSnowMana
            | Amount::ManaSpentOnTarget(_)
            | Amount::OfTarget { .. }
            | Amount::TargetManaTotal
            | Amount::TargetPowerExcess { .. }
            | Amount::CountersOnTarget { .. }
            | Amount::TargetPlayerDamage
            | Amount::TargetPlayerLifeLost
            | Amount::TargetPlayerDiscards
            | Amount::DrawnBy(_)
            | Amount::HandOf(_)
            | Amount::LibraryOf(_)
            | Amount::LifeOf(_)
            | Amount::NotedTotal(_)
            | Amount::GreatestManaValueDiscarded
            | Amount::GreatestPowerSacrificed
            | Amount::GreatestPowerExiled
            | Amount::NotedMostOfOnePlayer
            | Amount::NotedExiledPermanents
            | Amount::NotedInGraveyard(_)
            | Amount::SourceEnteredThisTurn(_)
            | Amount::DistinctTypesDiscarded
            | Amount::OpponentsUnableToDiscard
            | Amount::PerCardStillExiled(_)
            | Amount::Outcome(_)
            | Amount::LifeLostThisWay
            | Amount::CountersOnThis(_)
            | Amount::AllCountersOnThis
            | Amount::CounterKindsOnThis
            | Amount::Monarch(_)
            | Amount::TemptationsAsBearer
            | Amount::HaveRingBearer
            | Amount::CitysBlessing
            | Amount::EnduringStory
            | Amount::AllAttackersDeclared
            | Amount::CastTotalManaSpent
            | Amount::Converge
            | Amount::CastManaType(_)
            | Amount::AttackersDeclared
            | Amount::NoncombatDamageOfColor(_)
            | Amount::MaxOpponentDamageThisTurn
            | Amount::DamageToOpponents
            | Amount::NoncombatDamageToOpponents
            | Amount::LifeThisTurn { .. }
            | Amount::PlayersWhoLost
            | Amount::PlayersWhoLostLife
            | Amount::PlayersWithGraveyardAtLeast(_)
            | Amount::OpponentsWhoLostLife
            | Amount::OpponentsWithLessLife
            | Amount::EnergyRemovedThisTurn
            | Amount::DescentsThisTurn
            | Amount::CountersPlacedThisTurn(_)
            | Amount::ResolvedThisTurn
            | Amount::ChosenGraveyardSize
            | Amount::LargestGraveyard(_)
            | Amount::LargestHand(_)
            | Amount::MostDrawnThisTurn(_)
            | Amount::OpponentsDealtCombatDamage
            | Amount::OpponentsWithLargerHands
            | Amount::PlayersWithHandAtMost(_)
            | Amount::OpponentsWithHandAtMost(_)
            | Amount::PlaneswalkerActivationsThisTurn
            | Amount::SacrificedThisTurn(_)
            | Amount::AllSacrificedThisTurn(_)
            | Amount::DiscardsThisTurn(_)
            | Amount::PlayersWhoDiscardedThisTurn
            | Amount::OpponentDrawsThisTurn
            | Amount::LifeBelowStarting
            | Amount::CommanderCasts
            | Amount::LinkedCardsManaValue
            | Amount::CastThisTurnFrom(_)
            | Amount::LinkedCardCount
            | Amount::OpponentsWithDraws(_)
            | Amount::OpponentsWithLandEntries(_)
            | Amount::OpponentsAttackedThisCombat
            | Amount::PlayersBeingAttacked(_)
            | Amount::OpponentsAttackedThisTurn
            | Amount::StartingLife
            | Amount::YourSpeed
            | Amount::HasInitiative
            | Amount::CardsInExileOwnedBy(_)
            | Amount::AllCardsInExile
            | Amount::OwnedExileWithCounter(_)
            | Amount::CompletedDungeons
            | Amount::PlayersWithMore { .. }
            | Amount::Revolt
            | Amount::Void
            | Amount::TimesKicked
            | Amount::OtherSpellManaValue
            | Amount::ChosenOrRevealedPower { .. }
            | Amount::IfBargained { .. }
            | Amount::IfKicked { .. }
            | Amount::IfWaterbent { .. }
            | Amount::IfBlighted { .. }
            | Amount::IfForetold { .. }
            | Amount::PlayerCounters { .. } => {}
        }
    }
}

/// A zone an effect takes cards out of as it resolves.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum CardZone {
    Library,
    Hand,
    Graveyard,
    Battlefield,
    /// The shared, public command zone (CR 408). Excludes emblems.
    Command,
    /// D-689. Only face-up cards in exile owned by the relevant player.
    Exile,
}

/// Where an effect puts cards. A card always goes to its owner's hand, library or
/// graveyard (CR 400.3); onto the battlefield it comes under its owner's control.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum CardDest {
    Hand,
    Battlefield {
        #[serde(default)]
        tapped: bool,
    },
    Graveyard,
    Exile,
    LibraryTop,
    LibraryBottom,
    /// Leave the card in place without changing its identity or order.
    /// Used for a declined private look or for cards found by a search
    /// that [`Effect::Note`] records for later instructions. For example,
    /// put one revealed land onto the battlefield and the other into hand.
    Stay,
    /// CR 508.4. Put a creature from hand onto the battlefield
    /// tapped and attacking. A fixed defender is the opponent
    /// directly attacked by the source of the trigger.
    BattlefieldAttacking {
        fixed_defender: bool,
    },
    /// D-190. A card found in a library enters with additional counters.
    BattlefieldWithCounters {
        tapped: bool,
        kind: CounterKind,
        number: u32,
    },
    /// CR 508.4. Attack the defending player or a planeswalker
    /// they control. A battle they protect is not eligible.
    AttackDefenderOrWalker,
}

/// Additional requirements on the cards chosen for a move.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum CardSelectionRule {
    /// CR 201.2b. Each has at least one name and none share a name.
    DifferentNames,
    /// CR 608.2d, 701.23b. At most one card of each listed kind, even
    /// when a card could satisfy more than one requirement.
    OnePerFilter,
    /// CR 202.3, 608.2d. The selection's combined mana value
    /// may be at most this much.
    TotalManaValue(u32),
    /// CR 303.4i, 301.5. The Aura must be able to enchant the
    /// source. Equipment can enter unattached if needed.
    AttachToSource,
    /// CR 105.2. A card in the library must share any color
    /// with a permanent matching the given selector.
    SharesColorWithPermanent,
    /// D-1118. Search for a pair or find nothing. A chosen
    /// opponent assigns one to hand and the other to graveyard.
    DividePair,
    /// CR 201.2, 608.2h, 303.4i. Attach to this permanent.
    /// No shared name with a controlled Aura. Mana value at
    /// most that of the permanent whose entry triggered this.
    DistinctAuraWithinEnteringManaValue,
    /// CR 610.3b–d. Choose an untargeted group from your battlefield.
    ExileUntilSourceLeaves,
    /// D-1397. After the card enters, attach it to a creature
    /// you control if possible, before shuffling.
    AttachEquipmentAfterEntry,
    /// CR 201.2, 701.23b. Search for up to the limit with different
    /// names. An opponent assigns this many to the graveyard.
    DivideDistinct(u32),
    /// CR 608.2d. Choose the destination of a single found card
    /// after any reveal and before the library is shuffled.
    HandOrGraveyard,
    /// CR 205.3m, 608.2h. Compare with the single creature
    /// sacrificed to pay for this spell or activated ability.
    SharesCreatureTypeWithSacrifice,
    /// CR 401.7, 701.24b. Shuffle the other cards and put
    /// the found card beneath this many cards.
    LibraryBelow(u32),
    /// D-1454. Find any card privately, then optionally put a found
    /// artifact directly onto the battlefield instead of into hand.
    HandOrArtifact,
    /// D-1459. After a public artifact find and shuffle, check
    /// whether you control a permanent of this subtype.
    HandIfControl(CreatureType),
    /// D-1700. As DivideDistinct, with a land-only search. The
    /// remaining lands enter the battlefield tapped.
    DivideDistinctLands(u32),
    /// CR 201.2a, 701.23c. The card must share a name with
    /// the permanent chosen just before this search.
    SharesNameWithChosen,
    /// CR 608.2d. Select one player uniformly before determining
    /// whether their zone contains an eligible card.
    RandomPlayer,
    /// D-2713. Each opponent can search, then give one of the
    /// basic lands they found to the ability's controller.
    GiveOneLand,
    /// CR 608.2h, 508.4. Only a matching creature card in hand
    /// enters tapped and attacking. Other creatures enter normally.
    AttackIfType(CardType),
}

/// Who picks the cards an effect takes from a player's own zone (D-117; CR 701.9b: "by
/// default … the affected player … choose[s]. Some effects, however, require a random
/// discard or allow another player to choose").
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Picker {
    /// The player whose zone it is.
    #[default]
    Owner,
    /// Another player: "you choose a nonland card from it", "search target player's
    /// library". The cards stay the owner's: a discard is still the owner's discard.
    Player(PlayerRef),
    /// Nobody: "at random" — each card that qualifies is equally likely; nobody looks.
    Random,
    /// CR 508.5. The current or last defender of this attacker.
    DefendingPlayer,
}

impl Picker {
    pub fn is_owner(&self) -> bool {
        *self == Picker::Owner
    }
}

/// What a player's hand shows while cards are chosen from it (CR 701.20, D-117).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum HandShown {
    /// Nothing: only its owner sees it (CR 402.3).
    #[default]
    No,
    /// "Target player reveals their hand": every card of it, to every player (701.20a),
    /// for as long as the choice and the move need.
    Revealed,
    /// "Look at target player's hand": every card of it, to the chooser only (701.20e).
    LookedAt,
}

impl HandShown {
    pub fn is_no(&self) -> bool {
        *self == HandShown::No
    }
}

/// CR 122.6. Conditional additional +1/+1 counters on entry.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct EntryCounterBonus {
    pub max_mana_value: u32,
    pub number: u32,
}

/// How many of the cards a [`Effect::Dig`] looks at are taken.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Take {
    /// That many (as many as qualify, if fewer).
    Exactly(u32),
    /// "You may": up to that many.
    UpTo(u32),
    /// Every card that qualifies; no choice.
    All,
    /// Any number of those that qualify.
    Any,
    /// D-494. Each player chooses from their own library. Each
    /// selector is a separate optional category, in printed order.
    OnePerKind,
    /// CR 202.3, 608.2d. Any number of matching cards with
    /// total mana value no greater than the stated limit.
    TotalManaValue(u32),
    /// CR 608.2h. Evaluate once when looking at the cards, before
    /// any choices. Exact unless the player may choose fewer.
    Variable { number: Box<Amount>, optional: bool },
    /// D-1209, D-2337. Move a matching revealed top card to
    /// its specified destination. Only a nonmatch offers the bottom.
    MatchOrBottom,
    /// D-1553. Take a revealed match into hand. Only on a miss
    /// may the controller move it to the second destination.
    MatchOrOptionalRest,
    /// D-1746. The effect's controller may put one revealed
    /// permanent onto the battlefield under their own control.
    OneUnderYourControl,
    /// D-1749. An opponent picks one of the publicly revealed pair
    /// for your hand. Exile the other with the specified counter.
    OpponentPicksOne(CounterKind),
    /// D-1875. Up to one card to hand, then any number of
    /// remaining lands onto the battlefield tapped.
    OneThenLands,
    /// D-1880. Choose one or both categories if possible. At
    /// this X or higher the whole group may enter instead.
    OneOrBothAtX(u32),
    /// CR 707.10. A copy on the stack takes the ordinary number.
    AllIfCastOutsideHand { ordinary: u32 },
    /// CR 608.2c. Put any number of eligible permanents onto the
    /// battlefield together, then move the remainder in a separate batch.
    AnyThenRest,
    /// CR 205.3m, 608.2h. Up to one creature card that has no
    /// creature type in common with a creature you control.
    OneWithoutSharedCreatureType,
}

/// An object an effect refers to: a target slot, or the source itself.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ObjRef {
    Target(u8),
    /// The ability's source ("this creature").
    This,
    /// The object whose event triggered the ability ("it", "that creature"): the creature
    /// that entered, died or attacked.
    Triggering,
    /// "This card", where the ability was activated or triggered from outside the
    /// battlefield (a graveyard, a hand): the source for as long as it is still that
    /// object (CR 400.7).
    ThisCard,
    /// "That card" after a zone change, for as long as it remains
    /// in the same public zone (CR 400.7).
    TriggeringCard,
    /// "Those cards", "that card", "it": each of the cards an earlier instruction of this
    /// resolution noted ([`Effect::Note`]), while it is still where this resolution put it
    /// — in a public zone (CR 400.7j), or found by a search and not moved.
    Noted,
    /// CR 607.2a–b. All creature cards still in exile via the
    /// linked ability of this particular permanent.
    LinkedCreatures,
    /// The permanent this is attached to: "equipped creature", "enchanted creature"
    /// (CR 301.5, 303.4).
    Host,
    /// CR 400.7f (2026-11-06): this Aura's new graveyard object when
    /// the permanent it enchanted left. `owned` requires "your graveyard".
    DepartedAura {
        owned: bool,
    },
    /// CR 400.7k, 701.9a. The one discarded card, only if it is
    /// in the graveyard after this discard or uncast madness move.
    DiscardedCard,
    /// CR 400.7e, 400.7k. The card just sacrificed or discarded,
    /// only while that object is in a graveyard.
    EventGraveyardCard,
    /// CR 508.1, 509.1. The attacking creatures as this instruction
    /// resolves, optionally including all blocking creatures as well.
    Combatants {
        blockers: bool,
    },
    /// CR 608.2b. All legal targets in this mode's single group
    /// of permanents, fixed together for a delayed trigger.
    TargetedPermanents,
    /// CR 201.5a. The particular permanent that granted this ability.
    Grantor,
    /// CR 608.2b. All remaining legal targets in graveyards.
    TargetedGraveyardCards,
}

/// Which object deals the damage of a `DealDamage`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum DamageBy {
    /// The spell, or the ability's source.
    #[default]
    This,
    /// The object whose event triggered the ability ("it deals damage …").
    Triggering,
    /// The spell or permanent chosen for target slot `n` ("target creature deals damage
    /// to itself equal to its power"): as it is, or as it last existed (CR 608.2h). No
    /// damage if the target was illegal as resolution began (CR 608.2b).
    Target(u8),
    /// CR 120.4a. If the targeted source has trample, deal excess
    /// damage to the recipient creature's controller instead.
    TramplingTarget(u8),
    /// D-1629. The spell or ability's source deals excess damage
    /// to the target creature's controller instead.
    ThisWithExcess,
}

/// A closed instruction for one opponent chosen by this ability's controller.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum OpponentAction {
    /// CR 613.1b. The chosen opponent gains control of this permanent.
    GainControl,
    /// They choose and return a card from their own graveyard to their hand.
    ReturnCard,
    /// The chosen opponent draws this many cards.
    Draw(u32),
    /// If their hand is larger than yours, you draw the difference.
    DrawHandDifference,
    /// CR 702.144a. They may choose new targets.
    CopyThisSpell,
    /// CR 111.2. Apply this token instruction to you and the
    /// chosen opponent together. The choice expires immediately.
    ShareTokens(Box<Effect>),
    /// CR 608.2d, 701.21a. This opponent chooses a creature
    /// they control to sacrifice.
    SacrificeCreature,
    /// CR 608.2h. Each member of the chosen pair gains this
    /// much life per creature they currently control.
    ShareCreatureLife(u32),
    /// Choose one of the cards just exiled to shuffle into the
    /// resolving spell controller's library (D-2542).
    ShuffleNotedExile,
    /// CR 121.2c. The controller and this opponent draw in turn order.
    ShareDraw(u32),
    /// CR 701.26b. Untap all nonlands of this pair simultaneously.
    ShareUntapNonlands,
    /// CR 608.2b–d, 613.1b. The recipient is chosen on
    /// resolution. The permanent is the mode's sole target.
    GainControlOfTarget,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum EachPlayerAction {
    /// CR 701.9: each player discards `n` cards of their choice.
    Discard(u32),
    /// CR 701.21: each player sacrifices `n` creatures of their choice.
    SacrificeCreature(u32),
    /// Each player draws `n` (no choice; performed in APNAP order).
    Draw(u32),
}

/// What an effect is done to when that can be an object or a player (damage).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum TargetRef {
    /// Target slot `n` of the current mode.
    Target(u8),
    /// Players that aren't targets: "to you", "to each opponent".
    Players(PlayerRef),
    /// A permanent that isn't a target: "to itself", "to that creature".
    Object(ObjRef),
    /// CR 506.4c, 608.2h. The player or planeswalker the
    /// triggering creature is attacking, without targeting.
    AttackDestination,
    /// CR 115.10. The player or permanent dealt damage in
    /// the triggering event. Not a target.
    EventRecipient,
    /// CR 120.4, 608.2h. Everyone and every current creature
    /// except the permanent dealt damage in the triggering event.
    OtherCreaturesAndPlayers,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum PlayerRef {
    /// The controller of the spell or ability.
    You,
    /// The player chosen for target slot `n` (the slot must allow players).
    Target(u8),
    /// "each opponent" (of the controller), all at once.
    EachOpponent,
    /// "each player", all at once.
    Each,
    /// "its controller": who controls the object whose event triggered the ability — or
    /// controlled it last, if it has left the battlefield (CR 608.2h).
    TriggeringController,
    /// D-876. The owner of the permanent that entered.
    EnteringOwner,
    /// "That player": the player the triggering event happened to (the player dealt
    /// damage).
    TriggeringPlayer,
    /// "Its controller": the controller of the spell or permanent chosen for target slot
    /// `n` ("counter target spell unless its controller pays {3}"): as it is now, or as
    /// it last existed where it was targeted if it has left (CR 608.2h). Nobody, if the
    /// target was illegal as the spell or ability began to resolve (CR 608.2b).
    ControllerOf(u8),
    /// "Its owner": the owner of the spell or permanent chosen for target slot `n`
    /// (CR 108.3) — not its controller, if someone else controls it.
    OwnerOf(u8),
    /// The players who control "those cards" ([`Effect::Note`]) — as each is now if it is
    /// on the battlefield, otherwise as it last was before it moved (CR 608.2h: "each
    /// player who sacrificed a creature this way").
    NotedControllers,
    /// The players in the game who control none of "those cards" (as for
    /// [`PlayerRef::NotedControllers`]): "each player who didn't sacrifice a creature this
    /// way".
    NotNotedControllers,
    /// D-195. "You and that player each": the controller of the ability
    /// and the player from its triggering event, in APNAP order.
    YouAndTriggeringPlayer,
    /// D-627. Every legal player remaining in a single target group.
    TargetedPlayers,
    /// CR 508.1b, 608.2i. Each player this source attacked directly.
    AttackedBySourceThisTurn,
    /// CR 702.174b. A choice made on the stack, independent of targets.
    GiftRecipient,
    /// CR 607.2d. The player chosen as the permanent entered.
    ChosenAtEntry,
    /// D-336. Every opponent except the player from the triggering event.
    OtherOpponents,
    /// D-702. Opponents still attacking the player in question.
    AttackingEnchantedPlayer,
    /// CR 601.2i, 603.2. Every player except the spell's caster.
    ExceptCaster,
    /// CR 303.4, 608.2h. The player this Aura enchants, or last enchanted.
    AuraPlayer,
    /// CR 608.2h. Use the controller of the source, including LKI.
    SourceController,
    /// CR 108.3, 603.10a. The owner of a permanent that died.
    DepartedOwner,
    /// D-1396. The member of a linked pair other than this trigger's recipient.
    OtherChosenPlayer,
    /// CR 608.2h. Players who control at least one artifact
    /// or enchantment at resolution.
    ArtifactOrEnchantmentControllers,
    /// CR 608.2h. Everyone tied for the lowest creature count.
    FewestCreatureControllers,
    /// CR 608.2h. Determine these opponents only on resolution.
    EmptyHandOpponents,
    /// CR 108.3. Owner of the permanent whose ability was activated.
    SourceOwner,
    /// CR 603.10a, 608.2h. Every opponent of the last controller
    /// of the permanent in the death event.
    OpponentsOfDepartedController,
    /// CR 108.3, 603.10a. Every player except the owner of
    /// the permanent that just died.
    ExceptDepartedOwner,
    /// CR 508.3e. The ability's controller and the players
    /// attacked directly in the matching declaration.
    YouAndAttackedPlayers,
    /// CR 701.9. Opponents who couldn't discard during
    /// the preceding compulsory one-card discard.
    OpponentsWithoutDiscard,
    /// CR 115.4, 608.2h. That player or that permanent's controller.
    TargetOrController(u8),
    /// CR 102.1, 800.4j. None if the player taking the turn has left.
    Active,
    /// CR 508.5. The player defending against the source, including
    /// the latest attack selection before the source left combat.
    DefendingPlayer,
    /// D-2808. CR 608.2h. Every player controlling at least one
    /// creature with the given power or greater at resolution.
    ControllersWithMinimumPower(i32),
}

impl PlayerRef {
    /// Whether this reference can identify several players in a single
    /// instruction. An individual reference can still resolve to nobody.
    pub fn may_refer_to_many(self) -> bool {
        match self {
            Self::Each
            | Self::EachOpponent
            | Self::NotedControllers
            | Self::NotNotedControllers
            | Self::YouAndTriggeringPlayer
            | Self::TargetedPlayers
            | Self::AttackedBySourceThisTurn
            | Self::OtherOpponents
            | Self::AttackingEnchantedPlayer
            | Self::ExceptCaster
            | Self::ArtifactOrEnchantmentControllers
            | Self::FewestCreatureControllers
            | Self::EmptyHandOpponents
            | Self::OpponentsOfDepartedController
            | Self::ExceptDepartedOwner
            | Self::YouAndAttackedPlayers
            | Self::OpponentsWithoutDiscard
            | Self::ControllersWithMinimumPower(_) => true,
            Self::You
            | Self::Target(_)
            | Self::TriggeringController
            | Self::EnteringOwner
            | Self::TriggeringPlayer
            | Self::ControllerOf(_)
            | Self::OwnerOf(_)
            | Self::GiftRecipient
            | Self::ChosenAtEntry
            | Self::AuraPlayer
            | Self::SourceController
            | Self::DepartedOwner
            | Self::OtherChosenPlayer
            | Self::SourceOwner
            | Self::TargetOrController(_)
            | Self::Active
            | Self::DefendingPlayer => false,
        }
    }
}

/// CR 701.21a. Public categories counted at the moment a
/// player sacrifices a permanent.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum SacrificeKind {
    Permanent,
    Nontoken,
    Artifact,
    Food,
    Clue,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Amount {
    Fixed(u32),
    /// "the number of [selector]" on the battlefield as this resolves (relative to the
    /// controller and source).
    Count(Selector),
    /// "the total power of [selector]" (negative powers count as 0).
    TotalPower(Selector),
    /// The power / toughness of the object whose event triggered the ability ("its power",
    /// "that creature's toughness"): current, or last known if it has left (CR 608.2h).
    TriggeringPower,
    TriggeringToughness,
    /// CR 508.1, 608.2h. Greatest or total power of the original
    /// declared group, using the current or last known power of each.
    DeclaredGroupPower {
        total: bool,
    },
    /// The announced value of X (CR 107.3a).
    X,
    /// The source's power: current if it's still on the battlefield, otherwise as it last
    /// existed there (CR 608.2h, 113.7a).
    SourcePower,
    /// "the sacrificed creature's power": the total power, as they last existed on the
    /// battlefield, of the permanents sacrificed to pay this ability's cost (CR 608.2h).
    SacrificedPower,
    /// The source's toughness (as [`Amount::SourcePower`]).
    SourceToughness,
    /// "the number of [cards] in [your graveyard / all graveyards / your hand …]". A card
    /// outside the battlefield has its owner where a selector says "you control" (empty
    /// `cards` = every card).
    CardsIn {
        zone: CardZone,
        cards: Vec<Selector>,
    },
    /// An amount, then arithmetic: "twice the number of …", "… plus 1".
    Calc(Box<Amount>, Calc),
    /// "`then` if [test] is `at_least` or more, otherwise `otherwise`".
    IfAtLeast {
        test: Box<Amount>,
        at_least: u32,
        then: u32,
        otherwise: u32,
    },
    /// Domain: the number of basic land types among lands you control.
    Domain,
    /// Your devotion to these colors (CR 700.5): the mana symbols of those colors in the
    /// mana costs of permanents you control.
    Devotion(Vec<Color>),
    /// The greatest power / toughness / mana value among the matching permanents (0 if
    /// there are none).
    Greatest {
        of: Selector,
        what: Measure,
    },
    /// The number of cards in your hand.
    HandSize,
    /// Your life total (0 if it is negative).
    LifeTotal,
    /// "That much", "that many": the amount of the triggering event (the damage dealt).
    TriggeringAmount,
    /// The number of players in the game who are `who` relative to you ("the number of
    /// opponents you have", CR 102.2–3; players who have left the game don't count).
    Players(Who),
    /// The highest or lowest life total among the players in the game who are `who`
    /// relative to you (0 if it is negative, or if there are no such players).
    LifeAmong {
        players: Who,
        highest: bool,
    },
    /// CR 601.2h, 608.2h. Actual mana paid to cast the spell at this target slot.
    ManaSpentOnTarget(u8),
    /// "Its power", "its toughness", "its mana value" of the spell or permanent chosen for
    /// target slot `slot`: as it is now, or as it last existed where it was targeted if it
    /// has left (CR 608.2h) — "exile target creature; its controller gains life equal to
    /// its power". 0 if the target was illegal as resolution began (CR 608.2b).
    OfTarget {
        slot: u8,
        what: Measure,
    },
    /// The number of cards in the hand of one player other than you: "that player's
    /// hand", "target player's hand" (as the effect is applied, CR 608.2h). 0 for a
    /// player who has left the game.
    HandOf(PlayerRef),
    /// D-345. Public amounts for the same single player at resolution.
    LibraryOf(PlayerRef),
    LifeOf(PlayerRef),
    /// The number of "those cards" ([`Effect::Note`]) that match any of the selectors (no
    /// selectors: all of them) — "for each creature destroyed this way", "if it's a
    /// Spirit". Wherever they went, they count; each as it is now if this resolution can
    /// still find it, otherwise as it last was before it moved (CR 608.2h).
    Noted(Vec<Selector>),
    /// The total power, toughness or mana value of "those cards" ("its mana value", "that
    /// creature's power"), each as for [`Amount::Noted`].
    NotedTotal(Measure),
    /// "The life lost this way": the life the players lost to the most recent "lose
    /// life" instruction of this resolution — after replacement effects, so what was
    /// actually lost (CR 119.3, 608.2c). 0 before any.
    LifeLostThisWay,
    /// "The number of [kind] counters on this permanent" (CR 122): on the ability's source
    /// while it is on the battlefield (card-db refuses it where the source may be gone).
    CountersOnThis(CounterKind),
    /// The [kind] counters on the players in the game who are `players` relative to you:
    /// their total ("the number of {E} you have", "the total number of poison counters your
    /// opponents have") or, with `highest`, the most any one of them has ("an opponent has
    /// three or more poison counters": the highest is at least three). CR 122.1.
    PlayerCounters {
        players: Who,
        kind: CounterKind,
        #[serde(default, skip_serializing_if = "core::ops::Not::not")]
        highest: bool,
    },
    /// "The number of creatures that died this turn", "permanents that entered under your
    /// control this turn": the objects that came into zone `to` (from zone `from`, if
    /// given; a token created on the battlefield came from none) since this turn began, each
    /// as it last existed where it was before (as it first existed there, for the
    /// battlefield) and counted if it matches any of `what` (empty = all), whether or not it
    /// is still there (CR 400.7, 608.2h). A token counts too (CR 111.7, 700.4).
    /// Only disjoint origin alternatives may ask about `entered`
    /// (see [`Amount::graveyard_from_hand_or_library`]).
    EnteredThisTurn {
        to: AffectZone,
        from: Option<AffectZone>,
        what: Vec<Selector>,
    },
    /// "The life you gained this turn", "the total life your opponents lost this turn":
    /// what the players in the game who are `players` relative to you gained (or, with
    /// `gained` false, lost) since this turn began, summed — gains and losses are not netted
    /// (a player who gained 3 and lost 3 has gained 3), and what counts is what was really
    /// gained or lost after replacement effects (CR 119.9, 119.3, 119.4, 120.3a).
    LifeThisTurn {
        players: Who,
        gained: bool,
    },
    /// "If this is the second time this ability has resolved this turn": how many times the
    /// resolving ability — counting this resolution — has resolved this turn, for the object
    /// that is its source (a new object starts over, CR 400.7); a copy of the ability counts
    /// for the same one, a countered or fizzled one doesn't count. Only in the body of an
    /// activated or triggered ability.
    ResolvedThisTurn,
    /// "The greatest number of cards a player discarded this way" (D-113): of "those cards"
    /// (what this resolution noted, D-069), the most that one player owns — counted as it is
    /// reached, from what really happened.
    NotedMostOfOnePlayer,
    /// D-115: counted for each player an instruction is done to or by, as if that player
    /// were "you" — "deals damage to each player equal to the number of nonbasic lands that
    /// player controls", "each opponent loses life equal to the life they lost this turn".
    /// Every player's amount is counted before the instruction does anything (CR 608.2h,
    /// 608.2f: one action on several players, processed simultaneously). Only in the amount
    /// of an instruction for players (card-db sees to that); nothing in it is about "you".
    PerPlayer(Box<Amount>),
    /// CR 903.3e: the greatest current mana value of any commander
    /// card you own, in any zone, or zero if you have none.
    GreatestCommanderManaValue,
    /// Number of distinct creatures this player attacked with this turn (CR 608.2i).
    AttackersDeclared,
    /// Across all players, including when casting a spell on another player's turn.
    AllAttackersDeclared,
    /// D-135. One property of the matching permanents, e.g. the number of
    /// different powers among creatures you control (CR 107.1b).
    Among {
        of: Selector,
        what: Aggregate,
    },
    /// Matching permanents and matching cards in graveyards (CR 109.2).
    /// Away from the battlefield the controller filter refers to the owner.
    BattlefieldAndGraveyards(Selector),
    /// D-632. Add independent counts. An object can contribute to both.
    CountPair {
        zones: [CardZone; 2],
        filters: Box<[Selector; 2]>,
    },
    /// Most matching permanents controlled by one of `players`.
    MostControlled {
        players: Who,
        of: Selector,
    },
    /// Most cards in one graveyard of a player in `players`.
    LargestGraveyard(Who),
    /// CR 601.2a, 707.10: the first amount if this spell was cast from
    /// the given zone. A copy on the stack wasn't cast.
    IfCastFrom {
        zone: AffectZone,
        then: Box<Amount>,
        otherwise: u32,
    },
    /// One if this player is the monarch, zero otherwise (CR 726).
    Monarch(Who),
    /// The greatest number of cards in any one of these players' hands.
    LargestHand(Who),
    /// The starting life total for this game (CR 103.4).
    StartingLife,
    /// D-144. One value across the cards matching any of the filters
    /// in graveyards. No token is a card (CR 111.6).
    InGraveyards {
        cards: Vec<Selector>,
        what: GraveyardProperty,
    },
    /// One if a permanent you controlled left the battlefield this
    /// turn, zero otherwise (CR 603.6c, 608.2i).
    Revolt,
    /// CR 601.2i. Count casts this turn as they happened. With
    /// `card_types`, count distinct card types of those spells instead.
    CastThisTurn {
        by: Who,
        spells: Vec<Selector>,
        from_your_hand: bool,
        card_types: bool,
    },
    /// D-164. About the permanents sacrificed for this spell or ability's
    /// cost (CR 608.2h, 707.10). Power retains its original variant.
    PaidSacrifice(SacrificeMeasure),
    /// D-165. One if you control a land with all the subtypes of each
    /// group, zero otherwise. The same land can satisfy several groups.
    ControlsLands(Vec<Vec<String>>),
    /// The result bound within a single branch in this resolution.
    Outcome(Outcome),
    /// CR 702.33a. Select an amount as this spell resolves.
    IfKicked {
        then: u32,
        otherwise: u32,
    },
    /// CR 202.3e, 608.2h. The spell that was cast or copied, with
    /// the chosen value of each X while it was on the stack.
    TriggeringSpellManaValue,
    /// CR 122.1, 608.2h. The number of counters of one kind
    /// (None for all) on this target, including as it last existed.
    CountersOnTarget {
        slot: u8,
        kind: Option<CounterKind>,
    },
    /// CR 122.2, 603.10a, 608.2h. Counters on the permanent just
    /// before it left the battlefield. None counts every kind.
    DepartedCounters(Option<CounterKind>),
    /// CR 700.8. The maximum number of distinct party members.
    Party,
    /// CR 121.1. Highest individual draw total this turn among
    /// these players. Who::You is the controller's own count.
    MostDrawnThisTurn(Who),
    /// A single player's actual draws on this turn (CR 608.2h).
    DrawnBy(PlayerRef),
    /// CR 106.1, 400.7d. Number of colors of mana spent to
    /// cast this spell or the spell this permanent was.
    Converge,
    /// CR 601.2h. Total mana spent to cast this object.
    CastTotalManaSpent,
    /// CR 601.2i, 608.2h. All spells this turn by the triggering
    /// spell's caster, including those cast in response to this trigger.
    TriggeringPlayerSpellCount,
    /// CR 601.2i, 608.2h. Total mana spent to cast the spell
    /// that triggered this ability, including generic payments.
    TriggeringSpellManaSpent,
    /// CR 202.3e, 601.2h. The triggering spell's mana value less
    /// its actual payment, with a floor of zero.
    TriggeringSpellManaShortfall,
    /// The distinct colors in that same payment.
    TriggeringSpellConverge,
    /// CR 903.8. The command-zone cast history of the particular
    /// commander spell that triggered this mana rider.
    TriggeringCommanderCasts,
    /// CR 702.33c, 707.10. Announced multikicker repetitions.
    TimesKicked,
    /// CR 608.2h. "Other" and the type comparison are relative
    /// to the triggering permanent rather than the ability's source.
    CreaturesRelativeToTrigger {
        of: Selector,
        share_type: bool,
    },
    /// CR 603.2c, 608.2h. One if the triggering permanent
    /// satisfies any alternative, otherwise zero.
    TriggeringMatches {
        matches: Vec<Selector>,
        departed: bool,
    },
    /// CR 120.3, 608.2h. The most damage actually dealt to
    /// any one opponent of this ability's controller this turn.
    MaxOpponentDamageThisTurn,
    /// CR 702.131c. One if you have the city's blessing.
    CitysBlessing,
    /// CR 608.2h. Mana value of the triggering permanent at resolution.
    /// The original name also covers the Saga whose final chapter ability
    /// resolved (D-1703) and the sacrificed permanent's last value (D-1826).
    EnteringManaValue,
    /// CR 202.3, 406.3. Greatest mana value among all cards in exile.
    GreatestExileManaValue,
    /// D-601. How many opponents drew at least this many cards this turn.
    OpponentsWithDraws(u32),
    /// D-601. How many opponents had at least this many lands enter
    /// under their control this turn, even if those lands have left.
    OpponentsWithLandEntries(u32),
    /// D-602. Total power of the creatures of a single death event.
    DyingGroupPower,
    /// CR 608.2h. Lands of this type controlled by the
    /// sole targeted opponent as the instruction resolves.
    TargetLands(BasicLandType),
    /// CR 106.4, 106.6. All unspent mana of this color,
    /// including restricted units.
    UnspentMana(Color),
    /// All unspent mana, including colorless and restricted mana.
    AllUnspentMana,
    /// CR 603.7c, 608.2h. The supplied amount for each card
    /// this delayed ability remembers that remains in exile.
    PerCardStillExiled(u32),
    /// CR 701.54. Presence of a current bearer.
    HaveRingBearer,
    /// D-478. Zero unless the source is your current Ring-bearer.
    TemptationsAsBearer,
    /// Current power of the bearer's creature as this instruction resolves.
    RingBearerPower,
    /// CR 702.121. Count each opponent attacked directly this combat once.
    OpponentsAttackedThisCombat,
    /// D-705. Recount at this instruction, including prior returns.
    OpponentsWithLargerHands,
    /// CR 122.1, 608.2h. Total of all counter kinds on the source.
    AllCountersOnThis,
    /// D-515. Count separately for each eligible player,
    /// including any who control none.
    FewestControlled {
        players: Who,
        of: Selector,
    },
    /// D-738, D-664. Count permanents across the legal targeted players of this mode.
    ControlledByTargets(CardType),
    /// D-779. One if the card discarded to pay for this
    /// spell or ability had the specified property.
    PaidDiscard(DiscardTest),
    /// CR 800.4i. Include opponents who left after receiving
    /// combat damage earlier this turn.
    OpponentsDealtCombatDamage,
    /// D-830. Actual noncombat damage from sources of
    /// this color you controlled at the time.
    NoncombatDamageOfColor(Color),
    /// CR 601.2i, 608.2h–i. Sum the mana values of spells
    /// you cast this turn other than the resolving spell.
    OtherSpellManaValue,
    /// CR 121.1. Total cards drawn by opponents this turn.
    OpponentDrawsThisTurn,
    /// CR 606.3. Only planeswalkers at the time of activation.
    PlaneswalkerActivationsThisTurn,
    /// CR 608.2i, 701.21a. Use the former controller's history.
    SacrificedThisTurn(SacrificeKind),
    /// CR 103.4. Amount by which current life is below starting life.
    LifeBelowStarting,
    /// CR 107.3c, 601.2i. A single battlefield measurement
    /// recorded at casting rather than during resolution.
    AtCast(Box<Amount>),
    /// CR 701.9. The shortfall in "each opponent discards a card".
    OpponentsUnableToDiscard,
    /// CR 402.3. Count all players still in the game.
    PlayersWithHandAtMost(u32),
    /// CR 120.4, 800.4i. Include opponents who have left this turn.
    NoncombatDamageToOpponents,
    /// CR 205.2, 701.9. Distinct types across one noted discard.
    DistinctTypesDiscarded,
    /// D-1020. Count only the targeted player's permanents
    /// or graveyard cards. Bind choices before changing perspective.
    ForTargetedPlayer(Box<Amount>),
    /// D-1022. The player's own commanders cast from the command zone.
    CommanderCasts,
    /// CR 607.2a. This source's linked cards remaining in exile.
    LinkedCardCount,
    /// CR 713.8e. Each permanent exiled by this instruction,
    /// including a melded permanent, contributes one.
    NotedExiledPermanents,
    /// CR 107.1b, 608.2h. Absolute difference using both signed
    /// characteristics of the entering, attacking or blocking creature
    /// that triggered the ability. Keep the D-1152 wire name.
    EnteringStatDifference,
    /// CR 105.2, 608.2h. Number of distinct colors of the spell
    /// that triggered this ability, even if it has left the stack.
    TriggeringSpellColors,
    /// CR 118.8, 707.10. Whether this spell’s optional
    /// additional waterbend cost was paid.
    IfWaterbent {
        then: u32,
        otherwise: u32,
    },
    /// CR 120.3, 608.2h. Damage dealt to the one targeted player this turn.
    TargetPlayerDamage,
    /// CR 119.3, 608.2h. Gross life lost by that player this turn.
    TargetPlayerLifeLost,
    /// CR 603.4. Difference between a threshold and life lost
    /// this turn by the player dealt damage, floored at zero.
    TriggeringPlayerLifeShortfall(u32),
    /// CR 400.7j, 701.17c. Count the remembered cards in a
    /// graveyard, optionally requiring one card type there.
    NotedInGraveyard(Option<CardType>),
    /// CR 400.7. One if this object's entry this turn agrees
    /// with the requested value, otherwise zero.
    SourceEnteredThisTurn(bool),
    /// CR 107.1b, 608.2h. The target's power minus the
    /// source's power, taking the positive part only at the end.
    TargetPowerExcess {
        slot: u8,
    },
    /// CR 118.8, 707.10. Whether the printed optional blight cost was paid.
    IfBlighted {
        then: u32,
        otherwise: u32,
    },
    /// CR 702.143c. A spell cast from a foretold card.
    IfForetold {
        then: u32,
        otherwise: u32,
    },
    /// CR 106.1b, 601.2h. Count a specific type actually spent.
    CastManaType(ManaType),
    /// CR 120.4. Actual damage dealt by any source this turn.
    DamageToOpponents,
    /// CR 603.6c, 702.185c. One if a nonland permanent left the
    /// battlefield or a spell was warped this turn.
    Void,
    /// CR 107.4h, 601.2h. Units from snow sources spent to cast this spell.
    CastSnowMana,
    /// CR 106.3, 602.2b. Units actually spent on this activation.
    ActivationManaFrom(PaidSource),
    /// CR 608.2h. Number of current opponents meeting the hand limit.
    OpponentsWithHandAtMost(u32),
    /// CR 608.2h, 800.4i. That player's counters when the
    /// instruction checks them, including their last known state.
    TriggeringPlayerCounters(CounterKind),
    /// CR 508.1b, 608.2i. Every distinct opponent attacked
    /// directly this turn, across all combat phases.
    OpponentsAttackedThisTurn,
    /// CR 701.9, 800.4i. Cards actually discarded by the given players.
    DiscardsThisTurn(Who),
    /// CR 701.9. Each player counts at most once.
    PlayersWhoDiscardedThisTurn,
    /// CR 608.2h. The targeted player's turn total.
    TargetPlayerDiscards,
    /// CR 603.10a, 608.2h. Auras you controlled that were
    /// attached to the departing permanent.
    DepartedAurasYouControlled,
    /// CR 608.2h. Greatest power among creatures sacrificed by
    /// the noted instruction, as they last existed in play.
    GreatestPowerSacrificed,
    /// CR 119.3, 800.4i. Distinct opponents who lost life this turn.
    OpponentsWhoLostLife,
    /// CR 608.2h. Opponents whose current total is lower than yours.
    OpponentsWithLessLife,
    /// CR 104.3, 800.4. Includes every eliminated seat.
    PlayersWhoLost,
    /// CR 107.14, 122.1. Energy paid or lost this turn.
    EnergyRemovedThisTurn,
    /// CR 122.6. Actual placements this turn, after replacements.
    CountersPlacedThisTurn(CounterHistory),
    /// CR 508.6. Distinct live destinations, independent of declarations.
    PlayersBeingAttacked(AttackCount),
    /// CR 702.195. One if the controller has an enduring story.
    EnduringStory,
    /// CR 303.4m, 608.2h. Tapped permanents of this type
    /// controlled by the enchanted creature's controller.
    TappedByHostController(CardType),
    /// D-1501. CR 107.3, 608.2h. X of the triggering spell on the
    /// stack, or its last value there if it has already left.
    TriggeringSpellX,
    /// D-1823. Take the higher or lower of two independent
    /// counts in the same game state, using the D-632 zones.
    ExtremeCountPair {
        zones: [CardZone; 2],
        filters: Box<[Selector; 2]>,
        greatest: bool,
    },
    /// CR 601.2b, 707.10. Was bargain chosen for this spell?
    IfBargained {
        /// Scale the announced X instead of using a fixed amount.
        times_x: bool,
        then: u32,
        otherwise: u32,
    },
    /// CR 608.2h. Current power of the strongest creature card
    /// among the actual arrivals in exile, or zero if none.
    GreatestPowerExiled,
    /// D-1527. Only commanders owned on the battlefield or
    /// in the command zone contribute their current mana value.
    GreatestCommanderInPlayOrCommand,
    /// CR 700.11. Each permanent card that entered your graveyard.
    DescentsThisTurn,
    /// CR 608.2h. Damage received by this permanent before it died.
    SourceDamageReceivedThisTurn,
    /// D-1541. Highest known mana value among cards discarded together.
    GreatestManaValueDiscarded,
    /// CR 702.178–179. The current player's speed is zero
    /// until that player starts their engines.
    YourSpeed,
    /// CR 727. A controller who has the initiative counts one.
    HasInitiative,
    /// CR 309.7. Includes every completed visit to the same dungeon.
    CompletedDungeons,
    /// D-2046. Each remaining player who controls at least this
    /// many more permanents of the given type than you do.
    PlayersWithMore {
        kind: CardType,
        margin: u8,
    },
    /// CR 122.1, 608.2h. Each distinct counter kind on the source
    /// counts once regardless of the number of counters of that kind.
    CounterKindsOnThis,
    /// CR 108.2, 406.3. Count cards, independently of face and
    /// source, in exile with at least one counter of this kind.
    OwnedExileWithCounter(CounterKind),
    /// CR 701.47c, 608.2h. The Army chosen by a preceding amass,
    /// using last known information if it left before resolution.
    AmassedPower,
    /// CR 202.3, 608.2b. The combined mana value of all
    /// surviving targets of the spell's graveyard group.
    TargetManaTotal,
    /// CR 208.2a, 607.2d. Cards in the chosen player's graveyard,
    /// zero where the linked choice is undefined.
    ChosenGraveyardSize,
    /// CR 800.4i. Include the controller and count each player who lost life once.
    PlayersWhoLostLife,
    /// Number of current players whose own graveyard meets the threshold.
    PlayersWithGraveyardAtLeast(u32),
    /// CR 701.21a, 800.4i. Count every player's sacrifices of this kind,
    /// including events before a player left the game.
    AllSacrificedThisTurn(SacrificeKind),
    /// CR 702.140d, 731.2. Includes the merge that caused this trigger.
    TimesMutated,
    /// CR 607.3. Sum the mana values of all linked cards in exile.
    LinkedCardsManaValue,
    /// CR 601.2i, 608.2h–i. Spells you cast this turn from
    /// the specified zone, regardless of their current location.
    CastThisTurnFrom(CastOrigin),
    /// CR 120.4, 608.2h. Count damage by controllers at the time
    /// it was dealt, even after control changes or the source leaves.
    SourceDamageByYouThisTurn,
    /// CR 205.2, 608.2h. Distinct card types in one library to
    /// graveyard event, including the last types of departed cards.
    GraveyardArrivalTypes,
    /// CR 603.6a, 608.2i. Other permanents of this subtype that
    /// entered under your control this turn, as each entered.
    OtherEntrantsThisTurn(CreatureType),
    /// CR 608.2h. Power at resolution or last known power.
    /// The fixed amount applies only when the cost was declined.
    ChosenOrRevealedPower {
        otherwise: u32,
    },
    /// CR 108.2, 406.3. Every card in exile, face up or face down,
    /// without inspecting characteristics or restricting ownership.
    AllCardsInExile,
    /// CR 108.3, 406.3. Count actual cards, including those face
    /// down, by ownership relative to the ability controller.
    CardsInExileOwnedBy(Who),
    /// D-2801. Complete groups of counters removed to pay for this activation.
    PaidCounterGroups(core::num::NonZeroU32),
    /// CR 608.2h. Last toughness of the creature you sacrificed in the
    /// preceding instruction, even when each player sacrificed one.
    YourSacrificedToughness,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum AttackCount {
    Players,
    Opponents,
    ByYou,
}

/// CR 122.6a. "You" is the player querying the history. The
/// controller of each permanent was fixed at placement.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum CounterHistory {
    /// All counters you put on creatures.
    AnyOnCreatures,
    /// +1/+1 counters you put on creatures.
    PlusOnCreatures,
    /// +1/+1 counters you put on creatures you controlled.
    PlusOnYourCreatures,
    /// +1/+1 counters put by any player on permanents you controlled.
    PlusOnYourPermanents,
}

/// The number supplied to an instruction by its containing effect.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Outcome {
    Wins,
    Losses,
    Heads,
    Tails,
    /// The die result or the aggregate of a roll of several dice.
    Roll,
    /// The number of counters removed by this instruction.
    CountersRemoved,
    /// CR 706.4. The two results in the order chosen by the roller.
    ChosenRoll,
    OtherRoll,
    /// CR 701.9. Actual cards discarded to pay this whole-hand cost.
    HandDiscards,
    /// CR 706.6. Ignored dice do not contribute to these counts.
    OddDice,
    EvenDice,
    MaximumDice,
    /// CR 701.25. Number actually put back on top by this surveil.
    KeptOnTop,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum DiscardTest {
    Land,
    Nonland,
    OfType(CreatureType),
    /// D-1718. A card type, independent of its subtypes.
    Type(CardType),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum SacrificeMeasure {
    Toughness,
    ManaValue,
    Colors,
    Counters(CounterKind),
    Number,
    OfType(CreatureType),
    /// Number with the legendary supertype at payment.
    Legendary,
    /// D-1593. Count matching permanents in the same payment snapshot.
    LegendaryCreature,
    Outlaw,
    Color(Color),
    Type(CardType),
    Vehicle,
    Modified,
    /// D-2495. Number with the Treasure artifact subtype at payment.
    Treasure,
}

/// Properties of the matching cards in graveyards (CR 201.2, 202.3, 205.2a).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum GraveyardProperty {
    CardTypes,
    PermanentTypes,
    ManaValues,
    TotalManaValue,
    Names,
    /// D-1207. Number of independent filters represented by at
    /// least one card. A card can satisfy more than one.
    Represented,
    /// CR 604.3. The greatest current power of a matching card,
    /// including its characteristic-defining abilities.
    GreatestPower,
}

/// How to count the filtered permanents (Forge list expressions, D-135).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Aggregate {
    Different(Measure),
    /// D-1067. Distinct controllers among matching permanents.
    Controllers,
    Names,
    MostSameName,
    Colors,
    CardTypes,
    CreatureTypes,
    TotalManaValue,
    TotalToughness,
    /// None counts all kinds.
    Counters(Option<CounterKind>),
    /// CR 205.3m. Largest group with one common creature type.
    MostSameCreatureType,
    /// CR 608.2h. Opponents controlling strictly fewer of the
    /// matching permanents than the controller of this ability.
    OpponentsWithFewer,
}

impl Amount {
    /// D-2373. Each alternative requires a positive characteristic.
    /// Face-down exiled cards have none (CR 406.3a), even when their
    /// owner is allowed to look at them.
    pub fn owned_graveyard_exile_filters(&self) -> Option<&[Selector]> {
        let Amount::CountPair {
            zones: [CardZone::Graveyard, CardZone::Exile],
            filters,
        } = self
        else {
            return None;
        };
        let [graveyard, exile] = filters.as_ref();
        let choices = &graveyard.one_of;
        (graveyard == exile
            && !choices.is_empty()
            && *graveyard
                == Selector {
                    controller: Who::You,
                    one_of: choices.clone(),
                    ..Default::default()
                }
            && choices.iter().all(|s| {
                s.types.len() + s.subtypes.len() + s.names.len() == 1
                    && s.names
                        .iter()
                        .chain(&s.subtypes)
                        .all(|n| !n.trim().is_empty())
                    && *s
                        == Selector {
                            names: s.names.clone(),
                            subtypes: s.subtypes.clone(),
                            types: s.types.clone(),
                            ..Default::default()
                        }
            }))
        .then_some(choices)
    }

    /// Count distinct card types among cards in your graveyard.
    pub fn types_in_your_graveyard() -> Self {
        Self::InGraveyards {
            cards: alloc::vec![Selector {
                controller: Who::You,
                ..Selector::default()
            }],
            what: GraveyardProperty::CardTypes,
        }
    }

    /// Is it counted for each player separately ([`Amount::PerPlayer`] in it)?
    pub fn per_player(&self) -> bool {
        match self {
            Amount::PerPlayer(_) => true,
            Amount::Calc(base, _) => base.per_player(),
            Amount::IfAtLeast { test, .. } | Amount::IfCastFrom { then: test, .. } => {
                test.per_player()
            }
            _ => false,
        }
    }

    /// CR 107.3m. An entry replacement can use a multiple of the
    /// permanent spell's announced X, even if the payment was reduced.
    pub fn entry_x_multiplier(&self) -> Option<u32> {
        match self {
            Self::X => Some(1),
            Self::Calc(base, Calc::Times(n)) if **base == Self::X => Some(*n),
            _ => None,
        }
    }

    /// Can it be worked out from the game alone, without a spell or ability resolving
    /// (no X, no source or triggering object, nothing sacrificed)? Then a replacement
    /// effect can use it.
    pub fn stands_alone(&self) -> bool {
        match self {
            Amount::Fixed(_)
            | Amount::Count(_)
            | Amount::TotalPower(_)
            | Amount::Among { .. }
            | Amount::BattlefieldAndGraveyards(_)
            | Amount::CountPair { .. }
            | Amount::ExtremeCountPair { .. }
            | Amount::MostControlled { .. }
            | Amount::FewestControlled { .. }
            | Amount::ChosenGraveyardSize
            | Amount::LargestGraveyard(_)
            | Amount::LargestHand(_)
            | Amount::MostDrawnThisTurn(_)
            | Amount::OpponentsDealtCombatDamage
            | Amount::OpponentsWithLargerHands
            | Amount::PlayersWithHandAtMost(_)
            | Amount::OpponentsWithHandAtMost(_)
            | Amount::PlaneswalkerActivationsThisTurn
            | Amount::SacrificedThisTurn(_)
            | Amount::AllSacrificedThisTurn(_)
            | Amount::DiscardsThisTurn(_)
            | Amount::PlayersWhoDiscardedThisTurn
            | Amount::OpponentDrawsThisTurn
            | Amount::LifeBelowStarting
            | Amount::CommanderCasts
            | Amount::LinkedCardsManaValue
            | Amount::CastThisTurnFrom(_)
            | Amount::LinkedCardCount
            | Amount::OpponentsWithDraws(_)
            | Amount::OpponentsWithLandEntries(_)
            | Amount::OpponentsAttackedThisCombat
            | Amount::PlayersBeingAttacked(_)
            | Amount::OpponentsAttackedThisTurn
            | Amount::StartingLife
            | Amount::YourSpeed
            | Amount::HasInitiative
            | Amount::CardsInExileOwnedBy(_)
            | Amount::AllCardsInExile
            | Amount::OwnedExileWithCounter(_)
            | Amount::CompletedDungeons
            | Amount::PlayersWithMore { .. }
            | Amount::Revolt
            | Amount::Void
            | Amount::InGraveyards { .. }
            | Amount::CastThisTurn { .. }
            | Amount::CardsIn { .. }
            | Amount::Domain
            | Amount::Party
            | Amount::ControlsLands(_)
            | Amount::GreatestCommanderManaValue
            | Amount::GreatestCommanderInPlayOrCommand
            | Amount::GreatestExileManaValue
            | Amount::Devotion(_)
            | Amount::Greatest { .. }
            | Amount::HandSize
            | Amount::LifeTotal
            | Amount::AllUnspentMana
            | Amount::UnspentMana(_)
            | Amount::Players(_)
            | Amount::LifeAmong { .. }
            | Amount::PlayerCounters { .. }
            | Amount::Monarch(_)
            | Amount::TemptationsAsBearer
            | Amount::HaveRingBearer
            | Amount::CitysBlessing
            | Amount::EnduringStory
            | Amount::AllAttackersDeclared
            | Amount::CastTotalManaSpent
            | Amount::Converge
            | Amount::CastManaType(_)
            | Amount::AttackersDeclared
            | Amount::NoncombatDamageOfColor(_)
            | Amount::MaxOpponentDamageThisTurn
            | Amount::DamageToOpponents
            | Amount::NoncombatDamageToOpponents
            | Amount::LifeThisTurn { .. }
            | Amount::PlayersWhoLost
            | Amount::PlayersWhoLostLife
            | Amount::PlayersWithGraveyardAtLeast(_)
            | Amount::OpponentsWhoLostLife
            | Amount::OpponentsWithLessLife
            | Amount::EnergyRemovedThisTurn
            | Amount::DescentsThisTurn
            | Amount::CountersPlacedThisTurn(_)
            | Amount::EnteredThisTurn { .. } => true,
            Amount::Calc(base, _) => base.stands_alone(),
            Amount::IfAtLeast { test, .. } => test.stands_alone(),
            Amount::CastSnowMana
            | Amount::ActivationManaFrom(_)
            | Amount::OtherSpellManaValue
            | Amount::AtCast(_)
            | Amount::ForTargetedPlayer(_)
            | Amount::TimesKicked
            | Amount::IfCastFrom { .. }
            | Amount::IfWaterbent { .. }
            | Amount::IfBlighted { .. }
            | Amount::IfForetold { .. }
            | Amount::ChosenOrRevealedPower { .. }
            | Amount::IfBargained { .. }
            | Amount::IfKicked { .. } => false,
            Amount::X
            | Amount::RingBearerPower
            | Amount::SourcePower
            | Amount::TimesMutated
            | Amount::SourceToughness
            | Amount::GraveyardArrivalTypes
            | Amount::OtherEntrantsThisTurn(_)
            | Amount::SourceDamageByYouThisTurn
            | Amount::SourceDamageReceivedThisTurn
            | Amount::TriggeringPower
            | Amount::AmassedPower
            | Amount::TriggeringToughness
            | Amount::EnteringStatDifference
            | Amount::EnteringManaValue
            | Amount::DeclaredGroupPower { .. }
            | Amount::DyingGroupPower
            | Amount::TargetLands(_)
            | Amount::TappedByHostController(_)
            | Amount::ControlledByTargets(_)
            | Amount::TriggeringAmount
            | Amount::DepartedAurasYouControlled
            | Amount::DepartedCounters(_)
            | Amount::TriggeringPlayerSpellCount
            | Amount::TriggeringSpellManaSpent
            | Amount::TriggeringPlayerLifeShortfall(_)
            | Amount::TriggeringPlayerCounters(_)
            | Amount::TriggeringSpellManaShortfall
            | Amount::TriggeringSpellConverge
            | Amount::TriggeringCommanderCasts
            | Amount::TriggeringSpellManaValue
            | Amount::TriggeringSpellX
            | Amount::TriggeringSpellColors
            | Amount::PaidDiscard(_)
            | Amount::PaidCounterGroups(_)
            | Amount::YourSacrificedToughness
            | Amount::SacrificedPower
            | Amount::PaidSacrifice(_)
            | Amount::ManaSpentOnTarget(_)
            | Amount::OfTarget { .. }
            | Amount::TargetManaTotal
            | Amount::TargetPowerExcess { .. }
            | Amount::CountersOnTarget { .. }
            | Amount::TargetPlayerDamage
            | Amount::TargetPlayerLifeLost
            | Amount::TargetPlayerDiscards
            | Amount::DrawnBy(_)
            | Amount::HandOf(_)
            | Amount::LibraryOf(_)
            | Amount::LifeOf(_)
            | Amount::Noted(_)
            | Amount::NotedExiledPermanents
            | Amount::NotedInGraveyard(_)
            | Amount::SourceEnteredThisTurn(_)
            | Amount::NotedTotal(_)
            | Amount::GreatestManaValueDiscarded
            | Amount::GreatestPowerSacrificed
            | Amount::GreatestPowerExiled
            | Amount::NotedMostOfOnePlayer
            | Amount::DistinctTypesDiscarded
            | Amount::OpponentsUnableToDiscard
            | Amount::PerCardStillExiled(_)
            | Amount::PerPlayer(_)
            | Amount::ResolvedThisTurn
            | Amount::Outcome(_)
            | Amount::TriggeringMatches { .. }
            | Amount::CreaturesRelativeToTrigger { .. }
            | Amount::LifeLostThisWay => false,
            Amount::CountersOnThis(_) | Amount::AllCountersOnThis | Amount::CounterKindsOnThis => {
                true
            }
        }
    }

    /// CR 208.4b. A modifying bonus can also count base characteristics
    /// captured in the previous sublayer, never the resulting stats.
    pub fn countable_in_7c(&self) -> bool {
        self.countable_in_layers()
            || matches!(self,Amount::Count(s) if !s.looks_at_final_pt())
            || matches!(self,Amount::InGraveyards {cards, what:GraveyardProperty::GreatestPower}
                if cards.iter().all(|s| !s.looks_at_pt()))
    }

    /// Can a static ability's "+N/+N for each …" use it? It is re-counted inside the layer
    /// walk (CR 613.4c), so it must not depend on what the walk is still working out:
    /// permanents counted without looking at power or toughness, cards in other zones,
    /// hand sizes and life totals, and arithmetic on those.
    pub fn countable_in_layers(&self) -> bool {
        match self {
            Amount::Fixed(_)
            | Amount::HandSize
            | Amount::LifeTotal
            | Amount::AllUnspentMana
            | Amount::UnspentMana(_)
            | Amount::Players(_)
            | Amount::LifeAmong { .. }
            | Amount::Domain
            | Amount::Party
            | Amount::GreatestCommanderManaValue
            | Amount::GreatestCommanderInPlayOrCommand
            | Amount::GreatestExileManaValue
            | Amount::Devotion(_)
            | Amount::CountersOnThis(_)
            | Amount::AllCountersOnThis
            | Amount::CounterKindsOnThis
            | Amount::Monarch(_)
            | Amount::TemptationsAsBearer
            | Amount::HaveRingBearer
            | Amount::CitysBlessing
            | Amount::EnduringStory
            | Amount::AllAttackersDeclared
            | Amount::CastTotalManaSpent
            | Amount::Converge
            | Amount::CastManaType(_)
            | Amount::AttackersDeclared
            | Amount::NoncombatDamageOfColor(_)
            | Amount::MaxOpponentDamageThisTurn
            | Amount::DamageToOpponents
            | Amount::NoncombatDamageToOpponents
            | Amount::LifeThisTurn { .. }
            | Amount::PlayersWhoLost
            | Amount::PlayersWhoLostLife
            | Amount::PlayersWithGraveyardAtLeast(_)
            | Amount::OpponentsWhoLostLife
            | Amount::OpponentsWithLessLife
            | Amount::EnergyRemovedThisTurn
            | Amount::DescentsThisTurn
            | Amount::CountersPlacedThisTurn(_)
            | Amount::ChosenGraveyardSize
            | Amount::LargestGraveyard(_)
            | Amount::LargestHand(_)
            | Amount::MostDrawnThisTurn(_)
            | Amount::OpponentsDealtCombatDamage
            | Amount::OpponentsWithLargerHands
            | Amount::PlayersWithHandAtMost(_)
            | Amount::OpponentsWithHandAtMost(_)
            | Amount::PlaneswalkerActivationsThisTurn
            | Amount::SacrificedThisTurn(_)
            | Amount::AllSacrificedThisTurn(_)
            | Amount::DiscardsThisTurn(_)
            | Amount::PlayersWhoDiscardedThisTurn
            | Amount::OpponentDrawsThisTurn
            | Amount::LifeBelowStarting
            | Amount::CommanderCasts
            | Amount::LinkedCardsManaValue
            | Amount::CastThisTurnFrom(_)
            | Amount::LinkedCardCount
            | Amount::OpponentsWithDraws(_)
            | Amount::OpponentsWithLandEntries(_)
            | Amount::OpponentsAttackedThisCombat
            | Amount::PlayersBeingAttacked(_)
            | Amount::OpponentsAttackedThisTurn
            | Amount::StartingLife
            | Amount::YourSpeed
            | Amount::HasInitiative
            | Amount::CardsInExileOwnedBy(_)
            | Amount::AllCardsInExile
            | Amount::OwnedExileWithCounter(_)
            | Amount::CompletedDungeons
            | Amount::PlayersWithMore { .. }
            | Amount::Revolt
            | Amount::Void
            | Amount::CastThisTurn { .. }
            | Amount::PlayerCounters { .. } => true,
            // P/T is still being worked out in layer 7. Other properties
            // (including counters on the objects) are available already.
            Amount::Among {
                what:
                    Aggregate::Different(Measure::Power | Measure::Toughness)
                    | Aggregate::TotalToughness,
                ..
            } => false,
            Amount::Count(s)
            | Amount::Among { of: s, .. }
            | Amount::FewestControlled { of: s, .. }
            | Amount::MostControlled { of: s, .. }
            | Amount::BattlefieldAndGraveyards(s)
            | Amount::Greatest {
                of: s,
                what: Measure::ManaValue,
            } => !s.looks_at_pt(),
            // CR 608.2i. Don't make an entering object's P/T depend on a count
            // that in turn asks for its P/T as it entered.
            Amount::EnteredThisTurn { what, .. } => what.iter().all(|s| !s.looks_at_pt()),
            // D-2715. Reading a card's own CDA is safe in 7c, but
            // must not become a dependency of another such definition.
            Amount::InGraveyards { cards, what } => {
                *what != GraveyardProperty::GreatestPower && cards.iter().all(|s| !s.looks_at_pt())
            }
            Amount::CountPair { filters, .. } | Amount::ExtremeCountPair { filters, .. } => {
                filters.iter().all(|s| !s.looks_at_pt())
            }
            Amount::CardsIn { zone, cards } => {
                *zone != CardZone::Battlefield && cards.iter().all(|s| !s.looks_at_pt())
            }
            Amount::Calc(base, _) => base.countable_in_layers(),
            Amount::IfAtLeast { test, .. } => test.countable_in_layers(),
            _ => false,
        }
    }
}

/// Arithmetic on an [`Amount`]. Results never go below 0.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Calc {
    Plus(u32),
    Minus(u32),
    /// `n` minus the amount.
    From(u32),
    Times(u32),
    HalfUp,
    HalfDown,
    /// No more than.
    AtMost(u32),
    /// No less than.
    AtLeast(u32),
    /// Branch on an unsigned quantity, e.g. a count of paid sacrifices.
    IfEqual {
        value: u32,
        then: u32,
        otherwise: u32,
    },
    /// Two raised to the amount. The draw engine preserves larger
    /// counts symbolically even when ordinary amounts would saturate.
    TwoToPower,
    /// D-1725. Remainder of an unsigned count by a positive divisor.
    Remainder(core::num::NonZeroU32),
    /// CR 107.1. One third of an unsigned quantity, rounded up.
    ThirdUp,
}

impl Calc {
    pub fn apply(self, v: u32) -> u32 {
        match self {
            Calc::TwoToPower => 1u32.checked_shl(v).unwrap_or(u32::MAX),
            Calc::Remainder(n) => v % n,
            Calc::Plus(n) => v.saturating_add(n),
            Calc::Minus(n) => v.saturating_sub(n),
            Calc::From(n) => n.saturating_sub(v),
            Calc::Times(n) => v.saturating_mul(n),
            Calc::ThirdUp => v.div_ceil(3),
            Calc::HalfUp => v.div_ceil(2),
            Calc::HalfDown => v / 2,
            Calc::AtMost(n) => v.min(n),
            Calc::AtLeast(n) => v.max(n),
            Calc::IfEqual {
                value,
                then,
                otherwise,
            } => {
                if v == value {
                    then
                } else {
                    otherwise
                }
            }
        }
    }
}

/// What of a permanent is measured ([`Amount::Greatest`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Measure {
    Power,
    Toughness,
    ManaValue,
    /// CR 105.2, 613.1e. Count distinct colors of this object.
    ColorCount,
}

/// CR 903.4: a card's color identity — the colors of mana symbols in its mana cost or rules
/// text, plus its color indicator. (Basic land types are handled by CR 903.5d.)
pub fn color_identity(def: &CardDef) -> Vec<Color> {
    fn add_cost(m: &ManaCost, out: &mut Vec<Color>) {
        for s in &m.symbols {
            match s {
                ManaSymbol::Colored(c)
                | ManaSymbol::Phyrexian(c)
                | ManaSymbol::ColorlessHybrid(c)
                | ManaSymbol::MonocoloredHybrid(c) => out.push(*c),
                ManaSymbol::Hybrid(a, b) | ManaSymbol::HybridPhyrexian(a, b) => {
                    out.extend([*a, *b])
                }
                _ => {}
            }
        }
    }

    fn add_type(t: ManaType, out: &mut Vec<Color>) {
        if let Some(c) = Color::ALL
            .into_iter()
            .find(|c| ManaType::from_color(*c) == t)
        {
            out.push(c);
        }
    }

    // CR 903.4: symbols in the text count even for modes and optional payments
    // that are never chosen. "One mana of any color" has no mana symbols.
    fn effect(e: &Effect, out: &mut Vec<Color>) {
        match e {
            Effect::RollDice(roll) => roll.instructions().for_each(|e| effect(e, out)),
            Effect::FlipUntilStop(v)
            | Effect::Seq(v)
            | Effect::Together(v)
            | Effect::ChooseOne { options: v, .. } => v.iter().for_each(|e| effect(e, out)),
            Effect::ReturnOneDealer(e)
            | Effect::PayTargetEnergy(e)
            | Effect::May(e)
            | Effect::SurveilForResult { then: e, .. }
            | Effect::RemoveForResult { then: e, .. }
            | Effect::RemoveAllButForResult { then: e, .. }
            | Effect::RemoveAmongForResult { then: e, .. }
            | Effect::RemoveChosenForResult { then: e, .. }
            | Effect::Imprint(e)
            | Effect::UnlessTapEntrant(e)
            | Effect::Note(e)
            | Effect::GrantCreatedTokens { create: e, .. }
            | Effect::EachTarget(e)
            | Effect::CantBeRegenerated(e)
            | Effect::PlayerMay { effect: e, .. }
            | Effect::If { then: e, .. } => effect(e, out),
            Effect::ChooseCoinCount {
                won: then,
                lost: otherwise,
                ..
            }
            | Effect::FlipCoin {
                won_or_heads: then,
                lost_or_tails: otherwise,
                ..
            }
            | Effect::Clash {
                won: then,
                otherwise,
                ..
            }
            | Effect::IfElse {
                then, otherwise, ..
            }
            | Effect::EachMayDiscardToDraw {
                on_match: then,
                on_other: otherwise,
                ..
            }
            | Effect::IfDone {
                first: then,
                then: otherwise,
            } => {
                effect(then, out);
                effect(otherwise, out);
            }
            Effect::PayManaForDraw(mana) => add_cost(mana, out),
            Effect::Pay { cost, unpaid, .. } | Effect::PayForEachCounter { cost, unpaid, .. } => {
                if let Some(m) = &cost.mana {
                    add_cost(m, out);
                }
                if let Effect::Pay { paid, .. } = e {
                    effect(paid, out);
                }
                effect(unpaid, out);
            }
            Effect::TapForX { paid, .. } => effect(paid, out),
            Effect::PersistentMana(m) => effect(&m.add, out),
            Effect::AddMana { mana, .. } => add_type(*mana, out),
            Effect::AddManaOf { of, .. } | Effect::AddManaCombination { of, .. }
                if of.len() < 5 || of.contains(&ManaType::Colorless) =>
            {
                of.iter().for_each(|t| add_type(*t, out))
            }
            _ => {}
        }
    }

    let mut out = if def.colors.as_deref() == Some(&Color::ALL[..])
        && def
            .commander_rules()
            .any(|r| *r == CommanderRule::ExemptAllColors)
    {
        Vec::new()
    } else {
        def.colors.clone().unwrap_or_default()
    };
    if let Some(m) = &def.mana_cost {
        add_cost(m, &mut out);
    }
    for a in def.abilities.iter().chain(&def.granted) {
        if let AbilityDef::Activated { cost, .. }
        | AbilityDef::Mana { cost, .. }
        | AbilityDef::AlternativeCost(AltCost { cost, .. })
        | AbilityDef::OptionalCost { cost, .. }
        | AbilityDef::AdditionalCost(cost) = a
            && let Some(m) = &cost.mana
        {
            add_cost(m, &mut out);
        }
        match a {
            AbilityDef::TurnUp { cost, .. }
            | AbilityDef::Suspend { mana: cost, .. }
            | AbilityDef::AlternativeCost(AltCost {
                kind: AltKind::Plot { mana: cost },
                ..
            }) => add_cost(cost, &mut out),
            AbilityDef::KickerPair(costs) => {
                for m in costs {
                    add_cost(m, &mut out);
                }
            }
            AbilityDef::AdditionalCostChoice(options) => {
                for m in options.iter().filter_map(|c| c.mana.as_ref()) {
                    add_cost(m, &mut out);
                }
            }
            AbilityDef::Activated { body, .. }
            | AbilityDef::Triggered { body, .. }
            | AbilityDef::Spell(body)
            | AbilityDef::AlternativeCost(AltCost {
                kind: AltKind::Overload(body) | AltKind::Cleave(body),
                ..
            }) => {
                // CR 903.4. Printed mode prices contribute to color identity.
                if let Body::Modal {
                    mode_costs,
                    escalate,
                    ..
                } = body
                {
                    for price in mode_costs.iter().chain(escalate) {
                        add_cost(price, &mut out);
                    }
                }
                for mode in body.modes() {
                    effect(&mode.effect, &mut out);
                }
            }
            AbilityDef::CombatRule { rule, .. } => {
                let mut r = rule;
                while let CombatRule::Conditional { rule, .. } = r {
                    r = rule;
                }
                if let CombatRule::AttackPhyrexian { color, .. } = r {
                    out.push(*color);
                }
            }
            AbilityDef::FlexibleSpellReduction(colors) => out.extend_from_slice(colors),
            AbilityDef::ExileHandForMana(t) => add_type(*t, &mut out),
            AbilityDef::Mana { produce, then, .. } => {
                if let Some(e) = then {
                    effect(e, &mut out);
                }
                let named: Vec<ManaType> = match produce {
                    ManaProduce::One(t)
                    | ManaProduce::ForPlayer(t)
                    | ManaProduce::IfLinked { mana: t, .. } => alloc::vec![*t],
                    ManaProduce::AnyColor
                    | ManaProduce::AnyForPlayer
                    | ManaProduce::Devotion
                    | ManaProduce::AnyColorIfCounter(_)
                    | ManaProduce::StoredType
                    | ManaProduce::DoublePool
                    | ManaProduce::CounterThenMana(_)
                    | ManaProduce::RevealForColorless { .. }
                    | ManaProduce::ExiledColors
                    | ManaProduce::ImprintedColor
                    | ManaProduce::ExiledCreaturePlusOne
                    | ManaProduce::DifferentPair
                    | ManaProduce::CommanderIdentity => Vec::new(),
                    ManaProduce::LandPlayed { before, after } => alloc::vec![*before, *after],
                    ManaProduce::OneOf(of) => of.clone(),
                    ManaProduce::Times { of, .. }
                    | ManaProduce::Combination { of, .. }
                    | ManaProduce::Counted { of, .. }
                    | ManaProduce::CombinationCounted { of, .. }
                        if of.len() < 5 =>
                    {
                        of.clone()
                    }
                    // "One mana of the chosen color" has no mana symbol.
                    ManaProduce::Chosen { also, .. } => also.clone(),
                    ManaProduce::Times { .. }
                    | ManaProduce::Combination { .. }
                    | ManaProduce::Counted { .. }
                    | ManaProduce::CombinationCounted { .. }
                    | ManaProduce::ColorAmong { .. }
                    | ManaProduce::SourceColor
                    | ManaProduce::GraveyardColor { .. }
                    | ManaProduce::EachColorAmong { .. }
                    | ManaProduce::Reflected { .. }
                    | ManaProduce::SacrificedLand
                    | ManaProduce::ReflectedCounted { .. } => Vec::new(),
                    ManaProduce::Fixed(v) => v.clone(),
                };
                for t in named {
                    add_type(t, &mut out);
                }
            }
            _ => {}
        }
    }
    // CR 903.4d–e: include back faces and alternative characteristics.
    // CR 713.1b. Neither half of a meld result has characteristics of its own.
    if def.layout != Layout::Meld {
        for f in &def.faces {
            out.extend(color_identity(f));
        }
    }
    out.sort();
    out.dedup();
    out
}

/// A card file: the definition plus authoring metadata (spec §7.1). Parsed by `card-db`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CardScript {
    /// Only verified cards load in strict mode (CLAUDE.md invariant 8).
    pub verified: bool,
    /// Names of tests covering this card; every verified card must name at least one.
    #[serde(default)]
    pub tests: Vec<String>,
    pub card: CardDef,
}

/// The set of card definitions a game uses. Stored once per game (behind an `Arc`) and
/// referenced by [`CardDefId`] from every object, so saves are self-contained without
/// duplicating card data per object (docs/decisions.md D-005).
// Serialization in type_words.rs. Keep derived rule data out of saves.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct CardCatalog {
    pub defs: Vec<CardDef>,
    /// CR 612.2. Only the distinct texts reachable in this catalog.
    /// Separate from the printed entries, deck lists and naming choices.
    type_words: Option<Box<type_words::Texts>>,
    /// D-2400. Catalog capability, rebuilt on load with the other
    /// derived data. No deck or hidden-zone lookup is involved.
    watches_combat_sources: bool,
    /// CR 201.3a–b. A second printing resolves to the same entry
    /// before a game starts, including during deck construction.
    printing_names: BTreeMap<String, CardDefId>,
    /// Rule text, separate from all cards and from the serialized catalog. Kept
    /// here so an ability on the stack has the same lookup in games and clients.
    monarch: MonarchText,
    /// CR 702.179d. Inherent to a player with speed.
    speed: SpeedText,
    /// CR 729.1. A player with rad counters has an inherent trigger.
    radiation: RadiationText,
    initiative: undercity::InitiativeText,
    undercity: undercity::UndercityText,
    dungeons: undercity::DungeonText,
    /// CR 702.147. The same triggered text on any permanent with decayed.
    decayed: DecayedText,
    /// CR 701.54. The Ring is a named emblem, never a deck entry.
    ring: RingText,
    /// CR 305.6. Activated mana abilities gained from lands.
    land_mana: LandManaText,
    /// CR 701.65a. A payment defined by the rules. Never a
    /// printed alternative cost of any face.
    airbend: AirbendText,
    /// CR 702.170c–d. A plotted card needn't have a plot ability.
    plotted: PlottedText,
    /// CR 702.143e. A foretell price granted to the card in hand.
    granted_foretell: GrantedForetellText,
    /// CR 702.62. Grant the triggers only, with no printed cost.
    suspend: SuspendText,
    /// CR 708.2. Shared copiable values without a deck entry.
    face_down: FaceDownText,
}

impl CardDefId {
    /// CR 726.2 rule text only. Never a card, source, deck entry or game object.
    pub const MONARCH: Self = Self(u32::MAX);
    /// Nameless 2/2, with or without ward. The id carries no
    /// information about the card that is face down.
    pub const DISGUISED: Self = Self(u32::MAX - 1);
    pub const FACE_DOWN: Self = Self(u32::MAX - 2);
    /// CR 406.3a. Face-down cards in exile have no characteristics.
    pub const FORETOLD: Self = Self(u32::MAX - 3);
    /// Rule text only. The actual source is always the attacking permanent.
    pub const DECAYED: Self = Self(u32::MAX - 4);
    /// Rule text only. Never a card or a deck entry.
    pub const LAND_MANA: Self = Self(u32::MAX - 5);
    pub const RING: Self = Self(u32::MAX - 6);
    pub const AIRBEND: Self = Self(u32::MAX - 7);
    pub const SPEED: Self = Self(u32::MAX - 8);
    pub const PLOTTED: Self = Self(u32::MAX - 9);
    pub const SUSPEND: Self = Self(u32::MAX - 10);
    pub const RADIATION: Self = Self(u32::MAX - 11);
    pub const INITIATIVE: Self = Self(u32::MAX - 12);
    pub const UNDERCITY: Self = Self(u32::MAX - 13);
    pub const LOST_MINE: Self = Self(u32::MAX - 17);
    pub const TOMB: Self = Self(u32::MAX - 18);
    pub const MAD_MAGE: Self = Self(u32::MAX - 19);
    pub const GRANTED_FORETELL: Self = Self(u32::MAX - 14);
    pub const FACE_DOWN_FOREST: Self = Self(u32::MAX - 15);
    pub const FACE_DOWN_CYBERMAN: Self = Self(u32::MAX - 16);
    pub const FACE_DOWN_HORROR: Self = Self(u32::MAX - 20);
}

impl AbilityId {
    pub const AIRBEND: Self = Self::printed(CardDefId::AIRBEND, 0);
    pub const PLOTTED: Self = Self::printed(CardDefId::PLOTTED, 0);
    pub const GRANTED_FORETELL: Self = Self::printed(CardDefId::GRANTED_FORETELL, 0);
    pub const DECAYED_ATTACK: Self = Self::printed(CardDefId::DECAYED, 0);
    pub const SPEED_TRIGGER: Self = Self::printed(CardDefId::SPEED, 0);
    pub const RADIATION: Self = Self::printed(CardDefId::RADIATION, 0);
    pub const INITIATIVE_TAKEN: Self = Self::printed(CardDefId::INITIATIVE, 0);
    pub const INITIATIVE_UPKEEP: Self = Self::printed(CardDefId::INITIATIVE, 1);
    pub const INITIATIVE_TRANSFER: Self = Self::printed(CardDefId::INITIATIVE, 2);
    pub const MONARCH_DRAW: Self = Self::printed(CardDefId::MONARCH, 0);
    pub const MONARCH_TRANSFER: Self = Self::printed(CardDefId::MONARCH, 1);
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct SuspendText(Box<CardDef>);

impl Default for SuspendText {
    fn default() -> Self {
        Self(Box::new(CardDef {
            granted: alloc::vec![suspend_trigger(false), suspend_trigger(true)],
            ..CardDef::default()
        }))
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct GrantedForetellText(Box<CardDef>);

impl Default for GrantedForetellText {
    fn default() -> Self {
        Self(Box::new(CardDef {
            abilities: alloc::vec![AbilityDef::AlternativeCost(AltCost {
                kind: AltKind::Foretell,
                cost: Cost::default(),
                only_if: None,
                own_mana: true
            })],
            ..CardDef::default()
        }))
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct PlottedText(Box<CardDef>);

impl Default for PlottedText {
    fn default() -> Self {
        let alt = AbilityDef::AlternativeCost(AltCost {
            // Only this alternative cost is used. The card does not
            // gain a plot special action (CR 702.170c).
            kind: AltKind::Plot {
                mana: ManaCost::default(),
            },
            cost: Cost::default(),
            only_if: None,
            own_mana: false,
        });
        Self(Box::new(CardDef {
            abilities: alloc::vec![alt],
            ..CardDef::default()
        }))
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct AirbendText(Box<CardDef>);

impl Default for AirbendText {
    fn default() -> Self {
        let alt = AbilityDef::AlternativeCost(AltCost {
            kind: AltKind::Rather,
            cost: Cost {
                mana: Some(ManaCost {
                    symbols: alloc::vec![ManaSymbol::Generic(2)],
                }),
                ..Cost::default()
            },
            only_if: None,
            own_mana: false,
        });
        Self(Box::new(CardDef {
            abilities: alloc::vec![alt],
            ..CardDef::default()
        }))
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct LandManaText(Box<CardDef>);

impl Default for LandManaText {
    fn default() -> Self {
        let abilities = Color::ALL
            .into_iter()
            .map(|c| AbilityDef::Mana {
                cost: Cost {
                    tap: true,
                    ..Cost::default()
                },
                produce: ManaProduce::One(ManaType::from_color(c)),
                instant_speed: false,
                once_each_turn: false,
                only_if: None,
                spend: None,
                riders: ManaRiders::default(),
                then: None,
            })
            .collect();
        Self(Box::new(CardDef {
            abilities,
            ..CardDef::default()
        }))
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct DecayedText(Box<CardDef>);

impl Default for DecayedText {
    fn default() -> Self {
        let triggered = |when, effect| AbilityDef::Triggered {
            when,
            intervening_if: None,
            body: Body::Effect(Mode {
                targets: Vec::new(),
                groups: Vec::new(),
                effect,
            }),
            once_each_turn: false,
        };
        Self(Box::new(CardDef {
            name: "Decayed".into(),
            abilities: alloc::vec![triggered(
                Trigger::Attacks(ObjFilter::This),
                Effect::DelayedTrigger {
                    ability: 0,
                    window: DelayWindow::Next,
                    player: None,
                    amount: None,
                    objects: None,
                    one: false,
                    every_time: false
                }
            )],
            granted: alloc::vec![triggered(
                Trigger::BeginningOf {
                    step: TriggerStep::EndCombat,
                    whose: Who::Any
                },
                Effect::SacrificeThis
            )],
            ..CardDef::default()
        }))
    }
}

/// CR 701.54c. Real command-zone objects refer to these
/// granted abilities without making the emblem a deck card.
/// The remembered object of each trigger is the current bearer.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct RingText(Box<CardDef>);
impl Default for RingText {
    fn default() -> Self {
        let trigger = |when, effect| AbilityDef::Triggered {
            when,
            intervening_if: None,
            body: Body::Effect(Mode {
                targets: Vec::new(),
                groups: Vec::new(),
                effect,
            }),
            once_each_turn: false,
        };
        Self(Box::new(CardDef {
            name: "The Ring".into(),
            granted: alloc::vec![
                AbilityDef::Static {
                    affected: Affected::Remembered,
                    effects: alloc::vec![ContinuousEffect::MakeLegendary],
                    only_if: None
                },
                trigger(
                    Trigger::Attacks(ObjFilter::Remembered),
                    Effect::Seq(alloc::vec![
                        Effect::Draw {
                            who: PlayerRef::You,
                            amount: Amount::Fixed(1)
                        },
                        Effect::Discard {
                            who: PlayerRef::You,
                            amount: Amount::Fixed(1),
                            cards: Vec::new(),
                            by: Picker::Owner,
                            shown: HandShown::No,
                            unless: Vec::new()
                        }
                    ])
                ),
                trigger(
                    Trigger::BlockedBy {
                        attacker: ObjFilter::Remembered,
                        blocker: ObjFilter::Matching(Selector::default())
                    },
                    Effect::DelayedTrigger {
                        ability: 4,
                        window: DelayWindow::Next,
                        player: None,
                        amount: None,
                        objects: Some(ObjRef::Triggering),
                        one: false,
                        every_time: false
                    }
                ),
                trigger(
                    Trigger::Damage {
                        by: Some(ObjFilter::Remembered),
                        to: DamageTo::Player(Who::Any),
                        combat: Some(true),
                        per: DamagePer::Each
                    },
                    Effect::LoseLife {
                        who: PlayerRef::EachOpponent,
                        amount: Amount::Fixed(3)
                    }
                ),
                trigger(
                    Trigger::BeginningOf {
                        step: TriggerStep::EndCombat,
                        whose: Who::Any
                    },
                    Effect::ControllerSacrifices {
                        what: ObjRef::Noted
                    }
                ),
            ],
            ..CardDef::default()
        }))
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct SpeedText(Box<CardDef>);
impl Default for SpeedText {
    fn default() -> Self {
        Self(Box::new(CardDef {
            name: "Speed".into(),
            abilities: alloc::vec![AbilityDef::Triggered {
                when: Trigger::OpponentsLostLifeForSpeed,
                intervening_if: Some(Condition::MaxSpeed(false)),
                body: Body::Effect(Mode {
                    targets: Vec::new(),
                    groups: Vec::new(),
                    effect: Effect::IncreaseSpeed
                }),
                once_each_turn: true,
            }],
            ..CardDef::default()
        }))
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct RadiationText(Box<CardDef>);

impl Default for RadiationText {
    fn default() -> Self {
        let rad = Amount::PlayerCounters {
            players: Who::You,
            kind: CounterKind::RAD,
            highest: false,
        };
        let nonlands = Amount::Noted(alloc::vec![Selector {
            not_types: alloc::vec![CardType::Land],
            ..Selector::default()
        }]);
        let who = PlayerRef::TriggeringPlayer;
        Self(Box::new(CardDef {
            name: "Radiation".into(),
            abilities: alloc::vec![AbilityDef::Triggered {
                when: Trigger::BeginningOf {
                    step: TriggerStep::PrecombatMain,
                    whose: Who::Any
                },
                intervening_if: Some(Condition::Compare {
                    amount: rad.clone(),
                    cmp: Cmp::AtLeast,
                    n: 1,
                }),
                body: Body::Effect(Mode {
                    targets: Vec::new(),
                    groups: Vec::new(),
                    effect: Effect::Seq(alloc::vec![
                        Effect::Note(Box::new(Effect::Mill {
                            who,
                            amount: Amount::PerPlayer(Box::new(rad)),
                        })),
                        Effect::LoseLife {
                            who,
                            amount: nonlands.clone()
                        },
                        Effect::RemoveCounters {
                            from: CounterSubject::Players(who),
                            kind: Some(CounterKind::RAD),
                            count: Some(nonlands),
                            up_to: false,
                        },
                    ]),
                }),
                once_each_turn: false,
            }],
            ..CardDef::default()
        }))
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct MonarchText(Box<CardDef>);

impl Default for MonarchText {
    fn default() -> Self {
        let inherent = |when, effect| AbilityDef::Triggered {
            when,
            intervening_if: None,
            body: Body::Effect(Mode {
                targets: Vec::new(),
                groups: Vec::new(),
                effect,
            }),
            once_each_turn: false,
        };
        Self(Box::new(CardDef {
            name: "The monarch".into(),
            abilities: alloc::vec![
                inherent(
                    Trigger::MonarchEndStep,
                    Effect::Draw {
                        who: PlayerRef::TriggeringPlayer,
                        amount: Amount::Fixed(1),
                    }
                ),
                inherent(
                    Trigger::MonarchCombatDamage,
                    Effect::BecomeMonarch {
                        who: PlayerRef::TriggeringController,
                    }
                ),
            ],
            ..CardDef::default()
        }))
    }
}

/// CR 702.21a. Both printed ward and the ward of a disguised
/// creature use the same triggered ability and cost grammar.
pub fn ward(cost: Cost) -> AbilityDef {
    ward_ability(cost, None)
}

/// CR 608.2h, 702.21a. The ward controller measures X when
/// the trigger resolves. The opponent is the payer.
pub fn ward_per_player_counter(kind: CounterKind) -> AbilityDef {
    ward_ability(
        Cost {
            mana: Some(ManaCost {
                symbols: alloc::vec![ManaSymbol::X],
            }),
            ..Cost::default()
        },
        Some(Amount::PlayerCounters {
            players: Who::You,
            kind,
            highest: false,
        }),
    )
}

/// CR 608.2h, 702.21a. Resolve the power of the ward source before
/// the opponent chooses whether to pay that much life.
pub fn ward_life_for_power() -> AbilityDef {
    ward_ability(
        Cost {
            life_x: true,
            ..Cost::default()
        },
        Some(Amount::SourcePower),
    )
}

fn ward_ability(cost: Cost, count: Option<Amount>) -> AbilityDef {
    let pay = Effect::Pay {
        who: PlayerRef::TriggeringPlayer,
        cost,
        paid: Box::new(Effect::Seq(Vec::new())),
        unpaid: Box::new(Effect::CounterIt {
            what: ObjRef::Triggering,
        }),
    };
    AbilityDef::Triggered {
        when: Trigger::Ward,
        intervening_if: None,
        body: Body::Effect(Mode {
            targets: Vec::new(),
            effect: match count {
                Some(x) => Effect::Seq(alloc::vec![Effect::SetX(x), pay]),
                None => pay,
            },
            groups: Vec::new(),
        }),
        once_each_turn: false,
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct FaceDownText(Box<[CardDef; 6]>);

impl Default for FaceDownText {
    fn default() -> Self {
        let plain = CardDef {
            card_types: alloc::vec![CardType::Creature],
            power: Some(2),
            toughness: Some(2),
            ..CardDef::default()
        };
        let disguised = CardDef {
            abilities: alloc::vec![ward(Cost {
                mana: Some(ManaCost {
                    symbols: alloc::vec![ManaSymbol::Generic(2)]
                }),
                ..Cost::default()
            })],
            ..plain.clone()
        };
        let forest = CardDef {
            card_types: alloc::vec![CardType::Land],
            land_types: alloc::vec![BasicLandType::Forest],
            ..CardDef::default()
        };
        let horror = CardDef {
            creature_types: alloc::vec!["Horror".into()],
            ..plain.clone()
        };
        let cyberman = CardDef {
            card_types: alloc::vec![CardType::Artifact, CardType::Creature],
            creature_types: alloc::vec!["Cyberman".into()],
            ..plain.clone()
        };
        Self(Box::new([
            plain,
            disguised,
            CardDef::default(),
            forest,
            cyberman,
            horror,
        ]))
    }
}

impl CardCatalog {
    /// A trigger can look back to combat before its source entered.
    pub fn watches_combat_sources(&self) -> bool {
        self.watches_combat_sources
    }

    fn observe_combat_sources(&mut self, start: usize) {
        self.watches_combat_sources |= self.defs[start..]
            .iter()
            .flat_map(|def| def.abilities.iter().chain(&def.granted))
            .any(|ability| {
                matches!(ability, AbilityDef::Triggered {body,..}
                if body.modes().iter().any(|mode| mode.targets.iter().any(|f|
                    matches!(f, TargetFilter::NonlandOfCombatRecipient { .. }))))
            });
    }

    pub fn get(&self, id: CardDefId) -> &CardDef {
        match id {
            CardDefId::SPEED => &self.speed.0,
            CardDefId::RADIATION => &self.radiation.0,
            CardDefId::INITIATIVE => &self.initiative.0,
            CardDefId::UNDERCITY => &self.undercity.0,
            CardDefId::LOST_MINE => &self.dungeons.0[0],
            CardDefId::TOMB => &self.dungeons.0[1],
            CardDefId::MAD_MAGE => &self.dungeons.0[2],
            CardDefId::MONARCH => &self.monarch.0,
            CardDefId::DECAYED => &self.decayed.0,
            CardDefId::RING => &self.ring.0,
            CardDefId::AIRBEND => &self.airbend.0,
            CardDefId::PLOTTED => &self.plotted.0,
            CardDefId::GRANTED_FORETELL => &self.granted_foretell.0,
            CardDefId::SUSPEND => &self.suspend.0,
            CardDefId::LAND_MANA => &self.land_mana.0,
            CardDefId::FACE_DOWN => &self.face_down.0[0],
            CardDefId::DISGUISED => &self.face_down.0[1],
            CardDefId::FORETOLD => &self.face_down.0[2],
            CardDefId::FACE_DOWN_FOREST => &self.face_down.0[3],
            CardDefId::FACE_DOWN_CYBERMAN => &self.face_down.0[4],
            CardDefId::FACE_DOWN_HORROR => &self.face_down.0[5],
            _ if id.0 >= type_words::FIRST => self
                .type_words
                .as_ref()
                .expect("catalog text")
                .definition(id),
            _ => &self.defs[id.0 as usize],
        }
    }

    pub fn ability(&self, id: AbilityId) -> &AbilityDef {
        self.get(id.card).ability(id)
    }

    /// Add a card. Its other faces get entries of their own right after it, so face `n`
    /// of the card at `id` is at `id + n` ([`CardCatalog::face`]).
    pub fn add(&mut self, def: CardDef) -> CardDefId {
        let id = CardDefId(u32::try_from(self.defs.len()).expect("catalog overflow"));
        let faces: Vec<CardDef> = def
            .faces
            .iter()
            .map(|f| CardDef {
                face_of: Some(id),
                layout: def.layout,
                ..f.clone()
            })
            .collect();
        assert!(
            self.defs.len() + faces.len() < type_words::FIRST as usize,
            "catalog overflow"
        );
        self.defs.push(def);
        self.defs.extend(faces);
        self.observe_combat_sources(id.0 as usize);
        id
    }

    /// The entry of face `face` of the card `card` (0: the card itself, its front face).
    pub fn face(&self, card: CardDefId, face: u8) -> CardDefId {
        debug_assert!(
            face as usize <= self.get(card).faces.len(),
            "no face {face}"
        );
        CardDefId(card.0 + u32::from(face))
    }

    /// The card a catalog entry is a face of (itself for a front face).
    pub fn card_of(&self, entry: CardDefId) -> CardDefId {
        self.get(entry).face_of.unwrap_or(entry)
    }

    /// Register an interchangeable name for a card already in this
    /// catalog. A name cannot shadow another card or expose a back face.
    pub fn add_printing_name(&mut self, name: String, card: CardDefId) -> bool {
        if name.trim().is_empty()
            || self.find(&name).is_some()
            || self
                .defs
                .get(card.0 as usize)
                .is_none_or(|d| d.token || d.face_of.is_some())
        {
            return false;
        }
        self.printing_names.insert(name, card);
        true
    }

    /// CR 201.3–4. Public, alphabetical choices mapped to their
    /// equivalent printed names. Both split halves and alternate faces
    /// have their own entries. A token alone never contributes a name.
    pub fn card_name_choices(&self) -> BTreeMap<&str, &str> {
        self.card_name_ids(false)
            .into_iter()
            .map(|(name, id)| (name, self.get(id).name.as_str()))
            .collect()
    }

    /// CR 201.4. Filter the characteristics of the named face or
    /// half, independently of all other faces. An interchangeable
    /// printing names the same definition.
    pub fn card_name_ids(&self, nonland: bool) -> BTreeMap<&str, CardDefId> {
        let valid = |d: &CardDef| {
            !d.token
                && !d.name.is_empty()
                && !(d.layout == Layout::Split && d.face_of.is_none())
                && !(nonland && d.has_type(CardType::Land))
        };
        let mut names: BTreeMap<_, _> = self
            .defs
            .iter()
            .enumerate()
            .filter(|(_, d)| valid(d))
            .map(|(i, d)| (d.name.as_str(), CardDefId(i as u32)))
            .collect();
        for (alias, id) in &self.printing_names {
            let def = self.get(*id);
            if def.layout != Layout::Split && valid(def) {
                names.insert(alias.as_str(), *id);
            }
        }
        names
    }

    /// Look up a card by its key, name or interchangeable printing.
    /// Back faces are never separate deck entries.
    pub fn find(&self, name: &str) -> Option<CardDefId> {
        self.defs
            .iter()
            .position(|d| d.face_of.is_none() && d.key.as_deref().unwrap_or(&d.name) == name)
            .map(|i| CardDefId(i as u32))
            .or_else(|| self.printing_names.get(name).copied())
            .or_else(|| self.type_words.as_ref()?.token(name))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_mana_cost() {
        let c = ManaCost::parse("{2}{G}{G}").unwrap();
        assert_eq!(
            c.symbols,
            [
                ManaSymbol::Generic(2),
                ManaSymbol::Colored(Color::Green),
                ManaSymbol::Colored(Color::Green)
            ]
        );
        assert_eq!(c.mana_value(), 4);
        assert!(ManaCost::parse("{2}{G").is_err());
        assert!(ManaCost::parse("G").is_err());
    }

    #[test]
    fn mana_cost_serializes_as_text() {
        let c = ManaCost::parse("{X}{1}{C}{R}").unwrap();
        let s = serde_json::to_string(&c).unwrap();
        assert_eq!(s, r#""{X}{1}{C}{R}""#);
        assert_eq!(serde_json::from_str::<ManaCost>(&s).unwrap(), c);
        assert!(c.has_x());
        assert_eq!(c.mana_value(), 3);
    }

    #[test]
    fn externally_tagged_effects() {
        let e = Effect::DealDamage {
            to: TargetRef::Target(0),
            amount: Amount::X,
            by: DamageBy::This,
        };
        let s = serde_json::to_string(&e).unwrap();
        assert_eq!(
            s,
            r#"{"DealDamage":{"to":{"Target":0},"amount":"X","by":"This"}}"#
        );
    }
}
