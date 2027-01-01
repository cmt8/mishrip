//! The creature types (CR 205.3m (2026-11-06)) and the values a player can choose "as this
//! enters" or while a spell resolves: a creature type, a color (CR 105.4).

use crate::{CardType, Color};
use alloc::string::{String, ToString};
use alloc::vec::Vec;
use serde::{Deserialize, Serialize};

/// CR 205.3m: every creature type, sorted (byte order, for binary search). The CR's curly
/// apostrophes are written straight, as type lines have them ("C'tan").
pub const CREATURE_TYPES: [&str; 367] = [
    "Advisor",
    "Aenar",
    "Aetherborn",
    "Alien",
    "Ally",
    "Andorian",
    "Android",
    "Angel",
    "Antelope",
    "Ape",
    "Archer",
    "Archon",
    "Armadillo",
    "Army",
    "Artificer",
    "Assassin",
    "Assembly-Worker",
    "Astartes",
    "Atog",
    "Aurochs",
    "Avatar",
    "Azra",
    "Badger",
    "Bajoran",
    "Balloon",
    "Barbarian",
    "Bard",
    "Basilisk",
    "Bat",
    "Bear",
    "Beast",
    "Beaver",
    "Beeble",
    "Beholder",
    "Berserker",
    "Betazoid",
    "Bird",
    "Bison",
    "Blinkmoth",
    "Boar",
    "Bolian",
    "Borg",
    "Brikar",
    "Bringer",
    "Brushwagg",
    "C'tan",
    "Caitian",
    "Camarid",
    "Camel",
    "Capybara",
    "Cardassian",
    "Caribou",
    "Carrier",
    "Cat",
    "Centaur",
    "Child",
    "Chimera",
    "Citizen",
    "Cleric",
    "Clown",
    "Cockatrice",
    "Construct",
    "Coward",
    "Coyote",
    "Crab",
    "Crocodile",
    "Custodes",
    "Cyberman",
    "Cyclops",
    "Dalek",
    "Dauthi",
    "Demigod",
    "Demon",
    "Denobulan",
    "Deserter",
    "Detective",
    "Devil",
    "Dinosaur",
    "Djinn",
    "Doctor",
    "Dog",
    "Dragon",
    "Drake",
    "Dreadnought",
    "Drix",
    "Drone",
    "Druid",
    "Dryad",
    "Dwarf",
    "Echidna",
    "Edosian",
    "Efreet",
    "Egg",
    "El-Aurian",
    "Elder",
    "Eldrazi",
    "Elemental",
    "Elephant",
    "Elf",
    "Elk",
    "Employee",
    "Eternal",
    "Excalbian",
    "Eye",
    "Faerie",
    "Ferengi",
    "Ferret",
    "Fish",
    "Flagbearer",
    "Fox",
    "Fractal",
    "Frog",
    "Fungus",
    "Gamer",
    "Gamma",
    "Gargoyle",
    "Germ",
    "Giant",
    "Giraffe",
    "Gith",
    "Glimmer",
    "Gnoll",
    "Gnome",
    "Goat",
    "Goblin",
    "God",
    "Golem",
    "Gorgon",
    "Gorn",
    "Graveborn",
    "Gremlin",
    "Griffin",
    "Guest",
    "Hag",
    "Halfling",
    "Hamster",
    "Harpy",
    "Hedgehog",
    "Hellion",
    "Hero",
    "Hippo",
    "Hippogriff",
    "Hirogen",
    "Homarid",
    "Homunculus",
    "Horror",
    "Horse",
    "Human",
    "Hydra",
    "Hyena",
    "Illusion",
    "Illyrian",
    "Imp",
    "Incarnation",
    "Inhuman",
    "Inkling",
    "Inquisitor",
    "Insect",
    "Jackal",
    "Jellyfish",
    "Jem'Hadar",
    "Juggernaut",
    "Kangaroo",
    "Kavu",
    "Kelpien",
    "Kirin",
    "Kithkin",
    "Klingon",
    "Knight",
    "Kobold",
    "Kor",
    "Kraken",
    "Kree",
    "Kwejian",
    "Lamia",
    "Lammasu",
    "Lanthanite",
    "Leech",
    "Lemur",
    "Leviathan",
    "Lhurgoyf",
    "Licid",
    "Lizard",
    "Llama",
    "Lobster",
    "Manticore",
    "Masticore",
    "Medusan",
    "Melkotian",
    "Mercenary",
    "Merfolk",
    "Metathran",
    "Minion",
    "Minotaur",
    "Mite",
    "Mole",
    "Monger",
    "Mongoose",
    "Monk",
    "Monkey",
    "Moogle",
    "Moonfolk",
    "Mount",
    "Mouse",
    "Mutant",
    "Myr",
    "Mystic",
    "Na'kuhl",
    "Nautilus",
    "Necron",
    "Nephilim",
    "Nightmare",
    "Nightstalker",
    "Ninja",
    "Noble",
    "Noggle",
    "Nomad",
    "Nymph",
    "Ocampa",
    "Octopus",
    "Officer",
    "Ogre",
    "Ooze",
    "Orb",
    "Orc",
    "Orgg",
    "Orion",
    "Otter",
    "Ouphe",
    "Ox",
    "Oyster",
    "Pangolin",
    "Peasant",
    "Pegasus",
    "Pentavite",
    "Performer",
    "Pest",
    "Phelddagrif",
    "Phoenix",
    "Phyrexian",
    "Pilot",
    "Pincher",
    "Pirate",
    "Plant",
    "Platypus",
    "Porcupine",
    "Possum",
    "Praetor",
    "Primarch",
    "Prism",
    "Processor",
    "Q",
    "Qu",
    "Rabbit",
    "Raccoon",
    "Ranger",
    "Rat",
    "Rebel",
    "Reflection",
    "Rhino",
    "Rigger",
    "Robot",
    "Rogue",
    "Romulan",
    "Sable",
    "Salamander",
    "Samurai",
    "Sand",
    "Saproling",
    "Satyr",
    "Scarecrow",
    "Scientist",
    "Scion",
    "Scorpion",
    "Scout",
    "Sculpture",
    "Seal",
    "Serf",
    "Serpent",
    "Servo",
    "Shade",
    "Shaman",
    "Shapeshifter",
    "Shark",
    "Sheep",
    "Shi'ar",
    "Siren",
    "Skeleton",
    "Skrull",
    "Skunk",
    "Slith",
    "Sliver",
    "Sloth",
    "Slug",
    "Snail",
    "Snake",
    "Soldier",
    "Soltari",
    "Sorcerer",
    "Spawn",
    "Specter",
    "Spellshaper",
    "Sphinx",
    "Spider",
    "Spike",
    "Spirit",
    "Splinter",
    "Sponge",
    "Spy",
    "Squid",
    "Squirrel",
    "Starfish",
    "Surrakar",
    "Survivor",
    "Symbiote",
    "Synth",
    "Talaxian",
    "Talosian",
    "Tamarian",
    "Tellarite",
    "Tentacle",
    "Tetravite",
    "Thalakos",
    "Tholian",
    "Thopter",
    "Thrull",
    "Tiefling",
    "Time Lord",
    "Tosk",
    "Toy",
    "Treefolk",
    "Tribble",
    "Trill",
    "Trilobite",
    "Triskelavite",
    "Troll",
    "Turtle",
    "Tyranid",
    "Unicorn",
    "Utrom",
    "Vampire",
    "Varmint",
    "Vau-N'Akat",
    "Vedalken",
    "Villain",
    "Volver",
    "Vorta",
    "Vulcan",
    "Wall",
    "Walrus",
    "Warlock",
    "Warrior",
    "Weasel",
    "Weird",
    "Werewolf",
    "Whale",
    "Wizard",
    "Wolf",
    "Wolverine",
    "Wombat",
    "Worm",
    "Wraith",
    "Wurm",
    "Xindi",
    "Yeti",
    "Zombie",
    "Zubera",
];

/// One creature type of [`CREATURE_TYPES`] (CR 205.3m): what "choose a creature type"
/// chooses. Serialized as its name.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct CreatureType(u16);

impl CreatureType {
    /// The creature type called `name`, if it is one.
    pub fn named(name: &str) -> Option<CreatureType> {
        CREATURE_TYPES
            .binary_search(&name)
            .ok()
            .map(|i| CreatureType(i as u16))
    }

    pub fn name(self) -> &'static str {
        CREATURE_TYPES[self.0 as usize]
    }

    /// Every creature type, in [`CREATURE_TYPES`] order.
    pub fn all() -> impl Iterator<Item = CreatureType> {
        (0..CREATURE_TYPES.len() as u16).map(CreatureType)
    }
}

/// Split the words after the long dash of a type line (or of a Forge `Types:` line) into
/// subtypes. CR 205.3b: each word is a subtype, except a two-word creature type listed in
/// CR 205.3m ("Time Lord"), which is one. The only place that knows; the multi-word types
/// are the entries of [`CREATURE_TYPES`] with a space in them.
pub fn split_subtypes(text: &str) -> Vec<String> {
    let words: Vec<&str> = text.split_whitespace().collect();
    let mut out = Vec::new();
    let mut i = 0;
    while i < words.len() {
        let long = CREATURE_TYPES.iter().find(|t| {
            t.contains(' ') && {
                let n = t.split(' ').count();
                i + n <= words.len() && words[i..i + n].join(" ") == **t
            }
        });
        match long {
            Some(t) => {
                out.push(t.to_string());
                i += t.split(' ').count();
            }
            None => {
                out.push(words[i].to_string());
                i += 1;
            }
        }
    }
    out
}

/// Is `name` a creature type (CR 205.3m)?
pub fn is_creature_type(name: &str) -> bool {
    CreatureType::named(name).is_some()
}

impl Serialize for CreatureType {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(self.name())
    }
}

impl<'de> Deserialize<'de> for CreatureType {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let name = alloc::string::String::deserialize(d)?;
        CreatureType::named(&name)
            .ok_or_else(|| serde::de::Error::custom("not a creature type (CR 205.3m)"))
    }
}

/// CR 205.2. A fixed nonempty subset of the supported card types,
/// in a deterministic order independent of a player's deck.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct CardTypeChoices(u16);

impl CardTypeChoices {
    const TYPES: [CardType; 9] = [
        CardType::Artifact,
        CardType::Battle,
        CardType::Creature,
        CardType::Enchantment,
        CardType::Instant,
        CardType::Kindred,
        CardType::Land,
        CardType::Planeswalker,
        CardType::Sorcery,
    ];
    /// All traditional types, for actual cards in the game.
    pub const ALL: Self = Self((1 << Self::TYPES.len()) - 1);
    /// CR 205.2a. An unrestricted choice additionally includes
    /// types which cannot occur on ordinary deck cards.
    pub const UNRESTRICTED: Self = Self(Self::ALL.0 | (1 << Self::TYPES.len()));

    /// Reject duplicate options instead of silently dropping them.
    pub fn new(choices: &[CardType]) -> Option<Self> {
        let mask = choices
            .iter()
            .fold(0u16, |mask, &kind| mask | (1 << kind as u8));
        (mask != 0 && mask.count_ones() as usize == choices.len()).then_some(Self(mask))
    }

    /// CR 205.2a. Only the named types are excluded. Preserve
    /// the existing high bit for the six nontraditional types.
    pub fn excluding(excluded: &[CardType]) -> Option<Self> {
        Self::new(excluded).map(|types| Self(Self::UNRESTRICTED.0 & !types.0))
    }

    pub fn includes_nontraditional(self) -> bool {
        self.0 & (1 << Self::TYPES.len()) != 0
    }

    pub fn contains(self, kind: CardType) -> bool {
        self.0 & (1 << kind as u8) != 0
    }

    /// The choices that can occur on ordinary deck cards.
    pub fn options(self) -> impl Iterator<Item = CardType> {
        Self::TYPES
            .into_iter()
            .filter(move |&kind| self.contains(kind))
    }
}

/// CR 607.2f. A short choice word with no independent rules meaning.
/// Keep choices copyable and encode them as words in saves and replays.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct ChoiceWord([u8; 16]);

impl ChoiceWord {
    pub fn new(word: &str) -> Option<Self> {
        let mut bytes = [0; 16];
        if word.is_empty() || !word.bytes().all(|b| b.is_ascii_alphabetic()) {
            return None;
        }
        bytes
            .get_mut(..word.len())?
            .copy_from_slice(word.as_bytes());
        Some(Self(bytes))
    }

    pub fn text(&self) -> &str {
        core::str::from_utf8(&self.0)
            .expect("ASCII choice")
            .trim_end_matches('\0')
    }
}

impl TryFrom<String> for ChoiceWord {
    type Error = &'static str;
    fn try_from(s: String) -> Result<Self, Self::Error> {
        Self::new(&s).ok_or("invalid choice word")
    }
}

impl From<ChoiceWord> for String {
    fn from(word: ChoiceWord) -> Self {
        word.text().to_string()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct WordChoice {
    pub words: [ChoiceWord; 2],
    pub second: bool,
}
impl WordChoice {
    pub fn word(self) -> ChoiceWord {
        self.words[usize::from(self.second)]
    }
}

/// CR 607.2d. A choice of two out of three keywords retains its
/// original menu. An unrelated keyword grant cannot read this pair.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum KeywordPair {
    FirstSecond([crate::Keyword; 3]),
    SecondThird([crate::Keyword; 3]),
    FirstThird([crate::Keyword; 3]),
}
impl KeywordPair {
    pub fn menu(self) -> [crate::Keyword; 3] {
        match self {
            Self::FirstSecond(m) | Self::SecondThird(m) | Self::FirstThird(m) => m,
        }
    }
    pub fn selected(self) -> [crate::Keyword; 2] {
        match self {
            Self::FirstSecond([a, b, _])
            | Self::SecondThird([_, a, b])
            | Self::FirstThird([a, _, b]) => [a, b],
        }
    }
    pub fn valid_menu(menu: [crate::Keyword; 3]) -> bool {
        use crate::Keyword::*;
        menu[0] != menu[1]
            && menu[1] != menu[2]
            && menu[0] != menu[2]
            && menu.iter().all(|k| {
                matches!(
                    k,
                    FirstStrike
                        | DoubleStrike
                        | Deathtouch
                        | Vigilance
                        | Lifelink
                        | Menace
                        | Reach
                        | Trample
                        | Haste
                        | Flying
                        | Hexproof
                        | Indestructible
                )
            })
    }
}

/// What a player is asked to choose ("as this enters, choose …", "choose … ." while a
/// spell or ability resolves).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ChoiceOf {
    /// A creature type (CR 205.3m).
    CreatureType,
    /// One of the five colors (CR 105.4: never colorless, never "multicolored").
    Color,
    /// CR 105.4. Exclude one named color from the choices. The
    /// answer is still a normal chosen color for linked abilities.
    ColorExcept(Color),
    /// Choose one card type from a printed list.
    CardType(CardTypeChoices),
    /// Choose between the two printed words as a permanent enters.
    Words([ChoiceWord; 2]),
    /// CR 205.3i. One of the five basic land types.
    BasicLand,
    /// CR 107.1. A public choice of one integer from the printed range.
    Number {
        min: u32,
        max: u32,
    },
    /// A player still in the game, including the chooser.
    Player,
    /// D-1396. Two distinct players, including the chooser if desired.
    TwoPlayers,
    /// CR 201.4a–g. The chosen face supplies any required characteristics.
    CardName {
        nonland: bool,
    },
    KeywordPair([crate::Keyword; 3]),
}

impl ChoiceOf {
    /// CR 607.2d. Keep the word pair with the answer so unrelated
    /// word choices cannot supply a direction.
    pub fn direction() -> Self {
        Self::Words([
            ChoiceWord::new("left").expect("direction"),
            ChoiceWord::new("right").expect("direction"),
        ])
    }
}

/// A value that was chosen: an object's "chosen type" / "chosen color" (CR 607.2d).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Chosen {
    CreatureType(CreatureType),
    Color(Color),
    CardType(CardType),
    Word(WordChoice),
    BasicLand(crate::BasicLandType),
    Number(u32),
    /// D-858. A seat chosen as this permanent entered.
    Player(u8),
    /// CR 205.2a. An unrestricted card type choice.
    NontraditionalType(crate::NontraditionalType),
    /// D-1396. An unordered pair of seats, stored in seat order.
    TwoPlayers([u8; 2]),
    /// CR 607.2d. Store the canonical face of the named card and
    /// the definition that supplied this pair of linked abilities.
    CardName {
        card: crate::CardDefId,
        source: crate::CardDefId,
        nonland: bool,
    },
    KeywordPair(KeywordPair),
}

impl Chosen {
    /// What kind of choice this answers.
    pub fn of(self) -> ChoiceOf {
        match self {
            Chosen::CreatureType(_) => ChoiceOf::CreatureType,
            Chosen::Color(_) => ChoiceOf::Color,
            Chosen::CardType(_) => ChoiceOf::CardType(CardTypeChoices::ALL),
            Chosen::NontraditionalType(_) => ChoiceOf::CardType(CardTypeChoices::UNRESTRICTED),
            Chosen::BasicLand(_) => ChoiceOf::BasicLand,
            Chosen::Number(_) => ChoiceOf::Number {
                min: 0,
                max: u32::MAX,
            },
            Chosen::Player(_) => ChoiceOf::Player,
            Chosen::TwoPlayers(_) => ChoiceOf::TwoPlayers,
            Chosen::CardName { nonland, .. } => ChoiceOf::CardName { nonland },
            Chosen::Word(choice) => ChoiceOf::Words(choice.words),
            Chosen::KeywordPair(choice) => ChoiceOf::KeywordPair(choice.menu()),
        }
    }
}

/// A selector's reference to a choice: "of the chosen type", "that aren't of the chosen
/// type", "of the chosen color". Resolved against the choice of the ability's own source
/// (or of the resolving spell or ability) where the selector is used; with no choice made
/// (CR 607.5a) "of the chosen ..." matches nothing and "not of the chosen type" everything.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum OfChosen {
    Type,
    NotType,
    Color,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn split_subtypes_joins_two_word_types() {
        // CR 205.3b (2026-11-06)
        assert_eq!(split_subtypes("Elf Warrior"), ["Elf", "Warrior"]);
        assert_eq!(split_subtypes(""), Vec::<String>::new());
        assert_eq!(split_subtypes("Time Lord Doctor"), ["Time Lord", "Doctor"]);
        assert_eq!(
            split_subtypes("Soldier Time Lord"),
            ["Soldier", "Time Lord"]
        );
        assert_eq!(
            split_subtypes("Time Soldier Lord"),
            ["Time", "Soldier", "Lord"]
        );
    }

    #[test]
    fn creature_types_are_sorted_and_found() {
        assert!(CREATURE_TYPES.windows(2).all(|w| w[0] < w[1]));
        assert_eq!(
            CreatureType::named("Elf").map(CreatureType::name),
            Some("Elf")
        );
        assert!(is_creature_type("Time Lord") && is_creature_type("C'tan"));
        assert!(!is_creature_type("Forest") && !is_creature_type("Equipment"));
        let t = CreatureType::named("Zombie").unwrap();
        let s = serde_json::to_string(&t).unwrap();
        assert_eq!(s, "\"Zombie\"");
        assert_eq!(serde_json::from_str::<CreatureType>(&s).unwrap(), t);
        assert!(serde_json::from_str::<CreatureType>("\"Forest\"").is_err());
    }
}
