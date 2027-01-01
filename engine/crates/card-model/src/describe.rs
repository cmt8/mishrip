//! Plain-English rules text generated from a card's ability definitions. The UI shows it for
//! every card, so what a player reads is exactly what the engine does (for real cards the
//! UI can show Scryfall's Oracle text next to it). Every match is exhaustive: adding
//! vocabulary without describing it is a compile error.

mod effect;
use effect::effect;

use crate::{
    AbilityDef, ActivationZone, AffectZone, Affected, Amount, AsEnters, Body, Calc, CardDef,
    CardDest, CardType, CardZone, ChoiceOf, Cmp, Color, CombatRule, Condition, ContinuousEffect,
    CopyExcept, CopyWhat, Cost, CounterKind, DamagePer, DamageTo, DelayWindow, Effect, Entered,
    HandShown, Keyword, ManaExtra, ManaProduce, ManaRiders, ManaTo, Measure, Mode, ObjFilter,
    ObjRef, OfChosen, Picker, PlayerRef, ReplaceWith, Replaces, Selector, Take, TargetFilter,
    TargetRef, Timing, Trigger, TriggerStep, Who,
};
use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;

pub fn keyword(k: Keyword) -> String {
    match k {
        // "Toxic N" (CR 702.164a).
        Keyword::Toxic(n) => alloc::format!("Toxic {n}"),
        Keyword::Dredge(n) => alloc::format!("Dredge {n}"),
        // CR 702.16a: "Protection from [quality]".
        Keyword::Protection(q) => alloc::format!("Protection from {}", quality(q)),
        Keyword::HexproofFrom(q) => alloc::format!("Hexproof from {}", quality(q)),
        Keyword::HexproofFromAbilities => "Hexproof from activated and triggered abilities".into(),
        k => keyword_name(k).to_string(),
    }
}

/// The quality of a protection ability as a card writes it after "from" (CR 702.16a).
pub fn quality(q: crate::Quality) -> String {
    use crate::Quality as Q;
    match q {
        Q::Color(c) => color(c).to_string(),
        Q::Colorless => "colorless".to_string(),
        Q::Multicolored => "multicolored".to_string(),
        Q::Monocolored => "monocolored".to_string(),
        Q::CardType(t) => pluralize(card_type(t)),
        Q::NontraditionalType(t) => {
            use crate::NontraditionalType::*;
            match t {
                Conspiracy => "conspiracies",
                Dungeon => "dungeons",
                Phenomenon => "phenomena",
                Plane => "planes",
                Scheme => "schemes",
                Vanguard => "vanguards",
            }
            .to_string()
        }
        Q::Supertype(s) => supertype(s).to_string(),
        Q::CreatureType(t) => pluralize(t.name()),
        Q::Spell => "spells".into(),
        Q::RingBearer => "Ring-bearers".into(),
        Q::Player(None) => "that player".into(),
        Q::Player(Some(n)) => format!("player {}", u16::from(n) + 1),
        Q::PermanentCastThisTurn => "permanents that were cast this turn".into(),
        Q::ManaValueAtMost(n) => format!("mana value {n} or less"),
        Q::ManaValueAtLeast(n) => format!("mana value {n} or greater"),
        Q::Everything => "everything".to_string(),
        Q::Opponents => "each of your opponents".to_string(),
        Q::ChosenColor => "the chosen color".to_string(),
        Q::ChosenCardType => "the chosen card type".to_string(),
    }
}

/// The supertype as a type line writes it, in lower case.
fn supertype(s: crate::Supertype) -> &'static str {
    match s {
        crate::Supertype::Basic => "basic",
        crate::Supertype::Legendary => "legendary",
        crate::Supertype::Ongoing => "ongoing",
        crate::Supertype::Snow => "snow",
        crate::Supertype::World => "world",
    }
}

/// Keywords in running text, the first letter of each in lower case ("flying", "first
/// strike"). Protection abilities next to each other are written as one: "protection from
/// black and from red" (CR 702.16g), and all five colors as "protection from each color"
/// (702.16h).
pub fn keyword_list(ks: &[Keyword]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut i = 0;
    while i < ks.len() {
        let Keyword::Protection(_) = ks[i] else {
            out.push(lower_first(&keyword(ks[i])));
            i += 1;
            continue;
        };
        let mut run: Vec<crate::Quality> = Vec::new();
        while let Some(Keyword::Protection(q)) = ks.get(i) {
            run.push(*q);
            i += 1;
        }
        let all_colors = Color::ALL
            .iter()
            .all(|c| run.contains(&crate::Quality::Color(*c)));
        let mut parts: Vec<String> = Vec::new();
        for q in &run {
            match q {
                crate::Quality::Color(_) if all_colors => {
                    if !parts.iter().any(|p| p == "from each color") {
                        parts.push("from each color".to_string());
                    }
                }
                q => parts.push(format!("from {}", quality(*q))),
            }
        }
        run.clear();
        out.push(format!("protection {}", join(parts, "and")));
    }
    out
}

/// `s` with its first letter in lower case.
fn lower_first(s: &str) -> String {
    let mut c = s.chars();
    match c.next() {
        Some(f) => f.to_lowercase().chain(c).collect(),
        None => String::new(),
    }
}

/// `s` with its first letter in upper case.
fn upper_first(s: &str) -> String {
    let mut c = s.chars();
    match c.next() {
        Some(f) => f.to_uppercase().chain(c).collect(),
        None => String::new(),
    }
}

fn keyword_name(k: Keyword) -> &'static str {
    match k {
        Keyword::Deathtouch => "Deathtouch",
        Keyword::DoubleStrike => "Double strike",
        Keyword::FirstStrike => "First strike",
        Keyword::Flash => "Flash",
        Keyword::Retrace => "Retrace",
        Keyword::Flying => "Flying",
        Keyword::Haste => "Haste",
        Keyword::Lifelink => "Lifelink",
        Keyword::Menace => "Menace",
        Keyword::Reach => "Reach",
        Keyword::Trample => "Trample",
        Keyword::Vigilance => "Vigilance",
        Keyword::Defender => "Defender",
        Keyword::Fear => "Fear",
        Keyword::Hexproof | Keyword::HexproofFrom(_) | Keyword::HexproofFromAbilities => "Hexproof",
        Keyword::Indestructible => "Indestructible",
        Keyword::Intimidate => "Intimidate",
        Keyword::Shroud => "Shroud",
        Keyword::Shadow => "Shadow",
        Keyword::Horsemanship => "Horsemanship",
        Keyword::Skulk => "Skulk",
        Keyword::SplitSecond => "Split second",
        Keyword::StartYourEngines => "Start your engines!",
        Keyword::Ascend => "Ascend",
        Keyword::Storied => "Storied",
        Keyword::Flanking => "Flanking",
        Keyword::Changeling => "Changeling",
        Keyword::Devoid => "Devoid",
        Keyword::Convoke => "Convoke",
        Keyword::Improvise => "Improvise",
        Keyword::Delve => "Delve",
        Keyword::Daybound => "Daybound",
        Keyword::Nightbound => "Nightbound",
        Keyword::Landwalk(crate::BasicLandType::Plains) => "Plainswalk",
        Keyword::Landwalk(crate::BasicLandType::Island) => "Islandwalk",
        Keyword::Landwalk(crate::BasicLandType::Swamp) => "Swampwalk",
        Keyword::Landwalk(crate::BasicLandType::Mountain) => "Mountainwalk",
        Keyword::Landwalk(crate::BasicLandType::Forest) => "Forestwalk",
        Keyword::LandwalkWith(test) => test.name(),
        Keyword::Infect => "Infect",
        Keyword::Wither => "Wither",
        Keyword::Toxic(_) => "Toxic",
        Keyword::Dredge(_) => "Dredge",
        Keyword::Protection(_) => "Protection",
        Keyword::Phasing => "Phasing",
        Keyword::Decayed => "Decayed",
    }
}

pub fn card_type(t: CardType) -> &'static str {
    match t {
        CardType::Artifact => "artifact",
        CardType::Battle => "battle",
        CardType::Creature => "creature",
        CardType::Enchantment => "enchantment",
        CardType::Instant => "instant",
        CardType::Kindred => "kindred",
        CardType::Land => "land",
        CardType::Planeswalker => "planeswalker",
        CardType::Sorcery => "sorcery",
    }
}

fn color_count(c: crate::ColorCount) -> &'static str {
    match c {
        crate::ColorCount::Colored => "colored",
        crate::ColorCount::Monocolored => "monocolored",
        crate::ColorCount::Multicolored => "multicolored",
        crate::ColorCount::All => "five-color",
    }
}

fn mana_name(kind: crate::ManaType) -> &'static str {
    match kind {
        crate::ManaType::White => "white",
        crate::ManaType::Blue => "blue",
        crate::ManaType::Black => "black",
        crate::ManaType::Red => "red",
        crate::ManaType::Green => "green",
        crate::ManaType::Colorless => "colorless",
    }
}

pub fn source_activation_mana(method: crate::ActivationMana) -> String {
    use crate::ActivationMana;
    let (supply, as_what) = match method {
        ActivationMana::FromColor(c) => (format!("{} mana", color(c)), "color"),
        ActivationMana::AnyColor => ("mana".into(), "color"),
        ActivationMana::AnyType => ("mana".into(), "type"),
    };
    format!(
        "You may spend {supply} as though it were mana of any {as_what} to activate this permanent's abilities"
    )
}

fn color(c: Color) -> &'static str {
    match c {
        Color::White => "white",
        Color::Blue => "blue",
        Color::Black => "black",
        Color::Red => "red",
        Color::Green => "green",
    }
}

fn join(items: Vec<String>, last: &str) -> String {
    match items.len() {
        0 => String::new(),
        1 => items[0].clone(),
        n => format!("{} {last} {}", items[..n - 1].join(", "), items[n - 1]),
    }
}

fn types(ts: &[CardType], last: &str) -> String {
    join(ts.iter().map(|t| card_type(*t).to_string()).collect(), last)
}

/// "artifacts or enchantments": each type in the plural, not just the last.
fn types_plural(ts: &[CardType], last: &str) -> String {
    join(ts.iter().map(|t| pluralize(card_type(*t))).collect(), last)
}

/// Marks the start and end of the text of a "target …" word, with the index of the
/// target slot between the first two marks: `TARGET 0 TARGET target creature TARGET_END`.
/// [`resolve_targets`] says "that creature" for a later mention of the same slot.
const TARGET: char = '\u{7}';
const TARGET_END: char = '\u{8}';
/// Brackets "how many|key|amount" of a token an effect creates until [`expand_tokens`]
/// describes it from its definition.
const TOKEN: char = '\u{9}';

/// The plural of an English noun as Oracle text has it, for the last word of `s`:
/// "Elf" is "Elves", "Plains" are "Plains", "Eldrazi" are "Eldrazi" (CR 205.3m lists the
/// creature types).
fn pluralize(s: &str) -> String {
    let (head, word) = match s.rfind(' ') {
        Some(i) => s.split_at(i + 1),
        None => ("", s),
    };
    let plural = match word {
        // The same in the plural.
        "Plains" | "Equipment" | "Aetherborn" | "Aurochs" | "Bison" | "Borg" | "Caribou"
        | "Djinn" | "Efreet" | "Eldrazi" | "Fish" | "Hirogen" | "Jellyfish" | "Kavu"
        | "Kithkin" | "Kor" | "Merfolk" | "Metathran" | "Moonfolk" | "Myr" | "Nephilim"
        | "Ocampa" | "Sheep" | "Slith" | "Soltari" | "Starfish" | "Thalakos" | "Treefolk"
        | "Trill" | "Vedalken" | "Vorta" | "Xindi" | "Zubera" | "Dauthi" | "Lammasu" | "Gorn" => {
            word.to_string()
        }
        "Spacecraft" => "Spacecraft".to_string(),
        "Hero" => "Heroes".to_string(),
        "Elf" => "Elves".to_string(),
        "Dwarf" => "Dwarves".to_string(),
        "Wolf" => "Wolves".to_string(),
        "Werewolf" => "Werewolves".to_string(),
        "Mouse" => "Mice".to_string(),
        "Fungus" => "Fungi".to_string(),
        "Cyclops" => "Cyclopes".to_string(),
        "Homunculus" => "Homunculi".to_string(),
        "Pegasus" => "Pegasi".to_string(),
        "Ox" => "Oxen".to_string(),
        "Child" => "Children".to_string(),
        w if w.ends_with(['s', 'x', 'z']) || w.ends_with("ch") || w.ends_with("sh") => {
            format!("{w}es")
        }
        w if w.ends_with('y')
            && w.len() > 1
            && !w[..w.len() - 1].ends_with(['a', 'e', 'i', 'o', 'u']) =>
        {
            format!("{}ies", &w[..w.len() - 1])
        }
        w => format!("{w}s"),
    };
    format!("{head}{plural}")
}

/// The subtype and number of an amass action, as in "amass Orcs 2".
pub fn amass_words(subtype: crate::CreatureType, count: u32) -> String {
    format!("{} {count}", pluralize(subtype.name()))
}

/// The number in running text: Oracle spells out small numbers of things ("two cards")
/// and keeps digits for "+1/+1", "{2}", life, damage and X.
pub fn num(n: u32) -> String {
    match n {
        1 => "one".to_string(),
        2 => "two".to_string(),
        3 => "three".to_string(),
        4 => "four".to_string(),
        5 => "five".to_string(),
        6 => "six".to_string(),
        7 => "seven".to_string(),
        8 => "eight".to_string(),
        9 => "nine".to_string(),
        10 => "ten".to_string(),
        n => n.to_string(),
    }
}

/// A Roman numeral (CR 715.2a: I represents 1, II represents 2, …).
pub fn roman(mut n: u32) -> String {
    const DIGITS: [(u32, &str); 13] = [
        (1000, "M"),
        (900, "CM"),
        (500, "D"),
        (400, "CD"),
        (100, "C"),
        (90, "XC"),
        (50, "L"),
        (40, "XL"),
        (10, "X"),
        (9, "IX"),
        (5, "V"),
        (4, "IV"),
        (1, "I"),
    ];
    let mut out = String::new();
    for (value, digits) in DIGITS {
        while n >= value {
            out.push_str(digits);
            n -= value;
        }
    }
    out
}

/// "second", "third" …
fn ordinal(n: u32) -> String {
    match n {
        1 => "first".to_string(),
        2 => "second".to_string(),
        3 => "third".to_string(),
        4 => "fourth".to_string(),
        5 => "fifth".to_string(),
        6 => "sixth".to_string(),
        7 => "seventh".to_string(),
        8 => "eighth".to_string(),
        9 => "ninth".to_string(),
        10 => "tenth".to_string(),
        n if !(11..=13).contains(&(n % 100)) && n % 10 == 1 => format!("{n}st"),
        n if !(11..=13).contains(&(n % 100)) && n % 10 == 2 => format!("{n}nd"),
        n if !(11..=13).contains(&(n % 100)) && n % 10 == 3 => format!("{n}rd"),
        n => format!("{n}th"),
    }
}

/// How many of a countable thing an amount is: "a card", "two cards", "X cards", "that
/// many cards", "a number of cards equal to its power".
fn quantity(a: &Amount, one: &str, many: &str) -> String {
    match a {
        Amount::Fixed(1) => with_article(one),
        Amount::Fixed(n) => format!("{} {many}", num(*n)),
        Amount::X => format!("X {many}"),
        Amount::TriggeringAmount => format!("that many {many}"),
        Amount::SourceEnteredThisTurn(required) => format!(
            "{} {} this permanent entered this turn",
            with_article(one),
            if *required { "if" } else { "unless" }
        ),
        Amount::DistinctTypesDiscarded => format!(
            "{} for each card type among cards discarded this way",
            with_article(one)
        ),
        Amount::OpponentsUnableToDiscard => format!(
            "{} for each opponent who couldn't discard",
            with_article(one)
        ),
        Amount::OpponentsWithHandAtMost(n) => format!(
            "{} for each opponent who has {} in hand",
            with_article(one),
            hand_limit_phrase(*n),
        ),
        Amount::OpponentsWithLargerHands => format!(
            "{} for each opponent who has more cards in hand than you",
            with_article(one)
        ),
        Amount::OpponentsWithDraws(n) => format!(
            "{} for each opponent who drew {} or more cards this turn",
            with_article(one),
            num(*n)
        ),
        a => format!("a number of {many} equal to {}", amount(a)),
    }
}

/// How much of an uncountable thing (life, damage): "3 life", "X life", "that much life",
/// "life equal to its power".
fn amount_of(a: &Amount, thing: &str) -> String {
    match a {
        Amount::Fixed(_) | Amount::X => format!("{} {thing}", amount(a)),
        Amount::TriggeringAmount => format!("that much {thing}"),
        a => format!("{thing} equal to {}", amount(a)),
    }
}

/// An amount written about "you", said about "that player" (D-115): "the number of nonbasic
/// lands that player controls", "the life that player lost this turn", "half that player's
/// life total".
fn that_player(text: &str) -> String {
    let mut out = String::new();
    let words: Vec<&str> = text.split(' ').collect();
    let mut i = 0;
    while i < words.len() {
        let w = words[i];
        let next = words.get(i + 1).copied();
        let (said, skip) = match (w, next) {
            ("you", Some("control")) => ("that player controls", 2),
            ("you", Some("own")) => ("that player owns", 2),
            ("you", Some("have")) => ("that player has", 2),
            ("you", _) => ("that player", 1),
            ("your", _) => ("that player's", 1),
            _ => (w, 1),
        };
        if !out.is_empty() {
            out.push(' ');
        }
        out.push_str(said);
        i += skip;
    }
    out
}

fn land_requirements(groups: &[Vec<String>]) -> String {
    join(
        groups
            .iter()
            .map(|types| with_article(&types.join(" ")))
            .collect(),
        "and",
    )
}

fn sacrifice_noun(kind: crate::SacrificeKind) -> &'static str {
    use crate::SacrificeKind::*;
    match kind {
        Permanent => "permanent",
        Nontoken => "nontoken permanent",
        Artifact => "artifact",
        Food => "Food",
        Clue => "Clue",
    }
}

fn stat_comparison(test: &crate::StatComparison) -> String {
    let comparison = match test.relation {
        crate::StatRelation::AtMost => "less than or equal to",
        crate::StatRelation::LessThan => "less than",
        crate::StatRelation::GreaterThan => "greater than",
    };
    format!("{} {comparison} {}", test.stat.name(), amount(&test.count))
}

fn amount(a: &Amount) -> String {
    match a {
        Amount::Fixed(n) => n.to_string(),
        Amount::X => "X".into(),
        Amount::TimesMutated => "the number of times this creature has mutated".into(),
        Amount::SourcePower => "its power".into(),
        // (Permanents are counted, so with nobody named: "on the battlefield".)
        Amount::TimesKicked => "the number of times this spell was kicked".into(),
        Amount::AtCast(a) => format!("{} as you cast this spell", amount(a).replace("you control", "you controlled")),
        Amount::OtherSpellManaValue => "the total mana value of other spells you've cast this turn".into(),
        Amount::IfForetold { then, otherwise } => {
            format!("({then} if this spell was foretold, otherwise {otherwise})")
        }
        Amount::IfBlighted { then, otherwise } => {
            format!("({then} if the blight cost was paid, otherwise {otherwise})")
        }
        Amount::IfWaterbent { then, otherwise } => {
            format!("({then} if the waterbend cost was paid, otherwise {otherwise})")
        }
        Amount::ChosenOrRevealedPower {otherwise} => format!("the chosen permanent's or revealed card's power, otherwise {otherwise}"),
        Amount::IfBargained {then,otherwise,times_x} => {
            let value=|n:&u32| match (*times_x,*n) {
                (true,1)=>"X".to_string(),
                (true,2)=>"twice X".to_string(),
                (true,n)=>format!("{n} times X"),
                _=>n.to_string(),
            };
            format!("({} if this spell was bargained, otherwise {})", value(then),value(otherwise))
        }
        Amount::IfKicked { then, otherwise } => {
            format!("({then} if this spell was kicked, otherwise {otherwise})")
        }
        Amount::IfCastFrom {
            zone,
            then,
            otherwise,
        } => format!(
            "({} if this spell was cast from {}, otherwise {otherwise})",
            amount(then),
            zone_words(*zone, Who::Any)
        ),
        Amount::CreaturesRelativeToTrigger { of, share_type } => {
            let shared = if *share_type {
                " that share a creature type with it"
            } else {
                ""
            };
            format!("the number of {}{shared}", selector(of, true))
        }
        Amount::Count(s) if s.controller == Who::Any && s.owner == Who::Any => {
            format!("the number of {} on the battlefield", selector(s, true))
        }
        Amount::Count(s) => format!("the number of {}", selector(s, true)),
        Amount::TotalPower(s) => format!("the total power of {}", selector(s, true)),
        Amount::Among { of, what } => {
            use crate::Aggregate as A;
            let objects = selector(of, true);
            let property = match what {
                A::Different(Measure::Power) => "different powers",
                A::Different(Measure::Toughness) => "different toughnesses",
                A::Different(Measure::ColorCount) => "different color counts",
                A::Different(Measure::ManaValue) => "different mana values",
                A::Controllers if of.controller==Who::Opponent=>{
                    let mut sel=of.clone();
                    sel.controller=Who::Any;
                    return format!("the number of opponents who control {}",with_article(&selector(&sel,false)));
                }
                A::Controllers=>"different controllers",
                A::OpponentsWithFewer=>return format!("the number of opponents who control fewer {objects} than you"),
                A::Names => "different names",
                A::Colors => "colors",
                A::CardTypes => "card types",
                A::CreatureTypes => "creature types",
                A::TotalManaValue => return format!("the total mana value of {objects}"),
                A::TotalToughness => return format!("the total toughness of {objects}"),
                A::MostSameCreatureType => {
                    return format!("the greatest number of {objects} that have a creature type in common");
                }
                A::MostSameName => {
                    return format!("the greatest number of {objects} with the same name");
                }
                A::Counters(kind) => {
                    let which = kind.map_or_else(String::new, |k| format!("{} ", counter(k)));
                    return format!("the number of {which}counters on {objects}");
                }
            };
            format!("the number of {property} among {objects}")
        }
        Amount::CountPair { zones, filters } | Amount::ExtremeCountPair{zones, filters, ..} => {
            if let Some(branches) = a.owned_graveyard_exile_filters() {
                return format!("the number of {} you own in exile and in your graveyard",card_list(branches,true));
            }
            let term = |i:usize| {
                if zones[i]==CardZone::Battlefield {
                    amount(&Amount::Count(filters[i].clone()))
                } else {
                    amount(&Amount::CardsIn{zone:zones[i],cards:alloc::vec![filters[i].clone()]})
                }
            };
            if let Amount::ExtremeCountPair { greatest, .. } = a {
                format!("{} or {}, whichever is {}", term(0), term(1), if *greatest { "greater" } else { "less" })
            } else {
                format!("{} plus {}",term(0),term(1))
            }
        }
        Amount::BattlefieldAndGraveyards(s) => {
            let battlefield = selector(s, true);
            let cards = card_list(core::slice::from_ref(s), true);
            let cards = if s.controller == Who::You {
                format!("{} in your graveyard", cards.replace(" you own", ""))
            } else {
                format!("{cards} in all graveyards")
            };
            format!("the number of {battlefield} on the battlefield plus the number of {cards}")
        }
        Amount::FewestControlled{players,of}=>{
            let who=match players{Who::Opponent=>"an opponent",Who::Any=>"a player",Who::You=>"you"};
            format!("the fewest {} controlled by {who}",selector(of,true))
        }
        Amount::MostControlled { players, of } => {
            let who = match players {
                Who::Opponent => "an opponent controls",
                Who::Any => "a player controls",
                Who::You => "you control",
            };
            format!("the greatest number of {} {who}", selector(of, true))
        }
        Amount::InGraveyards { cards, what } => {
            use crate::GraveyardProperty::*;
            let property = match what {
                CardTypes => "number of card types among",
                PermanentTypes => "number of permanent types among",
                ManaValues => "number of different mana values among",
                TotalManaValue => "total mana value of",
                GreatestPower => "greatest power among",
                Names => "number of different names among",
                Represented => {
                    let kinds=join(cards.iter().map(|s|card_list(core::slice::from_ref(s), true)).collect(),"and");
                    return format!("the number of these categories represented in graveyards ({kinds})");
                }
            };
            let yours = !cards.is_empty() && cards.iter().all(|s| s.controller == Who::You);
            let place = if yours {
                "your graveyard"
            } else {
                "all graveyards"
            };
            let kinds = card_list(cards, true).replace(" you own", "");
            format!("the {property} {kinds} in {place}")
        }
        Amount::Void => "1 if a nonland permanent left the battlefield this turn or a spell was warped this turn, otherwise 0".into(),
        Amount::Revolt => {
            "1 if a permanent you controlled left the battlefield this turn, otherwise 0".into()
        }
        Amount::CastThisTurnFrom(origin) => format!(
            "the number of spells you cast this turn from {}", origin_words(*origin)
        ),
        Amount::CastThisTurn {
            by,
            spells,
            from_your_hand,
            card_types,
        } => {
            let counted = if *card_types { "card types among " } else { "" };
            let kinds = spell_kinds(spells, true);
            let cast = match by {
                Who::You => "you cast",
                Who::Opponent => "your opponents cast",
                Who::Any => "cast",
            };
            let from = if *from_your_hand {
                " from your hand"
            } else {
                ""
            };
            format!("the number of {counted}{kinds} {cast}{from} this turn")
        }
        Amount::MostDrawnThisTurn(players) => match players {
            Who::You => "the number of cards you've drawn this turn",
            Who::Opponent => "the greatest number of cards an opponent has drawn this turn",
            Who::Any => "the greatest number of cards a player has drawn this turn",
        }
        .into(),
        Amount::StartingLife => "your starting life total".into(),
        Amount::YourSpeed => "your speed".into(),
        Amount::CompletedDungeons => "the number of dungeons you've completed".into(),
        Amount::HasInitiative => "1 if you have the initiative, otherwise 0".into(),
        Amount::AllCardsInExile | Amount::CardsInExileOwnedBy(Who::Any) => "the number of cards in exile".into(),
        Amount::CardsInExileOwnedBy(Who::You) => "the number of cards you own in exile".into(),
        Amount::CardsInExileOwnedBy(Who::Opponent) => "the number of cards your opponents own in exile".into(),
        Amount::OwnedExileWithCounter(kind) => format!("the number of cards you own in exile with {} counter on them", with_article(&counter(*kind))),
        Amount::ChosenGraveyardSize => "the number of cards in the chosen player's graveyard".into(),
        Amount::LargestGraveyard(players) | Amount::LargestHand(players) => {
            let whose = match players {
                Who::Opponent => "an opponent's",
                Who::Any => "a player's",
                Who::You => "your",
            };
            let zone = if matches!(a, Amount::LargestHand(_)) {
                "hand"
            } else {
                "graveyard"
            };
            format!("the greatest number of cards in {whose} {zone}")
        }
        Amount::TriggeringMatches { matches, departed } => {
            format!("1 {}, otherwise 0", triggering_test(matches, *departed))
        }
        Amount::DeclaredGroupPower {total:false} => "the greatest power among those creatures".into(),
        Amount::DeclaredGroupPower {total:true} => "the total power of those creatures".into(),
        Amount::TriggeringPower => "its power".into(),
        Amount::AmassedPower => "the amassed Army's power".into(),
        Amount::TriggeringToughness => "its toughness".into(),
        Amount::TargetManaTotal => "the total mana value of those cards".into(),
        Amount::TargetPowerExcess { .. } => "the amount by which that creature's power exceeds this creature's power".into(),
        Amount::EnteringStatDifference => "the difference between that creature's power and its toughness".into(),
        Amount::EnteringManaValue => "that permanent's mana value".into(),
        Amount::DyingGroupPower => "the total power of those creatures".into(),
        Amount::TappedByHostController(kind)=>format!("the number of tapped {}s the enchanted creature's controller controls",card_type(*kind)),
        Amount::ControlledByTargets(kind)=>format!("the number of {}s those opponents control",card_type(*kind)),
        Amount::TargetLands(kind) => {
            let suffix = if *kind == crate::BasicLandType::Plains {
                ""
            } else {
                "s"
            };
            format!("the number of {kind:?}{suffix} target opponent controls")
        }
        Amount::TriggeringAmount => "that much".into(),
        Amount::CastManaType(kind)=>format!("the amount of {} mana spent to cast this spell",mana_name(*kind)),
        Amount::CastTotalManaSpent => "the amount of mana spent to cast this spell".into(),
        Amount::ActivationManaFrom(source) => format!("the amount of mana from {} spent to activate this ability", match source {
            crate::PaidSource::Artifact => "artifacts",
            crate::PaidSource::Treasure => "Treasures",
            crate::PaidSource::Creature => "creatures",
        }),
        Amount::CastSnowMana => "the amount of {S} spent to cast this spell".into(),
        Amount::TriggeringPlayerLifeShortfall(_) => "the difference".into(),
        Amount::TriggeringPlayerCounters(kind) => format!("the number of {} counters that player has",counter(*kind)),
        Amount::TriggeringSpellManaShortfall => "the difference between that spell's mana value and the amount of mana spent to cast it".into(),
        Amount::TriggeringPlayerSpellCount => "the number of spells that player has cast this turn".into(),
        Amount::TriggeringSpellManaSpent => "the amount of mana spent to cast that spell".into(),
        Amount::TriggeringCommanderCasts =>
            "the number of times that commander has been cast from the command zone this game".into(),
        Amount::TriggeringSpellColors => "the number of colors of that spell".into(),
        Amount::TriggeringSpellConverge => {
            "the number of colors of mana spent to cast that spell".into()
        }
        Amount::TriggeringSpellManaValue => "that spell's mana value".into(),
        Amount::TriggeringSpellX=>"the value of X for that spell".into(),
        Amount::YourSacrificedToughness => "the toughness of the creature you sacrificed this way".into(),
        Amount::PaidCounterGroups(n) if n.get()==1 => "the number of counters removed this way".into(),
        Amount::PaidCounterGroups(n) => format!("the number of complete groups of {} counters removed this way",num(n.get())),
        Amount::PaidDiscard(test)=>match test{
            crate::DiscardTest::Type(t)=>format!("the number of {} cards discarded to pay this cost",card_type(*t)),
            crate::DiscardTest::Land=>"the number of land cards discarded to pay this cost".into(),
            crate::DiscardTest::Nonland=>"the number of nonland cards discarded to pay this cost".into(),
            crate::DiscardTest::OfType(t)=>format!("the number of {} cards discarded to pay this cost",t.name()),
        },
        Amount::SacrificedPower => "the sacrificed creature's power".into(),
        Amount::PaidSacrifice(what) => {
            use crate::SacrificeMeasure as S;
            match what {
                S::Toughness => "the sacrificed creature's toughness".into(),
                S::ManaValue => "the sacrificed permanent's mana value".into(),
                S::Colors => "the number of colors of the sacrificed permanent".into(),
                S::Counters(k) => format!(
                    "the number of {} counters on the sacrificed permanent",
                    counter(*k)
                ),
                S::Number => "the number of permanents sacrificed".into(),
                S::Legendary => "the number of legendary permanents sacrificed".into(),
                S::LegendaryCreature => "the number of legendary creatures sacrificed".into(),
                S::Outlaw => "the number of outlaws sacrificed".into(),
                S::Color(c) => format!("the number of {} permanents sacrificed",color(*c)),
                S::Type(t) => format!("the number of {} sacrificed",pluralize(card_type(*t))),
                S::Vehicle => "the number of Vehicles sacrificed".into(),
                S::Treasure => "the number of Treasures sacrificed".into(),
                S::Modified => "the number of modified permanents sacrificed".into(),
                S::OfType(kind) => format!("the number of {} sacrificed", pluralize(kind.name())),
            }
        }
        Amount::SourceToughness => "its toughness".into(),
        Amount::GraveyardArrivalTypes => "the number of card types among those cards".into(),
        Amount::OtherEntrantsThisTurn(kind) => format!("the number of other {} permanents that entered under your control this turn", kind.name()),
        Amount::SourceDamageByYouThisTurn => "the damage dealt to this permanent this turn by sources you controlled".into(),
        Amount::SourceDamageReceivedThisTurn => "the amount of damage dealt to it this turn".into(),
        Amount::CardsIn { zone, cards } => {
            let what = card_list(cards, true);
            // "…you own" in a hand, graveyard or library is "your".
            let yours = !cards.is_empty() && cards.iter().all(|s| s.controller == Who::You);
            let place = match (zone, yours) {
                (CardZone::Graveyard, true) => "your graveyard",
                (CardZone::Graveyard, false) => "all graveyards",
                (CardZone::Hand, true) => "your hand",
                (CardZone::Hand, false) => "all hands",
                (CardZone::Library, true) => "your library",
                (CardZone::Library, false) => "all libraries",
                (CardZone::Battlefield, _) => "the battlefield",
                (CardZone::Command, _) => "the command zone",
                (CardZone::Exile, _) => "exile",
            };
            format!("the number of {} in {place}", what.replace(" you own", ""))
        }
        Amount::Calc(base, op) => {
            if let Amount::TriggeringMatches { matches, departed } = &**base {
                return format!(
                    "{} {}, otherwise {}",
                    op.apply(1),
                    triggering_test(matches, *departed),
                    op.apply(0)
                );
            }
            let v = amount(base);
            match op {
                Calc::TwoToPower=>format!("2^{v}"),
                Calc::Remainder(n) => format!("the remainder when {v} is divided by {n}"),
                Calc::Plus(n) => format!("{v} plus {n}"),
                Calc::Minus(n) => format!("{v} minus {n}"),
                Calc::From(n) => format!("{n} minus {v}"),
                Calc::Times(2) => format!("twice {v}"),
                Calc::Times(n) => format!("{n} times {v}"),
                Calc::ThirdUp => format!("one third of {v}, rounded up"),
                Calc::HalfUp => format!("half {v}, rounded up"),
                Calc::HalfDown => format!("half {v}, rounded down"),
                Calc::AtMost(n) => format!("{v} (at most {n})"),
                Calc::AtLeast(n) => format!("{v} (at least {n})"),
                Calc::IfEqual { value:1,then,otherwise } if **base == Amount::PaidSacrifice(crate::SacrificeMeasure::Legendary) =>
                    format!("{then} if exactly one legendary permanent was sacrificed, otherwise {otherwise}"),
                Calc::IfEqual { value,then,otherwise } => format!("{then} if {v} is {value}, otherwise {otherwise}"),
            }
        }
        Amount::Monarch(who) => format!("1 if {}, otherwise 0", monarch_clause(*who)),
        Amount::HaveRingBearer => "1 if you control a Ring-bearer, otherwise 0".into(),
        Amount::TemptationsAsBearer => "the number of times the Ring has tempted you if this permanent is your Ring-bearer, otherwise 0".into(),
        Amount::RingBearerPower => "your Ring-bearer's power".into(),
        Amount::EnduringStory => "1 if you have an enduring story, otherwise 0".into(),
        Amount::CitysBlessing => "1 if you have the city's blessing, otherwise 0".into(),
        Amount::IfAtLeast {
            test,
            at_least: 1,
            then,
            otherwise,
        } if **test == Amount::Void => {
            format!("{then} if a nonland permanent left the battlefield this turn or a spell was warped this turn, otherwise {otherwise}")
        }
        Amount::IfAtLeast { test, at_least:1, then, otherwise } if **test == Amount::Revolt => {
            format!(
                "{then} if a permanent you controlled left the battlefield this turn, otherwise {otherwise}"
            )
        }
        Amount::IfAtLeast {
            test,
            at_least: 1,
            then,
            otherwise,
        } if morbid_count(test) => {
            format!("{then} if a creature died this turn, otherwise {otherwise}")
        }
        Amount::IfAtLeast {
            test,
            at_least: 1,
            then,
            otherwise,
        } if **test == Amount::HandSize => {
            format!("{otherwise} if you have no cards in hand, otherwise {then}")
        }
        Amount::IfAtLeast {
            test,
            at_least,
            then,
            otherwise,
        } => match (&**test, *at_least) {
            (Amount::CastManaType(kind),n)=>format!("{then} if at least {} {} mana was spent to cast this spell, otherwise {otherwise}",number_word(n),mana_name(*kind)),
            (Amount::TriggeringMatches { matches, departed }, 1) => format!(
                "{then} {}, otherwise {otherwise}",
                triggering_test(matches, *departed)
            ),
            (Amount::ControlsLands(groups), 1) => {
                format!(
                    "{then} if you control {}, otherwise {otherwise}",
                    land_requirements(groups)
                )
            }
            (Amount::InGraveyards {cards,what:crate::GraveyardProperty::Represented}, n)
                if n as usize == cards.len() && cards.iter().all(|s| s.controller==Who::You || s.owner==Who::You) => {
                let kinds=join(cards.iter().map(|s|with_article(&card_list(core::slice::from_ref(s),false).replace(" you own",""))).collect(),"and");
                format!("{then} if there is {kinds} in your graveyard, otherwise {otherwise}")
            }
            (Amount::EnduringStory, 1) => {
                format!("{then} if you have an enduring story, otherwise {otherwise}")
            }
            (Amount::CitysBlessing, 1) => {
                format!("{then} if you have the city's blessing, otherwise {otherwise}")
            }
            (Amount::CompletedDungeons, 1) => {
                format!("{then} if you've completed a dungeon, otherwise {otherwise}")
            }
            (Amount::HasInitiative, 1) => {
                format!("{then} if you have the initiative, otherwise {otherwise}")
            }
            (Amount::Monarch(who), 1) => {
                format!("{then} if {}, otherwise {otherwise}", monarch_clause(*who))
            }
            _ => format!(
                "{then} if {} is {at_least} or more, otherwise {otherwise}",
                amount(test)
            ),
        },
        Amount::ControlsLands(groups) => format!(
            "1 if you control {}, otherwise 0",
            land_requirements(groups)
        ),
        Amount::Domain => "the number of basic land types among lands you control".into(),
        Amount::Party => "the number of creatures in your party".into(),
        Amount::Devotion(colors) => format!(
            "your devotion to {}",
            join(
                colors.iter().map(|c| color(*c).to_string()).collect(),
                "and"
            )
        ),
        Amount::GreatestExileManaValue => "the greatest mana value among cards in exile".into(),
        Amount::LinkedCardsManaValue => "the mana value of the exiled card".into(),
        Amount::LinkedCardCount => "the number of cards exiled with it".into(),
        Amount::CommanderCasts => "the number of times you've cast your commander from the command zone this game".into(),
        Amount::DiscardsThisTurn(who) => format!("the number of cards {} discarded this turn",match who {
            Who::You => "you", Who::Opponent => "your opponents", Who::Any => "all players",
        }),
        Amount::PlayersWhoLost => "the number of players who have lost the game".into(),
        Amount::PlayersWhoDiscardedThisTurn => "the number of players who discarded a card this turn".into(),
        Amount::TargetPlayerDiscards => "the number of cards that player discarded this turn".into(),
        Amount::SacrificedThisTurn(kind)=>format!("the number of {}s you sacrificed this turn",sacrifice_noun(*kind)),
        Amount::AllSacrificedThisTurn(kind)=>format!("the number of {}s sacrificed this turn",sacrifice_noun(*kind)),
        Amount::PlaneswalkerActivationsThisTurn => "the number of loyalty abilities of planeswalkers you activated this turn".into(),
        Amount::OpponentDrawsThisTurn => "the total number of cards your opponents have drawn this turn".into(),
        Amount::LifeBelowStarting => "the amount by which your life total is less than your starting life total".into(),
        Amount::OpponentsWithDraws(n) => format!(
            "the number of opponents who drew {} or more cards this turn",
            num(*n)
        ),
        Amount::OpponentsAttackedThisCombat => "the number of opponents you attacked this combat".to_string(),
        Amount::OpponentsAttackedThisTurn => "the number of opponents you attacked this turn".to_string(),
        Amount::PlayersBeingAttacked(scope) => match scope {
            crate::AttackCount::Players => "the number of players being attacked",
            crate::AttackCount::Opponents => "the number of opponents being attacked",
            crate::AttackCount::ByYou => "the number of opponents you're attacking",
        }.to_string(),
        Amount::OpponentsDealtCombatDamage=>"the number of opponents dealt combat damage this turn".into(),
        Amount::OpponentsWithLargerHands=>"the number of opponents who have more cards in hand than you".into(),
        Amount::OpponentsWithLandEntries(n) => format!(
            "the number of opponents who had {} or more lands enter the battlefield under their control this turn",
            num(*n)
        ),
        Amount::GreatestCommanderInPlayOrCommand => "the greatest mana value of a commander you own on the battlefield or in the command zone".into(),
        Amount::GreatestCommanderManaValue => {
            "the greatest mana value among your commanders".into()
        }
        Amount::Greatest { of, what } => format!(
            "the greatest {} among {}",
            match what {
                Measure::Power => "power",
                Measure::Toughness => "toughness",
                Measure::ManaValue => "mana value",
                Measure::ColorCount => "number of colors",
            },
            selector(of, true)
        ),
        Amount::HandSize => "the number of cards in your hand".into(),
        Amount::LifeTotal => "your life total".into(),
        Amount::AllUnspentMana => "the amount of unspent mana you have".into(),
        Amount::UnspentMana(c) => format!("the amount of unspent {} mana you have", color(*c)),
        Amount::Players(who) => match who {
            Who::Opponent => "the number of opponents you have".into(),
            Who::You => "1".into(),
            Who::Any => "the number of players".into(),
        },
        Amount::LifeAmong { players, highest } => format!(
            "the {} life total among {}",
            if *highest { "highest" } else { "lowest" },
            match players {
                Who::Opponent => "your opponents",
                Who::You => "you",
                Who::Any => "all players",
            }
        ),
        Amount::TargetPlayerDamage => "the damage dealt to that player this turn".into(),
        Amount::TargetPlayerLifeLost => "the amount of life they lost this turn".into(),
        Amount::DrawnBy(who)
        | Amount::HandOf(who)
        | Amount::LifeOf(who)
        | Amount::LibraryOf(who) => {
            let who = match who {
                PlayerRef::DefendingPlayer => "defending player",
                PlayerRef::Active => "the active player",
                PlayerRef::TriggeringPlayer => "that player",
                PlayerRef::ChosenAtEntry => "the chosen player",
                PlayerRef::OtherChosenPlayer => "the other chosen player",
                PlayerRef::GiftRecipient => "the chosen opponent",
                PlayerRef::Target(_) => "target player",
                PlayerRef::ControllerOf(_) | PlayerRef::TriggeringController => "its controller",
                PlayerRef::TargetOrController(_) => "that player or that permanent's controller",
                PlayerRef::OwnerOf(_) | PlayerRef::EnteringOwner | PlayerRef::DepartedOwner => "its owner",
                PlayerRef::SourceOwner=>"this permanent's owner",
                PlayerRef::SourceController=>"this permanent's controller",
                PlayerRef::AuraPlayer=>"enchanted player",
                PlayerRef::You => "you",
                PlayerRef::Each
                | PlayerRef::EachOpponent
                | PlayerRef::NotedControllers
                | PlayerRef::NotNotedControllers
                | PlayerRef::AttackingEnchantedPlayer
                | PlayerRef::ArtifactOrEnchantmentControllers
                | PlayerRef::FewestCreatureControllers
                | PlayerRef::ControllersWithMinimumPower(_)
                | PlayerRef::OpponentsWithoutDiscard
                | PlayerRef::EmptyHandOpponents
                | PlayerRef::AttackedBySourceThisTurn
                | PlayerRef::OtherOpponents
                | PlayerRef::ExceptDepartedOwner
                | PlayerRef::OpponentsOfDepartedController
                | PlayerRef::ExceptCaster
                | PlayerRef::TargetedPlayers
                | PlayerRef::YouAndAttackedPlayers
                | PlayerRef::YouAndTriggeringPlayer => "those players",
            };
            let whose = if who == "you" {
                "your".into()
            } else {
                format!("{who}'s")
            };
            match a {
                Amount::DrawnBy(_) => format!("the number of cards {who} drew this turn"),
                Amount::LibraryOf(_) => format!("the number of cards in {whose} library"),
                Amount::LifeOf(_) => format!("{whose} life total"),
                _ => format!("the number of cards in {whose} hand"),
            }
        }
        Amount::CountersOnTarget { kind, .. } => match kind {
            Some(kind) => format!("the number of {} counters on it", counter(*kind)),
            None => "the number of counters on it".into(),
        },
        Amount::ManaSpentOnTarget(_) => "the amount of mana spent to cast that spell".into(),
        Amount::OfTarget { what, .. } => match what {
            Measure::Power => "its power",
            Measure::Toughness => "its toughness",
            Measure::ColorCount => "the number of its colors",
            Measure::ManaValue => "its mana value",
        }
        .into(),
        Amount::Noted(cards) if cards.is_empty() => "the number of those cards".into(),
        Amount::Noted(cards) if cards==&[Selector{owner: Who::You, token:Some(false), ..Selector::default()}] =>
            "the number of those cards you own".into(),
        // Those a player controlled (or controls; a card that isn't a permanent: owns, CR
        // 108.4a) — D-115's "that many" of each player.
        Amount::Noted(cards)
            if cards.len() == 1
                && cards[0]
                    == Selector {
                        controller: Who::You,
                        ..Selector::default()
                    } =>
        {
            "the number of those cards you controlled".into()
        }
        Amount::Noted(cards) => format!(
            "the number of those cards that are {}",
            join(
                cards
                    .iter()
                    .map(|s| with_article(&card_list(core::slice::from_ref(s), false)))
                    .collect(),
                "or"
            )
        ),
        Amount::PerCardStillExiled(n) => {
            format!("{n} for each of those cards that are still exiled")
        }
        Amount::DistinctTypesDiscarded => "the number of card types among cards discarded this way".into(),
        Amount::OpponentsUnableToDiscard => "the number of opponents who couldn't discard".into(),
        Amount::PlayersWithHandAtMost(n) => format!("the number of players with {} or fewer cards in hand", num(*n)),
        Amount::OpponentsWithHandAtMost(n) => format!("the number of opponents with {} in hand", hand_limit_phrase(*n)),
        Amount::SourceEnteredThisTurn(required) => format!("1 if this permanent {} this turn, otherwise 0", if *required {"entered"} else {"didn't enter"}),
        Amount::NotedInGraveyard(kind) => {
            let ty = kind.map(|t| format!("{} ", card_type(t))).unwrap_or_default();
            format!("the number of {ty}cards put into a graveyard this way")
        }
        Amount::NotedExiledPermanents => "the number of permanents exiled this way".into(),
        Amount::NotedMostOfOnePlayer => "the greatest number of those cards one player owns".into(),
        // D-115: "you" in it is each player the instruction is about.
        Amount::PerPlayer(inner) | Amount::ForTargetedPlayer(inner) => that_player(&amount(inner)),
        Amount::GreatestManaValueDiscarded => "the highest mana value among the discarded cards".into(),
        Amount::GreatestPowerSacrificed => "the greatest power among creatures sacrificed this way".into(),
        Amount::GreatestPowerExiled => "the greatest power among creature cards exiled this way".into(),
        Amount::NotedTotal(what) => format!(
            "the total {} of those cards",
            match what {
                Measure::Power => "power",
                Measure::Toughness => "toughness",
                Measure::ManaValue => "mana value",
                Measure::ColorCount => "number of colors",
            }
        ),
        Amount::Outcome(result) => match result {
            crate::Outcome::Roll => "the result of the roll",
            crate::Outcome::OddDice => "the number of odd results",
            crate::Outcome::EvenDice => "the number of even results",
            crate::Outcome::MaximumDice => "the number of maximum results",
            crate::Outcome::ChosenRoll => "the chosen result",
            crate::Outcome::OtherRoll => "the other result",
            crate::Outcome::HandDiscards => "the number of cards discarded this way",
            crate::Outcome::KeptOnTop => "the number of cards put on top this way",
            crate::Outcome::CountersRemoved => "the number of counters removed this way",
            crate::Outcome::Wins => "the number of flips won",
            crate::Outcome::Losses => "the number of flips lost",
            crate::Outcome::Heads => "the number of heads",
            crate::Outcome::Tails => "the number of tails",
        }
        .into(),
        Amount::LifeLostThisWay => "the life lost this way".into(),
        Amount::DepartedAurasYouControlled => "the number of Auras you controlled attached to it when it left the battlefield".into(),
        Amount::DepartedCounters(kind) => {
            let kind = kind.map(|k| format!("{} ", counter(k))).unwrap_or_default();
            format!("the number of {kind}counters it had when it left the battlefield")
        }
        Amount::CountersOnThis(k) => {
            format!("the number of {} counters on this permanent", counter(*k))
        }
        Amount::AllCountersOnThis=>"the number of counters on this permanent".into(),
        Amount::CounterKindsOnThis=>"the number of different kinds of counters on this permanent".into(),
        Amount::PlayerCounters {
            players,
            kind,
            highest,
        } => {
            let what = if *kind == CounterKind::ENERGY {
                "{E}".to_string()
            } else {
                format!("{} counters", counter(*kind))
            };
            match (players, highest) {
                (Who::You, _) => format!("the number of {what} you have"),
                (Who::Opponent, false) => {
                    format!("the total number of {what} your opponents have")
                }
                (Who::Opponent, true) => format!("the most {what} an opponent has"),
                (Who::Any, false) => format!("the total number of {what} all players have"),
                (Who::Any, true) => format!("the most {what} a player has"),
            }
        }
        Amount::ResolvedThisTurn => {
            "the number of times this ability has resolved this turn".into()
        }
        Amount::AllAttackersDeclared => "the number of creatures that attacked this turn".into(),
        Amount::Converge => "the number of colors of mana spent to cast this spell".into(),
        Amount::NoncombatDamageOfColor(c) => format!(
            "the amount of noncombat damage {} sources you controlled dealt this turn",color(*c)
        ),
        Amount::DamageToOpponents => "the total damage dealt to your opponents this turn".into(),
        Amount::NoncombatDamageToOpponents =>
            "the total noncombat damage dealt to your opponents this turn".into(),
        Amount::MaxOpponentDamageThisTurn => {
            "the most damage dealt to any one opponent this turn".into()
        }
        Amount::AttackersDeclared => "the number of creatures you attacked with this turn".into(),
        Amount::PlayersWhoLostLife=>"the number of players who lost life this turn".into(),
        Amount::PlayersWithGraveyardAtLeast(n)=>format!("the number of players with {} or more cards in their graveyard",num(*n)),
        Amount::OpponentsWhoLostLife=>"the number of opponents who lost life this turn".into(),
        Amount::CountersPlacedThisTurn(which) => {
            use crate::CounterHistory::*;
            match which {
                AnyOnCreatures => "the number of counters you've put on creatures this turn",
                PlusOnCreatures => "the number of +1/+1 counters you've put on creatures this turn",
                PlusOnYourCreatures => "the number of +1/+1 counters you've put on creatures you controlled this turn",
                PlusOnYourPermanents => "the number of +1/+1 counters put on permanents under your control this turn",
            }.into()
        }
        Amount::DescentsThisTurn=>"the number of times you descended this turn".into(),
        Amount::EnergyRemovedThisTurn=>"the number of energy counters you've paid or lost this turn".into(),
        Amount::PlayersWithMore{kind,margin}=>{
            let gap=if *margin==1 {String::new()}else{format!("at least {} ",num(u32::from(*margin)))};
            format!("the number of players who control {gap}more {} than you",pluralize(card_type(*kind)))
        }
        Amount::OpponentsWithLessLife=>"the number of opponents who have less life than you".into(),
        Amount::LifeThisTurn { players, gained } => {
            let verb = if *gained { "gained" } else { "lost" };
            match players {
                Who::You => format!("the amount of life you {verb} this turn"),
                Who::Opponent => format!("the total life your opponents {verb} this turn"),
                Who::Any => format!("the total life all players {verb} this turn"),
            }
        }
        Amount::EnteredThisTurn {to:AffectZone::Graveyard,from:None,what}
            if what.as_slice()==[Selector{owner:Who::You,token:Some(false),..Selector::default()}]=>{
                "the number of cards put into your graveyard from anywhere this turn".into()
            }
        Amount::EnteredThisTurn {to:AffectZone::Graveyard,from:None,what}
            if what.len()==2 && a==&Amount::graveyard_from_hand_or_library() =>
                "the number of cards put into your graveyard from your hand or library this turn".into(),
        Amount::EnteredThisTurn { to, from, what } => {
            // "Entered the battlefield under your control this turn": whose it was as it
            // entered, when every alternative says the same.
            let under = (*to == AffectZone::Battlefield && from.is_none() && !what.is_empty())
                .then(|| what[0].controller)
                .filter(|w| *w != Who::Any && what.iter().all(|s| s.controller == *w));
            // Permanents if it was on the battlefield before or after; otherwise cards.
            let things = if *to != AffectZone::Battlefield && *from != Some(AffectZone::Battlefield)
            {
                let mut text = card_list(what, true);
                // (A card list leaves out whose cards: the zone's phrase says it elsewhere.)
                if !what.is_empty() && what.iter().all(|s| s.owner == Who::You) {
                    text.push_str(" you own");
                } else if !what.is_empty() && what.iter().all(|s| s.owner == Who::Opponent) {
                    text.push_str(" your opponents own");
                }
                text
            } else if what.is_empty() {
                "permanents".to_string()
            } else {
                // D-119: whose it was is said by "under your control" (the record has it as it
                // entered), not by "you control" (now).
                let plain: Vec<Selector> = what
                    .iter()
                    .map(|s| Selector {
                        controller: if under.is_some() {
                            Who::Any
                        } else {
                            s.controller
                        },
                        ..s.clone()
                    })
                    .collect();
                join(plain.iter().map(|s| selector(s, true)).collect(), "or")
            };
            let zone = |z: &AffectZone| match z {
                AffectZone::Battlefield => "the battlefield",
                AffectZone::Stack => "the stack",
                AffectZone::Hand => "a hand",
                AffectZone::Graveyard => "a graveyard",
                AffectZone::Library => "a library",
                AffectZone::Exile => "exile",
                AffectZone::Command => "the command zone",
            };
            match (to, from) {
                (AffectZone::Graveyard, Some(AffectZone::Battlefield)) => {
                    format!("the number of {things} that died this turn")
                }
                (AffectZone::Battlefield, None) => match under {
                    Some(Who::You) => {
                        format!("the number of {things} that entered under your control this turn")
                    }
                    Some(_) => format!(
                        "the number of {things} that entered under your opponents' control this \
                         turn"
                    ),
                    None => format!("the number of {things} that entered this turn"),
                },
                (_, None) => format!("the number of {things} put into {} this turn", zone(to)),
                (_, Some(from)) => format!(
                    "the number of {things} put into {} from {} this turn",
                    zone(to),
                    zone(from)
                ),
            }
        }
    }
}

/// "with a +1/+1 counter on it", "with three or more charge counters on it".
fn counter_words(s: &Selector, plural: bool) -> String {
    let on = if plural { "on them" } else { "on it" };
    let mut out = String::new();
    if let Some(has) = s.has_counters {
        let what = match (has, plural) {
            (false, _) => "no counters",
            (true, false) => "a counter",
            (true, true) => "counters",
        };
        out.push_str(&format!(" with {what} {on}"));
    }
    for t in &s.counters {
        let kind = counter(t.kind);
        let (one, many) = (format!("{kind} counter"), format!("{kind} counters"));
        let words = match (t.min, t.max) {
            (0, Some(0)) => format!(" with no {many} {on}"),
            (1, None) if plural => format!(" with {many} {on}"),
            (1, None) => format!(" with {} {on}", with_article(&one)),
            (n, None) => format!(" with {} or more {many} {on}", num(n)),
            (0, Some(1)) => format!(" with no more than one {one} {on}"),
            (0, Some(m)) => format!(" with {} or fewer {many} {on}", num(m)),
            (1, Some(1)) => format!(" with exactly one {one} {on}"),
            (n, Some(m)) if n == m => format!(" with exactly {} {many} {on}", num(n)),
            (n, Some(m)) => format!(" with between {} and {} {many} {on}", num(n), num(m)),
        };
        out.push_str(&words);
    }
    out
}

/// "that entered this turn": when a selector's object came into its zone.
fn entered_words(s: &Selector, plural: bool) -> String {
    match s.entered {
        None => String::new(),
        Some(Entered::ThisTurn) => " that entered this turn".to_string(),
        Some(Entered::ThisTurnFrom(AffectZone::Battlefield)) => {
            " that came from the battlefield this turn".to_string()
        }
        Some(Entered::ThisTurnFrom(z)) => format!(
            " that {} from {} this turn",
            if plural {
                "were put here"
            } else {
                "was put here"
            },
            match z {
                AffectZone::Battlefield => "the battlefield",
                AffectZone::Stack => "the stack",
                AffectZone::Hand => "a hand",
                AffectZone::Graveyard => "a graveyard",
                AffectZone::Library => "a library",
                AffectZone::Exile => "exile",
                AffectZone::Command => "the command zone",
            }
        ),
        Some(Entered::NotThisTurn) => " that didn't enter this turn".to_string(),
        Some(Entered::MilledThisTurn) => " that was milled this turn".to_string(),
    }
}

fn combat_recipient_target(kind: crate::CreatureType, at_least: u32, plural: bool) -> String {
    let noun = if plural { "permanents" } else { "permanent" };
    format!(
        "nonland {noun} whose controller was dealt combat damage by {} or more {} this turn",
        num(at_least),
        pluralize(kind.name())
    )
}

fn target_filter(f: &TargetFilter) -> String {
    let text = target_filter_words(f);
    // "Another target Elf card", not "target another Elf card".
    match text.strip_prefix("target another ") {
        Some(rest) => format!("another target {rest}"),
        None => text,
    }
}

/// "target creatures", "other target artifacts or enchantments", "targets": what a group
/// of targets of one "target" word may be. For "one to two targets" (the first must be
/// chosen, the second may be) it is "targets that are creatures": the word "targets" says
/// they are different ones (CR 115.3), which "target creatures" would not. (card-db's
/// `oracle_words_missing` accepts the word "targets" as "another target": this wording is
/// shaped for that guard, and pinned by its test.)
fn target_filter_plural(f: &TargetFilter, plain: bool, one_graveyard: bool) -> String {
    let target = |what: String| {
        if plain {
            format!("target {what}")
        } else {
            format!("targets that are {what}")
        }
    };
    let text = match f {
        TargetFilter::AnyTarget => return "targets".to_string(),
        TargetFilter::DamagedThisTurn => return "targets that were dealt damage this turn".to_string(),
        TargetFilter::YourCreatureExceptSubject=>return target("creatures you control other than that creature".into()),
        TargetFilter::AnyExceptSubject => return "targets other than that permanent".to_string(),
        TargetFilter::AnyExceptSource|TargetFilter::AnyExceptHost => return "other targets".to_string(),
        TargetFilter::AttackingWithLesserPower => {
            target("attacking creatures with lesser power".into())
        }
        TargetFilter::CreatureToughnessAtMostCount(sel) => target(format!(
            "creatures with toughness less than or equal to the number of {}",selector(sel,true)
        )),
        TargetFilter::CreatureAtMostArmyPower { nonlegendary, opposing } => target(format!(
            "{}creatures{} with power less than or equal to the amassed Army's power",
            if *nonlegendary { "nonlegendary " } else { "" },
            if *opposing { " an opponent controls" } else { "" },
        )),
        TargetFilter::DefendersCreatureWithLesserPower => target("creatures defending player controls with power less than this creature's power".into()),
        TargetFilter::Creature | TargetFilter::ReanimatedCreature => {
            target("creatures".to_string())
        }
        TargetFilter::Player => "target players".to_string(),
        TargetFilter::PlayerHitBySource => {
            "target players who were dealt combat damage by this permanent this turn".to_string()
        }
        TargetFilter::PlayerOtherThanCaster => {
            "target players other than that spell's caster".to_string()
        }
        TargetFilter::Opponent => "target opponents".to_string(),
        TargetFilter::Spell => target("spells".to_string()),
        TargetFilter::SpellOrPermanent { spell, permanent } => target(format!(
            "{} or {}",
            target_filter_plural(spell, true, false).trim_start_matches("target "),
            target_filter_plural(permanent, true, false).trim_start_matches("target ")
        )),
        TargetFilter::SingleTargetInstantOrSorcery => {
            target("instant or sorcery spells with a single target".into())
        }
        TargetFilter::TargetsOnlyOneCreature => {
            target("spells that target only a single creature".into())
        }
        TargetFilter::TargetsOnlyOnePermanentOrPlayer => target("spells that target only a single permanent or player".into()),
        TargetFilter::StackAlternatives{spells,activated,triggered,opposing}=>target(stack_alternatives(*spells,*activated,*triggered,*opposing,true)),
        TargetFilter::WithTargets => target("spells or abilities with one or more targets".into()),
        TargetFilter::InstantSorceryOrAbility => target(
            "instant spells, sorcery spells, activated abilities, or triggered abilities".into(),
        ),
        TargetFilter::PlaneswalkerLoyalty => target("loyalty abilities of planeswalkers".into()),
        TargetFilter::AbilityFromEitherType(a,b) => target(format!(
            "activated or triggered abilities from {} or {} sources", card_type(*a),card_type(*b)
        )),
        TargetFilter::YourAbilityFromOtherLegendaryNoncommander => target("activated or triggered abilities you control from other legendary sources that are not commanders".into()),
        TargetFilter::YourAbilityFromColorless => target("activated or triggered abilities you control from colorless sources".into()),
        TargetFilter::YourAbilityFrom(kind) => target(format!(
            "activated or triggered abilities you control from {} sources",
            card_type(*kind)
        )),
        TargetFilter::OnStack { abilities, .. } => target(
            if *abilities {
                "spells or abilities"
            } else {
                "spells"
            }
            .to_string(),
        ),
        TargetFilter::Targeting { base, targets } => format!(
            "{} that target {}",
            target_filter_plural(base, plain, one_graveyard),
            target_list(targets)
        ),
        TargetFilter::SpellMatching(s) => target(spell_noun(s, true)),
        TargetFilter::AbilityOnStack {
            activated,
            triggered,
            yours,
            ..
        } => target(format!(
            "{} abilities{}",
            ability_kind(*activated, *triggered),
            if *yours { " you control" } else { "" }
        )),
        TargetFilter::Permanent(selectors) | TargetFilter::PermanentChosenByDamagedPlayer(selectors) => {
            let parts: Vec<String> = selectors.iter().map(|s| selector(s, true)).collect();
            target(join(parts, "or"))
        }
        TargetFilter::PlayerOr(selectors) | TargetFilter::OpponentOr(selectors) => {
            let who = if matches!(f, TargetFilter::OpponentOr(_)) {
                "opponents"
            } else {
                "players"
            };
            let mut parts: Vec<String> = alloc::vec![who.to_string()];
            parts.extend(selectors.iter().map(|s| selector(s, true)));
            target(join(parts, "or"))
        }
        TargetFilter::AttachableInGraveyard => target("Aura and/or Equipment cards from your graveyard that could be attached to enchanted creature".into()),
        TargetFilter::DamagedPlayersCard => {
            target("nonland permanent cards from that player's graveyard".into())
        }
        TargetFilter::EntrantsSharedTypeExchange => target("permanents another player controls that share a card type with it".into()),
        TargetFilter::DamagedPlayersArtifactOrEnchantment => target("artifacts or enchantments that player controls".into()),
        TargetFilter::DamagedPlayersPlaneswalkerOrCreature => target("creatures or planeswalkers that player controls".into()),
        TargetFilter::NonlandOfCombatRecipient { kind, at_least } => target(combat_recipient_target(*kind,*at_least,true)),
        TargetFilter::DamagedPlayersCreature | TargetFilter::AttackedPlayersCreature => target("creatures that player controls".into()),
        TargetFilter::Mutate => target("non-Human creatures with the same owner as this spell".into()),
        TargetFilter::NontokenAttackingPlayer => target("nontoken creatures attacking that player".into()),
        TargetFilter::LinkedExiledCreature => {
            target("creature cards exiled with this permanent".into())
        }
        TargetFilter::OtherGraveyardCreatureAtMostDyingPower { excluded } => target(format!("other non-{} creature cards with equal or lesser power from your graveyard",excluded.name())),
        TargetFilter::OtherGraveyardCreatureWithLesserToughness => target("other creature cards with lesser toughness in your graveyard".into()),
        TargetFilter::GraveyardSpellOrExiledFlashback => target("instant or sorcery cards in your graveyard or cards you own in exile with flashback".into()),
        TargetFilter::FaceUpExiledCard => target("face-up exiled cards".into()),
        TargetFilter::CreatureExiledThisWay => target("creature cards exiled this way".into()),
        TargetFilter::LinkedExiledAtX => target("cards exiled with this permanent with mana value X".into()),
        TargetFilter::LinkedCreatureAtX => target("creature cards with mana value X exiled with this permanent".into()),
        TargetFilter::PermanentOrSuspended => target("permanents or suspended cards".into()),
        TargetFilter::OpposingCreatureWithGreaterPower => target("creatures your opponents control with greater power".into()),
        TargetFilter::OtherCreatureSharingName => target("other creatures with the same name as this creature".into()),
        TargetFilter::CreatureSharingName => target("creatures with the same name as this creature".into()),
        TargetFilter::UniqueName(kind) => target(format!("{} you control that don't have the same name as another permanent you control",pluralize(card_type(*kind)))),
        TargetFilter::SpellNonlandPermanentOrGraveyardCard => target("spells, nonland permanents, or cards in graveyards".into()),
        TargetFilter::CreatureOrGraveyardCreature => target("creature on the battlefield or creature card in a graveyard".into()),
        TargetFilter::OtherCreatureOrGraveyardCreature => target("other creatures from the battlefield and/or creature cards from graveyards".into()),
        TargetFilter::TargetPlayersGraveyard => target("cards from their graveyard".into()),
        TargetFilter::CreaturePowerAtMostX{your_graveyard:false}=>target("creatures with power X or less".into()),
        TargetFilter::CreaturePowerAtMostX{your_graveyard:true}=>target("creature cards with power X or less from your graveyard".into()),
        TargetFilter::EventPlayersGraveyard { cards, defender } => target(format!(
            "{} from {} graveyard",
            card_list(core::slice::from_ref(cards), true),
            if *defender { "defending player's" } else { "that player's" }
        )),
        TargetFilter::CardInGraveyard { cards, whose } => target(format!(
            "{} from {}",
            card_list(core::slice::from_ref(cards), true),
            match whose {
                Who::Any if !one_graveyard => "graveyards",
                Who::Any => "a single graveyard",
                Who::You => "your graveyard",
                Who::Opponent if !one_graveyard => "your opponents' graveyards",
                Who::Opponent => "an opponent's graveyard",
            }
        )),
    };
    match text.strip_prefix("target other ") {
        Some(rest) => format!("other target {rest}"),
        None => text,
    }
}

/// `text` with its first target mark (and the words in it) replaced by `with`.
fn replace_first_target(text: &str, with: &str) -> Option<String> {
    let start = text.find(TARGET)?;
    let end = text[start..].find(TARGET_END)? + start;
    Some(format!(
        "{}{with}{}",
        &text[..start],
        &text[end + TARGET_END.len_utf8()..]
    ))
}

/// The player an instruction makes do something, if it is about one.
fn acting_player(e: &Effect) -> Option<PlayerRef> {
    match e {
        Effect::Draw { who, .. }
        | Effect::Mill { who, .. }
        | Effect::Discard { who, .. }
        | Effect::DiscardHand { who, .. }
        | Effect::BecomeMonarch { who }
        | Effect::GainLife { who, .. }
        | Effect::LoseLife { who, .. }
        | Effect::SetLife { who, .. }
        | Effect::DrawUnlessPayment { who, .. }
        | Effect::LossUnlessPayment { who, .. }
        | Effect::Scry { who, .. }
        | Effect::Surveil { who, .. }
        | Effect::Manifest { who, .. }
        | Effect::Sacrifice { who, .. }
        | Effect::SacrificeChoice { who, .. }
        | Effect::PlayerCounters { who, .. }
        | Effect::Incubate { who, .. }
        | Effect::Investigate { who, .. }
        | Effect::CreateToken { who, .. }
        | Effect::CreateTappedToken { who, .. }
        | Effect::CreateSizedToken { who, .. }
        | Effect::CreateAttackingToken { who, .. } => Some(*who),
        // The sentence that starts it.
        Effect::Note(inner)
        | Effect::GrantCreatedTokens { create: inner, .. }
        | Effect::IfDone { first: inner, .. } => acting_player(inner),
        Effect::Seq(v) => v.first().and_then(acting_player),
        _ => None,
    }
}

/// "draws" -> "draw", "discards" -> "discard", "scries" -> "scry", "searches" -> "search".
fn base_verb(third: &str) -> String {
    if third.ends_with("ches") || third.ends_with("shes") || third.ends_with("sses") {
        third[..third.len() - 2].to_string()
    } else if let Some(stem) = third.strip_suffix("ies") {
        format!("{stem}y")
    } else {
        third.strip_suffix('s').unwrap_or(third).to_string()
    }
}

/// Put the leading verb in the base form, preserving a token marker
/// immediately after it ("may investigate").
fn infinitive(text: &str) -> String {
    let (verb, tail) = text.split_at(text.find([' ', TOKEN]).unwrap_or(text.len()));
    format!("{}{tail}", base_verb(verb))
}

fn target_list(targets: &[crate::CastTarget]) -> String {
    use crate::CastTarget;
    let options = targets
        .iter()
        .map(|t| match t {
            CastTarget::This => "this permanent".into(),
            CastTarget::Player(Who::You) => "you".into(),
            CastTarget::Player(Who::Opponent) => "an opponent".into(),
            CastTarget::Player(Who::Any) => "a player".into(),
            CastTarget::Permanent(s) if s.other => selector(s, false),
            CastTarget::Permanent(s) => with_article(&selector(s, false)),
        })
        .collect();
    join(options, "or")
}

fn target_filter_words(f: &TargetFilter) -> String {
    match f {
        TargetFilter::AnyTarget => "any target".into(),
        TargetFilter::DamagedThisTurn => "any target that was dealt damage this turn".into(),
        TargetFilter::YourCreatureExceptSubject=>"target creature you control other than that creature".into(),
        TargetFilter::AnyExceptSubject => "any target other than that permanent".into(),
        TargetFilter::AnyExceptSource|TargetFilter::AnyExceptHost => "any other target".into(),
        TargetFilter::AttackingWithLesserPower => {
            "target attacking creature with lesser power".into()
        }
        TargetFilter::CreatureToughnessAtMostCount(sel) => format!(
            "target creature with toughness less than or equal to the number of {}",selector(sel,true)
        ),
        TargetFilter::CreatureAtMostArmyPower { nonlegendary, opposing } => format!(
            "target {}creature{} with power less than or equal to the amassed Army's power",
            if *nonlegendary { "nonlegendary " } else { "" },
            if *opposing { " an opponent controls" } else { "" },
        ),
        TargetFilter::DefendersCreatureWithLesserPower =>
            "target creature defending player controls with power less than this creature's power".into(),
        TargetFilter::ReanimatedCreature => {
            "target creature put onto the battlefield with this Aura".into()
        }
        TargetFilter::Creature => "target creature".into(),
        TargetFilter::CreaturePowerAtMostX{your_graveyard:false}=>"target creature with power X or less".into(),
        TargetFilter::CreaturePowerAtMostX{your_graveyard:true}=>"target creature card with power X or less from your graveyard".into(),
        TargetFilter::EntrantsSharedTypeExchange => "target permanent another player controls that shares a card type with it".into(),
        TargetFilter::DamagedPlayersArtifactOrEnchantment => "target artifact or enchantment that player controls".into(),
        TargetFilter::DamagedPlayersPlaneswalkerOrCreature => "target creature or planeswalker that player controls".into(),
        TargetFilter::NonlandOfCombatRecipient { kind, at_least } => format!("target {}",combat_recipient_target(*kind,*at_least,false)),
        TargetFilter::DamagedPlayersCreature | TargetFilter::AttackedPlayersCreature => "target creature that player controls".into(),
        TargetFilter::Mutate => "target non-Human creature with the same owner as this spell".into(),
        TargetFilter::NontokenAttackingPlayer => "target nontoken creature attacking that player".into(),
        TargetFilter::Player => "target player".into(),
        TargetFilter::PlayerHitBySource => {
            "target player who was dealt combat damage by this permanent this turn".into()
        }
        TargetFilter::PlayerOtherThanCaster => {
            "target player other than that spell's caster".into()
        }
        TargetFilter::Opponent => "target opponent".into(),
        TargetFilter::Spell => "target spell".into(),
        TargetFilter::SpellOrPermanent { spell, permanent } => format!(
            "{} or {}",
            target_filter_words(spell),
            target_filter_words(permanent).trim_start_matches("target ")
        ),
        TargetFilter::SingleTargetInstantOrSorcery => {
            "target instant or sorcery spell with a single target".into()
        }
        TargetFilter::TargetsOnlyOneCreature => {
            "target spell that targets only a single creature".into()
        }
        TargetFilter::TargetsOnlyOnePermanentOrPlayer => "target spell that targets only a single permanent or player".into(),
        TargetFilter::StackAlternatives{spells,activated,triggered,opposing}=>format!("target {}",stack_alternatives(*spells,*activated,*triggered,*opposing,false)),
        TargetFilter::WithTargets => "target spell or ability with one or more targets".into(),
        TargetFilter::InstantSorceryOrAbility => {
            "target instant spell, sorcery spell, activated ability, or triggered ability".into()
        }
        TargetFilter::PlaneswalkerLoyalty => "target loyalty ability of a planeswalker".into(),
        TargetFilter::AbilityFromEitherType(a,b) => format!(
            "target activated or triggered ability from {} or {} source", with_article(card_type(*a)),card_type(*b)
        ),
        TargetFilter::YourAbilityFromOtherLegendaryNoncommander => "target activated or triggered ability you control from another legendary source that's not a commander".into(),
        TargetFilter::YourAbilityFromColorless => "target activated or triggered ability you control from a colorless source".into(),
        TargetFilter::YourAbilityFrom(kind) => format!(
            "target activated or triggered ability you control from {} source",
            with_article(card_type(*kind))
        ),
        TargetFilter::OnStack {
            abilities,
            single_target,
        } => format!(
            "target spell{}{}",
            if *abilities { " or ability" } else { "" },
            if *single_target {
                " with a single target"
            } else {
                ""
            }
        ),
        TargetFilter::Targeting { base, targets } => format!(
            "{} that targets {}",
            target_filter_words(base),
            target_list(targets)
        ),
        TargetFilter::SpellMatching(s) if s.cast.is_some() => {
            let test = s.cast.unwrap();
            format!(
                "target spell{} that {}{}",
                if s.controller == Who::You {
                    " you control"
                } else {
                    ""
                },
                if test.negated {
                    "wasn't cast"
                } else {
                    "was cast"
                },
                if test.from.is_some() {
                    format!(" from {}", cast_origin(test))
                } else {
                    String::new()
                }
            )
        }
        TargetFilter::SpellMatching(s) => format!("target {}", spell_noun(s, false)),
        TargetFilter::AbilityOnStack {
            activated,
            triggered,
            yours,
            ..
        } => format!(
            "target {} ability{}",
            ability_kind(*activated, *triggered),
            if *yours { " you control" } else { "" }
        ),
        TargetFilter::PermanentChosenByDamagedPlayer(selectors) => {
            let parts=selectors.iter().map(|s| selector(&Selector {controller: Who::Any, ..s.clone()},false)).collect();
            format!("target {} of that player's choice that one of your opponents controls",join(parts,"or"))
        }
        TargetFilter::Permanent(selectors) if selectors.len()>1 && selectors.iter().all(|s| s.other) => {
            let parts = selectors.iter().map(|s| selector(&Selector{other:false,..s.clone()},false)).collect();
            format!("target another {}", join(parts, "or"))
        }
        TargetFilter::Permanent(selectors) => {
            let parts: Vec<String> = selectors.iter().map(|s| selector(s, false)).collect();
            format!("target {}", join(parts, "or"))
        }
        TargetFilter::PlayerOr(selectors)
            if let [s] = selectors.as_slice()
                && *s == (Selector {
                    types: alloc::vec![CardType::Creature, CardType::Planeswalker],
                    commander: s.commander,
                    not_subtypes: s.not_subtypes.clone(),
                    ..Selector::default()
                })
                && let Some(except) = (match (s.commander, s.not_subtypes.as_slice()) {
                    (Some(false), []) => Some("commander"),
                    (None, [kind]) => Some(kind.as_str()),
                    _ => None,
                }) => format!("any target that isn't {}", with_article(except)),
        TargetFilter::PlayerOr(selectors) | TargetFilter::OpponentOr(selectors) => {
            let who = if matches!(f, TargetFilter::OpponentOr(_)) {
                "opponent"
            } else {
                "player"
            };
            let mut parts: Vec<String> = alloc::vec![who.to_string()];
            parts.extend(selectors.iter().map(|s| selector(s, false)));
            format!("target {}", join(parts, "or"))
        }
        TargetFilter::AttachableInGraveyard => "target Aura or Equipment card from your graveyard that could be attached to enchanted creature".into(),
        TargetFilter::DamagedPlayersCard => {
            "target nonland permanent card from that player's graveyard".into()
        }
        TargetFilter::LinkedExiledCreature => {
            "target creature card exiled with this permanent".into()
        }
        TargetFilter::OtherGraveyardCreatureAtMostDyingPower { excluded } => format!("another target non-{} creature card with equal or lesser power from your graveyard",excluded.name()),
        TargetFilter::OtherGraveyardCreatureWithLesserToughness => "other target creature card with lesser toughness in your graveyard".into(),
        TargetFilter::GraveyardSpellOrExiledFlashback => "target instant or sorcery card in your graveyard or card you own in exile with flashback".into(),
        TargetFilter::FaceUpExiledCard => "target face-up exiled card".into(),
        TargetFilter::CreatureExiledThisWay => "target creature card exiled this way".into(),
        TargetFilter::LinkedExiledAtX => "target card with mana value X exiled with this permanent".into(),
        TargetFilter::LinkedCreatureAtX => "target creature card with mana value X exiled with this permanent".into(),
        TargetFilter::PermanentOrSuspended => "target permanent or suspended card".into(),
        TargetFilter::OpposingCreatureWithGreaterPower => "target creature an opponent controls with greater power".into(),
        TargetFilter::OtherCreatureSharingName => "other target creature with the same name as this creature".into(),
        TargetFilter::CreatureSharingName => "target creature with the same name as this creature".into(),
        TargetFilter::UniqueName(kind) => format!("target {} you control that doesn't have the same name as another permanent you control",card_type(*kind)),
        TargetFilter::SpellNonlandPermanentOrGraveyardCard => "target spell, nonland permanent, or card in a graveyard".into(),
        TargetFilter::CreatureOrGraveyardCreature => "target creature on the battlefield or creature card in a graveyard".into(),
        TargetFilter::OtherCreatureOrGraveyardCreature => "another target creature or target creature card from a graveyard".into(),
        TargetFilter::TargetPlayersGraveyard => "target card from their graveyard".into(),
        TargetFilter::EventPlayersGraveyard { cards, defender } => format!(
            "target {} from {} graveyard",
            card_list(core::slice::from_ref(cards), false),
            if *defender { "defending player's" } else { "that player's" }
        ),
        TargetFilter::CardInGraveyard { cards, whose } => {
            let graveyard=match whose {
                Who::Any => "a graveyard",
                Who::You => "your graveyard",
                Who::Opponent => "an opponent's graveyard",
            };
            // CR 120.4b, 400.7d. Name the event that sets the
            // graveyard limit even when this is the only instruction.
            if let Some(limit)=match cards.mana_value_at_most.as_deref() {
                Some(Amount::TriggeringAmount)=>Some("the combat damage it dealt to that player"),
                Some(Amount::CastTotalManaSpent)=>Some("the amount of mana spent to cast this permanent"),
                _=>None,
            } {
                let filter=Selector{mana_value_at_most:None,..cards.clone()};
                return format!("target {} with mana value less than or equal to {limit} from {graveyard}",card_list(&[filter],false));
            }
            if cards.entered==Some(Entered::ThisTurn) {
                let filter=Selector{entered:None,..cards.clone()};
                format!("target {} from {graveyard} that was put there this turn",card_list(&[filter],false))
            } else {
                let another=if matches!(cards.mana_value_test.as_deref(),Some(crate::ManaValueTest::LessThanDepartedOther)) { "another " } else { "" };
                format!("{another}target {} from {graveyard}",card_list(core::slice::from_ref(cards),false))
            }
        }
    }
}

/// "an opponent or a permanent an opponent controls".
fn damaged(to: &DamageTo) -> String {
    match to {
        DamageTo::RememberedPlayer => "that player".to_string(),
        DamageTo::EnchantedPlayer => "enchanted player".to_string(),
        DamageTo::GrantingCaster => "the player who cast the granting spell".into(),
        DamageTo::OneOfChosenPlayers => "one of the chosen players".to_string(),
        DamageTo::ChosenPlayerOrPermanents => {
            "the chosen player or a permanent they control".to_string()
        }
        DamageTo::RememberedPlayerOrPermanents => {
            "that player or a permanent that player controls".to_string()
        }
        DamageTo::Anything => "a permanent or player".to_string(),
        DamageTo::PlayerWithMoreLands => "a player who controls more lands than you".to_string(),
        DamageTo::Player(Who::Any) => "a player".to_string(),
        DamageTo::Player(Who::You) => "you".to_string(),
        DamageTo::Player(Who::Opponent) => "an opponent".to_string(),
        DamageTo::Permanent(ObjFilter::Matching(s)) => with_article(&selector(s, false)),
        DamageTo::Permanent(f) => obj_filter(f),
        DamageTo::Either { player, permanent } => format!(
            "{} or {}",
            damaged(&DamageTo::Player(*player)),
            damaged(&DamageTo::Permanent(permanent.clone()))
        ),
    }
}

/// "If an effect would create one or more creature tokens under your control".
fn tokens_would(token: &Selector, effect_only: bool) -> String {
    let kind = spell_kind(token);
    let tokens = if kind.is_empty() {
        "tokens".to_string()
    } else {
        format!("{kind} tokens")
    };
    let whose = match token.controller {
        Who::Any => "",
        Who::You => " under your control",
        Who::Opponent => " under an opponent's control",
    };
    if effect_only {
        format!("If an effect would create one or more {tokens}{whose}")
    } else {
        format!("If one or more {tokens} would be created{whose}")
    }
}

/// "Clue, Food and Treasure": tokens named by their definitions (filled in by
/// `expand_tokens`).
fn token_names(keys: &[String]) -> String {
    join(
        keys.iter()
            .map(|k| format!("{TOKEN}nm|{k}{TOKEN}"))
            .collect(),
        "and",
    )
}

/// "twice that many", "that many plus 1", "half that much, rounded down".
fn scaled(c: Calc, v: &str) -> String {
    match c {
        Calc::Plus(n) => format!("{v} plus {n}"),
        Calc::Minus(n) => format!("{v} minus {n}"),
        Calc::From(n) => format!("{n} minus {v}"),
        Calc::Times(2) => format!("twice {v}"),
        Calc::TwoToPower => format!("2^{v}"),
        Calc::Remainder(n) => format!("the remainder when {v} is divided by {n}"),
        Calc::Times(3) => format!("three times {v}"),
        Calc::Times(n) => format!("{n} times {v}"),
        Calc::ThirdUp => format!("one third of {v}, rounded up,"),
        Calc::HalfUp => format!("half {v}, rounded up,"),
        Calc::HalfDown => format!("half {v}, rounded down,"),
        Calc::AtMost(n) => format!("{v} (at most {n})"),
        Calc::AtLeast(n) => format!("{v} (at least {n})"),
        Calc::IfEqual {
            value,
            then,
            otherwise,
        } => format!("{then} if {v} is {value}, otherwise {otherwise}"),
    }
}

/// Prepend the indefinite article appropriate to the first word.
pub fn with_article(s: &str) -> String {
    if s.starts_with("another ") {
        s.to_string()
    } else if takes_an(s) {
        format!("an {s}")
    } else {
        format!("a {s}")
    }
}

/// One option as a permanent enters, or the choice it already made.
pub fn keyword_pair(pair: crate::KeywordPair) -> String {
    let [a, b] = pair.selected();
    format!("{} and {}", keyword(a), keyword(b).to_lowercase())
}

/// "a creature type", "a color".
fn choice_of(c: ChoiceOf) -> String {
    match c {
        ChoiceOf::BasicLand => "a basic land type".into(),
        ChoiceOf::Number {
            min: 0,
            max: u32::MAX,
        } => "a number".into(),
        ChoiceOf::Number { min, max } => format!("a number between {min} and {max}"),
        ChoiceOf::Player => "a player".into(),
        ChoiceOf::TwoPlayers => "two players".into(),
        ChoiceOf::CardName { nonland: true } => "a nonland card name".into(),
        ChoiceOf::CardName { nonland: false } => "a card name".into(),
        ChoiceOf::Words([a, b]) => format!("{} or {}", a.text(), b.text()),
        ChoiceOf::KeywordPair(keys) => format!(
            "two abilities from among {}",
            join(keyword_list(&keys), "and")
        ),
        ChoiceOf::CreatureType => "a creature type".into(),
        ChoiceOf::CardType(crate::CardTypeChoices::UNRESTRICTED) => "a card type".into(),
        ChoiceOf::CardType(list) if list.includes_nontraditional() => {
            let excluded = crate::CardTypeChoices::ALL
                .options()
                .filter(|&kind| !list.contains(kind))
                .collect::<Vec<_>>();
            format!("a card type other than {}", types(&excluded, "or"))
        }
        ChoiceOf::CardType(list) => types(&list.options().collect::<Vec<_>>(), "or"),
        ChoiceOf::Color => "a color".into(),
        ChoiceOf::ColorExcept(c) => format!("a color other than {}", color(c)),
    }
}

/// " of the chosen type", " that aren't of the chosen type", " of the chosen color": what a
/// selector says about a choice, after its noun (empty if it says nothing).
fn of_chosen(s: &Selector, plural: bool) -> &'static str {
    match s.chosen {
        None => "",
        Some(OfChosen::Type) => " of the chosen type",
        Some(OfChosen::NotType) if plural => " that aren't of the chosen type",
        Some(OfChosen::NotType) => " that isn't of the chosen type",
        Some(OfChosen::Color) => " of the chosen color",
    }
}

/// Does the first word of `s` start with a vowel sound ("an artifact", "an Aura", "an
/// Elf", "an 8/8", "a unicorn", "a one-shot")?
fn takes_an(s: &str) -> bool {
    let word: String = s
        .chars()
        .take_while(|c| !c.is_whitespace())
        .flat_map(char::to_lowercase)
        .collect();
    let mut chars = word.chars();
    match chars.next() {
        Some('a' | 'e' | 'i') => !(word.starts_with("eu") || word.starts_with("ew")),
        Some('o') => !(word.starts_with("one") || word.starts_with("once")),
        Some('u') => {
            !(word.starts_with("uni")
                || word.starts_with("use")
                || word.starts_with("usu")
                || word.starts_with("uti"))
        }
        Some('h') => {
            word.starts_with("hour") || word.starts_with("honor") || word.starts_with("heir")
        }
        Some('x') => chars.next().is_none_or(|c| !c.is_alphabetic()),
        Some('8') => true,
        Some('1') => word.starts_with("11") || word.starts_with("18"),
        _ => false,
    }
}

/// "creature", "noncreature", "instant or sorcery", "blue Wizard".
/// What spending a mana ability's mana does (CR 106.6, D-110), after "Add …." and its
/// restriction: "If that mana is spent on an instant or sorcery spell, that spell can't be
/// countered." and the delayed ability "When that mana is spent to cast …, …" (its text
/// filled in by `quote_granted`, which has the card).
fn mana_riders(r: &ManaRiders, restricted: bool) -> String {
    let mut out = String::new();
    match &r.uncounterable {
        None => {}
        // Said with the restriction ("…, and that spell can't be countered").
        Some(s) if *s == Selector::default() && restricted => {}
        Some(s) if *s == Selector::default() => {
            out.push_str(" If that mana is spent on a spell, that spell can't be countered.")
        }
        Some(s) => out.push_str(&format!(
            " If that mana is spent on {}, that spell can't be countered.",
            with_article(&format!("{} spell", spell_kind(s)))
        )),
    }
    if let Some(h) = &r.haste {
        out.push_str(&format!(
            " If that mana is spent on {}, that spell gains haste{}.",
            with_article(&format!("{} spell", spell_kind(&h.spells))),
            if h.until_end_of_turn {
                " until end of turn"
            } else {
                ""
            }
        ));
    }
    if let Some(c) = &r.counters {
        if c.spells.commander == Some(true) {
            out.push_str(" If you spend this mana to cast your commander, it enters with an additional +1/+1 counter for each time that commander was cast from the command zone this game.");
        } else {
            out.push_str(&format!(" If this mana is spent to cast {}, it enters with an additional +1/+1 counter on it.",with_article(&format!("{} spell",spell_kind(&c.spells)))));
        }
    }
    if let Some(i) = r.when_spent {
        out.push_str(&format!(" {LASTING}{i}|{LASTING}."));
    }
    out
}

fn stack_alternatives(
    spells: Option<crate::StackSpellKind>,
    activated: bool,
    triggered: bool,
    opposing: bool,
    plural: bool,
) -> String {
    use crate::StackSpellKind::*;
    let mut list = Vec::new();
    let kind = if plural { "spells" } else { "spell" };
    match spells {
        Some(InstantOrSorcery) => {
            list.push(format!("instant {kind}"));
            list.push(format!("sorcery {kind}"));
        }
        Some(Legendary) => list.push(format!("legendary {kind}")),
        Some(NonCreature) => list.push(format!("noncreature {kind}")),
        Some(Colorless) => list.push(format!("colorless {kind}")),
        None => {}
    }
    let kind = if plural { "abilities" } else { "ability" };
    let by = if opposing { " you don't control" } else { "" };
    if activated && triggered && spells.is_some() {
        list.push(format!("activated {kind}{by}"));
        list.push(format!("triggered {kind}{by}"));
    } else {
        list.push(format!("{} {kind}{by}", ability_kind(activated, triggered)));
    }
    join(list, "or")
}

fn ability_presence(s: &Selector) -> &'static str {
    match s.with_abilities {
        Some(true) => " with abilities",
        Some(false) => " with no abilities",
        None => "",
    }
}

fn spell_noun(s: &Selector, plural: bool) -> String {
    let mut noun = spell_kind(s);
    if !noun.is_empty() {
        noun.push(' ');
    }
    noun.push_str(if plural { "spells" } else { "spell" });
    noun.push_str(of_chosen(s, plural));
    match s.controller {
        Who::You => noun.push_str(" you control"),
        Who::Opponent => noun.push_str(" an opponent controls"),
        Who::Any => {}
    }
    noun.push_str(ability_presence(s));
    noun.push_str(mana_test(s, plural));
    noun.push_str(&mana_value(s));
    noun
}

fn spell_kind(s: &Selector) -> String {
    let (s, adjectives) = creature_last(s);
    let s = &*s;
    let mut words: Vec<String> = Vec::new();
    if let Some(down) = s.face_down {
        words.push(if down { "face-down" } else { "face-up" }.to_string());
    }
    if let Some(is_commander) = s.commander {
        words.push(
            if is_commander {
                "commander"
            } else {
                "noncommander"
            }
            .to_string(),
        );
    }
    words.extend(
        s.not_supertypes
            .iter()
            .map(|t| format!("non{}", format!("{t:?}").to_lowercase())),
    );
    words.extend(s.supertypes.iter().map(|t| format!("{t:?}").to_lowercase()));
    if let Some(h) = s.historic {
        words.push(if h { "historic" } else { "nonhistoric" }.to_string());
    }
    // Each list is "at least one of".
    if !s.colors.is_empty() {
        words.push(join(
            s.colors.iter().map(|c| color(*c).to_string()).collect(),
            "or",
        ));
    }
    if let Some(n) = s.color_count {
        words.push(color_count(n).to_string());
    }
    if s.not_colors.len() == 5 {
        words.push("colorless".to_string());
    } else {
        words.extend(s.not_colors.iter().map(|c| format!("non{}", color(*c))));
    }
    // "Permanent spell" (CR 110.4b): neither instant nor sorcery.
    let permanent = s.types.is_empty()
        && s.not_types.len() == 2
        && s.not_types.contains(&CardType::Instant)
        && s.not_types.contains(&CardType::Sorcery);
    if !permanent {
        words.extend(s.not_types.iter().map(|t| format!("non{}", card_type(*t))));
    }
    let types: Vec<String> = s.types.iter().map(|t| card_type(*t).to_string()).collect();
    words.extend(adjectives.iter().cloned());
    words.extend(s.not_subtypes.iter().map(|t| format!("non-{t}")));
    if !s.subtypes.is_empty() {
        words.push(join(s.subtypes.clone(), "or"));
    }
    if !types.is_empty() {
        words.push(join(types, "or"));
    }
    if permanent {
        words.push("permanent".to_string());
    }
    words.join(" ")
}

fn target(mode: &Mode, r: TargetRef) -> String {
    match r {
        TargetRef::Target(i) => {
            let text = mode
                .targets
                .get(i as usize)
                .map_or("the target".to_string(), target_filter);
            // A slot that may stay empty (CR 115.3: "up to one target …").
            let text = match mode.group_of(i as usize) {
                Some(g) if g.variable.is_none() && g.count == 1 && g.min == 0 => {
                    match text.strip_prefix("another ") {
                        Some(rest) => format!("up to one other {rest}"),
                        None => format!("up to one {text}"),
                    }
                }
                _ => text,
            };
            // Marked, so that a later mention of the same target can say "that creature".
            format!("{TARGET}{i}{TARGET}{text}{TARGET_END}")
        }
        TargetRef::Players(p) => player(mode, p),
        TargetRef::Object(o) => obj(mode, o),
        TargetRef::EventRecipient => "that permanent or player".into(),
        TargetRef::OtherCreaturesAndPlayers => "each other creature and each player".into(),
        TargetRef::AttackDestination => "the player or planeswalker it's attacking".into(),
    }
}

/// What a later instruction calls a target already named: "that creature", "that player".
/// `None` when the words would not say which of several targets is meant.
fn later_mention(mode: &Mode, i: usize) -> Option<String> {
    let word = |f: &TargetFilter| -> String {
        match f {
            TargetFilter::Creature
            | TargetFilter::CreaturePowerAtMostX {
                your_graveyard: false,
            }
            | TargetFilter::DamagedPlayersCreature
            | TargetFilter::YourCreatureExceptSubject
            | TargetFilter::AttackedPlayersCreature
            | TargetFilter::NontokenAttackingPlayer
            | TargetFilter::Mutate
            | TargetFilter::ReanimatedCreature
            | TargetFilter::CreatureAtMostArmyPower { .. }
            | TargetFilter::CreatureToughnessAtMostCount(_)
            | TargetFilter::DefendersCreatureWithLesserPower
            | TargetFilter::AttackingWithLesserPower => "that creature".to_string(),
            TargetFilter::PlayerHitBySource
            | TargetFilter::Player
            | TargetFilter::Opponent
            | TargetFilter::PlayerOtherThanCaster => "that player".to_string(),
            TargetFilter::Spell | TargetFilter::SpellMatching(_) => "that spell".to_string(),
            TargetFilter::OnStack {
                abilities: false, ..
            } => "that spell".to_string(),
            TargetFilter::OnStack {
                abilities: true, ..
            } => "it".to_string(),
            TargetFilter::SingleTargetInstantOrSorcery
            | TargetFilter::TargetsOnlyOneCreature
            | TargetFilter::TargetsOnlyOnePermanentOrPlayer => "that spell".to_string(),
            TargetFilter::WithTargets
            | TargetFilter::InstantSorceryOrAbility
            | TargetFilter::StackAlternatives { .. } => "it".to_string(),
            TargetFilter::AbilityFromEitherType(_, _)
            | TargetFilter::PlaneswalkerLoyalty
            | TargetFilter::YourAbilityFromOtherLegendaryNoncommander
            | TargetFilter::YourAbilityFromColorless
            | TargetFilter::YourAbilityFrom(_)
            | TargetFilter::AbilityOnStack { .. } => "that ability".to_string(),
            TargetFilter::Targeting { .. }
            | TargetFilter::PermanentOrSuspended
            | TargetFilter::SpellNonlandPermanentOrGraveyardCard
            | TargetFilter::CreatureOrGraveyardCreature
            | TargetFilter::OtherCreatureOrGraveyardCreature
            | TargetFilter::OtherCreatureSharingName
            | TargetFilter::CreatureSharingName
            | TargetFilter::UniqueName(_)
            | TargetFilter::OpposingCreatureWithGreaterPower
            | TargetFilter::EntrantsSharedTypeExchange
            | TargetFilter::DamagedPlayersArtifactOrEnchantment
            | TargetFilter::DamagedPlayersPlaneswalkerOrCreature
            | TargetFilter::SpellOrPermanent { .. } => "it".to_string(),
            TargetFilter::AnyTarget
            | TargetFilter::DamagedThisTurn
            | TargetFilter::AnyExceptSource
            | TargetFilter::AnyExceptHost
            | TargetFilter::AnyExceptSubject
            | TargetFilter::PlayerOr(_)
            | TargetFilter::OpponentOr(_) => "it".to_string(),
            TargetFilter::AttachableInGraveyard
            | TargetFilter::DamagedPlayersCard
            | TargetFilter::EventPlayersGraveyard { .. }
            | TargetFilter::TargetPlayersGraveyard
            | TargetFilter::CreaturePowerAtMostX {
                your_graveyard: true,
            }
            | TargetFilter::LinkedExiledCreature
            | TargetFilter::CreatureExiledThisWay
            | TargetFilter::FaceUpExiledCard
            | TargetFilter::OtherGraveyardCreatureAtMostDyingPower { .. }
            | TargetFilter::OtherGraveyardCreatureWithLesserToughness
            | TargetFilter::GraveyardSpellOrExiledFlashback
            | TargetFilter::LinkedExiledAtX
            | TargetFilter::LinkedCreatureAtX
            | TargetFilter::CardInGraveyard { .. } => "that card".to_string(),
            TargetFilter::NonlandOfCombatRecipient { .. } => "that permanent".to_string(),
            TargetFilter::Permanent(sels) | TargetFilter::PermanentChosenByDamagedPlayer(sels) => {
                match sels.as_slice() {
                    [s] if s.types.len() == 1 && s.subtypes.is_empty() => {
                        format!("that {}", card_type(s.types[0]))
                    }
                    [s] if s.types.is_empty() && s.subtypes.len() == 1 => {
                        format!("that {}", s.subtypes[0])
                    }
                    _ => "that permanent".to_string(),
                }
            }
        }
    };
    let mine = word(mode.targets.get(i)?);
    // Another target that would be called the same: don't say which.
    let group = mode.group_of(i).map(|g| g.first as usize);
    let clash = mode.targets.iter().enumerate().any(|(j, f)| {
        j != i
            && word(f) == mine
            && !(group.is_some() && mode.group_of(j).map(|g| g.first as usize) == group)
    });
    if clash { None } else { Some(mine) }
}

/// The text of an instruction with its target marks resolved: the first mention of a
/// target says "target creature", later ones "that creature".
fn resolve_targets(mode: &Mode, text: &str) -> String {
    let mut out = String::new();
    let mut seen: Vec<usize> = Vec::new();
    let mut rest = text;
    while let Some(start) = rest.find(TARGET) {
        out.push_str(&rest[..start]);
        let after = &rest[start + TARGET.len_utf8()..];
        let Some(mid) = after.find(TARGET) else {
            rest = after;
            break;
        };
        let index: usize = after[..mid].parse().unwrap_or(usize::MAX);
        let after = &after[mid + TARGET.len_utf8()..];
        let Some(end) = after.find(TARGET_END) else {
            rest = after;
            break;
        };
        let shown = &after[..end];
        rest = &after[end + TARGET_END.len_utf8()..];
        if seen.contains(&index)
            && seen.len() == 1
            && mode.targets.len() > 1
            && [" fights ", " fight ", " deals "]
                .iter()
                .any(|s| rest.starts_with(s))
        {
            // "Put a counter on target creature. Then it fights target …".
            // Only the first creature was named so far. Repeating "target
            // creature" would read like a third, independently chosen one.
            out.push_str("it");
        } else if seen.contains(&index) {
            match later_mention(mode, index) {
                Some(words) => out.push_str(&words),
                None => out.push_str(shown),
            }
        } else {
            seen.push(index);
            out.push_str(shown);
        }
    }
    out.push_str(rest);
    out
}

/// `text` without its target marks (the words as they were first said).
fn plain_targets(text: &str) -> String {
    let mut out = String::new();
    let mut inside = false;
    let mut index = false;
    for c in text.chars() {
        match c {
            TARGET if !inside => {
                inside = true;
                index = true;
            }
            TARGET if index => index = false,
            TARGET_END => inside = false,
            _ if inside && index => {}
            c => out.push(c),
        }
    }
    out
}

/// D-611. CR 608.2h. The same question about the target before
/// it moved can apply to several consecutive instructions.
fn past_target(mode: &Mode, seq: &[Effect]) -> Option<String> {
    let [first, rest @ ..] = seq else { return None };
    let Effect::If { test, .. } = rest.first()? else {
        return None;
    };
    let Condition::Is {
        what: ObjRef::Target(0),
        matches,
        negated: false,
    } = test
    else {
        return None;
    };
    let [s] = matches.as_slice() else { return None };
    let condition = match (first, mode.targets.as_slice()) {
        (
            Effect::Counter {
                what: TargetRef::Target(0),
            }
            | Effect::CounterTo {
                what: TargetRef::Target(0),
                ..
            },
            [TargetFilter::Spell | TargetFilter::SpellMatching(_)],
        ) => format!("it was {}", with_article(&spell_noun(s, false))),
        (
            Effect::Exile {
                what: ObjRef::Target(0),
            },
            [TargetFilter::CardInGraveyard { .. }],
        ) if *s
            == (Selector {
                types: [CardType::Creature].into(),
                ..Selector::default()
            }) =>
        {
            "it was a creature card".into()
        }
        (
            Effect::ReturnToHand {
                what: ObjRef::Target(0),
            },
            [target @ (TargetFilter::Permanent(_) | TargetFilter::Creature)],
        ) if *s
            == (Selector {
                mana_value_max: s.mana_value_max,
                ..Selector::default()
            }) =>
        {
            let n = s.mana_value_max?;
            if matches!(target, TargetFilter::Creature) {
                format!("its mana value was {n} or less")
            } else {
                format!("that permanent had mana value {n} or less")
            }
        }
        _ => return None,
    };
    let instructions = rest
        .iter()
        .map(|e| match e {
            Effect::If { test: t, then } if t == test => Some(effect(mode, then)),
            _ => None,
        })
        .collect::<Option<Vec<_>>>()?;
    Some(format!(
        "{}. If {condition}, {}",
        effect(mode, first),
        join(instructions, "and")
    ))
}

/// A single lasting rule about the group the preceding instruction tapped,
/// either noted as a set or written out once per target (D-134).
fn rule_after_tapping(tap: &Effect, rule: &Effect) -> Option<u16> {
    let one = |e: &Effect, object: ObjRef| match e {
        Effect::Lasting {
            abilities,
            about: Some(r),
            until_end_of_turn: false,
            while_source: false,
            until_your_next_turn: false,
            until_your_turn_begins: false,
            until_your_next_end_step: false,
        } if *r == object && abilities.len() == 1 => Some(abilities[0]),
        _ => None,
    };
    match (tap, rule) {
        (Effect::Note(inner), rule)
            if matches!(
                **inner,
                Effect::TapAll(_)
                    | Effect::TapControlled {
                        action: crate::TapAction::Tap,
                        ..
                    }
            ) =>
        {
            one(rule, ObjRef::Noted)
        }
        (Effect::Together(taps), Effect::Together(rules)) if taps.len() == rules.len() => {
            let mut pairs = taps.iter().zip(rules).map(|(tap, rule)| match tap {
                Effect::Tap { what } => one(rule, *what),
                _ => None,
            });
            let a = pairs.next()??;
            pairs.all(|other| other == Some(a)).then_some(a)
        }
        _ => None,
    }
}

/// The instruction a mode performs, as text.
fn mode_effect(m: &Mode) -> String {
    if let Some((token, kind)) = m.tokens_then_shrink_parts() {
        return format!(
            "target player creates {TOKEN}n:X|{token}{TOKEN}. Then up to one target creature gets -1/-1 until end of turn for each {} that player controls",
            kind.name()
        );
    }
    let text = resolve_targets(m, &effect(m, &m.effect));
    if m.targets == [TargetFilter::Opponent] {
        text.replace("target player's hand", "target opponent's hand")
    } else {
        text
    }
}

fn obj(mode: &Mode, r: ObjRef) -> String {
    match r {
        ObjRef::Target(i) => target(mode, TargetRef::Target(i)),
        ObjRef::This => "this permanent".into(),
        ObjRef::Triggering => "it".into(),
        ObjRef::ThisCard => "this card".into(),
        ObjRef::DepartedAura { owned: false } => "this Aura from its owner's graveyard".into(),
        ObjRef::DepartedAura { owned: true } => "this Aura from your graveyard".into(),
        ObjRef::TriggeringCard => "that card".into(),
        ObjRef::DiscardedCard => "that card from your graveyard".into(),
        ObjRef::Combatants { blockers: false } => "each attacking creature".into(),
        ObjRef::Combatants { blockers: true } => {
            "each attacking creature and each blocking creature".into()
        }
        ObjRef::EventGraveyardCard => "that card from a graveyard".into(),
        ObjRef::Noted if mode.returned_condition().is_some() => "it".into(),
        ObjRef::Noted => "those cards".into(),
        ObjRef::Grantor => "the permanent that granted this ability".into(),
        ObjRef::TargetedPermanents => "those permanents".into(),
        ObjRef::TargetedGraveyardCards => format!(
            "{} and {}",
            obj(mode, ObjRef::Target(0)),
            obj(mode, ObjRef::Target(1))
        ),
        ObjRef::LinkedCreatures => "all creature cards exiled with this permanent".into(),
        // `rules_text` says "equipped" for an Equipment.
        ObjRef::Host => "enchanted creature".into(),
    }
}

/// ", except it isn't legendary and it has haste" (CR 707.9); empty for none.
fn copy_except(except: &[CopyExcept]) -> String {
    copy_exceptions(except, None)
}

fn copy_exceptions(except: &[CopyExcept], counters: Option<&crate::CopyCounters>) -> String {
    if counters.is_none()
        && let [
            CopyExcept::SetName(name),
            CopyExcept::Legendary,
            CopyExcept::CreatureOnly(first),
            rest @ ..,
        ] = except
    {
        let other = match rest {
            [] => Some(&[][..]),
            [
                CopyExcept::AddTypes {
                    card_types,
                    subtypes,
                },
            ] if card_types.is_empty() => Some(subtypes.as_slice()),
            _ => None,
        };
        if let Some(others) = other {
            let kinds = core::iter::once(first.name())
                .chain(others.iter().map(String::as_str))
                .collect::<Vec<_>>()
                .join(" ");
            return format!(", except its name is {name} and it's a legendary {kinds} creature");
        }
    }
    use crate::CopyCounters;
    if counters.is_none()
        && let [
            CopyExcept::AddKeywords(added),
            CopyExcept::CreatureOnly(kind),
            CopyExcept::SetPT { power, toughness },
            CopyExcept::SetColors(colors),
        ] = except
        && !colors.is_empty()
        && !added.is_empty()
    {
        let colors = join(
            colors.iter().map(|c| color(*c).to_string()).collect(),
            "and",
        );
        let description = with_article(&format!(
            "{power}/{toughness} {colors} {} creature",
            kind.name()
        ));
        let keywords = join(keyword_list(added), "and");
        return format!(", except it's {description} with {keywords}");
    }
    if counters.is_none()
        && let [
            CopyExcept::SetPT { power, toughness },
            CopyExcept::SetColors(colors),
            CopyExcept::SetCreatureTypes(types),
        ] = except
        && !colors.is_empty()
        && !types.is_empty()
    {
        let colors = join(
            colors.iter().map(|c| color(*c).to_string()).collect(),
            "and",
        );
        let phrase = format!("{power}/{toughness} {colors} {}", types.join(" "));
        return format!(", except it's {}", with_article(&phrase));
    }
    let mut parts: Vec<String> = except
        .iter()
        .map(|e| match e {
            CopyExcept::SetName(name) => format!("its name is {name}"),
            CopyExcept::Legendary => "it's legendary".to_string(),
            CopyExcept::Snow => "it's snow".to_string(),
            CopyExcept::RemoveSoulbond => "it loses soulbond".into(),
            CopyExcept::StartingLoyalty(n) => format!("its starting loyalty is {n}"),
            CopyExcept::NotLegendary => "it isn't legendary".to_string(),
            CopyExcept::AddKeywords(ks) => format!("it has {}", join(keyword_list(ks), "and")),
            CopyExcept::AddTypes {
                card_types,
                subtypes,
            } => {
                let mut words: Vec<String> = subtypes.clone();
                words.extend(card_types.iter().map(|t| card_type(*t).to_string()));
                format!(
                    "it's {} in addition to its other types",
                    with_article(&words.join(" "))
                )
            }
            CopyExcept::FoodOnly => "it's a Food artifact and loses all other card types".into(),
            CopyExcept::ArtifactOnly => "it's an artifact".into(),
            CopyExcept::CreatureOnly(kind) => format!(
                "it's {}",
                with_article(&format!("{} creature", kind.name()))
            ),
            CopyExcept::VehicleOnly => {
                "it's a Vehicle artifact and loses all other card types".into()
            }
            CopyExcept::EntryCreature(v) => format!(
                "it's {} in addition to its other types",
                with_article(&format!(
                    "{}/{} {} creature",
                    v.power,
                    v.toughness,
                    v.subtype.name()
                ))
            ),
            CopyExcept::SetPT { power, toughness } => format!("it's {power}/{toughness}"),
            CopyExcept::AddColors(cs) => format!(
                "it's {} in addition to its other colors",
                join(cs.iter().map(|c| color(*c).to_string()).collect(), "and")
            ),
            CopyExcept::NoManaCost => "it has no mana cost".into(),
            CopyExcept::SetColors(cs) if cs.is_empty() => "it's colorless".to_string(),
            CopyExcept::SetColors(cs) => format!(
                "it's {}",
                join(cs.iter().map(|c| color(*c).to_string()).collect(), "and")
            ),
            CopyExcept::SetCreatureTypes(ts) => format!("it's {}", with_article(&ts.join(" "))),
            CopyExcept::VanishingIfNew { n, .. } => {
                format!("it has vanishing {n} if that creature doesn't have vanishing")
            }
            CopyExcept::HasAbilities(indices) => format!(
                "it has {}",
                join(
                    indices
                        .iter()
                        .map(|i| format!("{GRANTED}{i}{GRANTED}"))
                        .collect(),
                    "and"
                )
            ),
        })
        .collect();
    match counters {
        None => {}
        Some(CopyCounters::X(kind)) => parts.push(format!(
            "it enters with X additional {} counters on it",
            counter(*kind)
        )),
        Some(CopyCounters::IfYouControl(kind)) => parts.push(format!(
            "it enters with {} counter on it if you control that creature",
            with_article(&counter(*kind))
        )),
        Some(CopyCounters::IfCreatureWithChangeling(n)) => {
            if except == [CopyExcept::Legendary, CopyExcept::Snow] {
                parts = alloc::vec!["it's legendary and snow".to_string()];
            }
            parts.push(format!(
                "if it's a creature, it enters with {} additional +1/+1 {} and has changeling",
                num(*n),
                if *n == 1 { "counter" } else { "counters" }
            ));
        }
        Some(CopyCounters::PlusOne(n)) => parts.push(format!(
            "it enters with {} additional +1/+1 {}",
            num(*n),
            if *n == 1 { "counter" } else { "counters" }
        )),
        Some(CopyCounters::ForTypes(pairs)) => {
            for &(ty, kind) in pairs {
                parts.push(format!(
                    "it enters with an additional {} counter on it if it's {}",
                    counter(kind),
                    with_article(card_type(ty))
                ));
            }
        }
    }
    if parts.is_empty() {
        String::new()
    } else {
        format!(", except {}", join(parts, "and"))
    }
}

fn player(mode: &Mode, r: PlayerRef) -> String {
    match r {
        PlayerRef::You => "you".into(),
        PlayerRef::Target(i) => target(mode, TargetRef::Target(i)),
        PlayerRef::EachOpponent => "each opponent".into(),
        PlayerRef::OtherOpponents => "each other opponent".into(),
        PlayerRef::OpponentsOfDepartedController => "each of its controller's opponents".into(),
        PlayerRef::ExceptDepartedOwner => "each other player".into(),
        PlayerRef::ExceptCaster => "each player other than that spell's caster".into(),
        PlayerRef::OpponentsWithoutDiscard => "each opponent who couldn't discard".into(),
        PlayerRef::EmptyHandOpponents => "each opponent with no cards in hand".into(),
        PlayerRef::SourceOwner => "this permanent's owner".into(),
        PlayerRef::SourceController => "this permanent's controller".into(),
        PlayerRef::AuraPlayer => "enchanted player".into(),
        PlayerRef::Each => "each player".into(),
        PlayerRef::TriggeringController => "its controller".into(),
        PlayerRef::DefendingPlayer => "defending player".into(),
        PlayerRef::Active => "the active player".into(),
        PlayerRef::TriggeringPlayer => "that player".into(),
        PlayerRef::ChosenAtEntry => "the chosen player".into(),
        PlayerRef::OtherChosenPlayer => "the other chosen player".into(),
        PlayerRef::GiftRecipient => "the chosen opponent".into(),
        PlayerRef::AttackingEnchantedPlayer => "each opponent attacking that player".into(),
        PlayerRef::ArtifactOrEnchantmentControllers => {
            "each player who controls an artifact or enchantment".into()
        }
        PlayerRef::FewestCreatureControllers => {
            "each player who controls the fewest creatures".into()
        }
        PlayerRef::ControllersWithMinimumPower(n) => {
            format!("each player who controls a creature with power {n} or greater")
        }
        PlayerRef::AttackedBySourceThisTurn => {
            "each player this permanent attacked this turn".into()
        }
        PlayerRef::TargetedPlayers => "each of those players".into(),
        PlayerRef::YouAndAttackedPlayers => "you and those players each".into(),
        PlayerRef::YouAndTriggeringPlayer => "you and that player each".into(),
        PlayerRef::ControllerOf(_) => "its controller".into(),
        PlayerRef::TargetOrController(_) => "that player or that permanent's controller".into(),
        PlayerRef::OwnerOf(_) | PlayerRef::EnteringOwner | PlayerRef::DepartedOwner => {
            "its owner".into()
        }
        PlayerRef::NotedControllers => "their controllers".into(),
        PlayerRef::NotNotedControllers => "each player who controlled none of those cards".into(),
    }
}

/// "draw" (an instruction to its controller has no subject) vs "target player draws".
fn verb(who: &str, base: &str, third: &str) -> String {
    if who == "you" {
        base.to_string()
    } else {
        format!("{who} {third}")
    }
}

/// "you gain" (Oracle keeps "you" for life) vs "target player gains".
fn verb_you(who: &str, base: &str, third: &str) -> String {
    if who == "you" {
        format!("you {base}")
    } else {
        format!("{who} {third}")
    }
}

/// `rest` said of `who`: "search your library" for the controller, "target player
/// searches their library" for another.
fn lead(who: &str, rest: &str) -> String {
    if who == "you" {
        rest.to_string()
    } else {
        format!("{who} {rest}")
    }
}

/// The selector worded with "creature" as the noun: "Artifact.Creature" (an artifact that is
/// also a creature) is said "artifact creature", whichever type the filter named first.
fn creature_last(s: &Selector) -> (alloc::borrow::Cow<'_, Selector>, Vec<String>) {
    let words = |ts: &[CardType]| ts.iter().map(|t| card_type(*t).to_string()).collect();
    let mut display = alloc::borrow::Cow::Borrowed(s);
    // CR 700.12. Use the collective term in the display only.
    if s.subtypes == crate::OUTLAW_TYPES {
        display.to_mut().subtypes = alloc::vec!["outlaw".into()];
    }
    if s.not_subtypes == crate::OUTLAW_TYPES {
        display.to_mut().not_subtypes = alloc::vec!["outlaw".into()];
    }
    if s.all_types.contains(&CardType::Creature) && !s.types.contains(&CardType::Creature) {
        let c = display.to_mut();
        let mut adjectives: Vec<String> = Vec::new();
        // "Artifact or land creatures": any of `types`, and a creature.
        if !s.types.is_empty() {
            adjectives.push(join(
                s.types.iter().map(|t| card_type(*t).to_string()).collect(),
                "or",
            ));
        }
        c.types = alloc::vec![CardType::Creature];
        c.all_types.retain(|x| *x != CardType::Creature);
        adjectives.extend(words(&c.all_types));
        c.all_types.clear();
        return (display, adjectives);
    }
    (display, words(&s.all_types))
}

/// D-2518. The compiler checks this exact group against the printed instruction.
pub fn transform_any_text(what: &Selector) -> String {
    format!("transform any number of {}", selector(what, true))
}

fn selector(s: &Selector, plural: bool) -> String {
    if let [first, group] = s.one_of.as_slice()
        && first.only_source
    {
        return format!("this permanent and {}", selector(group, true));
    }
    if !s.one_of.is_empty() {
        // The shared controller stays on the outer selector so a
        // caller can supply it as the subject ("if you control ...").
        return join(
            s.one_of
                .iter()
                .map(|branch| {
                    if s.controller == Who::Any {
                        selector(branch, plural)
                    } else {
                        selector(
                            &Selector {
                                controller: s.controller,
                                ..branch.clone()
                            },
                            plural,
                        )
                    }
                })
                .collect(),
            "or",
        );
    }
    let (s, adjectives) = creature_last(s);
    let s = &*s;
    let mut out = String::new();
    if s.other || s.combat_relation == Some(crate::CombatRelation::OtherAttackingOpponent) {
        out.push_str(if plural { "other " } else { "another " });
    }
    if s.token == Some(false) {
        out.push_str("nontoken ");
    }
    match s.attachment {
        Some(crate::AttachmentFilter::Equipped(b)) => {
            out.push_str(if b { "equipped " } else { "unequipped " })
        }
        Some(crate::AttachmentFilter::Enchanted(b)) => {
            out.push_str(if b { "enchanted " } else { "unenchanted " })
        }
        Some(crate::AttachmentFilter::Modified) => out.push_str("modified "),
        _ => {}
    }
    if let Some(down) = s.face_down {
        out.push_str(if down { "face-down " } else { "face-up " });
    }
    if let Some(renowned) = s.renowned {
        out.push_str(if renowned {
            "renowned "
        } else {
            "nonrenowned "
        });
    }
    if s.tapped == Some(true) {
        out.push_str("tapped ");
    } else if s.tapped == Some(false) {
        out.push_str("untapped ");
    }
    match (s.attacking, s.blocking) {
        (Some(true), Some(true)) => out.push_str("attacking or blocking "),
        (Some(true), _) => out.push_str("attacking "),
        (_, Some(true)) => out.push_str("blocking "),
        (Some(false), Some(false)) => out.push_str("nonattacking, nonblocking "),
        (Some(false), _) => out.push_str("nonattacking "),
        (_, Some(false)) => out.push_str("nonblocking "),
        (None, None) => {}
    }
    // At least one of them: "white or blue permanent".
    if !s.colors.is_empty() {
        let colors = s.colors.iter().map(|c| color(*c).to_string()).collect();
        out.push_str(&join(colors, "or"));
        out.push(' ');
    }
    if let Some(n) = s.color_count {
        out.push_str(color_count(n));
        out.push(' ');
    }
    if s.not_colors.len() == 5 {
        out.push_str("colorless ");
    } else {
        for c in &s.not_colors {
            out.push_str(&format!("non{c:?} ").to_lowercase());
        }
    }
    for st in &s.not_supertypes {
        out.push_str(&format!("non{st:?} ").to_lowercase());
    }
    for st in &s.not_subtypes {
        out.push_str(&format!("non-{st} "));
    }
    for st in &s.supertypes {
        out.push_str(&format!("{st:?} ").to_lowercase());
    }
    if let Some(h) = s.historic {
        out.push_str(if h { "historic " } else { "nonhistoric " });
    }
    for t in &s.not_types {
        out.push_str(&format!("non{} ", card_type(*t)));
    }
    let commander_noun = s.commander == Some(true)
        && s.types.is_empty()
        && s.subtypes.is_empty()
        && s.token != Some(true);
    match s.commander {
        Some(true) if !commander_noun => out.push_str("commander "),
        Some(false) => out.push_str("noncommander "),
        _ => {}
    }
    // "Artifact creatures": the card types that must all be there come before the noun.
    for a in &adjectives {
        out.push_str(&format!("{a} "));
    }
    // "Dinosaurs", "Dragon creatures", "creatures", "permanents"; "Elf tokens",
    // "creature tokens" (the type is an adjective of "token").
    let token = s.token == Some(true);
    let noun = match (s.types.is_empty(), s.subtypes.is_empty()) {
        (true, true) if commander_noun => {
            if plural {
                "commanders".into()
            } else {
                "commander".into()
            }
        }
        (true, true) if token => String::new(),
        (true, true) if plural => "permanents".to_string(),
        (true, true) => "permanent".to_string(),
        (true, false) if s.require_all_subtypes => {
            let name = s.subtypes.join(" ");
            if plural && !token {
                pluralize(&name)
            } else {
                name
            }
        }
        (true, false) if plural && !token => {
            join(s.subtypes.iter().map(|t| pluralize(t)).collect(), "or")
        }
        (true, false) => s.subtypes.join(" or "),
        (false, true) if plural && !token => types_plural(&s.types, "or"),
        (false, true) => types(&s.types, "or"),
        (false, false) if plural && !token => {
            format!(
                "{} {}",
                s.subtypes.join(" or "),
                types_plural(&s.types, "or")
            )
        }
        (false, false) => format!("{} {}", s.subtypes.join(" or "), types(&s.types, "or")),
    };
    out.push_str(&noun);
    if token {
        if !noun.is_empty() {
            out.push(' ');
        }
        out.push_str(if plural { "tokens" } else { "token" });
    }
    let mana_ability = s.mana_test == Some(crate::ManaTest::HasManaAbility);
    if !mana_ability {
        out.push_str(mana_test(s, plural));
    }
    match s.has_adventure {
        Some(true) => out.push_str(if plural {
            " that have an Adventure"
        } else {
            " that has an Adventure"
        }),
        Some(false) => out.push_str(" without an Adventure"),
        None => {}
    }
    for k in &s.keywords {
        out.push_str(&format!(" with {}", lower_first(&keyword(*k))));
    }
    if s.with_partner {
        out.push_str(" with partner");
    }
    if let Some(with) = s.with_protection {
        out.push_str(if with {
            " with protection"
        } else {
            " without protection"
        });
    }
    if let Some(with) = s.with_toxic {
        out.push_str(if with {
            " with toxic"
        } else {
            " without toxic"
        });
    }
    if !s.not_keywords.is_empty() {
        let names = s
            .not_keywords
            .iter()
            .map(|k| lower_first(&keyword(*k)))
            .collect();
        out.push_str(&format!(" without {}", join(names, "or")));
    }
    if s.controller == Who::Any {
        out.push_str(&power_toughness(s));
    }
    out.push_str(&mana_value(s));
    if !s.names.is_empty() {
        out.push_str(&format!(" named {}", s.names.join(" or ")));
    }
    if let Some(name) = &s.not_name {
        out.push_str(&format!(" not named {name}"));
    }
    out.push_str(noted(s.noted));
    match s.owner {
        Who::Any => {}
        Who::You => out.push_str(" you own"),
        Who::Opponent => out.push_str(if plural {
            " your opponents own"
        } else {
            " an opponent owns"
        }),
    }
    if s.owner != Who::Any && s.controller != Who::Any {
        out.push_str(" and");
    }
    match s.controller {
        Who::Any => {}
        Who::You => out.push_str(" you control"),
        Who::Opponent => out.push_str(if plural {
            " your opponents control"
        } else {
            " an opponent controls"
        }),
    }
    out.push_str(ability_presence(s));
    if mana_ability {
        out.push_str(mana_test(s, plural));
    }
    if s.controller != Who::Any {
        out.push_str(&power_toughness(s));
    }
    if s.greatest_power {
        out.push_str(if s.controller == Who::You {
            " with the greatest power among creatures you control"
        } else {
            " with the greatest power among creatures on the battlefield"
        });
    }
    if s.equal_pt {
        out.push_str(if plural {
            " with power equal to their toughness"
        } else {
            " with power equal to its toughness"
        });
    }
    if s.toughness_above_power {
        out.push_str(if plural {
            " with toughness greater than their power"
        } else {
            " with toughness greater than its power"
        });
    }
    match (s.base_power, s.base_toughness) {
        (Some(p), Some(t)) => out.push_str(&format!(" with base power and toughness {p}/{t}")),
        (Some(p), None) => out.push_str(&format!(" with base power {p}")),
        (None, Some(t)) => out.push_str(&format!(" with base toughness {t}")),
        _ => {}
    }
    if s.above_base_power {
        out.push_str(if plural {
            " each with power greater than its base power"
        } else {
            " with power greater than its base power"
        });
    }
    if let Some(relation) = s.combat_relation {
        use crate::CombatRelation::*;
        out.push_str(match relation {
            ControlledByDefender => " defending player controls",
            ControlledByTriggeringPlayer => " that player controls",
            BlockingTriggeredAttacker => " blocking that creature",
            BlockingSource => " blocking this creature",
            BlockedBySource => " blocked by this creature",
            BlockedBySourceLki => " this creature is blocking",
            UnblockedAttacker => " that is attacking and unblocked",
            SaddledSource => " that saddled this permanent this turn",
            CrewedSource => " that crewed this permanent this turn",
            AttackingYou => " attacking you",
            AttackingEnchantedPlayer => " attacking enchanted player",
            AttackingOpponent | OtherAttackingOpponent => " attacking one of your opponents",
            AttackingYouOrWalker => " attacking you or a planeswalker you control",
            AttackingOpponentOrWalker => " attacking your opponents or planeswalkers they control",
            RequiredToAttack => " that had to attack this combat",
        });
    }
    if let Some(relation) = s.attachment {
        use crate::AttachmentFilter;
        match relation {
            AttachmentFilter::EnchantedBy { other, controller } => {
                out.push_str(if other {
                    " with another Aura"
                } else {
                    " with an Aura"
                });
                out.push_str(match controller {
                    Who::You => " you control",
                    Who::Opponent => " an opponent controls",
                    Who::Any => "",
                });
                out.push_str(if plural {
                    " attached to them"
                } else {
                    " attached to it"
                });
            }
            AttachmentFilter::ControlledByEnchantedPlayer => {
                out.push_str(" enchanted player controls")
            }
            AttachmentFilter::OnSource => out.push_str(" attached to this permanent"),
            AttachmentFilter::Host => out.push_str(" this permanent is attached to"),
            AttachmentFilter::Equipped(_)
            | AttachmentFilter::Enchanted(_)
            | AttachmentFilter::Modified => {}
            AttachmentFilter::OnPermanent(controller) => out.push_str(match controller {
                Who::You => " attached to permanents you control",
                Who::Opponent => " attached to permanents your opponents control",
                Who::Any => " attached to permanents",
            }),
            AttachmentFilter::OnType(kind, controller) => {
                let host = Selector {
                    types: alloc::vec![kind],
                    controller,
                    ..Selector::default()
                };
                out.push_str(&format!(" attached to a {}", selector(&host, false)));
            }
        }
    }
    if let Some(test) = s.declared {
        use crate::DeclarationTest::*;
        out.push_str(match test {
            Attacked(true) => " that attacked this turn",
            Attacked(false) => " that didn't attack this turn",
            Blocked(true) => " that blocked this turn",
            Blocked(false) => " that didn't block this turn",
        });
    }
    if let Some(damage) = s.damage {
        use crate::DamageTest::*;
        let by_type;
        out.push_str(match damage {
            NotReceivedThisTurn if plural => " that weren't dealt damage this turn",
            NotReceivedThisTurn => " that wasn't dealt damage this turn",
            ReceivedThisTurn if plural => " that were dealt damage this turn",
            ReceivedThisTurn => " that was dealt damage this turn",
            DealtThisTurn => " that dealt damage this turn",
            DealtToYouThisTurn => " that dealt damage to you this turn",
            DealtCombatToYouThisTurn => " that dealt combat damage to you this turn",
            ReceivedFromThis => " dealt damage by this permanent this turn",
            ReceivedFromYours(kind) => {
                by_type = format!(
                    " dealt damage this turn by {} you controlled",
                    with_article(kind.name())
                );
                &by_type
            }
            DealtToOpponentThisTurn => " that dealt damage to an opponent this turn",
            EverDealt if plural => " that have dealt damage",
            EverDealt => " that has dealt damage",
            NeverDealt if plural => " that haven't dealt damage",
            NeverDealt => " that hasn't dealt damage",
        });
    }
    // "Creatures you control that entered this turn".
    out.push_str(&entered_words(s, plural));
    out.push_str(&counter_words(s, plural));
    // "Creatures you control of the chosen type".
    out.push_str(of_chosen(s, plural));
    out
}

pub fn counter(k: CounterKind) -> String {
    match k {
        CounterKind::PlusOne => "+1/+1".into(),
        CounterKind::MinusOne => "-1/-1".into(),
        CounterKind::Named(n) => n.as_str().into(),
        CounterKind::Stat {
            subtract,
            power,
            toughness,
        } => {
            let sign = if subtract { '-' } else { '+' };
            format!("{sign}{power}/{sign}{toughness}")
        }
    }
}

/// "a +1/+1 counter", "two -1/-1 counters", "X +1/+1 counters".
/// "{E}{E}" (CR 107.14: each symbol is one energy counter), else as [`counters_phrase`].
fn player_counters_phrase(count: &Amount, kind: CounterKind) -> String {
    match count {
        Amount::Fixed(n) if kind == CounterKind::ENERGY && (1..=10).contains(n) => {
            "{E}".repeat(*n as usize)
        }
        _ if kind == CounterKind::ENERGY => format!("{{E}} equal to {}", amount(count)),
        _ => counters_phrase(count, kind),
    }
}

fn counters_phrase(count: &Amount, kind: CounterKind) -> String {
    quantity(
        count,
        &format!("{} counter", counter(kind)),
        &format!("{} counters", counter(kind)),
    )
}

fn signed(n: i32) -> String {
    if n >= 0 {
        format!("+{n}")
    } else {
        n.to_string()
    }
}

/// "gets +1/+1 and has flying": what continuous effects do, for a client's log.
pub fn continuous_text(effects: &[ContinuousEffect], plural: bool) -> String {
    continuous(effects, plural)
}

/// "gets +1/+1 and has flying" for a subject (`plural` picks get/gets, have/has).
fn continuous(effects: &[ContinuousEffect], plural: bool) -> String {
    // CR 205.1b. A simple animation keeps the former types.
    if let [
        ContinuousEffect::AddTypes {
            card_types,
            subtypes,
            land_types,
        },
        ContinuousEffect::AddKeywords(keys),
        ContinuousEffect::SetPT(power, toughness),
    ] = effects
        && card_types == &[CardType::Creature]
        && land_types.is_empty()
        && let [kind] = subtypes.as_slice()
        && crate::is_creature_type(kind)
    {
        let abilities = join(keyword_list(keys), "and");
        return if plural {
            format!(
                "become {power}/{toughness} {kind} creatures with {abilities} in addition to their other types"
            )
        } else {
            let creature = with_article(&format!("{power}/{toughness} {kind} creature"));
            format!("becomes {creature} with {abilities} in addition to its other types")
        };
    }
    continuous_parts(effects, plural, false, None)
}

fn continuous_parts(
    effects: &[ContinuousEffect],
    plural: bool,
    entering: bool,
    recipient: Option<(&Mode, ObjRef)>,
) -> String {
    let (get, have, lose, is, become_) = if plural {
        ("get", "have", "lose", "are", "become")
    } else {
        ("gets", "has", "loses", "is", "becomes")
    };
    // CR 611.2e. "Becomes" and "gains" would mean after entry.
    let become_ = if entering { is } else { become_ };
    let kws = |ks: &[Keyword]| join(keyword_list(ks), "and");
    // CR 205.1b. A named change can keep the original types.
    // Describe the new name and type line together.
    let mut legendary = None;
    let mut effects = effects;
    let (name, types) = match effects {
        [ContinuousEffect::SetName(name), rest @ ..] => (Some(name), rest),
        _ => (None, effects),
    };
    if !plural
        && !entering
        && let [
            ContinuousEffect::MakeLegendary,
            ContinuousEffect::AddTypes {
                card_types,
                subtypes,
                land_types,
            },
            rest @ ..,
        ] = types
        && card_types.len() <= 1
        && !(card_types.is_empty() && subtypes.is_empty())
        && land_types.is_empty()
    {
        let mut kinds = subtypes.clone();
        kinds.extend(card_types.iter().map(|ty| card_type(*ty).to_string()));
        let named = name
            .map(|name| format!(" named {name}"))
            .unwrap_or_default();
        legendary = Some(format!(
            "becomes a legendary {}{named} in addition to its other types",
            kinds.join(" ")
        ));
        effects = rest;
    }
    let parts: Vec<String> = effects
        .iter()
        .enumerate()
        .map(|(i, e)| match e {
            ContinuousEffect::GainControl => "is under your control".to_string(),
            ContinuousEffect::OwnerControl => "is under its owner's control".to_string(),
            ContinuousEffect::SetName(name) => format!("{is} named {name}"),
            // "Becomes an artifact creature in addition to its other types".
            ContinuousEffect::AddTypes {
                card_types,
                subtypes,
                land_types,
            } if land_types.is_empty() && !card_types.is_empty()
                && (subtypes.is_empty() || subtypes.len() == 1
                    && card_types.contains(&CardType::Creature)
                    && (card_types.contains(&CardType::Artifact)
                        || card_types == &[CardType::Creature])) => {
                let mut ts = card_types.clone();
                // "artifact creature", "enchantment creature": the creature type last.
                ts.sort_by_key(|t| *t == CardType::Creature);
                let mut words = subtypes.clone();
                words.extend(ts.iter().map(|t| card_type(*t).to_string()));
                if plural {
                    let last = words.pop().unwrap_or_default();
                    words.push(format!("{last}s"));
                    format!(
                        "{become_} {} in addition to their other types",
                        words.join(" ")
                    )
                } else {
                    format!(
                        "{become_} {} in addition to its other types",
                        with_article(&words.join(" "))
                    )
                }
            }
            ContinuousEffect::AddTypes { card_types, subtypes, land_types }
                if card_types.is_empty() && subtypes.is_empty()
                    && land_types.len() == crate::BasicLandType::ALL.len()
                    && crate::BasicLandType::ALL.iter().all(|ty| land_types.contains(ty)) => {
                let whose = if plural { "their" } else { "its" };
                format!("{have} every basic land type in addition to {whose} other types")
            }
            ContinuousEffect::AddTypes { card_types, subtypes, land_types }
                if card_types.is_empty()
                    && land_types.len() + subtypes.len() == crate::LAND_TYPES.len()
                    && crate::LAND_TYPES.iter().all(|t| match crate::BasicLandType::named(t) {
                        Some(basic) => land_types.contains(&basic),
                        None => subtypes.iter().any(|s| s == t),
                    }) => {
                let whose = if plural { "their" } else { "its" };
                format!("{have} every land type in addition to {whose} other types")
            }
            ContinuousEffect::AddTypes {
                card_types,
                subtypes,
                land_types,
            } => {
                let mut names: Vec<String> = card_types
                    .iter()
                    .map(|t| format!("{}{}", card_type(*t), if plural { "s" } else { "" }))
                    .collect();
                names.extend(land_types.iter().map(|t| {
                    let name = format!("{t:?}");
                    if plural { pluralize(&name) } else { name }
                }));
                names.extend(subtypes.iter().map(|name| {
                    if plural { pluralize(name) } else { name.clone() }
                }));
                let adds_subtype = !subtypes.is_empty() && effects.iter().all(|e|matches!(e,
                    ContinuousEffect::AddTypes{..} | ContinuousEffect::AddKeywords(_)
                ));
                if (entering || adds_subtype) && !plural && names.len() == 1 {
                    format!("{is} also {}", with_article(&names[0]))
                } else {
                    format!("{is} also {}", join(names, "and"))
                }
            }
            ContinuousEffect::SetChosenColor => format!("{is} the chosen color"),
            ContinuousEffect::AddChosenColor => {
                let who = if plural { "their" } else { "its" };
                format!("{is} the chosen color in addition to {who} other colors")
            }
            ContinuousEffect::AddColors(cs) => {
                let who = if plural { "their" } else { "its" };
                let names = join(cs.iter().map(|c| color(*c).to_string()).collect(), "and");
                format!("{is} {names} in addition to {who} other colors")
            }
            ContinuousEffect::SetColors(cs) if cs.is_empty() => format!("{is} colorless"),
            ContinuousEffect::SetColors(cs) => {
                format!(
                    "{is} {}",
                    join(cs.iter().map(|c| color(*c).to_string()).collect(), "and")
                )
            }
            ContinuousEffect::AddKeywords(ks) => format!("{have} {}", kws(ks)),
            ContinuousEffect::ChosenKeywordPair(_)=>format!("{have} each of the chosen abilities"),
            ContinuousEffect::ProtectionKeepingAttachments => format!("{have} protection from the chosen color. This effect doesn't remove Auras and Equipment you control that are already attached to it"),
            ContinuousEffect::ProtectionKeepingAuras => format!("{have} protection from each color. This effect doesn't remove Auras"),
            ContinuousEffect::ProtectionFromControlledColors => format!("{have} protection from the colors of permanents you control. This effect doesn't remove this Aura"),
            ContinuousEffect::AuraProtection(q) => format!("{have} {}. This effect doesn't remove this Aura",kws(&[Keyword::Protection(*q)])),
            ContinuousEffect::HexproofFromOwnColors => format!(
                "{have} hexproof from each of {} colors", if plural { "their own" } else { "its" }
            ),
            ContinuousEffect::ProtectionOutsideIdentity => format!(
                "{have} protection from each color that's not in your commander's color identity"
            ),
            ContinuousEffect::LoseKeywords(ks) => format!("{lose} {}", kws(ks)),
            ContinuousEffect::LoseGraveyardEnchant => format!("{lose} “enchant creature card in a graveyard”"),
            ContinuousEffect::LoseLandwalk => format!("{lose} all landwalk abilities"),
            ContinuousEffect::LoseProtection => format!("{lose} protection"),
            ContinuousEffect::LoseWard => format!("{lose} ward"),
            ContinuousEffect::CantHaveKeywords(ks) => format!(
                "{lose} {} and can't have or gain {}",
                kws(ks), join(keyword_list(ks), "or")
            ),
            ContinuousEffect::LoseAllAbilities if entering => format!("{have} no abilities"),
            ContinuousEffect::LoseAllAbilities if effects[i+1..].iter().any(|part| matches!(part, ContinuousEffect::GrantAbilities(_) | ContinuousEffect::AddKeywords(_))) => format!("{lose} all other abilities"),
            ContinuousEffect::LoseAllAbilities => format!("{lose} all abilities"),
            ContinuousEffect::SetPT(p, t) => format!("{have} base power and toughness {p}/{t}"),
            ContinuousEffect::SetBaseEqual(value) => {
                use crate::StaticBase::*;
                let what = match value {
                    ManaValue => "its mana value".into(),
                    Counters(kind) => format!("the number of {} counters on it",counter(*kind)),
                    LifeTotal => "your life total".into(),
                    CreaturesYouControl => "the number of creatures you control".into(),
                };
                format!("{have} base power and toughness each equal to {what}")
            }
            // A zero takes the sign of the other half: "-1/-0", as cards print it.
            ContinuousEffect::ModifyPT(p, t) => {
                let half = |n: i32, other: i32| {
                    if n == 0 && other < 0 {
                        "-0".to_string()
                    } else {
                        signed(n)
                    }
                };
                format!("{get} {}/{}", half(*p, *t), half(*t, *p))
            }
            ContinuousEffect::ModifyEach { power, toughness, per } => {
                use crate::AffectedCount::*;
                let unit = match per {
                    SharingCreatureType { you_control } => {
                        let yours = if *you_control { " you control" } else { "" };
                        format!("other creature{yours} that shares a creature type with it")
                    }
                    SameNameYouControl => "other creature you control with the same name as it".into(),
                    LegendaryYouControl => "other legendary creature you control".into(),
                    Counters(kind) => format!("{} counter on it", counter(*kind)),
                    AllCounters => "counter on it".into(),
                    Equipment => "Equipment attached to it".into(),
                    Aura => "Aura attached to it".into(),
                    AuraOrEquipment => "Aura and Equipment attached to it".into(),
                    Colors => "of its colors".into(),
                    ManaSymbols(c) => format!("{} mana symbol in its mana cost", color(*c)),
                    AttacksThisTurn => "time it attacked this turn".into(),
                    DefenderControls(kind) => format!("{} defending player controls", card_type(*kind)),
                };
                let bonus = continuous(&[ContinuousEffect::ModifyPT(*power,*toughness)],plural);
                format!("{bonus} for each {unit}")
            }
            ContinuousEffect::ModifyByControllerCounters {kind,negative} => {
                let step = if *negative { "-1/-1" } else { "+1/+1" };
                format!("{get} {step} for each {} counter its controller has", counter(*kind))
            }
            ContinuousEffect::TriplePT { power, toughness } => {
                let own = if plural { "its own" } else { "its" };
                match (power, toughness) {
                    (true, false) => format!("{get} +X/+0, where X is twice {own} power"),
                    (false, true) => format!("{get} +0/+X, where X is twice {own} toughness"),
                    _ => format!("{get} +X/+Y, where X is twice {own} power and Y is twice {own} toughness"),
                }
            }
            // CR 701.10b: doubling is +X/+Y, X and Y being its own power and toughness.
            ContinuousEffect::DoublePT { power, toughness } => {
                let own = if plural { "its own" } else { "its" };
                match (power, toughness) {
                    (true, false) => format!("{get} +X/+0, where X is {own} power"),
                    (false, true) => format!("{get} +0/+X, where X is {own} toughness"),
                    _ => format!("{get} +X/+Y, where X is {own} power and Y is {own} toughness"),
                }
            }
            ContinuousEffect::ModifyPTBy { power, toughness } => {
                let sign = |s: &crate::Signed, other: &crate::Signed| {
                    let half = if s.amount == Amount::Fixed(0) {
                        other
                    } else {
                        s
                    };
                    if half.negative { "-" } else { "+" }
                };
                let (p_sign, t_sign) = (sign(power, toughness), sign(toughness, power));
                // "+2/+0 for each artifact you control": each half counts the same
                // permanents (possibly multiplied), or is zero.
                fn each(a: &Amount) -> Option<(Option<&Selector>, u32)> {
                    match a {
                        Amount::Count(sel) => Some((Some(sel), 1)),
                        Amount::Fixed(0) => Some((None, 0)),
                        Amount::Calc(base, Calc::Times(n)) => match base.as_ref() {
                            Amount::Count(sel) => Some((Some(sel), *n)),
                            _ => None,
                        },
                        _ => None,
                    }
                }
                if let (Some((p, pn)), Some((t, tn))) =
                    (each(&power.amount), each(&toughness.amount))
                    && let Some(sel) = p.or(t)
                    && p.is_none_or(|x| x == sel)
                    && t.is_none_or(|x| x == sel)
                {
                    let place = if sel.controller == Who::Any && sel.owner == Who::Any {
                        " on the battlefield"
                    } else {
                        ""
                    };
                    return format!(
                        "{get} {p_sign}{pn}/{t_sign}{tn} for each {}{place}",
                        each_of(sel)
                    );
                }
                // Give the count a name even for a one-sided bonus. Preserve an
                // announced X if the other half uses it.
                // D-564. A different recipient makes "its" ambiguous.
                // Reuse the normal later mention of the measured target.
                let amount=|a:&Amount|{
                    if let (Some((mode,receiver)),Amount::OfTarget{slot,what})=(recipient,a)
                        && receiver!=ObjRef::Target(*slot)
                    {
                        let noun=later_mention(mode,usize::from(*slot)).filter(|s|s!="it")
                            .unwrap_or_else(||"the target".to_string());
                        let stat=match what {
                            Measure::Power=>"power",
                            Measure::Toughness=>"toughness",
                            Measure::ManaValue=>"mana value", Measure::ColorCount=>"number of colors",
                        };
                        return format!("{noun}'s {stat}");
                    }
                    amount(a)
                };
                let (p, t) = (&power.amount, &toughness.amount);
                // Do not redefine the spell's announced X as twice itself.
                let twice_x = |a: &Amount| matches!(a,Amount::Calc(base, Calc::Times(2)) if **base == Amount::X);
                if (twice_x(p) && (p==t || *t==Amount::Fixed(0))) || (twice_x(t) && *p==Amount::Fixed(0)) {
                    let part=|a:&Amount| if twice_x(a) { "X" } else { "0" };
                    return format!("{get} twice {p_sign}{}/{t_sign}{}",part(p),part(t));
                }
                let variable = |a: &Amount| !matches!(a, Amount::Fixed(_) | Amount::X);
                match (variable(p), variable(t)) {
                    (false, false) => format!("{get} {p_sign}{}/{t_sign}{}", amount(p), amount(t)),
                    (true, true) if p == t => {
                        format!("{get} {p_sign}X/{t_sign}X, where X is {}", amount(p))
                    }
                    (true, true) => format!(
                        "{get} {p_sign}X/{t_sign}Y, where X is {} and Y is {}",
                        amount(p),
                        amount(t)
                    ),
                    (true, false) => {
                        let x = if *t == Amount::X { "Y" } else { "X" };
                        format!(
                            "{get} {p_sign}{x}/{t_sign}{}, where {x} is {}",
                            amount(t),
                            amount(p)
                        )
                    }
                    (false, true) => {
                        let x = if *p == Amount::X { "Y" } else { "X" };
                        format!(
                            "{get} {p_sign}{}/{t_sign}{x}, where {x} is {}",
                            amount(p),
                            amount(t)
                        )
                    }
                }
            }
            ContinuousEffect::SwitchPT => {
                let own=if plural {"their"}else{"its"};
                format!("{have} {own} power and toughness switched")
            },
            ContinuousEffect::AddAllCreatureTypes => format!("{is} every creature type"),
            ContinuousEffect::SetChosenLandType => format!("{is} the chosen type"),
            ContinuousEffect::AddLinkedCreatureTypes => format!("{have} the last exiled creature card's creature types in addition to its other types"),
            ContinuousEffect::SetLinkedBase => format!("{have} the last exiled creature card's power and toughness"),
            ContinuousEffect::AddChosenType if effects.contains(&ContinuousEffect::LoseCreatureTypes) => format!("{is} the chosen type"),
            ContinuousEffect::SetAttachedName => "has the last chosen name".into(),
        ContinuousEffect::SetAttachedCreatureType => format!("{is} the last chosen creature type"),
        ContinuousEffect::AddChosenType => {
                let its = if plural { "their" } else { "its" };
                format!("{is} the chosen type in addition to {its} other types")
            }
            ContinuousEffect::SetTypes {
                card_types,
                subtypes,
            } => {
                let mut types = card_types.clone();
                types.sort_by_key(|t| *t == CardType::Creature);
                let mut words = subtypes.clone();
                words.extend(types.into_iter().map(|t| card_type(t).to_string()));
                let phrase = words.join(" ");
                if plural {
                    format!("{become_} {phrase}s and lose all other card types")
                } else {
                    format!(
                        "{become_} {} and loses all other card types",
                        with_article(&phrase)
                    )
                }
            }
            ContinuousEffect::SetLandTypes(ts) => {
                if ts.is_empty() {
                    let lose = if plural { "lose" } else { "loses" };
                    format!("{lose} all land types")
                } else {
                    let words = ts
                        .iter()
                        .map(|t| {
                            if plural {
                                if *t == crate::BasicLandType::Plains {
                                    format!("{t:?}")
                                } else {
                                    format!("{t:?}s")
                                }
                            } else {
                                with_article(&format!("{t:?}"))
                            }
                        })
                        .collect();
                    format!("{become_} {}", join(words, "and"))
                }
            }
            ContinuousEffect::MakeLegendary=>format!("{is} legendary"),
            ContinuousEffect::LoseLegendary=>format!("{is} no longer legendary"),
            ContinuousEffect::LoseSnow => format!("{is} no longer snow"),
            ContinuousEffect::RemoveSubtypes(ts) => {
                format!("{is} no longer {}", join(ts.clone(), "or"))
            }
            ContinuousEffect::RemoveTypes(ts) => {
                let not = if plural { "aren't" } else { "isn't" };
                let names: Vec<String> = ts
                    .iter()
                    .map(|t| {
                        let name = card_type(*t);
                        if plural {
                            format!("{name}s")
                        } else {
                            with_article(name)
                        }
                    })
                    .collect();
                format!("{not} {}", join(names, "or"))
            }
            ContinuousEffect::SetPTBy { power, toughness } => match (power, toughness) {
                (Some(p), Some(t)) if p == t => {
                    format!("{have} power and toughness each equal to {}", amount(p))
                }
                (Some(p), Some(t)) => format!(
                    "{have} power equal to {} and toughness equal to {}",
                    amount(p),
                    amount(t)
                ),
                (Some(p), None) => format!("{have} power equal to {}", amount(p)),
                (None, Some(t)) => format!("{have} toughness equal to {}", amount(t)),
                (None, None) => String::new(),
            },
            // D-119 (CR 613.4b): "has base power and toughness X/X, where X is …", "has base
            // power 3".
            ContinuousEffect::SetBaseStat{stat,value}=>format!("{have} base {} {value}",stat.name()),
            ContinuousEffect::SetBasePT { power, toughness } => {
                let fixed = |a: &Amount| match a {
                    Amount::Fixed(n) => Some(n.to_string()),
                    _ => None,
                };
                match (power.as_deref(), toughness.as_deref()) {
                    (Some(Amount::SourcePower), Some(Amount::SourceToughness)) =>
                        format!("{have} base power and toughness equal to this permanent's power and toughness"),
                    (Some(p), Some(t)) => match (fixed(p), fixed(t)) {
                        (Some(p), Some(t)) => format!("{have} base power and toughness {p}/{t}"),
                        // (X itself — the spell's X or the chain's "X is …" — needs no
                        // "where".)
                        _ if p == t && *p == Amount::X => {
                            format!("{have} base power and toughness X/X")
                        }
                        _ if p == t => format!(
                            "{have} base power and toughness X/X, where X is {}",
                            amount(p)
                        ),
                        (Some(p), None) => format!(
                            "{have} base power and toughness {p}/X, where X is {}",
                            amount(t)
                        ),
                        (None, Some(t)) => format!(
                            "{have} base power and toughness X/{t}, where X is {}",
                            amount(p)
                        ),
                        (None, None) => format!(
                            "{have} base power and toughness X/Y, where X is {} and Y is {}",
                            amount(p),
                            amount(t)
                        ),
                    },
                    (Some(a), None) | (None, Some(a)) => {
                        let which = if power.is_some() {
                            "power"
                        } else {
                            "toughness"
                        };
                        match fixed(a) {
                            Some(n) => format!("{have} base {which} {n}"),
                            None if *a == Amount::X => format!("{have} base {which} X"),
                            None => format!("{have} base {which} equal to {}", amount(a)),
                        }
                    }
                    (None, None) => String::new(),
                }
            }
            // CR 205.1a: said after what it becomes ("is also creature and Frog and loses all
            // other creature types").
            ContinuousEffect::LoseCreatureTypes => String::new(),
            ContinuousEffect::FixedActivations(_) => "gains the activated abilities of that card".into(),
            ContinuousEffect::GainTopActivated(from)=>{
                let cards=card_list(core::slice::from_ref(&**from),false);
                format!("{have} all activated abilities of the top card of your library if it's {}",with_article(&cards))
            }
            ContinuousEffect::SetCraftPower => "has power and toughness each equal to the total power of the exiled cards used to craft it".into(),
            ContinuousEffect::GainCraftKeywords(listed) => {
                let names = shared_keyword_names(listed);
                let Some((first, rest)) = names.split_first() else { return String::new() };
                let mut line = format!("has {first} as long as an exiled card used to craft it has {first}");
                if !rest.is_empty() {
                    line.push_str(&format!(". The same is true for {}", join(rest.to_vec(), "and")));
                }
                line
            }
            ContinuousEffect::GainCraftActivated => "has each activated ability of the exiled cards used to craft it. You may activate each of those abilities only once each turn".into(),
            ContinuousEffect::GainLinkedActivated(from)=>{
                let cards=card_list(core::slice::from_ref(&**from),true);
                format!("{have} all activated abilities of {cards} exiled with this permanent")
            }
            ContinuousEffect::GainActivated { from, different_name, nonmana, graveyards,any_color, loyalty_only } => {
                let sources=if *graveyards{
                    let cards=card_list(core::slice::from_ref(&**from),true);
                    let zone=if from.controller==Who::You {"your graveyard"}else{"graveyards"};
                    format!("{cards} in {zone}")
                }else{selector(from,true)};
                let suffix=if *different_name{" that don't have the same name as this permanent"}else{""};
                let exceptions=if *nonmana{" except mana abilities"}else{""};
                let spend=if *any_color{". You may spend mana as though it were mana of any color to activate those abilities"}else{""};
                let kind=if *loyalty_only{"loyalty"}else{"activated"};
                format!("{have} all {kind} abilities of {sources}{suffix}{exceptions}{spend}")
            }
            // The quoted texts are filled in by `quote_granted`, which has the card.
            ContinuousEffect::GrantAbilities(indices) => {
                let quoted = join(
                    indices
                        .iter()
                        .map(|i| format!("{GRANTED}{i}{GRANTED}"))
                        .collect(),
                    "and",
                );
                // "Has flying and \"…\"": one "has" for keywords and quoted abilities.
                match i.checked_sub(1).map(|j| &effects[j]) {
                    Some(ContinuousEffect::AddKeywords(_)) => quoted,
                    _ => format!("{have} {quoted}"),
                }
            }
        })
        .filter(|p| !p.is_empty())
        .collect();
    let mut parts = parts;
    if let Some(change) = legendary {
        parts.insert(0, change);
    }
    if effects.contains(&ContinuousEffect::LoseCreatureTypes)
        && !effects.contains(&ContinuousEffect::AddChosenType)
    {
        let new_types = effects.iter().any(
            |e| matches!(e, ContinuousEffect::AddTypes { subtypes, .. } | ContinuousEffect::SetTypes {subtypes,..} if !subtypes.is_empty()),
        );
        parts.push(format!(
            "{lose} all {}creature types",
            if new_types { "other " } else { "" }
        ));
    }
    join(parts, "and")
}

/// Brackets the index of a granted ability until its text is filled in.
const GRANTED: char = '\u{1}';
/// Brackets "index|what it is about" of an ability a lasting effect carries.
const LASTING: char = '\u{2}';
/// Starts the "what it is about" of a delayed triggered ability: when it can trigger.
const DELAYED: char = '\u{3}';
/// Comes right before the marker of an emblem's ability (CR 114).
const EMBLEM: char = '\u{4}';

/// The text of a delayed ability about objects (CR 603.7c), worded as cards say it: "it"
/// for one object, "those cards" for several; a card put onto the battlefield with no
/// controller named goes there under its owner's control (CR 110.2a).
fn delayed_objects(text: &str, one: bool) -> String {
    let (it, sacrifice, owners, phase) = if one {
        ("it", "sacrifice it", "its owner's", "it phases out")
    } else {
        // An animated permanent or created token need not be a card.
        (
            "those cards",
            "sacrifice them",
            "their owner's",
            "those permanents phase out",
        )
    };
    text.replace(
        "put those cards onto the battlefield transformed under your control",
        &format!("return {it} to the battlefield transformed under your control"),
    )
    .replace(
        "put those cards onto the battlefield transformed",
        &format!("return {it} to the battlefield transformed under {owners} control"),
    )
    .replace(
        "put those cards onto the battlefield tapped under your control",
        &format!("return {it} to the battlefield tapped under your control"),
    )
    .replace(
        "put those cards onto the battlefield under your control",
        &format!("return {it} to the battlefield under your control"),
    )
    .replace(
        "put those cards onto the battlefield tapped",
        &format!("return {it} to the battlefield tapped under {owners} control"),
    )
    .replace(
        "put those cards onto the battlefield",
        &format!("return {it} to the battlefield under {owners} control"),
    )
    .replace("those permanents phase out", phase)
    .replace("you sacrifice those cards", sacrifice)
    .replace("sacrifice those cards", sacrifice)
    .replace("those cards", it)
    .replace("one or more of it attacked", "it attacked")
}

/// Replace each marker `continuous` left with the quoted text of that ability of
/// `def.granted` (which can quote others in turn).
fn quote_granted(def: &CardDef, text: &str, top: bool) -> String {
    // The abilities of lasting effects first, said outright: "target creature can't be
    // blocked" for "That permanent can't be blocked."
    let mut said = String::new();
    let mut parts = text.split(LASTING);
    while let Some(plain) = parts.next() {
        said.push_str(plain);
        let Some(marker) = parts.next() else { break };
        let (index, about) = marker.split_once('|').unwrap_or((marker, ""));
        let fixed = index.strip_prefix("fixed:");
        match fixed
            .unwrap_or(index)
            .parse::<usize>()
            .ok()
            .and_then(|i| def.granted.get(i))
        {
            Some(a) => {
                let mut text = ability(def, a);
                // A lasting effect supplies its own duration.
                if matches!(
                    a,
                    AbilityDef::PlayerRule {
                        rule: crate::PlayerRule::LoyaltyTwice { .. },
                        ..
                    }
                ) {
                    text = text.replace("twice each turn", "twice");
                }
                // (What the ability itself makes for a while: "target creature can't block
                // this turn" inside "when you do, …".)
                if text.contains(LASTING) {
                    text = quote_granted(def, &text, false);
                }
                // A delayed triggered ability (CR 603.7): "at the beginning of the next
                // upkeep", "… of your next main phase", "… of the next turn's upkeep".
                let delayed = about.strip_prefix(DELAYED);
                if let Some(d) = delayed {
                    let mut parts = d.split('|');
                    let when = parts.next().unwrap_or("");
                    let much = parts.next().unwrap_or("");
                    let objects = parts.next().unwrap_or("");
                    if matches!(
                        a,
                        AbilityDef::Triggered {
                            when: Trigger::ChosenOpponentEndStep,
                            ..
                        }
                    ) {
                        text = format!("choose an opponent. {text}");
                    } else if a.departed_owner_loses_game() {
                        text = text.replacen(
                            "Whenever that permanent dies",
                            "When that creature dies",
                            1,
                        );
                    } else if let Some(subject) = parts.next()
                        && matches!(
                            a,
                            AbilityDef::Triggered {
                                when: Trigger::Dies(ObjFilter::Remembered),
                                ..
                            }
                        )
                    {
                        text = text.replacen(
                            "Whenever that permanent dies",
                            &format!("When {subject} dies"),
                            1,
                        );
                    }
                    if !much.is_empty() {
                        if when == "reflexive"
                            && much == "the total power of those cards"
                            && said.contains("sacrifice another creature")
                        {
                            text = text.replace(
                                "that much damage",
                                "damage equal to that creature's power",
                            );
                        }
                        if matches!(
                            when,
                            "reflexive:you discard a card this way"
                                | "reflexive:you discard a nonland card this way"
                        ) {
                            text = text.replace("that much damage", "damage equal to that much");
                            text = text.replace("that many cards", "cards equal to that much");
                        }
                        text = text.replace(
                            ", where X is that much until end of turn",
                            " until end of turn, where X is that much",
                        );
                        text = text.replace("that much", much);
                    }
                    if !objects.is_empty() {
                        text = delayed_objects(&text, objects == "it");
                        if matches!(
                            a,
                            AbilityDef::Triggered {
                                when: Trigger::EndStepIfStillExiled,
                                ..
                            }
                        ) {
                            text = text
                                .replace(
                                    "those cards into its owner's graveyard",
                                    "them into their owners' graveyards",
                                )
                                .replace(
                                    "the number of those cards",
                                    "the number of cards put into a graveyard this way",
                                );
                        }
                        if objects == "tokens" {
                            text = text
                                .replace("those cards", "those tokens")
                                .replace("sacrifice them", "sacrifice those tokens");
                        }
                    }
                    let next = if when == "next-turn" {
                        "the next turn's"
                    } else {
                        "the next"
                    };
                    // Every time for a while (CR 603.7b), or at once (603.12): as written.
                    let once = !when.starts_with("every") && !when.starts_with("reflexive");
                    // CR 603.12: "when they do", "when [it happened] this way".
                    if when == "reflexive-they" {
                        text = text.replacen("When you do", "When they do", 1);
                    } else if let Some(cond) = when.strip_prefix("reflexive:") {
                        text = text.replacen("When you do", &format!("When {cond}"), 1);
                    }
                    match when {
                        // Right after a trigger condition: "When this creature enters,
                        // until end of turn, whenever …" (as printed).
                        "every-this-turn" if said.ends_with(", ") => {
                            text = format!(
                                "until end of turn, {}",
                                text.replacen("Whenever ", "whenever ", 1)
                            )
                        }
                        "every-this-turn" => {
                            // D-2149. A previous instruction has named the
                            // creature. The watch makes no additional choice.
                            let mut condition = "";
                            if text.starts_with("Whenever that permanent deals combat damage, ") {
                                if let Some(earlier) = said.strip_suffix("Choose that creature. ") {
                                    said.truncate(earlier.len());
                                } else if let Some(earlier) = said.strip_suffix(
                                    "Then if this spell was kicked, choose that creature. ",
                                ) {
                                    said.truncate(earlier.len());
                                    condition = "if this spell was kicked, ";
                                }
                            }
                            text = text.replacen(", ", &format!(" this turn, {condition}"), 1);
                        }
                        "every-this-combat" => {
                            // A prior instruction has already named this target.
                            if let Some(earlier) = said.strip_suffix("Choose that creature. ") {
                                said.truncate(earlier.len());
                                text = text.replacen("that permanent", "that creature", 1);
                            }
                            text = text.replacen(", ", " this combat, ", 1);
                        }
                        "until-next-turn-end" => {
                            text = format!(
                                "until the end of your next turn, {}",
                                text.replacen("Whenever ", "whenever ", 1)
                            )
                        }
                        "until-defender-turn-end" => {
                            text = format!(
                                "until the end of defending player's next turn, {}",
                                text.replacen("Whenever ", "whenever ", 1)
                            )
                        }
                        "until-your-turn" => {
                            text = format!(
                                "until your next turn, {}",
                                text.replacen("Whenever ", "whenever ", 1)
                            )
                        }
                        "every-next-turn" => {
                            text = format!(
                                "during the next turn, {}",
                                text.replacen("Whenever ", "whenever ", 1)
                            )
                        }
                        "every-game" => {
                            text = format!(
                                "for the rest of the game, {}",
                                text.replacen("Whenever ", "whenever ", 1)
                            )
                        }
                        _ => {}
                    }
                    if once {
                        if matches!(a, AbilityDef::Triggered { when, .. } if when.watches_spell_or_loyalty())
                        {
                            text = text.replacen("Whenever you cast", "When you next cast", 1);
                        }
                        text = text
                            .replacen("Whenever you attack, ", "When you next attack, ", 1)
                            .replacen("Whenever you cast an ", "When you cast your next ", 1)
                            .replacen("Whenever you cast a ", "When you cast your next ", 1)
                            .replace(
                                "At the beginning of each player's ",
                                &format!("at the beginning of {next} "),
                            )
                            .replace(
                                "At the beginning of each opponent's ",
                                "at the beginning of the next opponent's ",
                            )
                            // (It triggers once, CR 603.7c.)
                            .replace(
                                "At the beginning of each combat",
                                "at the beginning of the next combat",
                            )
                            .replace(
                                "At the beginning of your ",
                                "at the beginning of your next ",
                            )
                            .replace(
                                "At end of combat on each opponent's turn",
                                "at end of combat on an opponent's turn",
                            )
                            .replace("At end of combat", "at end of combat");
                    }
                    if when == "this-turn" {
                        text = text.replacen(", ", " this turn, ", 1);
                    }
                }
                let about = if delayed.is_some() { "" } else { about };
                if let AbilityDef::DoesntUntap {
                    what: crate::UntapSubject::Matching(s),
                    only_if: None,
                } = a
                {
                    text = format!(
                        "{} target opponent controls don't untap during that player's next untap step.",
                        capitalize(&types_plural(&s.types, "and"))
                    );
                } else if about == "those permanents"
                    && matches!(a, AbilityDef::DoesntUntapAtTargetStep)
                {
                    text =
                        "Those permanents don't untap during that player's next untap step.".into();
                } else if about == "those permanents" && matches!(a, AbilityDef::DoesntUntapNext) {
                    text =
                        "Those permanents don't untap during their controllers' next untap steps."
                            .to_string();
                } else if !about.is_empty() {
                    text = text
                        .replace("That permanent", about)
                        .replace("that permanent", about);
                }
                if let Some(player) = about.strip_prefix("player:") {
                    text = match a {
                        AbilityDef::PlayerRule {
                            rule: crate::PlayerRule::CantActivate { .. },
                            ..
                        } => {
                            format!("{player} can't activate abilities that aren't mana abilities")
                        }
                        _ => text.replacen("Players", player, 1),
                    };
                }
                // A permission about the one card an instruction moved (D-103).
                if about == "that card"
                    || (about.starts_with("target ")
                        && matches!(
                            a,
                            AbilityDef::PlayerRule {
                                rule: crate::PlayerRule::PlayThose { .. }
                                    | crate::PlayerRule::ZoneSpell(
                                        crate::ZoneSpell::GraveyardTargetThisTurn { .. }
                                            | crate::ZoneSpell::RememberedGraveyardCard
                                    ),
                                ..
                            }
                        ))
                {
                    text = text
                        .replace("those cards", about)
                        .replace("to cast spells this way", "to cast that spell");
                    if matches!(
                        a,
                        AbilityDef::AlternativeCost(crate::AltCost {
                            kind: crate::AltKind::WithoutManaCost(crate::FreeCast::Exile { .. }),
                            ..
                        })
                    ) {
                        text = text.replace("their mana costs", "its mana cost");
                    }
                }
                let mut text = text.trim_end_matches('.');
                // A rule about players for one turn: "you may play an additional land
                // this turn", not "on each of your turns this turn".
                if matches!(a, AbilityDef::PlayerRule { .. }) {
                    for each in [" on each of your turns", " on each of their turns"] {
                        text = text.strip_suffix(each).unwrap_or(text);
                    }
                }
                // (Lower case inside a sentence: "…. Then target creature can't …".)
                let starts = said.is_empty()
                    || said.ends_with(": ")
                    || said.ends_with("• ")
                    || said.ends_with("— ")
                    || said.ends_with(". ");
                let mut chars = text.chars();
                if let Some(first) = chars.next() {
                    if starts {
                        said.extend(first.to_uppercase());
                    } else {
                        said.extend(first.to_lowercase());
                    }
                    said.push_str(chars.as_str());
                }
                // D-2576. The lack of a common end boundary does not
                // extend a rule with its own expiry, such as the next untap.
                if fixed.is_some()
                    && matches!(
                        a,
                        AbilityDef::CombatRule {
                            rule: CombatRule::Goad,
                            ..
                        }
                    )
                {
                    said.push_str(" for the rest of the game");
                }
            }
            None => said.push_str("[a missing ability]"),
        }
    }
    // "this permanent" is what the card is: "this creature", "this Aura" — but in the
    // quoted text of an ability it gives to others, those others.
    let typed;
    let text = if top {
        let word = this_word(def);
        let mut t = said
            // D-1202. The specific duration already describes the grant.
            .replace(
                "until you exile another card with this permanent for as long as it remains there",
                "until you exile another card with this permanent",
            )
            // D-434. The duration qualifies a requirement as well.
            .replace("each combat if able this combat", "this combat if able")
            // D-336. The optional assignment rule is filled in only after
            // the granted text has acquired its subject.
            .replace(
                "may it assigns no combat damage",
                "may have it assign no combat damage",
            )
            .replace(
                ". If that spell would be put into your graveyard, exile it instead this turn",
                " this turn. If that spell would be put into your graveyard, exile it instead",
            )
            // D-255. The condition lasts for the rest of the turn.
            .replace(
                ". Then if it would die, exile it instead this turn",
                ". If it would die this turn, exile it instead",
            )
            .replace(
                "dealt damage this way would die, exile it instead this turn",
                "dealt damage this way would die this turn, exile it instead",
            )
            .replace(
                "planeswalkers enter, they enter as copies of the chosen creature this turn",
                "planeswalkers enter this turn, they enter as copies of the chosen creature",
            )
            .replace("this permanent", &format!("this {word}"))
            .replace("This permanent", &capitalize(&format!("this {word}")));
        // Only a creature "dies" (CR 700.4); anything else is put into a graveyard.
        let not_creature = match word.as_str() {
            "creature" | "token" | "spell" => false,
            "permanent" => !def.card_types.contains(&CardType::Creature),
            _ => true,
        };
        if not_creature {
            t = t
                .replace(
                    &format!("this {word} enters or dies"),
                    &format!("this {word} enters or is put into a graveyard from the battlefield"),
                )
                .replace(
                    &format!("this {word} dies"),
                    &format!("this {word} is put into a graveyard from the battlefield"),
                );
        }
        typed = t;
        typed.as_str()
    } else {
        said.as_str()
    };
    let mut out = String::new();
    let mut parts = text.split(GRANTED);
    // A quotation that ends a sentence ends it with its own full stop.
    let mut ends_sentence = false;
    while let Some(plain) = parts.next() {
        let plain = match plain.strip_prefix('.') {
            Some(rest) if ends_sentence => rest,
            _ => plain,
        };
        // An emblem's ability: "this" in it is the emblem (CR 114.4).
        let (plain, emblem) = match plain.strip_suffix(EMBLEM) {
            Some(rest) => (rest, true),
            None => (plain, false),
        };
        out.push_str(plain);
        ends_sentence = false;
        let Some(index) = parts.next() else { break };
        match index
            .parse::<usize>()
            .ok()
            .and_then(|i| def.granted.get(i).map(|a| (i, a)))
        {
            Some((i, a)) => {
                out.push('"');
                let mut quoted = spells_only(a, quote_granted(def, &ability(def, a), false));
                if matches!(
                    a,
                    AbilityDef::Static {
                        affected: Affected::Enchanted,
                        ..
                    }
                ) && (def.granted_by_equipment_animation(i) || def.granted_by_equipment_aura(i))
                {
                    quoted = quoted.replace("nchanted creature", "quipped creature");
                }
                if emblem {
                    // D-682. An ability granted by an emblem is a
                    // nested quotation. Its source is the recipient.
                    quoted = quoted
                        .split('"')
                        .enumerate()
                        .map(|(i, part)| {
                            if i % 2 == 0 {
                                part.replace("this permanent", "this emblem")
                                    .replace("This permanent", "This emblem")
                            } else {
                                part.to_string()
                            }
                        })
                        .collect::<Vec<_>>()
                        .join("'");
                } else if matches!(
                    a,
                    AbilityDef::Activated {
                        body: Body::Effect(Mode {
                            effect: Effect::Emblem { .. },
                            ..
                        }),
                        ..
                    }
                ) {
                    // CR 113.10, 114.2. A granted activation quotes
                    // the emblem's ability inside its own quotation.
                    quoted = quoted.replace('"', "'");
                }
                out.push_str(&quoted);
                out.push('"');
                ends_sentence = out.ends_with(".\"") || out.ends_with(".'\"");
            }
            None => out.push_str("[a missing ability]"),
        }
    }
    out
}

/// Does this instruction move (or exile) at most one card, so that what it noted is "that
/// card"? Only the plainly single ones: one referenced object, or a choice of one card.
fn moves_one_card(e: &Effect) -> bool {
    match e {
        Effect::May(inner) | Effect::Note(inner) => moves_one_card(inner),
        Effect::Exile { what }
        | Effect::ExileUntilSourceLeaves { what }
        | Effect::PutInto { what, .. } => {
            matches!(
                what,
                ObjRef::Target(_) | ObjRef::This | ObjRef::Triggering | ObjRef::DiscardedCard
            )
        }
        Effect::ReturnToBattlefield {
            what:
                ObjRef::ThisCard
                | ObjRef::TriggeringCard
                | ObjRef::Target(_)
                | ObjRef::DepartedAura { .. },
        } => true,
        Effect::ChooseCards { count, .. } => *count == Amount::Fixed(1),
        Effect::ExileTopFaceDown => true,
        Effect::Mill { who, amount: count } | Effect::ExileTop { who, count } => {
            *count == Amount::Fixed(1) && !matches!(who, PlayerRef::Each | PlayerRef::EachOpponent)
        }
        // Of a Dig only the cards put in its first place are noted.
        Effect::DivideThree(crate::ThreeDestinations::HandBottomExile) => true,
        Effect::Dig { take, .. } => matches!(take, Take::Exactly(1) | Take::UpTo(1)),
        _ => false,
    }
}

/// Does the noted instruction `e` note exactly one object that an attach after it calls
/// "it" — one token created, one card returned to the battlefield (D-114)?
fn notes_one(e: &Effect) -> bool {
    match e {
        Effect::May(inner) => notes_one(inner),
        Effect::CreateToken {
            count: Amount::Fixed(1),
            ..
        }
        | Effect::CreateTappedToken {
            count: Amount::Fixed(1),
            ..
        } => true,
        Effect::ReturnToBattlefield { what } => {
            matches!(what, ObjRef::Target(_) | ObjRef::This | ObjRef::Triggering)
        }
        _ => false,
    }
}

/// An attach of the one object just noted: "attach it to …", "attach … to it" (D-114).
fn attach_it(text: String) -> String {
    if !text.contains("attach ") {
        return text;
    }
    text.replace("attach those cards ", "attach it ")
        .replace(" to those cards", " to it")
}

/// A reflexive triggered ability (CR 603.12): "when you do, …".
fn is_reflexive(e: &Effect) -> bool {
    matches!(
        e,
        Effect::DelayedTrigger {
            window: DelayWindow::Reflexive
                | DelayWindow::ReflexiveSearch
                | DelayWindow::ReflexiveEquipment,
            ..
        }
    )
}

fn fight(mode: &Mode, first: ObjRef, second: ObjRef, optional: bool) -> String {
    let prefix = if optional { "you may have " } else { "" };
    if let (ObjRef::Target(i), ObjRef::Target(j)) = (first, second)
        && let Some(g) = mode.group_of(i as usize)
        && g.first == i
        && g.count == 2
        && i.checked_add(1) == Some(j)
        && let Some(f) = mode.targets.get(i as usize)
    {
        if mode.distinct_partner(i as usize).is_some() {
            let verb = if optional { "fight" } else { "fights" };
            return format!(
                "{prefix}{} {verb} another {}",
                obj(mode, first),
                obj(mode, second)
            );
        }
        return format!(
            "{prefix}two {} fight each other",
            target_filter_plural(f, true, g.one_graveyard)
        );
    }
    let verb = if optional { "fight" } else { "fights" };
    format!("{prefix}{} {verb} {}", obj(mode, first), obj(mode, second))
}

fn roll_description(mode: &Mode, roll: &crate::DiceRoll) -> String {
    if let Some((source, base)) = roll.activation_dice() {
        let kinds = match source {
            crate::PaidSource::Artifact => "artifacts",
            crate::PaidSource::Treasure => "Treasures",
            crate::PaidSource::Creature => "creatures",
        };
        return format!(
            "roll {base}d{} plus an additional d{} for each mana from {kinds} spent to activate this ability",
            roll.sides, roll.sides
        );
    }
    let mut text = if roll.highest_only && roll.tally.is_none() {
        format!("roll two d{} and ignore the lower roll", roll.sides)
    } else if roll.highest_only {
        format!(
            "roll a d{} for each player being attacked and ignore all but the highest roll",
            roll.sides
        )
    } else if let Some(count) = roll.tally.as_deref() {
        match count {
            Amount::X => format!("roll X {}-sided dice", roll.sides),
            Amount::Fixed(n) => format!("roll {}d{}", n, roll.sides),
            _ => format!(
                "roll X {}-sided dice, where X is {}",
                roll.sides,
                amount(count)
            ),
        }
    } else if roll.count == 1 {
        format!("roll a d{}", roll.sides)
    } else {
        format!("roll {}d{}", roll.count, roll.sides)
    };
    if roll.subtract {
        text.push_str(&format!(" and subtract {}", amount(&roll.modifier)));
    } else if !matches!(roll.modifier, Amount::Fixed(0)) {
        text.push_str(&format!(
            " and add {} to each result",
            amount(&roll.modifier)
        ));
    }
    if roll.difference {
        text.push_str(" and take the difference");
    }
    if roll.choose {
        text.push_str(" and choose one result");
    }
    if roll.each_with_doubles {
        text.push_str(". Apply the table for each result");
    }
    // CR 706.3. With all positive faces covered, the fallback
    // describes what happens only on a nonpositive result.
    let below_one = roll.subtract
        && roll.rows.first().is_some_and(|r| r.low == 1)
        && roll
            .rows
            .last()
            .is_some_and(|r| r.high >= u32::from(roll.sides))
        && roll
            .rows
            .windows(2)
            .all(|pair| pair[0].high.checked_add(1) == Some(pair[1].low));
    if below_one && let Some(e) = &roll.otherwise {
        text.push_str(&format!(
            ". If the result is 0 or less, {}",
            effect(mode, e)
        ));
    }
    if let Some(e) = &roll.otherwise
        && roll.rows.is_empty()
    {
        text.push_str(&format!(". Then {}", effect(mode, e)));
    }
    // D-1205. Every row sets a limit for the same instructions.
    if roll.rows.first().is_some_and(|r| {
        matches!(
            r.effect,
            Effect::ExileForCast(crate::ExileForCast::EachOpponent(_))
        )
    }) {
        text.push_str(". Each opponent exiles cards from the top of their library until they exile an instant or sorcery card, then shuffles the rest into their library. You may cast up to X instant and/or sorcery spells from the exiled cards without paying their mana costs");
    }
    let copy_target = (!roll.rows.is_empty()
        && roll.rows.iter().all(|r| {
            matches!(
                r.effect,
                Effect::CopyPermanent {
                    what: CopyWhat::Obj(ObjRef::Target(0)),
                    ..
                }
            )
        }))
    .then(|| obj(mode, ObjRef::Target(0)));
    let stack_target = matches!(mode.targets.as_slice(), [TargetFilter::WithTargets])
        .then(|| target(mode, TargetRef::Target(0)));
    if let Some(target) = copy_target.as_ref().or(stack_target.as_ref()) {
        text = format!("choose {target}, then {text}");
    }
    for r in &roll.rows {
        let range = if r.low == r.high {
            r.low.to_string()
        } else if r.high == u32::MAX {
            format!("{}+", r.low)
        } else {
            format!("{}–{}", r.low, r.high)
        };
        // CR 110.2a. The first return in this roll happens under the
        // owners' control, just like the later one.
        let mut instruction = if let Effect::Seq(steps) = &r.effect
            && let [
                Effect::PutInto {
                    what: ObjRef::Noted,
                    to: CardDest::Battlefield { tapped: false },
                    controller: None,
                    shuffle: false,
                    transformed: false,
                    counters,
                    entering,
                    ..
                },
                Effect::Exile {
                    what: ObjRef::Noted,
                },
                delay @ Effect::DelayedTrigger {
                    objects: Some(ObjRef::Noted),
                    ..
                },
            ] = steps.as_slice()
            && counters.is_empty()
            && entering.is_empty()
        {
            format!(
                "return those cards to the battlefield under their owners' control, then exile them again. Then {}",
                effect(mode, delay)
            )
        } else {
            effect(mode, &r.effect)
        };
        if let Some(target) = &copy_target {
            instruction = instruction.replacen(target, "that creature", 1);
        }
        if let Some(target) = &stack_target {
            instruction = instruction
                .replacen(target, "that spell or ability", 1)
                .replace(target, "it");
        }
        text.push_str(&format!(". {range} | {}", capitalize(&instruction)));
        if r.may_roll_again {
            text.push_str(". You may roll again");
        }
    }
    if let Some(e) = &roll.otherwise
        && !roll.rows.is_empty()
        && !below_one
    {
        text.push_str(&format!(". Otherwise, {}", effect(mode, e)));
    }
    if let Some(e) = &roll.then {
        text.push_str(if roll.each_with_doubles {
            ". If you rolled doubles, "
        } else if is_reflexive(e) {
            ". "
        } else {
            ". Then "
        });
        text.push_str(&effect(mode, e));
    }
    text
}

fn target_group_text(mode: &Mode, g: &crate::TargetGroup) -> String {
    let slot = mode.targets.get(g.first as usize);
    if g.pair == Some(crate::TargetRelation::ControllersGraveyard)
        && let Some(filter) = slot
    {
        let permanent = target_filter(filter);
        if let Some(TargetFilter::CardInGraveyard { cards, .. }) = mode.targets.get(1) {
            let card = card_list(core::slice::from_ref(cards), false);
            return format!(
                "{permanent} a player controls and target {card} in that player's graveyard"
            );
        }
        return permanent;
    }
    format!("each of {}", target_group_subject(mode, g))
}

// A whole target group can also be the subject of a plural verb.
fn target_group_subject(mode: &Mode, g: &crate::TargetGroup) -> String {
    let n = match (g.min, g.count) {
        (0, n) => format!("up to {}", num(n.into())),
        (m, n) if m == n => num(n.into()),
        (m, n) => format!("{} to {}", num(m.into()), num(n.into())),
    };
    let slot = mode.targets.get(g.first as usize);
    let clause = match g.pair {
        Some(crate::TargetRelation::DifferentControllers) => " controlled by different players",
        Some(crate::TargetRelation::SharedCreatureType) => " that share a creature type",
        Some(crate::TargetRelation::SharedCardType) => " that share a card type",
        Some(crate::TargetRelation::SharedPermanentType) => " that share a permanent type",
        Some(crate::TargetRelation::ControllersGraveyard) | None => "",
    };
    format!(
        "{n} {}{clause}",
        slot.map_or("targets".to_string(), |f| target_filter_plural(
            f,
            g.min == 0 || g.min == g.count,
            g.one_graveyard,
        ))
    )
}

// A later instruction that uses every slot in this same group.
fn acts_on_group(e: &Effect, g: &crate::TargetGroup) -> bool {
    match e {
        Effect::Together(v) => v.len() == usize::from(g.count),
        Effect::Divide { first } => *first == g.first,
        Effect::If { then, .. } => acts_on_group(then, g),
        _ => false,
    }
}

fn counter_to(mode: &Mode, what: TargetRef, to: CardDest, unless: &str) -> String {
    format!(
        "counter {}{unless}. If that spell is countered this way, put it {} instead of into its owner's graveyard",
        target(mode, what),
        dest(to, "its owner's"),
    )
}

fn public_piles(count: &Amount, rest_to_bottom: bool) -> String {
    let (cards, group) = match count {
        Amount::Fixed(1) => ("the top card of your library".into(), "that card"),
        Amount::Domain => ("the top X cards of your library, where X is the number of basic land types among lands you control".into(), "those cards"),
        _ => (format!("the top {} of your library", quantity(count, "card", "cards")), "those cards"),
    };
    let rest = if rest_to_bottom {
        "on the bottom of your library in any order"
    } else {
        "into your graveyard"
    };
    format!(
        "reveal {cards}. An opponent separates {group} into two piles. Put one pile into your hand and the other {rest}"
    )
}

/// "your", "target player's".
fn possessive(who: &str) -> String {
    match who {
        "you" => "your".to_string(),
        other => format!("{other}'s"),
    }
}

/// "into your hand", "onto the battlefield tapped", "on top of their library".
fn dest(to: CardDest, whose: &str) -> String {
    match to {
        CardDest::Hand => format!("into {whose} hand"),
        CardDest::Battlefield { tapped: false } => "onto the battlefield".to_string(),
        CardDest::Battlefield { tapped: true } => "onto the battlefield tapped".to_string(),
        CardDest::AttackDefenderOrWalker=>"onto the battlefield under your control tapped and attacking that player or a planeswalker they control".into(),
        CardDest::BattlefieldAttacking { fixed_defender } => {
            let whom = if fixed_defender { " that opponent" } else { "" };
            format!("onto the battlefield tapped and attacking{whom}")
        }
        CardDest::BattlefieldWithCounters {
            tapped,
            kind,
            number,
        } => format!(
            "{} with {} on it",
            dest(CardDest::Battlefield { tapped }, whose),
            counters_phrase(&Amount::Fixed(number), kind),
        ),
        CardDest::Graveyard => format!("into {whose} graveyard"),
        CardDest::Exile => "into exile".to_string(),
        CardDest::LibraryTop => format!("on top of {whose} library"),
        CardDest::LibraryBottom => format!("on the bottom of {whose} library"),
        CardDest::Stay => "where they are".to_string(),
    }
}

/// D-2301. Name the graveyard before describing which arrival matters.
fn graveyard_return(
    cards: &[Selector],
    whose: PlayerRef,
    to: CardDest,
    controller: Option<PlayerRef>,
) -> Option<String> {
    let arrival = cards.first()?.entered?;
    let origin = match arrival {
        Entered::ThisTurn => "anywhere",
        Entered::ThisTurnFrom(AffectZone::Battlefield) => "the battlefield",
        _ => return None,
    };
    let (verb, zone, owner) = match (whose, controller) {
        (PlayerRef::You, None) => ("return", "your graveyard", Who::You),
        (PlayerRef::Each, None) => ("each player returns", "their graveyard", Who::Any),
        (PlayerRef::Each, Some(PlayerRef::You)) => ("put", "all graveyards", Who::Any),
        _ => return None,
    };
    if !cards
        .iter()
        .all(|s| s.entered == Some(arrival) && s.controller == owner)
    {
        return None;
    }
    let mut plain = cards.to_vec();
    for s in &mut plain {
        s.entered = None;
        s.controller = Who::Any;
    }
    let list = card_list(&plain, true);
    let end = match to {
        CardDest::Hand if whose == PlayerRef::You => "to your hand".into(),
        CardDest::Battlefield { tapped } => {
            let tapped = if tapped { " tapped" } else { "" };
            if controller.is_some() {
                format!("onto the battlefield{tapped} under your control")
            } else {
                format!("to the battlefield{tapped}")
            }
        }
        _ => return None,
    };
    Some(format!(
        "{verb} all {list} in {zone} that were put there from {origin} this turn {end}"
    ))
}

/// Cards in a hand, library or graveyard: "basic land card", "creature cards with mana
/// value 3 or less", "card named Test Elf", "artifact or enchantment cards".
fn card_list(cards: &[Selector], plural: bool) -> String {
    // D-566. A single graveyard target can have complete alternatives.
    let cards = match cards {
        [s] if !s.one_of.is_empty() && s.controller == Who::Any => s.one_of.as_slice(),
        _ => cards,
    };
    // "A land card with a basic land type" (CR 205.3i): any of the five.
    card_list_words(cards, plural)
        .replace(
            "Plains or Island or Swamp or Mountain or Forest land cards",
            "land cards with a basic land type",
        )
        .replace(
            "Plains or Island or Swamp or Mountain or Forest land card",
            "land card with a basic land type",
        )
}

fn card_list_words(cards: &[Selector], plural: bool) -> String {
    let noun = if plural { "cards" } else { "card" };
    if cards.is_empty() {
        return noun.to_string();
    }
    // Selectors that differ only in an exact mana value are one: "creature card with
    // mana value 4, 5 or 6".
    // And ones that differ only in their card types are one ("creature or land card"),
    // or only in their colors ("white or blue card"): each list means "at least one of".
    let mut merged: Vec<Selector> = Vec::new();
    for s in cards {
        let no_types = |s: &Selector| Selector {
            types: Vec::new(),
            ..s.clone()
        };
        let no_colors = |s: &Selector| Selector {
            colors: Vec::new(),
            ..s.clone()
        };
        let no_costs = |s: &Selector| Selector {
            mana_costs: Vec::new(),
            ..s.clone()
        };
        if let Some(m) = merged.iter_mut().find(|m| {
            !m.mana_costs.is_empty() && !s.mana_costs.is_empty() && no_costs(m) == no_costs(s)
        }) {
            // "artifact card with mana cost {0} or {1}".
            for c in &s.mana_costs {
                if !m.mana_costs.contains(c) {
                    m.mana_costs.push(c.clone());
                }
            }
        } else if let Some(m) = merged
            .iter_mut()
            .find(|m| !m.types.is_empty() && !s.types.is_empty() && no_types(m) == no_types(s))
        {
            for t in &s.types {
                if !m.types.contains(t) {
                    m.types.push(*t);
                }
            }
        } else if let Some(m) = merged
            .iter_mut()
            .find(|m| !m.colors.is_empty() && !s.colors.is_empty() && no_colors(m) == no_colors(s))
        {
            for c in &s.colors {
                if !m.colors.contains(c) {
                    m.colors.push(*c);
                }
            }
        } else {
            merged.push(s.clone());
        }
    }
    let mut groups: Vec<(Selector, Vec<u32>)> = Vec::new();
    for s in &merged {
        match (s.mana_value_min, s.mana_value_max) {
            (Some(a), Some(b)) if a == b => {
                let base = Selector {
                    mana_value_min: None,
                    mana_value_max: None,
                    ..s.clone()
                };
                match groups.iter_mut().find(|(g, v)| *g == base && !v.is_empty()) {
                    Some((_, values)) => values.push(a),
                    None => groups.push((base, alloc::vec![a])),
                }
            }
            _ => groups.push((s.clone(), Vec::new())),
        }
    }
    let parts: Vec<String> = groups
        .iter()
        .map(|(s, values)| {
            let (s, adjectives) = creature_last(s);
            let s = &*s;
            let mut words: Vec<String> = Vec::new();
            if s.other {
                words.push(if plural { "other" } else { "another" }.to_string());
            }
            if !s.colors.is_empty() {
                words.push(join(
                    s.colors.iter().map(|c| color(*c).to_string()).collect(),
                    "or",
                ));
            }
            if let Some(n) = s.color_count {
                words.push(color_count(n).to_string());
            }
            if s.not_colors.len() == 5 {
                words.push("colorless".to_string());
            } else {
                words.extend(s.not_colors.iter().map(|c| format!("non{}", color(*c))));
            }
            words.extend(
                s.not_supertypes
                    .iter()
                    .map(|t| format!("non{}", format!("{t:?}").to_lowercase())),
            );
            words.extend(s.supertypes.iter().map(|t| format!("{t:?}").to_lowercase()));
            if let Some(h) = s.historic {
                words.push(if h { "historic" } else { "nonhistoric" }.to_string());
            }
            words.extend(s.not_subtypes.iter().map(|t| format!("non-{t}")));
            // "Permanent card" (CR 110.4a): neither instant nor sorcery.
            let permanent_card = s.types.is_empty()
                && s.not_types.contains(&CardType::Instant)
                && s.not_types.contains(&CardType::Sorcery);
            words.extend(
                s.not_types
                    .iter()
                    .filter(|t| {
                        !(permanent_card && matches!(t, CardType::Instant | CardType::Sorcery))
                    })
                    .map(|t| format!("non{}", card_type(*t))),
            );
            if !s.subtypes.is_empty() {
                words.push(
                    s.subtypes
                        .join(if s.require_all_subtypes { " " } else { " or " }),
                );
            }
            // "Dragon permanent card".
            if permanent_card {
                words.push("permanent".to_string());
            }
            words.extend(adjectives.iter().cloned());
            if !s.types.is_empty() {
                words.push(types(&s.types, "or"));
            }
            match s.token {
                Some(true) => words.push("token".to_string()),
                Some(false) => words.insert(0, "nontoken".to_string()),
                None => {}
            }
            words.push(noun.to_string());
            let mut out = words.join(" ");
            for k in &s.keywords {
                out.push_str(&format!(" with {}", lower_first(&keyword(*k))));
            }
            if !s.mana_costs.is_empty() {
                out.push_str(&format!(
                    " with mana cost {}",
                    join(s.mana_costs.iter().map(|c| c.to_text()).collect(), "or")
                ));
            }
            out.push_str(&power_toughness(s));
            if values.is_empty() {
                out.push_str(&mana_value(s));
            } else {
                out.push_str(&format!(
                    " with mana value {}",
                    join(values.iter().map(|v| v.to_string()).collect(), "or")
                ));
            }
            if !s.names.is_empty() {
                out.push_str(&format!(" named {}", s.names.join(" or ")));
            }
            if let Some(name) = &s.not_name {
                out.push_str(&format!(" not named {name}"));
            }
            out.push_str(&entered_words(s, plural));
            out.push_str(mana_test(s, plural));
            match s.has_adventure {
                Some(true) if plural => out.push_str(" that have an Adventure"),
                Some(true) => out.push_str(" that has an Adventure"),
                Some(false) => out.push_str(" without an Adventure"),
                None => {}
            }
            out.push_str(noted(s.noted));
            match s.controller {
                Who::Any => {}
                Who::You => out.push_str(" you own"),
                Who::Opponent => out.push_str(" an opponent owns"),
            }
            out.push_str(ability_presence(s));
            out.push_str(of_chosen(s, plural));
            out
        })
        .collect();
    join(parts, "or")
}

/// " among those cards" / " other than those cards" (empty if the selector doesn't ask).
fn noted(n: Option<bool>) -> &'static str {
    match n {
        None => "",
        Some(true) => " among those cards",
        Some(false) => " other than those cards",
    }
}

/// " with power 2 or less and toughness 3 or greater": every bound the selector sets
/// (empty if it sets none).
fn power_toughness(s: &Selector) -> String {
    let mut bounds: Vec<String> = Vec::new();
    for (name, min, max) in [
        ("power", s.power_min, s.power_max),
        ("toughness", s.toughness_min, s.toughness_max),
        ("total power and toughness", s.total_pt_min, s.total_pt_max),
    ] {
        match (min, max) {
            (Some(a), Some(b)) if a == b => bounds.push(format!("{name} {a}")),
            (Some(a), Some(b)) => bounds.push(format!("{name} {a} to {b}")),
            (Some(a), None) => bounds.push(format!("{name} {a} or greater")),
            (None, Some(b)) => bounds.push(format!("{name} {b} or less")),
            (None, None) => {}
        }
    }
    if bounds.is_empty() {
        String::new()
    } else {
        format!(" with {}", join(bounds, "and"))
    }
}

fn mana_test(s: &Selector, plural: bool) -> &'static str {
    match s.mana_test {
        Some(crate::ManaTest::CostContainsX) if plural => " with {X} in their mana costs",
        Some(crate::ManaTest::CostContainsX) => " with {X} in its mana cost",
        Some(crate::ManaTest::HasManaAbility) => " with a mana ability",
        Some(crate::ManaTest::HasActivatedAbility) => " with an activated ability",
        Some(crate::ManaTest::HasTapSymbol) => " with an activated ability with {T} in its cost",
        Some(crate::ManaTest::OddValue) if plural => " with odd mana values",
        Some(crate::ManaTest::OddValue) => " with an odd mana value",
        Some(crate::ManaTest::EvenValue) if plural => " with even mana values",
        Some(crate::ManaTest::EvenValue) => " with an even mana value",
        None => "",
    }
}

/// " with mana value 3 or less" (empty if the selector doesn't ask).
fn mana_value(s: &Selector) -> String {
    if let Some(test) = s.mana_value_test.as_deref() {
        return match test {
            crate::ManaValueTest::AtMostControllerGraveyard =>
                " with mana value less than or equal to the number of cards in its controller's graveyard".into(),
            crate::ManaValueTest::LessThanDeparted | crate::ManaValueTest::LessThanDepartedOther => " with lesser mana value".to_string(),
            crate::ManaValueTest::AtMostControlledSubtype(kind) => format!(" with mana value less than or equal to the number of {} you control",pluralize(kind)),
            crate::ManaValueTest::AtMostTriggeringSpellManaValue => " with mana value less than or equal to that spell's mana value".to_string(),
            crate::ManaValueTest::BelowSourcePower => " with mana value less than this permanent's power".to_string(),
            crate::ManaValueTest::AtMostSourcePower => " with mana value less than or equal to this permanent's power".to_string(),
            crate::ManaValueTest::AtMostLifeGained => " with mana value less than or equal to the amount of life you gained this turn".to_string(),
            crate::ManaValueTest::AtMostGraveyardPermanents => " with mana value less than or equal to the number of permanent cards in your graveyard".to_string(),
            crate::ManaValueTest::AtMostLifeLost => " with mana value less than or equal to the amount of life you lost this turn".to_string(),
            crate::ManaValueTest::Exactly(Amount::X|Amount::TriggeringAmount) => " with mana value X".to_string(),
            crate::ManaValueTest::Exactly(Amount::Calc(base,crate::Calc::Plus(1))) if **base==Amount::X =>" with mana value X plus 1".into(),
            crate::ManaValueTest::Exactly(Amount::SourcePower) => {
                " with mana value equal to this permanent's power".to_string()
            }
            crate::ManaValueTest::LessThan(Amount::SourcePower) => {
                " with mana value less than this permanent's power".to_string()
            }
            crate::ManaValueTest::Exactly(a) => format!(" with mana value equal to {}", amount(a)),
            crate::ManaValueTest::GreaterThan(a) => format!(" with mana value greater than {}", amount(a)),
            crate::ManaValueTest::LessThan(a) => {
                format!(" with mana value less than {}", amount(a))
            }
        };
    }
    if let Some(a) = &s.mana_value_at_most {
        return match &**a {
            Amount::X => " with mana value X or less".to_string(),
            Amount::EnteringManaValue
            | Amount::OfTarget {
                what: Measure::ManaValue,
                ..
            } => " with equal or lesser mana value".to_string(),
            Amount::TriggeringPower => {
                " with mana value less than or equal to that creature's power".to_string()
            }
            Amount::SourcePower => {
                " with mana value less than or equal to this creature's power".to_string()
            }
            a => format!(" with mana value less than or equal to {}", amount(a)),
        };
    }
    match (s.mana_value_min, s.mana_value_max) {
        (None, None) => String::new(),
        (Some(a), Some(b)) if a == b => format!(" with mana value {a}"),
        (Some(a), Some(b)) => format!(" with mana value {a} to {b}"),
        (Some(a), None) => format!(" with mana value {a} or greater"),
        (None, Some(b)) => format!(" with mana value {b} or less"),
    }
}

fn sentence(mut s: String) -> String {
    if let Some(first) = s.chars().next() {
        let upper: String = first.to_uppercase().collect();
        s.replace_range(..first.len_utf8(), &upper);
    }
    if !s.ends_with('.') {
        s.push('.');
    }
    s
}

fn body(b: &Body) -> String {
    describe_body(b, true)
}

fn describe_body(b: &Body, spell_timing: bool) -> String {
    match b {
        Body::Effect(m) => sentence(mode_effect(m)),
        Body::RandomMode(modes) => {
            let list: Vec<_> = modes
                .iter()
                .map(|m| format!("• {}", sentence(mode_effect(m))))
                .collect();
            format!("Choose one at random — {}", list.join(" "))
        }
        Body::OptionalPlayerPair(modes) | Body::DistinctOpponentModes(modes) => {
            let list: Vec<_> = modes
                .iter()
                .map(|m| format!("• {}", sentence(mode_effect(m))))
                .collect();
            let choose = if matches!(b, Body::DistinctOpponentModes(_)) {
                "Choose one or more"
            } else {
                "You may choose two"
            };
            format!(
                "{choose}. Each mode must target a different player. {}",
                list.join(" ")
            )
        }
        Body::Simultaneous(pair) => {
            let second = mode_effect(&pair[1]);
            sentence(format!(
                "{} and {}",
                mode_effect(&pair[0]),
                second.strip_prefix("put ").unwrap_or(&second)
            ))
        }
        Body::Fused(halves) => format!(
            "Fuse (You may cast both halves together from your hand.) {} Then {}",
            sentence(mode_effect(&halves[0])),
            lower_first(&sentence(mode_effect(&halves[1])))
        ),
        Body::Modal {
            repeat,
            pawprints,
            min,
            max,
            modes,
            more,
            restriction,
            mode_costs,
            escalate,
            escalate_action,
        } => {
            if !pawprints.is_empty() {
                let options: Vec<_> = modes
                    .iter()
                    .zip(pawprints)
                    .map(|(mode, weight)| {
                        format!(
                            "{} — {}",
                            "{P}".repeat(usize::from(*weight)),
                            sentence(mode_effect(mode))
                        )
                    })
                    .collect();
                return format!(
                    "Choose up to {} {{P}} worth of modes. You may choose the same mode more than once. {}",
                    num(u32::from(*max)),
                    options.join(" ")
                );
            }
            if !mode_costs.is_empty() {
                let options: Vec<_> = modes
                    .iter()
                    .zip(mode_costs)
                    .map(|(mode, cost)| {
                        format!("+ {} — {}", cost.to_text(), sentence(mode_effect(mode)))
                    })
                    .collect();
                let header = if *max == 1 {
                    "Tiered (Choose one additional cost.)"
                } else {
                    "Spree (Choose one or more additional costs.)"
                };
                return format!("{header} {}", options.join(" "));
            }
            let (min, max) = (u32::from(*min), u32::from(*max));
            let n = if min == max {
                format!("Choose {}", num(min))
            } else if min == 1 && max as usize == modes.len() && modes.len() == 2 {
                "Choose one or both".to_string()
            } else if min == 1 && max as usize == modes.len() {
                "Choose one or more".to_string()
            } else if min == 0 && max as usize == modes.len() {
                "Choose any number".to_string()
            } else if min == 0 {
                format!("Choose up to {}", num(max))
            } else {
                format!("Choose {} to {}", num(min), num(max))
            };
            // One bullet for each mode, as the card prints them.
            let list: Vec<String> = modes
                .iter()
                .map(|m| format!("• {}", sentence(mode_effect(m))))
                .collect();
            if *repeat {
                return format!(
                    "{n}. You may choose the same mode more than once. {}",
                    list.join(" ")
                );
            }
            if let Some(action) = escalate_action {
                return format!(
                    "Escalate—{}. (Pay this cost for each mode chosen beyond the first.) {n} — {}",
                    action.description(1),
                    list.join(" ")
                );
            }
            if let Some(price) = escalate {
                return format!(
                    "Escalate {} (Pay this cost for each mode chosen beyond the first.) {n} — {}",
                    price.to_text(),
                    list.join(" ")
                );
            }
            // "Choose one. If you control a commander as you cast this spell, you may choose
            // both instead." (D-111)
            if let Some(m) = more {
                let c = condition(&m.only_if);
                let instead = if m.max == 2 && modes.len() == 2 {
                    "both".to_string()
                } else if m.max as usize == modes.len() && min == 1 {
                    "one or more".to_string()
                } else {
                    num(u32::from(m.max))
                };
                return format!(
                    "{n}. If {}{}, you may choose {instead} instead. {}",
                    c.strip_prefix("if ").unwrap_or(&c),
                    if spell_timing {
                        " as you cast this spell"
                    } else {
                        ""
                    },
                    list.join(" ")
                );
            }
            let previous = match restriction {
                None => "",
                Some(crate::ModeRestriction::ThisTurn) => " that hasn't been chosen this turn",
                Some(crate::ModeRestriction::ThisGame) => " that hasn't been chosen",
            };
            format!("{n}{previous} — {}", list.join(" "))
        }
    }
}

/// "creature card", "Zombie card", "card".
fn card_noun(s: &Selector) -> String {
    let (s, adjectives) = creature_last(s);
    let s = &*s;
    let mut words: Vec<String> = Vec::new();
    if let Some(h) = s.historic {
        words.push(if h { "historic" } else { "nonhistoric" }.to_string());
    }
    // "A nonland card" (a discard cost, D-106 review of Hypothesizzle).
    for t in &s.not_types {
        words.push(format!("non{}", card_type(*t)));
    }
    if !s.subtypes.is_empty() {
        words.push(join(s.subtypes.clone(), "or"));
    }
    words.extend(adjectives.iter().cloned());
    if !s.types.is_empty() {
        words.push(types(&s.types, "or"));
    }
    words.push("card".into());
    words.join(" ") + of_chosen(s, false)
}

/// A discard (CR 701.9b, D-117): chosen by the player, by another player from the hand they
/// reveal or look at, or at random.
fn discard_text(
    mode: &Mode,
    who: PlayerRef,
    a: &Amount,
    cards: &[Selector],
    by: Picker,
    shown: HandShown,
) -> String {
    let plural = who == PlayerRef::YouAndAttackedPlayers;
    let who = player(mode, who);
    let you = who == "you";
    let their = if you { "your" } else { "their" };
    let what = quantity(a, &card_list(cards, false), &card_list(cards, true));
    let discard = verb(&who, "discard", if plural { "discard" } else { "discards" });
    let reveals = format!("{} {their} hand", verb(&who, "reveal", "reveals"));
    match by {
        Picker::Owner => match shown {
            HandShown::No => format!("{discard} {what}"),
            _ => format!(
                "{reveals} and {} {what}",
                if you { "discard" } else { "discards" }
            ),
        },
        Picker::DefendingPlayer => format!("defending player chooses {what}. {discard} that card"),
        Picker::Random => format!("{discard} {what} at random"),
        Picker::Player(c) => {
            let chooser = player(mode, c);
            let that = if *a == Amount::Fixed(1) {
                "that card"
            } else {
                "those cards"
            };
            let choose = verb(&chooser, "choose", "chooses");
            let first = match shown {
                // "Target player reveals their hand. You choose a nonland card from it."
                HandShown::Revealed => format!(
                    "{reveals}. {} {what} from it",
                    capitalize(&format!(
                        "{chooser} {}",
                        if chooser == "you" {
                            "choose"
                        } else {
                            "chooses"
                        }
                    ))
                ),
                // "Look at target player's hand and choose X cards from it."
                HandShown::LookedAt => format!(
                    "{} at {} hand and {} {what} from it",
                    verb(&chooser, "look", "looks"),
                    possessive(&who),
                    if chooser == "you" {
                        "choose"
                    } else {
                        "chooses"
                    }
                ),
                HandShown::No => format!("{choose} {what} from {} hand", possessive(&who)),
            };
            let then = if you {
                format!("You discard {that}")
            } else {
                format!("That player discards {that}")
            };
            format!("{first}. {then}")
        }
    }
}

/// Cards taken out of a player's zone by someone else, or at random (D-117): "target
/// opponent reveals their hand. You choose a nonland card from it and exile that card",
/// "search target player's library for a card and exile it. Then that player shuffles",
/// "put a Zombie card at random from your graveyard into your hand".
#[allow(clippy::too_many_arguments)]
fn others_cards_text(
    mode: &Mode,
    who: PlayerRef,
    from: CardZone,
    cards: &[Selector],
    count: &Amount,
    must: bool,
    to: CardDest,
    shuffle: bool,
    by: Picker,
    shown: HandShown,
    reveal: bool,
    gain_control: bool,
) -> String {
    let who = player(mode, who);
    let you = who == "you";
    let their = if you { "your" } else { "their" };
    let whose = if you { "your" } else { "that player's" };
    let one = *count == Amount::Fixed(1);
    let what = quantity(count, &card_list(cards, false), &card_list(cards, true));
    let it = if one { "it" } else { "them" };
    let that = if one { "that card" } else { "those cards" };
    let zone = match from {
        CardZone::Library => "library",
        CardZone::Hand => "hand",
        CardZone::Graveyard => "graveyard",
        CardZone::Battlefield => "battlefield",
        CardZone::Command => "command zone",
        CardZone::Exile => "exile",
    };
    // "exile it", "put it into your hand", "put them on top of that player's library in
    // any order" (the player who chose them orders them).
    let put = |thing: &str| match to {
        CardDest::Exile => format!("exile {thing}"),
        CardDest::LibraryTop | CardDest::LibraryBottom if !one => {
            format!("put {thing} {} in any order", dest(to, whose))
        }
        to => format!("put {thing} {}", dest(to, whose)),
    };
    let mut out = match by {
        // Their own hand, revealed first; they choose.
        Picker::Owner => {
            let rest = if must {
                put(&format!("{what} from it"))
            } else {
                format!("may {}", put(&format!("{what} from it")))
            };
            format!(
                "{} {their} hand. {}",
                verb(&who, "reveal", "reveals"),
                capitalize(&lead(&who, &rest))
            )
        }
        Picker::DefendingPlayer => format!(
            "defending player chooses {what} from {their} {zone}. {}",
            put(that)
        ),
        Picker::Random => match to {
            CardDest::Exile if from == CardZone::Hand && who == "its controller" => {
                format!("{who} exiles {what} at random from their hand")
            }
            CardDest::Exile => format!("exile {what} at random from {} {zone}", possessive(&who)),
            to => format!(
                "put {what} at random from {} {zone} {}",
                possessive(&who),
                dest(to, whose)
            ),
        },
        Picker::Player(c) => {
            let chooser = player(mode, c);
            let me = chooser == "you";
            let s = |base: &str| {
                if me {
                    base.to_string()
                } else {
                    format!("{base}s")
                }
            };
            let lead_cap = |rest: &str| {
                if me {
                    format!("You {rest}")
                } else {
                    capitalize(&format!("{chooser} {rest}"))
                }
            };
            let pick = if must {
                format!("{} {what} from it and {}", s("choose"), put(that))
            } else {
                format!("may {}", put(&format!("{what} from it")))
            };
            match (from, shown) {
                (CardZone::Library, _) => {
                    // A stated quality needn't be found (CR 701.23b): "for an artifact card".
                    let what = if must || one {
                        what.clone()
                    } else {
                        format!("up to {what}")
                    };
                    format!(
                        "{} {} library for {what} and {}{}",
                        lead(&chooser, &s("search")),
                        possessive(&who),
                        put(it),
                        if gain_control {
                            " under your control"
                        } else {
                            ""
                        }
                    )
                }
                (_, HandShown::Revealed) => format!(
                    "{} {their} hand. {}",
                    verb(&who, "reveal", "reveals"),
                    lead_cap(&pick)
                ),
                (_, HandShown::LookedAt) => format!(
                    "{} at {} {zone}. {}",
                    lead(&chooser, &s("look")),
                    possessive(&who),
                    lead_cap(&pick)
                ),
                (_, HandShown::No) => format!(
                    "{} {what} from {} {zone} and {}",
                    lead(&chooser, &s("choose")),
                    possessive(&who),
                    put(that)
                ),
            }
        }
    };
    // CR 701.20a: the chosen cards are shown on their way to a hidden zone.
    if reveal {
        out.push_str(" (revealed)");
    }
    if shuffle {
        out.push_str(if you {
            ". Then shuffle"
        } else {
            ". Then that player shuffles"
        });
    }
    out
}

fn capitalize(s: &str) -> String {
    let mut chars = s.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().chain(chars).collect(),
        None => String::new(),
    }
}

/// A cost as a client shows it: "{2}", "Pay 3 life", "Discard a card".
pub fn cost_text(c: &Cost) -> String {
    cost(c)
}

/// An instruction for a payment button or a mandatory additional cost.
pub fn payment_text(c: &Cost) -> String {
    if c.mana.is_some() && !c.waterbend {
        format!("Pay {}", cost(c))
    } else {
        cost(c)
    }
}

fn cost(c: &Cost) -> String {
    cost_parts(c).join(", ")
}

/// D-2527. Validate the subject as well as the minimum when matching
/// a printed keyword. Other kinds of variable groups remain unsupported.
pub fn craft_minimum_keyword(ch: &crate::CostChoice) -> Option<String> {
    let materials = craft_minimum_materials(ch)?;
    Some(format!("Craft with {} or more {materials}", num(ch.count)))
}

fn craft_minimum_materials(ch: &crate::CostChoice) -> Option<String> {
    if ch.count == 0 {
        return None;
    }
    let [what] = ch.what.as_slice() else {
        return None;
    };
    let materials = if *what == Selector::nonland_with_activation() {
        "nonlands with activated abilities".to_string()
    } else {
        let [kind] = what.types.as_slice() else {
            return None;
        };
        if matches!(
            kind,
            CardType::Instant | CardType::Sorcery | CardType::Kindred
        ) || *what
            != (Selector {
                types: alloc::vec![*kind],
                other: true,
                ..Selector::default()
            })
        {
            return None;
        }
        format!("{}s", card_type(*kind))
    };
    Some(materials)
}

/// CR 702.167b. The same type applies to both card and permanent.
pub fn craft_keyword(ch: &crate::CostChoice) -> Option<String> {
    let [s] = ch.what.as_slice() else { return None };
    if ch.count == 0
        || *s
            != (Selector {
                other: true,
                types: s.types.clone(),
                subtypes: s.subtypes.clone(),
                ..Selector::default()
            })
    {
        return None;
    }
    let kind = match (s.types.as_slice(), s.subtypes.as_slice()) {
        ([t], []) => card_type(*t),
        ([], [t]) if !t.is_empty() => t.as_str(),
        _ => return None,
    };
    Some(if ch.count == 1 {
        format!("Craft with {kind}")
    } else {
        format!("Craft with {} {kind}s", number_word(ch.count))
    })
}

fn shared_keyword_names(listed: &[crate::SharedKeyword]) -> Vec<String> {
    use crate::SharedKeyword as K;
    listed
        .iter()
        .map(|k| match k {
            K::Exact(k) => lower_first(&keyword(*k)),
            K::Hexproof => "hexproof".into(),
            K::Landwalk => "landwalk".into(),
            K::Protection => "protection".into(),
        })
        .collect()
}

fn hand_count_phrase(cmp: Cmp, n: u32) -> Option<String> {
    Some(match (cmp, n) {
        (Cmp::AtMost, _) | (Cmp::Exactly, 0) => hand_limit_phrase(n),
        (Cmp::AtLeast, _) => format!("{} or more cards", num(n)),
        (Cmp::Exactly, 1) => "exactly one card".into(),
        (Cmp::Exactly, _) => format!("exactly {} cards", num(n)),
        (Cmp::Not, _) => return None,
    })
}

fn hand_limit_phrase(n: u32) -> String {
    if n == 0 {
        "no cards".into()
    } else {
        format!("{} or fewer cards", num(n))
    }
}

/// A card in a hand by what is asked of it: "a green card", "a nonland card", "an Island
/// card".
fn hand_card_noun(s: &Selector) -> String {
    let mut words: Vec<String> = s
        .supertypes
        .iter()
        .map(|&ty| supertype(ty).to_string())
        .collect();
    if let Some(n) = s.color_count {
        words.push(color_count(n).to_string());
    }
    if s.not_colors.len() == 5 {
        words.push("colorless".to_string());
    } else {
        for c in &s.not_colors {
            words.push(format!("non{}", color(*c)));
        }
    }
    if !s.colors.is_empty() {
        words.push(join(
            s.colors.iter().map(|c| color(*c).to_string()).collect(),
            "or",
        ));
    }
    words.push(card_noun(s));
    words.join(" ")
}

/// What counters a player can remove for an ability or spell.
pub fn counter_payment(pay: &crate::CounterCost) -> String {
    counter_price(
        Amount::Fixed(pay.count),
        pay.kind,
        pay.permanents.as_deref(),
    )
}

fn counter_price(
    n: Amount,
    kind: Option<crate::CounterKind>,
    permanents: Option<&[Selector]>,
) -> String {
    let many = n != Amount::Fixed(1);
    let what = match kind {
        Some(k) => counters_phrase(&n, k),
        None => quantity(&n, "counter", "counters"),
    };
    let from = if let Some(sels) = permanents {
        let kinds = join(sels.iter().map(|s| selector(s, many)).collect(), "or");
        let group = if many {
            format!("among {kinds}")
        } else {
            with_article(&kinds)
        };
        format!("{group} you control")
    } else {
        "this permanent".into()
    };
    format!("{what} from {from}")
}

/// The parts of a cost, each as an instruction ("Sacrifice a creature", "Pay 2 life").
fn cost_parts(c: &Cost) -> Vec<String> {
    let mut parts = Vec::new();
    if let Some(m) = &c.mana {
        parts.push(if c.waterbend {
            format!("Waterbend {}", m.to_text())
        } else {
            m.to_text()
        });
    }
    if c.tap {
        parts.push("{T}".to_string());
    }
    if c.forage {
        parts.push("Forage".into());
    }
    if let Some(kind) = c.choose_permanent {
        parts.push(format!("Choose {} you control", with_article(kind.name())));
    }
    if let Some(kind) = c.behold_exile {
        parts.push(format!("Behold {} and exile it", with_article(kind.name())));
    }
    if let Some(n) = c.blight {
        parts.push(format!("Blight {n}"));
    }
    if c.opponent_gains_life > 0 {
        parts.push(format!(
            "Have an opponent gain {} life",
            c.opponent_gains_life
        ));
    }
    if let Some(cost) = c.untap {
        use crate::UntapCost;
        parts.push(match cost {
            UntapCost::Symbol => "{Q}".into(),
            UntapCost::Creatures(1) => "Untap a tapped creature you control".into(),
            UntapCost::Creatures(n) => format!("Untap {} tapped creatures you control", num(n)),
        });
    }
    if c.mill > 0 {
        parts.push(if c.mill == 1 {
            "Mill a card".to_string()
        } else {
            format!("Mill {} cards", num(c.mill))
        });
    }
    if let Some(pay) = &c.remove_any {
        parts.push(format!("Remove {}", counter_payment(pay)));
    }
    if c.exert_self {
        parts.push("Exert this permanent".to_string());
    }
    if c.discard_hand {
        parts.push("Discard your hand".to_string());
    }
    if c.unattach_self {
        parts.push("Unattach this Equipment".to_string());
    }
    if let Some((kind, n)) = c.add_counters {
        parts.push(format!(
            "Put {} on this permanent",
            counters_phrase(&Amount::Fixed(n), kind)
        ));
    }
    if let Some(kind) = c.remove_all_counters {
        parts.push(format!(
            "Remove all {} counters from this permanent",
            counter(kind)
        ));
    }
    if let Some((kind, n)) = c.remove_counters {
        parts.push(format!(
            "Remove {} from this permanent",
            counters_phrase(&Amount::Fixed(n), kind)
        ));
    }
    if let Some(kind) = c.remove_x_counters {
        parts.push(format!(
            "Remove {} from this permanent",
            counters_phrase(&Amount::X, kind)
        ));
    }
    // A source paying both costs must still exist to remove counters.
    if c.sacrifice_grantor {
        parts.push("Sacrifice this Equipment".to_string());
    }
    if c.sacrifice_self {
        parts.push("Sacrifice this permanent".to_string());
    }
    let chosen = |c: &crate::CostChoice, cards: bool| {
        let what: Vec<String> = c
            .what
            .iter()
            .map(|s| {
                if cards {
                    card_noun(s)
                } else {
                    selector(s, c.count != 1)
                }
            })
            .collect();
        if c.count == 1 {
            with_article(&join(what, "or"))
        } else if cards {
            // "two creature cards", "two creature cards or land cards".
            let what = c
                .what
                .iter()
                .map(|s| format!("{}s", card_noun(s)))
                .collect();
            format!("{} {}", num(c.count), join(what, "or"))
        } else {
            format!("{} {}", num(c.count), join(what, "or"))
        }
    };
    if let Some(v) = c.choice_x.as_deref() {
        use crate::ActivationChoice;
        let text = match v {
            ActivationChoice::Sacrifice(what) => format!(
                "Sacrifice X {}",
                join(what.iter().map(|s| selector(s, true)).collect(), "or")
            ),
            ActivationChoice::Energy => "Pay X {E}".into(),
            ActivationChoice::BlightUpToToughness => "Blight X. X can't be greater than the greatest toughness among creatures you control".into(),
            ActivationChoice::RemoveAmong(kind,what) => format!(
                "Remove {}",counter_price(Amount::X,Some(*kind),Some(what))
            ),
            ActivationChoice::RemoveFromOne(what) => format!(
                "Remove X counters from {} you control",
                chosen(
                    &crate::CostChoice {
                        count: 1,
                        what: what.clone()
                    },
                    false
                )
            ),
            ActivationChoice::DiscardManaValue => "Discard a card with mana value X".into(),
            ActivationChoice::SacrificeOtherCreatureManaValue=>"Sacrifice another creature with mana value X".into(),
            ActivationChoice::Discard(what) => format!(
                "Discard X {}",
                join(
                    what.iter().map(|s| format!("{}s", card_noun(s))).collect(),
                    "or"
                )
            ),
            ActivationChoice::Tap(what) => {
                let kinds = what
                    .iter()
                    .map(|s| {
                        let mut s = s.clone();
                        s.controller = Who::You;
                        selector(&s, true)
                    })
                    .collect();
                format!("Tap X untapped {}", join(kinds, "or"))
            }
        };
        parts.push(text);
    }
    if let Some(s) = &c.sacrifice {
        if let Some(first) = &c.paired_sacrifice {
            parts.push(format!(
                "Sacrifice {} and {}",
                chosen(first, false),
                chosen(s, false)
            ));
        } else if c.distinct_sacrifice_names {
            parts.push(format!(
                "Sacrifice {} with different names",
                chosen(s, false)
            ));
        } else {
            parts.push(format!("Sacrifice {}", chosen(s, false)));
        }
    }
    if let Some(d) = &c.discard
        && !c.discard_random
    {
        let rest = if c.discard_another {
            " and another card"
        } else {
            ""
        };
        parts.push(format!("Discard {}{rest}", chosen(d, true)));
    }
    if c.life > 0 {
        parts.push(format!("Pay {} life", c.life));
    }
    if c.life_x {
        parts.push("Pay X life".to_string());
    }
    if let Some(price) = c.life_by {
        use crate::LifePrice;
        parts.push(match price {
            LifePrice::CommanderColors => {
                "Pay life equal to the number of colors in your commanders' color identity".into()
            }
            LifePrice::HalfRoundedUp => "Pay half your life, rounded up".into(),
            LifePrice::PerCounter { kind, each } => format!(
                "Pay {each} life for each {} counter on this permanent",
                counter(kind)
            ),
        });
    }
    // CR 107.14: "Pay {E}{E}".
    if c.energy > 0 {
        parts.push(format!("Pay {}", "{E}".repeat(c.energy as usize)));
    }
    if c.discard_self {
        parts.push("Discard this card".to_string());
    }
    if c.exile_self {
        parts.push("Exile this card from your graveyard".to_string());
    }
    if c.bottom_this_permanent {
        parts.push("Put this permanent on the bottom of its owner's library".to_string());
    }
    if c.return_this_permanent {
        parts.push("Return this permanent to its owner's hand".to_string());
    }
    if c.exile_this_permanent
        && let Some(ch) = &c.exile_permanents
        && ch.what.iter().all(|s| s.other)
    {
        let many = ch.count > 1;
        let kinds = ch
            .what
            .iter()
            .map(|s| {
                selector(
                    &Selector {
                        other: false,
                        controller: Who::Any,
                        ..s.clone()
                    },
                    many,
                )
            })
            .collect();
        let count = if many {
            format!("{} other", num(ch.count))
        } else {
            "another".into()
        };
        let nouns = join(kinds, if many { "and/or" } else { "or" });
        parts.push(format!(
            "Exile this permanent and {count} {nouns} you control"
        ));
    } else if c.exile_this_permanent {
        parts.push("Exile this permanent".to_string());
    } else if let Some(ch) = &c.exile_permanents {
        let mut owned = ch.clone();
        for s in &mut owned.what {
            s.controller = Who::You;
        }
        parts.push(format!("Exile {}", chosen(&owned, false)));
    }
    if c.process_linked_creature {
        parts.push(
            "Put a creature card exiled with this permanent into its owner's graveyard".into(),
        );
    }
    if let Some(exile) = &c.exile_from_graveyard {
        use crate::GraveyardExile;
        match exile {
            GraveyardExile::Evidence(n) => parts.push(format!("Collect evidence {n}")),
            GraveyardExile::Historic(n) => parts.push(format!("Exile any number of historic cards from your graveyard with total mana value {n} or greater")),
            GraveyardExile::All => parts.push("Exile all cards from your graveyard".to_string()),
            GraveyardExile::DyingSource => parts.push("Exile it".to_string()),
            GraveyardExile::CraftAtLeast(ch) => {
                let materials = craft_minimum_materials(ch).unwrap_or_else(|| "materials".into());
                parts.push(format!("Exile {} or more other {materials} from among permanents you control and cards in your graveyard", num(ch.count)));
            }
            GraveyardExile::Craft(ch) => {
                let s = &ch.what[0];
                let noun = selector(
                    &Selector {
                        other: false,
                        ..s.clone()
                    },
                    false,
                );
                let card = hand_card_noun(s);
                parts.push(if ch.count == 1 {
                    format!("Exile another {noun} you control or {} from your graveyard", with_article(&card))
                } else {
                    format!("Exile {} objects from among other {noun}s you control and {card}s in your graveyard", number_word(ch.count))
                });
            }
            GraveyardExile::Cards(crate::CostChoice { what, .. }) | GraveyardExile::X(what) => {
                let (one, count) = match exile {
                    GraveyardExile::Cards(ch) if ch.count == 1 => (true, String::new()),
                    GraveyardExile::Cards(ch) => (false, format!("{} ", number_word(ch.count))),
                    _ => (false, "X ".to_string()),
                };
                let nouns = what
                    .iter()
                    .map(|s| {
                        let noun = hand_card_noun(s);
                        match (one, s.other) {
                            (true, true) => format!("another {noun}"),
                            (true, false) => with_article(&noun),
                            (false, true) => format!("other {noun}s"),
                            (false, false) => format!("{noun}s"),
                        }
                    })
                    .collect();
                parts.push(format!(
                    "Exile {count}{} from your graveyard",
                    join(nouns, "or")
                ));
            }
        }
    }
    if let Some(ch) = &c.reveal_from_hand {
        let what = join(ch.what.iter().map(hand_card_noun).collect(), "or");
        parts.push(format!("Reveal {} from your hand", with_article(&what)));
    }
    if let Some(e) = &c.exile_from_hand {
        let what = join(e.what.iter().map(hand_card_noun).collect(), "or");
        parts.push(if e.count == 1 {
            format!("Exile {} from your hand", with_article(&what))
        } else {
            format!("Exile {} {what}s from your hand", number_word(e.count))
        });
    }
    if let Some(required) = c
        .tap_others
        .as_ref()
        .and_then(|t| t.enchanted_creature_color())
    {
        parts.push(format!("Tap the enchanted {} creature", color(required)));
    } else if let Some(t) = &c.tap_others {
        // "Tap another untapped Citizen you control".
        let other = t.what.iter().all(|s| s.other);
        let what: Vec<String> = t
            .what
            .iter()
            .map(|s| {
                let mut s = s.clone();
                s.controller = Who::You;
                s.other = false;
                selector(&s, t.count != 1)
            })
            .collect();
        let what = join(what, "or");
        parts.push(match (t.count, other) {
            (1, false) => format!("Tap an untapped {what}"),
            (1, true) => format!("Tap another untapped {what}"),
            (n, false) => format!("Tap {} untapped {what}", num(n)),
            (n, true) => format!("Tap {} other untapped {what}", num(n)),
        });
    }
    if let Some(n) = c.crew.or(c.saddle) {
        parts.push(format!(
            "Tap any number of other untapped creatures you control with total power {n} or greater"
        ));
    }
    if let Some(r) = &c.return_to_hand {
        let mut what: Vec<String> = Vec::new();
        for s in &r.what {
            let mut s = s.clone();
            s.controller = Who::You;
            what.push(selector(&s, r.count != 1));
        }
        let what = join(what, "or");
        parts.push(if r.count == 1 {
            format!("Return {} to its owner's hand", with_article(&what))
        } else {
            format!(
                "Return {} {what} to their owner's hand",
                number_word(r.count)
            )
        });
    }
    // CR 601.2h. These are paid last.
    if let Some(d) = &c.discard
        && c.discard_random
    {
        parts.push(format!("Discard {} at random", chosen(d, true)));
    }
    parts
}

/// A cost as words inside a sentence: "pay {U}", "exile a green card from your hand",
/// "pay {1} and return a basic land you control to its owner's hand".
fn cost_words(c: &Cost) -> String {
    let mut parts = Vec::new();
    if let Some(m) = &c.mana {
        parts.push(format!(
            "{} {}",
            if c.waterbend { "waterbend" } else { "pay" },
            m.to_text()
        ));
    }
    let rest = Cost {
        mana: None,
        ..c.clone()
    };
    for p in cost_parts(&rest) {
        let mut chars = p.chars();
        let first: String = chars
            .next()
            .into_iter()
            .flat_map(|c| c.to_lowercase())
            .collect();
        parts.push(first + chars.as_str());
    }
    join(parts, "and")
}

/// "Flashback {2}{R}", "Evoke—Exile a white card from your hand".
fn keyword_cost(name: &str, c: &Cost) -> String {
    let rest = Cost {
        mana: None,
        ..c.clone()
    };
    match (&c.mana, rest == Cost::default()) {
        (Some(m), true) => format!("{name} {}", m.to_text()),
        (None, true) => format!("{name} {{0}}"),
        // "Flashback—{1}{G}, Pay 3 life", "Evoke—Exile a white card from your hand".
        _ => format!("{name}\u{2014}{}", cost(c)),
    }
}

fn alt_cost(a: &crate::AltCost, def: &crate::CardDef) -> String {
    match &a.kind {
        crate::AltKind::PermanentEnergyPrice => format!("You may pay {} energy counters rather than pay the mana cost for permanent spells you cast.", a.cost.energy),
        crate::AltKind::FixedSpellPrice => format!("You may cast spells by paying {} instead of their mana costs.", cost(&a.cost)),
        crate::AltKind::LimitedPrice(price)=>{
            use crate::LimitedPrice::*;
            let when=if price.your_turn(){"Once during each of your turns"}else{"Once each turn"};
            let zero=|spell:&str|format!("{when}, you may pay {{0}} rather than pay the mana cost for {spell}.");
            let cast=|spell:&str|format!("{when}, you may cast {spell} without paying its mana cost.");
            let life=|spell:&str|format!("{when}, you may cast {spell} by paying life equal to its mana value rather than paying its mana cost.");
            match price{
                TimeCounters=>zero("a spell you cast with mana value X or less, where X is the number of time counters on this permanent"),
                ColorlessInHand=>zero("a colorless spell that you cast from your hand"),
                NotOwned{max}=>zero(&format!("a spell you cast that you don't own with mana value {max} or less")),
                Exile{creatures,..}=>zero(if *creatures{"a creature spell you cast from exile"}else{"a spell you cast from exile"}),
                HandOrTop=>cast("a spell from your hand or the top of your library"),
                HandInstantOrSorcery=>cast("an instant or sorcery spell from your hand"),
                HandNoncreatureOr(kind)=>cast(&format!("a noncreature or {} spell from your hand",kind.name())),
                LifeFromHand=>life("a spell from your hand"),
                LifeForEnchantment=>life("an enchantment spell"),
                LinkedThisTurn(a, b) => cast(&format!(
                    "a spell with mana value less than or equal to the number of {} and {} you control from among cards exiled with this permanent this turn",
                    pluralize(a.name()), pluralize(b.name())
                )),
            }
        }
        crate::AltKind::ExileChoice(crate::ExileChoice::Life)=>"You may play one of those cards (paying life equal to a spell's mana value instead of its mana cost).".into(),
        crate::AltKind::ExileChoice(crate::ExileChoice::SpellType(kind))=>format!("You may cast one {} spell from those cards without paying its mana cost.",card_type(*kind)),
        crate::AltKind::ExileChoice(crate::ExileChoice::LinkedCard)=>"You may play one card exiled with this permanent without paying its mana cost.".into(),
        crate::AltKind::ExileChoice(crate::ExileChoice::LinkedSpell)=>"You may cast one spell from cards exiled with this permanent without paying its mana cost.".into(),
        crate::AltKind::ExileChoice(crate::ExileChoice::Free)=>"You may play one of those cards without paying its mana cost.".into(),
        crate::AltKind::LinkedExileLife=>"During your turn, you may play cards exiled with this permanent. If you cast a spell this way, pay life equal to its mana value rather than pay its mana cost.".into(),
        crate::AltKind::ResolvingLife=>"Pay life equal to the spell's mana value instead of its mana cost.".into(),
        crate::AltKind::LibraryTopLife=>"You may play the top card of your library. To cast a spell this way, pay life equal to its mana value instead of paying its mana cost.".into(),
        crate::AltKind::WithoutManaCost(crate::FreeCast::NextCreature([a,b])) =>
            format!("You may cast your next {} or {} creature spell without paying its mana cost.",color(*a),color(*b)),
        crate::AltKind::WithoutManaCost(crate::FreeCast::CreatureSubtype(kind)) =>
            format!("You may pay {{0}} rather than pay the mana cost for {} creature spells you cast.",kind.name()),
        crate::AltKind::WithoutManaCost(crate::FreeCast::Subtype(kind)) =>
            format!("You may cast {} spells without paying their mana costs.",kind.name()),
        crate::AltKind::WithoutManaCost(crate::FreeCast::Hand) =>
            "You may cast spells from your hand without paying their mana costs.".into(),
        crate::AltKind::WithoutManaCost(crate::FreeCast::ExileOwnedOrLesser) =>
            "You may play the card you own exiled this way and any other card exiled this way with lesser mana value than it without paying their mana costs.".into(),
        crate::AltKind::WithoutManaCost(crate::FreeCast::ExileArtifactSubtype(kind)) =>
            format!("You may cast {} spells this way without paying their mana costs.",kind.name()),
        crate::AltKind::WithoutManaCost(crate::FreeCast::ExileInstantSorcery) =>
            "You may cast instant and sorcery spells from among those cards without paying their mana costs.".into(),
        crate::AltKind::WithoutManaCost(crate::FreeCast::Exile { lands }) => {
            let action = if *lands { "play" } else { "cast" };
            format!("You may {action} those cards without paying their mana costs.")
        }
        crate::AltKind::Rather => {
            let free = a.cost == Cost::default();
            let text = if free {
                "you may cast this spell without paying its mana cost".to_string()
            } else {
                format!(
                    "you may {} rather than pay this spell's mana cost",
                    cost_words(&a.cost)
                )
            };
            match &a.only_if {
                Some(c) => format!("{}, {text}.", capitalize(&condition(c))),
                None => format!("{}.", capitalize(&text)),
            }
        }
        // "The flashback cost is equal to that card's mana cost" (CR 702.1b).
        crate::AltKind::Flashback if a.own_mana => {
            "Flashback (the flashback cost is equal to its mana cost)".to_string()
        }
        crate::AltKind::Flashback => keyword_cost("Flashback", &a.cost),
        crate::AltKind::CommanderReducedFlashback => format!(
            "{}. This spell costs {{X}} less to cast this way, where X is {}.",
            keyword_cost("Flashback", &a.cost),
            amount(&Amount::GreatestCommanderInPlayOrCommand)
        ),
        crate::AltKind::Mayhem if a.own_mana => {
            "Mayhem (the mayhem cost is equal to its mana cost)".to_string()
        }
        crate::AltKind::Mayhem => keyword_cost("Mayhem", &a.cost),
        crate::AltKind::Mutate => format!("{} (For this cost, merge it over or under target non-Human creature with the same owner as this spell. Use the top creature with all abilities from below.)",keyword_cost("Mutate",&a.cost)),
        crate::AltKind::Bestow{..}=>format!("{} (For this cost, cast it as an Aura with enchant creature. If its target is illegal as it resolves or it becomes unattached, it becomes a creature.)",keyword_cost("Bestow",&a.cost)),
        crate::AltKind::Sneak=>format!(
            "Sneak {} (During your declare blockers step, you may cast this spell for this cost any time you could cast an instant if you also return an unblocked attacker you control to its owner's hand. A permanent cast this way enters tapped and attacking the same defender.)",
            a.cost.mana.as_ref().map(|m|m.to_text()).unwrap_or_default()
        ),
        crate::AltKind::Emerge(quality) => {
            let (name, what) = if *quality == crate::CardType::Artifact {
                ("Emerge from artifact","an artifact")
            } else {
                ("Emerge","a creature")
            };
            format!("{} (You may cast this spell by sacrificing {what} and paying the emerge cost reduced by its mana value.)",keyword_cost(name,&a.cost))
        }
        crate::AltKind::WebSlinging=>format!(
            "Web-slinging {} (You may cast this spell for this cost if you also return a tapped creature you control to its owner's hand.)",
            a.cost.mana.as_ref().map(|m|m.to_text()).unwrap_or_default()
        ),
        crate::AltKind::Spectacle=>keyword_cost("Spectacle",&a.cost),
        crate::AltKind::Prowl(grant) => {
            let keyword = match grant {
                Some(kind) => format!("{} spells you cast have prowl {}.", kind.name(), cost(&a.cost)),
                None => keyword_cost("Prowl", &a.cost),
            };
            format!("{keyword} (You may pay a spell's prowl cost if a source you controlled with any of that spell's creature types dealt combat damage to a player this turn.)")
        }
        crate::AltKind::Freerunning=>format!(
            "{} (You may cast this spell for its freerunning cost if you dealt combat damage to a player this turn with an Assassin or commander.)",
            keyword_cost("Freerunning", &a.cost)
        ),
        crate::AltKind::Harmonize=>keyword_cost("Harmonize",&a.cost),
        crate::AltKind::GraveyardExile { others } => {
            let cards=quantity(&Amount::Fixed(*others),"other card","other cards");
            format!("You may cast this card from your graveyard by paying {} and exiling {cards} from your graveyard rather than paying its mana cost.",cost(&a.cost))
        }
        crate::AltKind::Escape { others } => {
            let cards = quantity(&Amount::Fixed(*others), "other card", "other cards");
            if a.own_mana {
                format!("Escape (the escape cost is its mana cost plus exile {cards} from your graveyard)")
            } else {
                format!("Escape—{}, Exile {cards} from your graveyard.", cost(&a.cost))
            }
        }
        crate::AltKind::ReducedMiracle { reduction, .. } => format!("Miracle—its mana cost reduced by {{{reduction}}}"),
        crate::AltKind::Miracle { .. } => format!(
            "{} (You may reveal this card as you draw it if it's the first card you've drawn this turn. When you do, you may cast it for its miracle cost.)",
            keyword_cost("Miracle",&a.cost)
        ),
        crate::AltKind::Madness { .. } => format!(
            "{} (If you discard this card, discard it into exile. When you do, cast it for its madness cost or put it into your graveyard.)",
            keyword_cost("Madness", &a.cost)
        ),
        crate::AltKind::MoreThanMeetsTheEye => format!(
            "{} (You may cast this card converted for this cost.)",
            keyword_cost("More Than Meets the Eye", &a.cost)
        ),
        crate::AltKind::Disturb => format!(
            "{} (You may cast this card transformed from your graveyard for its disturb cost.)",
            keyword_cost("Disturb", &a.cost)
        ),
        crate::AltKind::Foretell => format!(
            "{} (During your turn, you may pay {{2}} and exile this card from your hand face down. Cast it on a later turn for its foretell cost.)",
            keyword_cost("Foretell", &a.cost)
        ),
        crate::AltKind::Plot { mana } => format!(
            "Plot {} (Exile this card from your hand and pay its plot cost. On a later turn, you may cast it without paying its mana cost. Plot and cast this way only as a sorcery.)",
            mana.to_text()
        ),
        crate::AltKind::Warp { .. } => format!(
            "{} (You may cast this card from your {} for its warp cost. If you do, exile the permanent it becomes at the beginning of the next end step. Its owner may cast it from exile after that turn.)",
            keyword_cost("Warp", &a.cost),
            if def.abilities.contains(&AbilityDef::GraveyardWarp) { "hand or graveyard" } else { "hand" }
        ),
        crate::AltKind::Evoke => keyword_cost("Evoke", &a.cost),
        crate::AltKind::GrantedBlitz{..}=>"Blitz (pay this spell's mana cost)".into(),
        crate::AltKind::Blitz { .. } => format!(
            "{} (If cast this way, sacrifice the permanent at the beginning of the next end step.)",
            keyword_cost("Blitz", &a.cost)
        ),
        crate::AltKind::Impending{time}=>format!("Impending {time}—{}",cost(&a.cost)),
        crate::AltKind::Dash { .. } => format!(
            "{} (If cast this way, return the permanent to its owner's hand at the beginning of the next end step.)",
            keyword_cost("Dash", &a.cost)
        ),
        crate::AltKind::Overload(_) => keyword_cost("Overload", &a.cost),
        crate::AltKind::Cleave(changed) => format!("{} (For this cost, use the following instructions instead.) {}",keyword_cost("Cleave",&a.cost),body(changed)),
    }
}

fn who_possessive(w: Who) -> &'static str {
    match w {
        Who::Any => "each player's",
        Who::You => "your",
        Who::Opponent => "each opponent's",
    }
}

fn obj_filter(f: &ObjFilter) -> String {
    match f {
        ObjFilter::This => "this permanent".into(),
        ObjFilter::Matching(s) => {
            let text = selector(s, false);
            if s.other { text } else { with_article(&text) }
        }
        ObjFilter::ThisOr(s)
            if s.attachment == Some(crate::AttachmentFilter::Host)
                && *f == ObjFilter::this_or_equipped() =>
        {
            "this permanent or the equipped creature".into()
        }
        ObjFilter::ThisOr(s) => format!("this permanent or another {}", selector(s, false)),
        ObjFilter::ThisMatchingOr { this, other } => format!(
            "this {} or {}",
            selector(this, false),
            with_article(&selector(other, false))
        ),
        ObjFilter::AnyOf(choices) => join(
            choices
                .iter()
                .map(|s| {
                    let text = selector(s, false);
                    if s.other { text } else { with_article(&text) }
                })
                .collect(),
            "or",
        ),
        ObjFilter::Host => "enchanted or equipped permanent".into(),
        ObjFilter::Remembered => "that permanent".into(),
        ObjFilter::ThisMatching(s) => format!("this {}", selector(s, false)),
    }
}

/// What "when this permanent enters" adds for [`ObjFilter::ThisMatching`] (D-111): "
/// untapped" (part of the event), then ", if you cast it" / ", if it isn't a token" (what it
/// is; card-db allows nothing else there).
fn this_entering(s: &Selector) -> String {
    let mut text = String::new();
    if s.tapped == Some(false) {
        text.push_str(" untapped");
    }
    let mut ifs = Vec::new();
    if let Some(t) = s.cast {
        let from = match t.from {
            None => String::new(),
            Some(z) => format!(" from your {}", affect_zone_noun(z)),
        };
        ifs.push(match (t.by, t.negated) {
            (Who::You, false) => format!("you cast it{from}"),
            (Who::You, true) => format!("you didn't cast it{from}"),
            (Who::Opponent, false) => format!("an opponent cast it{from}"),
            (Who::Opponent, true) => format!("no opponent cast it{from}"),
            (Who::Any, false) => format!("it was cast{from}"),
            (Who::Any, true) => format!("it wasn't cast{from}"),
        });
    }
    if s.token == Some(false) {
        ifs.push("it isn't a token".to_string());
    }
    if !ifs.is_empty() {
        text.push_str(", if ");
        text.push_str(&join(ifs, "and"));
    }
    text
}

fn origin_words(origin: crate::CastOrigin) -> &'static str {
    use crate::CastOrigin::*;
    match origin {
        YourGraveyard => "your graveyard",
        Exile => "exile",
        YourGraveyardOrExile => "your graveyard or from exile",
        OutsideYourHand => "anywhere other than your hand",
    }
}

fn cast_origin(test: crate::CastTest) -> String {
    match test.from {
        None => String::new(),
        Some(AffectZone::Exile) if test.any_owner => "exile".into(),
        Some(AffectZone::Command) if test.any_owner => "the command zone".into(),
        Some(z) => format!(
            "{} {}",
            if test.any_owner {
                "a"
            } else if test.caster_zone {
                "their"
            } else {
                "your"
            },
            affect_zone_noun(z)
        ),
    }
}

fn affect_zone_noun(z: crate::AffectZone) -> &'static str {
    use crate::AffectZone as Z;
    match z {
        Z::Battlefield => "battlefield",
        Z::Stack => "stack",
        Z::Hand => "hand",
        Z::Graveyard => "graveyard",
        Z::Library => "library",
        Z::Exile => "exile",
        Z::Command => "command zone",
    }
}

/// What happens to the objects of a [`Trigger::Dies`]: "dies" when they are creatures,
/// "is put into a graveyard from the battlefield" otherwise. CR 700.4 (2026-11-06) defines
/// "dies" as "is put into a graveyard from the battlefield" for any permanent, so the two are
/// the same event; Oracle text says "dies" only of creatures, and so does this text.
/// (`This` and `Host` are decided by what the card is, in `rules_text_in`.)
fn dies(f: &ObjFilter) -> &'static str {
    const LONG: &str = "is put into a graveyard from the battlefield";
    match f {
        ObjFilter::Matching(s) | ObjFilter::ThisOr(s) if !necessarily_creature(s) => LONG,
        ObjFilter::AnyOf(v) if !v.iter().all(necessarily_creature) => LONG,
        _ => "dies",
    }
}

/// A zone as a zone-change trigger names it ("into your graveyard", "onto the battlefield"):
/// a hand, graveyard or library is the owner's (CR 400.1, 404.1).
fn zone_words(z: AffectZone, whose: Who) -> &'static str {
    match (z, whose) {
        (AffectZone::Battlefield, _) => "the battlefield",
        (AffectZone::Stack, _) => "the stack",
        (AffectZone::Hand, Who::You) => "your hand",
        (AffectZone::Hand, Who::Opponent) => "an opponent's hand",
        (AffectZone::Hand, Who::Any) => "a hand",
        (AffectZone::Graveyard, Who::You) => "your graveyard",
        (AffectZone::Graveyard, Who::Opponent) => "an opponent's graveyard",
        (AffectZone::Graveyard, Who::Any) => "a graveyard",
        (AffectZone::Library, Who::You) => "your library",
        (AffectZone::Library, Who::Opponent) => "an opponent's library",
        (AffectZone::Library, Who::Any) => "a library",
        (AffectZone::Exile, _) => "exile",
        (AffectZone::Command, _) => "the command zone",
    }
}

/// What a card off the battlefield is called ("a creature card", "one or more land cards"):
/// whose it is is said by the zone (`whose`, taken out of the selector). A card is never a
/// token (CR 111.1): "nontoken" goes without saying.
fn card_words(s: &Selector, plural: bool) -> String {
    let mut s = s.clone();
    s.controller = Who::Any;
    s.owner = Who::Any;
    if s.token == Some(false) {
        s.token = None;
    }
    if s.not_types.contains(&CardType::Instant) && s.not_types.contains(&CardType::Sorcery) {
        return card_list(&[s], plural);
    }
    let text = selector(&s, plural);
    let (noun, cards) = if plural {
        ("permanents", "cards")
    } else {
        ("permanent", "card")
    };
    if let Some(rest) = text.strip_suffix(noun) {
        return format!("{rest}{cards}");
    }
    // "creatures" → "creature cards", "land" → "land card": after the last type the
    // selector names, in its singular form.
    let nouns: Vec<(String, String)> = s
        .types
        .iter()
        .map(|t| (types_plural(&[*t], "or"), types(&[*t], "or")))
        .chain(s.subtypes.iter().map(|t| (pluralize(t), t.clone())))
        .collect();
    let mut best: Option<(usize, usize, String)> = None;
    for (many, one) in &nouns {
        let word = if plural { many } else { one };
        if let Some(i) = text.rfind(word.as_str())
            && best.as_ref().is_none_or(|(j, _, _)| i > *j)
        {
            best = Some((i, word.len(), one.clone()));
        }
    }
    match best {
        Some((i, len, one)) => format!("{}{one} {cards}{}", &text[..i], &text[i + len..]),
        None => format!("{text} {cards}"),
    }
}

/// D-112: a zone-change trigger by its zones (`Trigger::ChangesZone`).
fn changes_zone(from: &[AffectZone], to: &[AffectZone], what: &ObjFilter, many: bool) -> String {
    let on_battlefield = from == [AffectZone::Battlefield] || to == [AffectZone::Battlefield];
    // Whose hand, graveyard or library: off the battlefield the owner's (CR 108.4a).
    let whose = match what {
        ObjFilter::Matching(s) | ObjFilter::ThisMatching(s) if s.owner != Who::Any => s.owner,
        ObjFilter::This if from == [AffectZone::Library] && to == [AffectZone::Graveyard] => {
            Who::You
        }
        ObjFilter::Matching(s) if !on_battlefield => s.controller,
        _ => Who::Any,
    };
    let per_player = |zs: &[AffectZone]| {
        zs.iter().any(|z| {
            matches!(
                z,
                AffectZone::Hand | AffectZone::Graveyard | AffectZone::Library
            )
        })
    };
    // Whose it is, said where no zone of its owner says it.
    let owned = |s: &str| -> String {
        if whose == Who::Any || per_player(from) || per_player(to) {
            return s.to_string();
        }
        match whose {
            Who::You => format!("{s} you own"),
            _ => format!("{s} an opponent owns"),
        }
    };
    let subject = match what {
        ObjFilter::This if !on_battlefield && to == [AffectZone::Graveyard] => {
            "this card".to_string()
        }
        ObjFilter::ThisMatching(s) if per_player(to) || per_player(from) => {
            let mut s = s.clone();
            s.owner = Who::Any;
            obj_filter(&ObjFilter::ThisMatching(s))
        }
        ObjFilter::ThisOr(s) if many && from.is_empty() && to == [AffectZone::Battlefield] => {
            format!(
                "this permanent and/or one or more other {}",
                selector(s, true)
            )
        }
        ObjFilter::Matching(s) if many && on_battlefield => {
            let mut s = s.clone();
            if per_player(to) || per_player(from) {
                s.owner = Who::Any;
            }
            format!("one or more {}", selector(&s, true))
        }
        ObjFilter::Matching(s) if many => format!("one or more {}", owned(&card_words(s, true))),
        ObjFilter::Matching(s) if !on_battlefield => {
            let t = owned(&card_words(s, false));
            if s.other { t } else { with_article(&t) }
        }
        ObjFilter::Matching(s) if per_player(to) || per_player(from) => {
            let mut s = s.clone();
            s.owner = Who::Any;
            obj_filter(&ObjFilter::Matching(s))
        }
        f => obj_filter(f),
    };
    let verb = |one: &str, more: &str| {
        if many {
            more.to_string()
        } else {
            one.to_string()
        }
    };
    let zones = |zs: &[AffectZone]| {
        join(
            zs.iter()
                .map(|z| zone_words(*z, whose).to_string())
                .collect(),
            "or",
        )
    };
    let rest = match (from, to) {
        ([], [AffectZone::Battlefield]) => verb("enters", "enter"),
        ([AffectZone::Graveyard | AffectZone::Hand], [AffectZone::Battlefield]) => {
            format!("{} from {}", verb("enters", "enter"), zones(from))
        }
        ([AffectZone::Battlefield], [AffectZone::Graveyard]) => match what {
            ObjFilter::Matching(s) if necessarily_creature(s) => verb("dies", "die"),
            _ => format!(
                "{} put into {} from the battlefield",
                verb("is", "are"),
                zone_words(AffectZone::Graveyard, whose)
            ),
        },
        ([AffectZone::Battlefield], []) => {
            format!("{} the battlefield", verb("leaves", "leave"))
        }
        ([AffectZone::Battlefield], [AffectZone::Exile]) => {
            format!("{} exiled from the battlefield", verb("is", "are"))
        }
        ([z], []) => format!("{} {}", verb("leaves", "leave"), zone_words(*z, whose)),
        (from, to) => {
            let into = if to == [AffectZone::Battlefield] {
                "onto"
            } else {
                "into"
            };
            let into_zones = if to.is_empty() {
                "a zone".to_string()
            } else {
                zones(to)
            };
            // (A card is never put into a zone from that zone.)
            let missing: Vec<AffectZone> = AffectZone::ALL
                .iter()
                .copied()
                .filter(|z| !from.contains(z) && !to.contains(z))
                .collect();
            let whence = if from.is_empty() || missing.is_empty() {
                "anywhere".to_string()
            } else if missing.len() < from.len() {
                format!("anywhere other than {}", zones(&missing))
            } else {
                zones(from)
            };
            format!(
                "{} put {into} {into_zones} from {whence}",
                verb("is", "are")
            )
        }
    };
    format!("Whenever {subject} {rest}")
}

/// Is everything this selector matches a creature? Its card types are all creature, or it
/// names only creature types (CR 205.3m) and no card type.
fn necessarily_creature(s: &Selector) -> bool {
    if s.all_types.contains(&CardType::Creature) {
        true
    } else if !s.types.is_empty() {
        s.types.iter().all(|t| *t == CardType::Creature)
    } else {
        !s.subtypes.is_empty() && s.subtypes.iter().all(|t| crate::is_creature_type(t))
    }
}

/// "When this creature enters" (it happens once), "Whenever a creature enters".
fn trigger(t: &Trigger) -> String {
    let text = trigger_event(t);
    // Entering, dying and leaving happen to the object once: "When this creature enters
    // or dies".
    fn once(t: &Trigger) -> bool {
        match t {
            Trigger::Any(v) => v.iter().all(once),
            Trigger::DuringTurn { event, .. }
            | Trigger::DuringPhase { event, .. }
            | Trigger::UntilActionTaken(event) => once(event),
            t => matches!(
                t,
                Trigger::Enters(ObjFilter::This | ObjFilter::ThisMatching(_))
                    | Trigger::Dies(ObjFilter::This)
                    | Trigger::DiesWithCounters {
                        what: ObjFilter::This,
                        ..
                    }
                    | Trigger::Leaves(ObjFilter::This)
            ),
        }
    }
    let once = once(t);
    match text.strip_prefix("Whenever ") {
        Some(rest) if once => format!("When {rest}"),
        _ => text,
    }
}

fn attacked(d: crate::Attacked) -> String {
    use crate::Attacked::*;
    match d {
        Player(Who::You) => "you",
        Player(Who::Opponent) => "an opponent",
        Player(Who::Any) => "a player",
        Planeswalker(Who::You) => "a planeswalker you control",
        Planeswalker(Who::Opponent) => "a planeswalker an opponent controls",
        Planeswalker(Who::Any) => "a planeswalker",
        PlayerOrPlaneswalker(Who::You) => "you or a planeswalker you control",
        PlayerOrPlaneswalker(Who::Opponent) => "an opponent or a planeswalker an opponent controls",
        PlayerOrPlaneswalker(Who::Any) => "a player or a planeswalker",
        HighestLifePlayer => "the player with the most life or tied for most life",
        PlayerWithLands(n) => return format!("a player who controls {} or more lands", num(n)),
    }
    .into()
}

fn turn_limit(yours: bool) -> &'static str {
    if yours {
        "during your turn"
    } else {
        "during an opponent's turn"
    }
}

fn restricted_time(timing: Timing) -> String {
    use crate::PhaseWindow::*;
    let (phase, yours) = match timing {
        Timing::DuringTurn { yours } => return turn_limit(yours).to_string(),
        Timing::DuringPhase { phase, yours } => (phase, yours),
        _ => unreachable!("card-db requires a turn or phase restriction"),
    };
    let time = match phase {
        Upkeep => "during upkeep",
        EndStep => "during the end step",
        Combat => "during combat",
        CombatBeforeBlockers => "during combat before blockers are declared",
        DeclareAttackers => "during the declare attackers step",
        DeclareBlockers => "during the declare blockers step",
        EndCombat => "during the end of combat step",
        BeforeAttackers => "before attackers are declared",
        BeforeBlockers => "before blockers are declared",
        BeforeCombatDamage => "before the combat damage step",
        BeforeCombatOrBeforeBlockers => {
            "before combat or during combat before blockers are declared"
        }
    };
    match (phase, yours) {
        (_, None) => time.to_string(),
        (Upkeep, Some(true)) => "during your upkeep".to_string(),
        (Upkeep, Some(false)) => "during an opponent's upkeep".to_string(),
        (EndStep, Some(true)) => "during your end step".to_string(),
        (Combat, Some(true)) => "during combat on your turn".to_string(),
        (Combat, Some(false)) => "during combat on an opponent's turn".to_string(),
        (_, Some(yours)) => format!("{}, {time}", turn_limit(yours)),
    }
}

// D-1233. In this game only a card's owner can have it in
// hand (CR 400.3). Keep a partial list literal.
fn outside_hand_land_plays(events: &[Trigger]) -> bool {
    use AffectZone::{Command, Exile, Graveyard, Hand, Library};
    events.len() == 5
        && [Command, Exile, Graveyard, Library, Hand]
            .into_iter()
            .all(|zone| {
                events.iter().any(|t| {
                    matches!(t,
                        Trigger::PlaysLand { by: Who::You, land, from: Some(from) }
                            if *from == zone && *land == Selector {
                                types: alloc::vec![CardType::Land],
                                owner: if zone == Hand { Who::Opponent } else { Who::Any },
                                ..Selector::default()
                            }
                    )
                })
            })
}

fn trigger_event(t: &Trigger) -> String {
    if let Some((entry, n)) = t.played_card_type_count() {
        let start = if entry {
            "When this permanent enters and whenever"
        } else {
            "Whenever"
        };
        return format!(
            "{start} you play a card with {} or more card types",
            num(u32::from(n))
        );
    }
    match t {
        Trigger::UntilActionTaken(event) => trigger_event(event),
        Trigger::DuringPhase{phase,event}=>format!("{} {}",trigger_event(event),restricted_time(Timing::DuringPhase{phase:*phase,yours:None})),
        Trigger::MainBeforeMana => "At the beginning of each of your main phases, if you haven't added mana with this ability this turn".into(),
        Trigger::DuringTurn { yours, event } => {
            let text = trigger_event(event);
            match text.strip_suffix(" each turn") {
                Some(start) if !*yours => format!("{start} during each opponent's turn"),
                Some(start) => format!("{start} during your turn"),
                None => format!("{text} {}", turn_limit(*yours)),
            }
        }
        Trigger::Attacks(f) | Trigger::AttacksWhileInGraveyard(f) => format!("Whenever {} attacks", obj_filter(f)),
        Trigger::AttackCountWhileInGraveyard(min) => format!("Whenever you attack with {} or more creatures",num(*min)),
        Trigger::PlayerAttacksWhileInGraveyard(s) => {
            let mut what = s.clone();
            what.controller = Who::Any;
            format!("Whenever you attack with one or more {}", selector(&what,true))
        }
        Trigger::AttacksAlone(f) => format!("Whenever {} attacks alone", obj_filter(f)),
        Trigger::AttacksWhen { attacker, check } => {
            use crate::AttackCheck;
            let who = obj_filter(attacker);
            match check.as_ref() {
                AttackCheck::Saddled => format!("Whenever {who} attacks while saddled"),
                AttackCheck::WithGreaterPower => format!(
                    "Whenever {who} attacks with at least one other creature with greater power"
                ),
                AttackCheck::Goaded => "Whenever a goaded creature attacks".into(),
                AttackCheck::FirstAttack => format!("Whenever {who} attacks for the first time each turn"),
                AttackCheck::FirstCombat { alone } => {
                    let qualifier = if *alone { " alone" } else { "" };
                    format!("Whenever {who} attacks{qualifier}, if it's the first combat phase of the turn")
                }
                AttackCheck::Against(d) => format!("Whenever {who} attacks {}", attacked(*d)),
                AttackCheck::ControllerHasMostLife => format!("Whenever {who} attacks while you have the most life or are tied for most life"),
                AttackCheck::FirstWithTotalPower{..} | AttackCheck::AgainstEnchantedPlayer | AttackCheck::BetweenAuraPlayers | AttackCheck::AgainstYouAtLeast(_) | AttackCheck::AgainstYouAsMonarch | AttackCheck::SourceOrYourCommander=> unreachable!("card-db requires a player declaration"),
                AttackCheck::While(Condition::AttackingHighestLifePlayer)=>format!("Whenever {who} attacks the player with the most life or tied for most life"),
                AttackCheck::While(c) => format!(
                    "Whenever {who} attacks while {}",
                    condition(c).trim_start_matches("if ")
                ),
                AttackCheck::WithOthers { what, at_least } => format!(
                    "Whenever {who} and at least {} other {} attack",
                    num(*at_least),
                    selector(what, *at_least != 1)
                ),
                AttackCheck::WithTotalPower { at_least } => format!(
                    "Whenever {who} attacks, if you attacked with creatures with total power {at_least} or greater this combat"
                ),
            }
        }
        Trigger::PlayerAttacksWhen { by, check } => {
            let who = match by {
                Who::Any => "a player attacks",
                Who::You => "you attack",
                Who::Opponent => "an opponent attacks",
            };
            match check.as_ref() {
                crate::AttackCheck::Against(crate::Attacked::Player(Who::Opponent)) =>
                    format!("Whenever {who} one or more of your opponents"),
                crate::AttackCheck::Against(d) => format!("Whenever {who} {}", attacked(*d)),
                crate::AttackCheck::SourceOrYourCommander => "Whenever you attack with this creature and/or your commander".into(),
                crate::AttackCheck::WithOthers { what, at_least } => format!(
                    "Whenever {who} with this creature and at least {} other {}",
                    num(*at_least), selector(what, *at_least != 1)
                ),
                crate::AttackCheck::BetweenAuraPlayers if *by==Who::You => "Whenever you attack enchanted opponent or a planeswalker they control".into(),
                crate::AttackCheck::BetweenAuraPlayers => "Whenever enchanted opponent attacks you or a planeswalker you control".into(),
                crate::AttackCheck::AgainstEnchantedPlayer => "Whenever enchanted player is attacked".into(),
                crate::AttackCheck::AgainstYouAsMonarch => format!("Whenever {who} you while you're the monarch"),
                crate::AttackCheck::AgainstYouAtLeast(n) => format!(
                    "Whenever {who} you with {} or more creatures", num(*n)
                ),
                crate::AttackCheck::While(c) => format!(
                    "Whenever {who} while {}",
                    condition(c).trim_start_matches("if ")
                ),
                crate::AttackCheck::FirstCombat { alone: false } =>
                    format!("Whenever {who}, if it's the first combat phase of the turn"),
                crate::AttackCheck::FirstWithTotalPower{at_least} =>
                    format!("Whenever {who} with creatures with total power {at_least} or greater for the first time each turn"),
                crate::AttackCheck::WithTotalPower { at_least } =>
                    format!("Whenever {who} with creatures with total power {at_least} or greater"),
                _ => unreachable!("card-db requires a player attack condition"),
            }
        }
        Trigger::OpponentOrWalkerAttacked =>
            "Whenever one or more creatures attack one of your opponents or a planeswalker they control".into(),
        Trigger::OpponentAttacked(by) => match by {
            Who::Any => "Whenever a player attacks one of your opponents".into(),
            Who::Opponent => "Whenever an opponent attacks another one of your opponents".into(),
            Who::You => "Whenever you attack one of your opponents".into(),
        },
        Trigger::AttackEachPlayer {with,at_least} => {
            let n=num(*at_least);
            if *with==(Selector{types:alloc::vec![CardType::Creature],controller:Who::You,..Selector::default()}) {
                if *at_least==1 {
                    "Whenever you attack a player".into()
                } else {
                    format!("Whenever {n} or more creatures you control attack a player")
                }
            } else {
                format!("Whenever {n} or more {} attack a player",selector(with,true))
            }
        }
        Trigger::PlayerAttacks { by, with, at_least } => {
            let who = match by {
                Who::Any => "a player attacks",
                Who::You => "you attack",
                Who::Opponent => "an opponent attacks",
            };
            match (with, at_least) {
                (None, 0 | 1) => format!("Whenever {who}"),
                (None, n) => format!("Whenever {who} with {} or more creatures", num(*n)),
                (Some(s), 0 | 1) => {
                    format!("Whenever {who} with one or more {}", selector(s, true))
                }
                (Some(s), n) => format!(
                    "Whenever {who} with {} or more {}",
                    num(*n),
                    selector(s, true)
                ),
            }
        }
        Trigger::YouPutCounters{on}=>format!("Whenever you put one or more counters on {}",on.as_ref().map_or_else(||"a permanent or player".into(),obj_filter)),
        Trigger::CountersPlaced { what, kind, by_you, how } => {
            use crate::CounterTrigger;
            let name = kind.map(counter).unwrap_or_default();
            let on = match (how, what) {
                (CounterTrigger::Group, ObjFilter::Matching(s)) => format!("one or more {}", selector(s, true)),
                _ => obj_filter(what),
            };
            let (number, verb) = match how {
                CounterTrigger::Reaches(n) => return format!("When the {} {name} counter is put on {on}", ordinal(*n)),
                CounterTrigger::Each if kind.is_none() => ("a counter".into(),"is"),
                CounterTrigger::Each => (with_article(&format!("{name} counter")), "is"),
                CounterTrigger::First if kind.is_none() => ("one or more counters".into(),"are"),
                _ => (format!("one or more {name} counters"), "are"),
            };
            let first = if *how == CounterTrigger::First { " for the first time each turn" } else { "" };
            if *by_you {
                format!("Whenever you put {number} on {on}{first}")
            } else {
                format!("Whenever {number} {verb} put on {on}{first}")
            }
        }
        Trigger::PlayerCountersAdded { kind, own_turn } => {
            let when = if *own_turn { " during your turn" } else { "" };
            let what = if *kind == CounterKind::ENERGY { "{E}".into() } else { format!("{} counters", counter(*kind)) };
            format!("Whenever you get one or more {what}{when}")
        }
        Trigger::FirstLife { who, gained, own_turn } => {
            let event = if *gained { Trigger::GainsLife(*who) } else { Trigger::LosesLife(*who) };
            let when = match (own_turn, who) {
                (false, _) => "each turn",
                (true, Who::You) => "during each of your turns",
                (true, _) => "during each of their turns",
            };
            format!("{} for the first time {when}", trigger_event(&event))
        }
        Trigger::ActiveOpponentDraws(what) | Trigger::ActiveOpponentGainsLife(what) => {
            let action = if matches!(t, Trigger::ActiveOpponentDraws(_)) { "draws a card" } else { "gains life" };
            format!("Whenever an opponent who controls {} {action} during their turn", with_article(&selector(what, false)))
        },
        Trigger::GainsLife(who) => match who {
            Who::Any => "Whenever a player gains life".to_string(),
            Who::You => "Whenever you gain life".to_string(),
            Who::Opponent => "Whenever an opponent gains life".to_string(),
        },
        Trigger::OpponentsLoseLife => "Whenever one or more opponents lose life".into(),
        Trigger::OpponentsLoseExactly(n) => format!("Whenever one or more opponents each lose exactly {n} life"),
        Trigger::PaysLife(who) => match who {
            Who::Any => "Whenever a player pays life".to_string(),
            Who::You => "Whenever you pay life".to_string(),
            Who::Opponent => "Whenever an opponent pays life".to_string(),
        },
        Trigger::LosesLife(who) => match who {
            Who::Any => "Whenever a player loses life".to_string(),
            Who::You => "Whenever you lose life".to_string(),
            Who::Opponent => "Whenever an opponent loses life".to_string(),
        },
        Trigger::PlaysLand { by, land, from } => {
            let player = match by {
                Who::Any => "a player plays",
                Who::You => "you play",
                Who::Opponent => "an opponent plays",
            };
            let origin = from.map(|z| format!(" from {}", zone_words(z, Who::Any))).unwrap_or_default();
            let what = with_article(&selector(land, false));
            format!("Whenever {player} {what}{origin}")
        }
        Trigger::RevealsFirstDraw(kind) => {
            let kind = match kind {
                crate::RevealedDraw::Creature => "creature",
                crate::RevealedDraw::BasicLand => "basic land",
                crate::RevealedDraw::Land => "land",
                crate::RevealedDraw::Nonland => "nonland",
            };
            format!("Whenever you reveal a {kind} card this way")
        }
        Trigger::EnchantedPlayerDraws => "Whenever enchanted player draws a card".into(),
        Trigger::DrawWhileInGraveyard { who, nth } => trigger(&Trigger::Draws {who:*who,nth:Some(*nth)}),
        Trigger::Draws { who, nth } => {
            let who_draws = match who {
                Who::Any => "a player draws",
                Who::You => "you draw",
                Who::Opponent => "an opponent draws",
            };
            match nth {
                None => format!("Whenever {who_draws} a card"),
                // "Whenever you draw your second card each turn".
                Some(n) => format!(
                    "Whenever {who_draws} {} {} card each turn",
                    if *who == Who::You { "your" } else { "their" },
                    ordinal(*n)
                ),
            }
        }
        Trigger::ActiveDraw(n) => format!(
            "Whenever a player draws their {} card during their turn", ordinal(*n)
        ),
        Trigger::OpponentCastChosenNumber{include_stats}=>format!(
            "Whenever an opponent casts a spell with {} equal to the chosen number",
            if *include_stats {"mana value, power, or toughness"}else{"mana value"}
        ),
        Trigger::EnchantedPlayerCasts { noncreature } => format!(
            "Whenever enchanted player casts a {}spell", if *noncreature {"noncreature "} else {""}
        ),
        Trigger::CastUnowned(by)=>match by {
            Who::You=>"Whenever you cast a spell you don't own".into(),
            Who::Any=>"Whenever a player casts a spell they don't own".into(),
            Who::Opponent=>"Whenever an opponent casts a spell they don't own".into(),
        },
        Trigger::FirstCastOfEach { subtype } => format!("Whenever you cast a spell, if it's the first instant spell, the first sorcery spell, or the first {subtype} spell other than this permanent you've cast this turn"),
        Trigger::CastSharingCreatureType => "Whenever you cast a spell that shares a creature type with this creature".into(),
        Trigger::CastDuringCombat => "Whenever you cast a spell during combat".into(),
        Trigger::CastWhileAttacking => "Whenever you cast a spell while this creature is attacking".into(),
        Trigger::OutsideOwnTurnCast => "Whenever a player casts a spell, if it isn't that player's turn".into(),
        Trigger::ChosenPlayerCasts => "Whenever the chosen player casts a spell".into(),
        Trigger::WatchedPlayerCasts => "Whenever that player casts a spell".into(),
        Trigger::ActiveCast(n) => format!(
            "Whenever a player casts their {} spell during their turn", ordinal(*n)
        ),
        Trigger::DrawStepCard { who, first } => {
            let (draws, possessive) = match who {
                Who::Any => ("a player draws", "their"),
                Who::You => ("you draw", "your"),
                Who::Opponent => ("an opponent draws", "their"),
            };
            if *first {
                format!("Whenever {draws} the first card in each of {possessive} draw steps")
            } else {
                format!("Whenever {draws} a card except the first in each of {possessive} draw steps")
            }
        }
        Trigger::DiscardsMatching { who, types, not_types, subtypes, other, one_or_more, first } => {
            let subject = match who {
                Who::Any => "a player discards",
                Who::You => "you discard",
                Who::Opponent => "an opponent discards",
            };
            let card = if *types == crate::KeepByType::PERMANENT_TYPES && not_types.is_empty() && subtypes.is_empty() {
                "permanent card".into()
            } else {
                card_noun(&Selector {
                    types: types.clone(),
                    not_types: not_types.clone(),
                    subtypes: subtypes.clone(),
                    ..Selector::default()
                })
            };
            let card = if *one_or_more {
                let other = if *other { "other " } else { "" };
                format!("one or more {other}{card}s")
            } else if *other {
                format!("another {card}")
            } else {
                with_article(&card)
            };
            let timing = if *first { " for the first time each turn" } else { "" };
            format!("Whenever {subject} {card}{timing}")
        }
        Trigger::DiscardedByOpponent => "When a spell or ability an opponent controls causes you to discard this card".into(),
        Trigger::Discards(who) => match who {
            Who::Any => "Whenever a player discards a card".to_string(),
            Who::You => "Whenever you discard a card".to_string(),
            Who::Opponent => "Whenever an opponent discards a card".to_string(),
        },
        Trigger::Exploited{your_creatures,nontoken}=>format!("{} exploits a {}creature",if *your_creatures {"Whenever a creature you control"}else{"When this creature"},if *nontoken {"nontoken "}else{""}),
        Trigger::Sacrifices { who, what } => format!(
            "Whenever {} {}",
            match who {
                Who::Any => "a player sacrifices",
                Who::You => "you sacrifice",
                Who::Opponent => "an opponent sacrifices",
            },
            obj_filter(what)
        ),
        Trigger::ClassLevelReached(level) => format!("When this permanent becomes level {level}"),
        Trigger::SacrificedFoodGroup => "Whenever you sacrifice one or more Foods".into(),
        Trigger::Foraged => "Whenever you forage".into(),
        Trigger::Foretell => "Whenever you foretell a card".into(),
        Trigger::ExertedByThisCost => "When you do".into(),
        Trigger::Exerted => "Whenever you exert a creature".into(),
        Trigger::EnchantedUpkeep => "At the beginning of the upkeep of enchanted creature's controller".into(),
        Trigger::EnchantedFirstUpkeep => "At the beginning of enchanted player's first upkeep each turn".into(),
        Trigger::Evolves => "Whenever this creature evolves".into(),
        Trigger::Connives { who } => match who {
            Who::You => "Whenever a creature you control connives",
            Who::Opponent => "Whenever a creature an opponent controls connives",
            Who::Any => "Whenever a creature connives",
        }
        .into(),
        Trigger::Explores { who, land } => {
            let controller = match who {
                Who::You => " you control",
                Who::Opponent => " an opponent controls",
                Who::Any => "",
            };
            let card = match land {
                Some(true) => " a land card",
                Some(false) => " a nonland card",
                None => "",
            };
            format!("Whenever a creature{controller} explores{card}")
        }
        Trigger::Blocks(f) => format!("Whenever {} blocks", obj_filter(f)),
        Trigger::FirstCrewedBy(n) => format!("Whenever this Vehicle becomes crewed for the first time each turn, if it was crewed by exactly {n} creature{}",if *n==1{""}else{"s"}),
        Trigger::BecomesCrewed => "Whenever this Vehicle becomes crewed".into(),
        Trigger::ManaAbilityResolves => "Whenever a mana ability of this permanent resolves".into(),
        Trigger::FinalChapterTriggered => "Whenever the final chapter ability of a Saga you control triggers".into(),
        Trigger::FinalChapterResolves => "Whenever the final chapter ability of a Saga you control resolves".into(),
        Trigger::Mutates => "Whenever this creature mutates".into(),
        Trigger::OpponentTargetsCreatureOrSpell => "Whenever a creature you control or a creature spell you control becomes the target of a spell or ability an opponent controls".into(),
        Trigger::YourAbilityTargetsPlayerOrPermanent => "Whenever a player or permanent becomes the target of an ability you control".into(),
        Trigger::CreaturesTargetedByActivation => "Whenever one or more creatures you control become the target of an activated ability".into(),
        Trigger::OpponentGainsControlFromYou => "Whenever an opponent gains control of a permanent from you".into(),
        Trigger::ControlChangedFromYou => "Whenever this permanent changes controllers".into(),
        Trigger::BecomesRenowned(f) => format!("Whenever {} becomes renowned",obj_filter(f)),
        Trigger::BecomesMonstrous => "When this permanent becomes monstrous".into(),
        Trigger::UnlockThisDoor => "When you unlock this door".into(),
        Trigger::FullyUnlockRoom => "Whenever you fully unlock a Room".into(),
        Trigger::CounterRemovedFromThis(kind) => format!("Whenever a {} counter is removed from this permanent", counter(*kind)),
        Trigger::TimeRemovedInExile { last: false } => "Whenever a time counter is removed from this card while it's exiled".into(),
        Trigger::TimeRemovedInExile { last: true } => "When the last time counter is removed from this card while it's exiled".into(),
        Trigger::BecomesPlotted => "When this card becomes plotted".into(),
        Trigger::Transformed(ObjFilter::Matching(s)) if s.controller == Who::You => {
            let mut into = s.clone();
            into.controller = Who::Any;
            if into == Selector::default() {
                "Whenever a permanent you control transforms".into()
            } else {
                format!(
                    "Whenever a permanent you control transforms into {}",
                    with_article(&selector(&into, false))
                )
            }
        }
        Trigger::Transformed(f) => format!("Whenever {} transforms", obj_filter(f)),
        Trigger::TurnedFaceUpWhileInGraveyard => "Whenever a permanent you control is turned face up".into(),
        Trigger::TurnedFaceUp(f) => format!("Whenever {} is turned face up", obj_filter(f)),
        Trigger::TapThisForMana => "Whenever you tap this permanent for mana".into(),
        Trigger::TappedForMana { what, by, off_turn } => {
            use crate::ManaProducer;
            let what = match what {
                ManaProducer::Land => "a land".to_string(),
                ManaProducer::NonbasicLand => "a nonbasic land".to_string(),
                ManaProducer::LandType(t) => with_article(&format!("{t:?}")),
                ManaProducer::Artifact => "an artifact".to_string(),
            };
            let (by, when) = match by {
                Who::You => ("you tap", "during another player's turn"),
                Who::Opponent => ("an opponent taps", "outside their turn"),
                Who::Any => ("a player taps", "outside their turn"),
            };
            let restriction = if *off_turn { format!(" {when}") } else { String::new() };
            format!("Whenever {by} {what} for mana{restriction}")
        }
        Trigger::BecomesUnattached => "Whenever this Equipment becomes unattached from a permanent".into(),
        Trigger::Expend(n) => format!("Whenever you expend {n}"),
        Trigger::WinsClash => "Whenever you win a clash".into(),
        Trigger::Scry => "Whenever you scry".into(),
        Trigger::Surveil => "Whenever you surveil".into(),
        Trigger::TappedGroup(s) => format!("Whenever one or more {} become tapped", selector(s, true)),
        Trigger::YouBend => "Whenever you waterbend, earthbend, firebend, or airbend".into(),
        Trigger::YouTapOpponentCreature { one_or_more: true } =>
            "Whenever you tap one or more untapped creatures your opponents control".into(),
        Trigger::YouTapOpponentCreature { one_or_more: false } =>
            "Whenever you tap an untapped creature an opponent controls".into(),
        Trigger::BecomesTapped(f) => format!("Whenever {} becomes tapped", obj_filter(f)),
        Trigger::FirstTapThisTurn(f) => format!("Whenever {} becomes tapped for the first time", obj_filter(f)),
        Trigger::TappedOutsideDeclaration(f) => format!("Whenever {} becomes tapped, if it isn't being declared as an attacker", obj_filter(f)),
        Trigger::BecomesUntapped(f) => format!("Whenever {} becomes untapped", obj_filter(f)),
        Trigger::UntapsDuringYourUntap => "Whenever this permanent becomes untapped during your untap step".into(),
        Trigger::YourUntapGroup => "Whenever you untap one or more permanents during your untap step".into(),
        // CR 715.2b.
        Trigger::Chapter(n) => format!(
            "When one or more lore counters are put onto this Saga, if the number of lore \
             counters on it was less than {n} and became at least {n}"
        ),
        Trigger::YourCreaturesFight => "Whenever one or more creatures you control fight".into(),
        Trigger::YourCreaturesBecomeBlocked => "Whenever one or more creatures you control become blocked".into(),
        Trigger::EquippedBlocksOrBlockedByGroup => "Whenever equipped creature blocks or becomes blocked by one or more creatures".into(),
        Trigger::BecomesBlocked(f) => format!("Whenever {} becomes blocked", obj_filter(f)),
        Trigger::Unblocked(f) => format!("Whenever {} attacks and isn't blocked", obj_filter(f)),
        Trigger::UnblockedAgainstPlayer(f) => format!("Whenever {} attacks a player and isn't blocked", obj_filter(f)),
        Trigger::UnblockedWhileInExile(f) => format!("When {} attacks and isn't blocked, if this card is exiled", obj_filter(f)),
        Trigger::UnblockedAttackOnYou => "Whenever one or more creatures an opponent controls attack you and aren't blocked".into(),
        Trigger::BlocksOrBecomesBlockedByThis(other) => format!(
            "Whenever {} blocks or becomes blocked by this creature", obj_filter(other)
        ),
        Trigger::BlockedBy { attacker, blocker } => format!(
            "Whenever {} blocks {}",
            obj_filter(blocker),
            obj_filter(attacker)
        ),
        Trigger::Cycles { this: true, .. } => "When you cycle this card".to_string(),
        Trigger::Cycles { by, this: false } => format!(
            "Whenever {} a card",
            match by {
                Who::Any => "a player cycles",
                Who::You => "you cycle",
                Who::Opponent => "an opponent cycles",
            }
        ),
        Trigger::Any(_) if t.watches_spell_or_loyalty() =>
            "Whenever you cast an instant or sorcery spell or activate a loyalty ability".into(),
        Trigger::Any(_) if t.watches_control_loss() => "When you lose control of this permanent".into(),
        Trigger::Any(_) if t.watches_your_graveyard_entries() =>
            "Whenever this permanent or another creature you control enters, if it entered from your graveyard or you cast it from your graveyard".into(),
        Trigger::Any(v) => {
            // "Whenever this permanent enters or attacks".
            let parts: Vec<String> = if let Some((plays, rest)) = v.split_at_checked(5)
                && outside_hand_land_plays(plays)
            {
                core::iter::once("Whenever you play a land from anywhere other than your hand".into())
                    .chain(rest.iter().map(trigger_event)).collect()
            } else if let [Trigger::EntersExceptFrom{excluded, what: what @ ObjFilter::Matching(entry)},
                Trigger::ChangesZone{from,to,one_or_more:false,what:ObjFilter::Matching(foreign)}, rest @ ..] = v.as_slice()
                && excluded == &[AffectZone::Hand] && from == excluded && to == &[AffectZone::Battlefield]
                && entry.owner == Who::Any
                && *foreign == (Selector { owner:Who::Opponent,..entry.clone() })
            {
                // CR 400.3. A card in a hand is in its owner's hand.
                core::iter::once(format!("{} from anywhere other than your hand",
                    changes_zone(&[], &[AffectZone::Battlefield], what, false)))
                    .chain(rest.iter().map(trigger_event)).collect()
            } else {
                v.iter().map(trigger_event).collect()
            };
            let mut out = parts.first().cloned().unwrap_or_default();
            // Once an event has been added with a subject of its own, the following ones are
            // too ("… or another creature dies or a creature card leaves …").
            let mut whole = false;
            for p in parts.iter().skip(1) {
                // "When this enchantment enters and at the beginning of your end step".
                // (Two steps stay "at the beginning of your next precombat main phase or
                // postcombat main phase".)
                if !out.starts_with("At ")
                    && let Some(rest) = p.strip_prefix("At ")
                {
                    out.push_str(&format!(" and at {rest}"));
                    continue;
                }
                // What differs from the first event, after the words they share ("this
                // permanent enters or deals combat damage to a player").
                let first: Vec<&str> = out.split(' ').collect();
                let words: Vec<&str> = p.split(' ').collect();
                let mut shared = first
                    .iter()
                    .zip(&words)
                    .take_while(|(a, b)| a == b)
                    .count()
                    .max(1);
                // Only a whole subject is shared: what follows it in both is the verb
                // ("another creature dies or a creature card … leaves", not "another
                // creature card is put … or dies", D-112).
                const VERBS: [&str; 26] = [
                    "transforms",
                    "is",
                    "are",
                    "dies",
                    "die",
                    "enters",
                    "enter",
                    "leaves",
                    "leave",
                    "attacks",
                    "attack",
                    "blocks",
                    "becomes",
                    "become",
                    "fight",
                    "deals",
                    "deal",
                    "gains",
                    "loses",
                    "draws",
                    "discards",
                    "sacrifices",
                    "cycles",
                    "casts",
                    "scry",
                    "surveil",
                ];
                let verb = |w: Option<&&str>| w.is_some_and(|w| VERBS.contains(w));
                if out.starts_with("Whenever ") && p.starts_with("Whenever ") {
                    while shared > 1 && !(verb(first.get(shared)) && verb(words.get(shared))) {
                        shared -= 1;
                    }
                    if whole {
                        shared = 1;
                    }
                    whole |= shared == 1;
                }
                out.push_str(&format!(" or {}", words[shared..].join(" ")));
            }
            out
        }
        Trigger::EntersGift(_) | Trigger::EntersIfGiftPromised => "When this permanent enters, if the gift was promised".into(),
        Trigger::EntersSquad => "When this permanent enters, if its squad cost was paid".into(),
        Trigger::EntersOffspring => "When this permanent enters, if its offspring cost was paid".into(),
        Trigger::EntersDuringDeclareAttackers => "When this permanent enters during the declare attackers step".into(),
        Trigger::EntersKicker(required) => format!("When this permanent enters, if it was {}", required.label()),
        Trigger::EntersKicked(paid) => format!("When this permanent enters, if it {} kicked", if *paid { "was" } else { "wasn't" }),
        Trigger::Enters(ObjFilter::ThisMatchingOr {..}) if *t==Trigger::direct_from_your_graveyard() =>
            "Whenever this permanent or another creature enters from your graveyard".into(),
        Trigger::Enters(ObjFilter::Matching(s)) if s.cast.is_some() => {
            let cast=Selector { cast:s.cast, ..Selector::default() };
            let mut creature = s.clone();
            creature.cast=None;
            format!("Whenever {} enters{}", obj_filter(&ObjFilter::Matching(creature)), this_entering(&cast))
        }
        Trigger::Enters(ObjFilter::ThisMatching(s)) => {
            format!("Whenever this permanent enters{}", this_entering(s))
        }
        Trigger::ControlsNone(what) =>
            condition(&Condition::Control {what:what.clone(),at_least:1}).replacen("if you control ", "When you don't control ", 1),
        Trigger::ControlThreshold { what, at_least } =>
            condition(&Condition::Control {what:what.clone(),at_least:*at_least}).replacen("if ", "When ", 1),
        Trigger::CounterThreshold { kind, at_least } => format!(
            "When this permanent has {at_least} or more {} counters on it",counter(*kind)),
        Trigger::NoCounters(kind) => format!(
            "When this permanent has no {} counters on it",counter(*kind)),
        Trigger::CastRememberedCard => "when you cast that card".into(),
        Trigger::CastWhileInGraveyard(spell) => {
            use crate::GraveyardCast as Cast;
            let spell=match spell {
                Cast::ColorlessManaValueAtLeast(n)=>return format!("Whenever you cast a colorless spell with mana value {n} or greater"),
                Cast::Cascade=>"a spell with cascade",
                Cast::Multicolored=>"a multicolored spell",
                Cast::Creature=>"a creature spell",
                Cast::Noncreature=>"a noncreature spell",
                Cast::Historic=>"a historic spell",
                Cast::SecondCreature=>"your second creature spell each turn",
                Cast::YourCommander=>"your commander",
                Cast::OutsideYourHand=>"a spell from anywhere other than your hand",
                Cast::Planeswalker=>"a planeswalker spell",
            };
            format!("Whenever you cast {spell}")
        }
        Trigger::MilledWhileInGraveyard { who, cards } => {
            let event=trigger_event(&Trigger::Milled{who:*who,cards:*cards,group:crate::MillGroup::Card});
            format!("{event}, if this card is in your graveyard")
        }
        Trigger::DayNightSwitch | Trigger::DayNightSwitchWhileInGraveyard =>
            "Whenever day becomes night or night becomes day".into(),
        Trigger::CrimeWhileInGraveyard => "Whenever you commit a crime".into(),
        Trigger::DiesWhileInGraveyard(_) =>
            "Whenever another creature is put into your graveyard from the battlefield".into(),
        Trigger::Enters(f) | Trigger::EntersWhileInGraveyard(f) => format!("Whenever {} enters", obj_filter(f)),
        Trigger::EntersWhileInExile(f) => format!("Whenever {} enters, if this card is exiled",obj_filter(f)),
        Trigger::EntersNotByThisAbility(f)=>format!("Whenever {} enters, if this ability didn't put it onto the battlefield",obj_filter(f)),
        Trigger::RememberedToYourGraveyard => "When that creature is put into your graveyard".into(),
        Trigger::Dies(f) => format!("Whenever {} {}", obj_filter(f), dies(f)),
        Trigger::OpponentDestroysNoncreature => "Whenever a spell or ability an opponent controls destroys a noncreature permanent you control".into(),
        Trigger::ChosenOpponentLoses => "When the chosen player loses the game".into(),
        Trigger::PlayersAttackedBy(kind)=>format!("Whenever one or more {} you control attack one or more players",pluralize(kind.name())),
        Trigger::PlayedLinkedCard => "When a player plays a card this way".into(),
        Trigger::PlayerLoses(crate::LosingPlayer::Any) => "Whenever a player loses the game".into(),
        Trigger::PlayerLoses(crate::LosingPlayer::Opponent) => "Whenever an opponent loses the game".into(),
        Trigger::PlayerLoses(crate::LosingPlayer::Enchanted) => "When enchanted player loses the game".into(),
        Trigger::PlayerLoses(crate::LosingPlayer::AttackedBy(kind)) => format!(
            "Whenever a player loses the game, if they were attacked this turn by {} you controlled",
            with_article(kind.name())
        ),
        Trigger::ChosenCreatureLeaves => "When the chosen creature leaves the battlefield".into(),
        Trigger::GoadedCombatantDies => "Whenever a goaded attacking or blocking creature dies".into(),
        Trigger::DiesWithCounters { what, test } => {
            let s = Selector { counters: alloc::vec![*test], ..Selector::default() };
            let words = counter_words(&s, false);
            format!("Whenever {} {}, if it had {}", obj_filter(what), dies(what), words.trim_start_matches(" with "))
        }
        Trigger::Leaves(f) => format!("Whenever {} leaves the battlefield", obj_filter(f)),
        Trigger::PlayersDamaged { by, opponents_only, combat } => {
            use crate::GroupDealer;
            let kind = match combat {
                Some(true) => "combat damage",
                Some(false) => "noncombat damage",
                None => "damage",
            };
            let who = if *opponents_only { "one or more of your opponents" } else { "one or more players" };
            match by {
                GroupDealer::Any => format!("Whenever {who} are dealt {kind}"),
                GroupDealer::OpponentsCreatures =>
                    format!("Whenever one or more creatures an opponent controls deal {kind} to {who}"),
                GroupDealer::YourCreatures(None) =>
                    format!("Whenever one or more creatures you control deal {kind} to {who}"),
                GroupDealer::YourCreatures(Some(t)) =>
                    format!("Whenever one or more {} creatures you control deal {kind} to {who}", t.name()),
                GroupDealer::YourPermanents(t) =>
                    format!("Whenever one or more {} you control deal {kind} to {who}", pluralize(t.name())),
                GroupDealer::CreaturesOfType(t) =>
                    format!("Whenever one or more {} creatures deal {kind} to {who}", t.name()),
            }
        }
        Trigger::Damage {
            to: DamageTo::Permanent(ObjFilter::Matching(s)),
            combat: Some(false),
            per: DamagePer::Excess{together},
            ..
        } => if *together {
            format!("Whenever one or more {} are dealt excess noncombat damage",selector(s,true))
        } else {
            format!("Whenever {} is dealt excess noncombat damage",with_article(&selector(s,false)))
        },
        Trigger::CombatDamageWhileInGraveyard { by, per } =>
            trigger_event(&Trigger::combat_damage_to_player(by, *per)),
        Trigger::Damage {
            by,
            to,
            combat,
            per,
        } => {
            let kind = match combat {
                Some(true) => "combat damage",
                Some(false) => "noncombat damage",
                None => "damage",
            };
            let whom = match to {
                DamageTo::Permanent(ObjFilter::Matching(s)) if *per == DamagePer::Source =>
                    format!(" to one or more {}", selector(s, true)),
                DamageTo::Anything => String::new(),
                DamageTo::RememberedPlayer => " to that player".to_string(),
                DamageTo::Player(Who::Any) => " to a player".to_string(),
                DamageTo::Player(Who::You) => " to you".to_string(),
                DamageTo::Player(Who::Opponent) => " to an opponent".to_string(),
                DamageTo::Permanent(f) => format!(" to {}", obj_filter(f)),
                DamageTo::Either { .. }|DamageTo::EnchantedPlayer|DamageTo::PlayerWithMoreLands|DamageTo::RememberedPlayerOrPermanents|DamageTo::GrantingCaster|DamageTo::OneOfChosenPlayers|DamageTo::ChosenPlayerOrPermanents => format!(" to {}", damaged(to)),
            };
            match (by, per) {
                // "Whenever this creature is dealt damage".
                (None, _) => match to {
                    DamageTo::Permanent(f) => format!("Whenever {} is dealt {kind}", obj_filter(f)),
                    DamageTo::Player(Who::You) => format!("Whenever you are dealt {kind}"),
                    DamageTo::Player(Who::Opponent) => {
                        format!("Whenever an opponent is dealt {kind}")
                    }
                    DamageTo::RememberedPlayer => format!("Whenever that player is dealt {kind}"),
                    DamageTo::Player(Who::Any) => format!("Whenever a player is dealt {kind}"),
                    DamageTo::Anything => format!("Whenever {kind} is dealt"),
                    DamageTo::Either { .. }|DamageTo::EnchantedPlayer|DamageTo::PlayerWithMoreLands|DamageTo::RememberedPlayerOrPermanents|DamageTo::GrantingCaster|DamageTo::OneOfChosenPlayers|DamageTo::ChosenPlayerOrPermanents => {
                        format!("Whenever {} is dealt {kind}", damaged(to))
                    }
                },
                (Some(ObjFilter::Matching(s)), DamagePer::SourceController) => format!(
                    "Whenever one or more {} deal {kind}{whom}",
                    selector(s,true).replace("your opponents control", "an opponent controls")
                ),
                (Some(ObjFilter::Matching(s)), DamagePer::Recipient | DamagePer::RecipientWithSources) => format!(
                    "Whenever one or more {} deal {kind}{whom}",
                    selector(s, true)
                ),
                (Some(f), _) => format!("Whenever {} deals {kind}{whom}", obj_filter(f)),
            }
        }
        Trigger::ControlledSourceDamage(c)=>format!(
            "Whenever a {} source you control deals damage to one or more permanents and/or players",color(*c)
        ),
        Trigger::SourceDamage { by, other, to, combat, amount } => {
            let which = if *other { "another" } else { "a" };
            let source = match by {
                Who::Any => "source",
                Who::You => "source you control",
                Who::Opponent => "source an opponent controls",
            };
            let recipient = match to {
                Some(Who::Any) => "a player",
                Some(Who::You) => "you",
                Some(Who::Opponent) => "an opponent",
                None => "a permanent or player",
            };
            let kind = match combat {
                Some(true) => "combat damage",
                Some(false) => "noncombat damage",
                None => "damage",
            };
            let number = match amount {
                None => String::new(),
                Some((Cmp::AtLeast,n)) => format!("{n} or more "),
                Some((Cmp::AtMost,n)) => format!("{n} or less "),
                Some((Cmp::Exactly,n)) => format!("exactly {n} "),
                Some((Cmp::Not,n)) => format!("an amount other than {n} of "),
            };
            format!("Whenever {which} {source} deals {number}{kind} to {recipient}")
        }
        Trigger::OpponentsLostLifeForSpeed=>"Whenever one or more opponents lose life during your turn".into(),
        Trigger::EndStepIfStillExiled => "At the beginning of the next end step, if any of those cards remain exiled".into(),
        Trigger::Milled { who, cards, group } => {
            use crate::{MillFilter, MillGroup};
            let kind = match cards {
                MillFilter::Any => "",
                MillFilter::Creature => "creature ",
                MillFilter::Nonland => "nonland ",
            };
            let (who, verb) = match who {
                Who::Any => ("a player", "mills"),
                Who::You => ("you", "mill"),
                Who::Opponent => ("an opponent", "mills"),
            };
            match group {
                MillGroup::Card => format!("Whenever {who} {verb} a {kind}card"),
                MillGroup::Player => format!("Whenever {who} {verb} one or more {kind}cards"),
                MillGroup::Batch => format!("Whenever one or more {kind}cards are milled"),
            }
        }
        Trigger::ChosenOpponentEndStep => "At the beginning of that player's next end step".into(),
        Trigger::ExiledCardOwnerEndStep => "At the beginning of that card's owner's next end step".into(),
        Trigger::InitiativeTaken => "When a player takes the initiative".into(),
        Trigger::InitiativeUpkeep => "At the beginning of the initiative holder's upkeep".into(),
        Trigger::InitiativeCombatDamage => "Whenever one or more creatures a player controls deal combat damage to the initiative holder".into(),
        Trigger::EnterRoom(room)=>format!("When you enter {}",room.name()),
        Trigger::MonarchEndStep => "At the beginning of the monarch's end step".into(),
        Trigger::MonarchCombatDamage => "Whenever a creature deals combat damage to the monarch".into(),
        Trigger::DungeonCompleted => "Whenever you complete a dungeon".into(),
        Trigger::RingTempted | Trigger::RingTemptedWhileInGraveyard => "Whenever the Ring tempts you".into(),
        Trigger::ChoosesRingBearer { other: false } =>
            "Whenever you choose a creature as your Ring-bearer".into(),
        Trigger::ChoosesRingBearer { other: true } =>
            "Whenever you choose another creature as your Ring-bearer".into(),
        Trigger::BecomesMonarch { who, began } => {
            let when = match who {
                Who::Any => "Whenever a player becomes the monarch",
                Who::You => "Whenever you become the monarch",
                Who::Opponent => "Whenever an opponent becomes the monarch",
            };
            match began {
                None => when.into(),
                Some(w) => {
                    let clause = match w {
                        Who::You => "you were",
                        Who::Opponent => "an opponent was",
                        Who::Any => "a player was",
                    };
                    format!("{when}, if {clause} the monarch as the turn began")
                }
            }
        }
        Trigger::Echo => "At the beginning of your upkeep, if this permanent came under your control since the beginning of your last upkeep".to_string(),
        Trigger::StepWhileInGraveyard { step, whose } =>
            trigger_event(&Trigger::BeginningOf { step:*step, whose:*whose }),
        Trigger::BeginningOf {step: TriggerStep::EndFirstCombat,whose} => {
            let turn=match whose {
                Who::You=>"your turn",
                Who::Opponent=>"each opponent's turn",
                Who::Any=>"each turn",
            };
            format!("At the end of the first combat phase on {turn}")
        }
        // CR 511.2: "at end of combat" (as the end of combat step begins).
        Trigger::BeginningOf {
            step: TriggerStep::EndCombat,
            whose,
        } => match whose {
            Who::Any => "At end of combat".to_string(),
            Who::You => "At end of combat on your turn".to_string(),
            Who::Opponent => "At end of combat on each opponent's turn".to_string(),
        },
        Trigger::BeginningOf {
            step: TriggerStep::BeginCombat,
            whose,
        } => match whose {
            Who::Any => "At the beginning of each combat".to_string(),
            Who::You => "At the beginning of combat on your turn".to_string(),
            Who::Opponent => "At the beginning of combat on each opponent's turn".to_string(),
        },
        Trigger::BeginningOf { step:TriggerStep::EachMain, whose:Who::You } => "At the beginning of each of your main phases".into(),
        Trigger::BeginningOf { step, .. } | Trigger::EnchantedPlayerStep { step, .. } => format!(
            "At the beginning of {} {}",
            match t {
                Trigger::BeginningOf {whose,..}=>who_possessive(*whose),
                Trigger::EnchantedPlayerStep {opponent:true,..}=>"enchanted opponent's",
                _=>"enchanted player's",
            },
            match step {
                TriggerStep::Upkeep => "upkeep",
                TriggerStep::DrawStep => "draw step",
                TriggerStep::EndStep => "end step",
                TriggerStep::EachMain => "main phase",
                TriggerStep::PrecombatMain => "precombat main phase",
                TriggerStep::PostcombatMain => "postcombat main phase",
                TriggerStep::SecondMain => "second main phase",
                TriggerStep::Cleanup => "cleanup step",
                TriggerStep::BeginCombat | TriggerStep::EndCombat => "combat",
                TriggerStep::EndFirstCombat => "first end of combat step",
            }
        ),
        Trigger::Madness => "When this card is exiled this way".into(),
        Trigger::Miracle => "When you reveal this card this way".into(),
        Trigger::SiegeDefeated => "When the last defense counter is removed from this permanent".into(),
        Trigger::Vanishing=>"When the last time counter is removed from this permanent".into(),
        Trigger::WhileSuspended(crate::SuspendedEvent::OpponentGraveyardMayRemove) =>
            "Whenever a card is put into an opponent's graveyard from anywhere, if this card is suspended".into(),
        Trigger::WhileSuspended(_) => "Whenever an opponent casts a spell, if this card is suspended".into(),
        Trigger::Suspend { last:false } => "At the beginning of your upkeep, if this card is suspended".into(),
        Trigger::Suspend { last:true } => "When the last time counter is removed from this card, if it's exiled".into(),
        Trigger::CreatureAbilityTriggered{entering,by}=>{
            let action=match (entering,by){
                (true,Who::You)=>"entering under your control",
                (true,Who::Opponent)=>"entering under an opponent's control",
                (true,Who::Any)=>"entering",
                (false,Who::You)=>"you control attacking",
                (false,Who::Opponent)=>"an opponent controls attacking",
                (false,Who::Any)=>"attacking",
            };
            format!("Whenever a creature {action} causes a triggered ability of that creature to trigger")
        }
        Trigger::CastPermanentWithX=>"Whenever you cast a permanent spell with a mana cost that contains {X}".into(),
        Trigger::NextCastOrActivateWithX=>"When you next cast a spell with {X} in its mana cost or activate an ability with {X} in its activation cost".into(),
        Trigger::CastOrActivateWithX=>"Whenever you cast an instant or sorcery spell or activate an ability, if that spell's mana cost or that ability's activation cost contains {X}".into(),
        Trigger::ActivateNinjutsu => "Whenever you activate a ninjutsu ability".into(),
        Trigger::ActivateLoyalty => "Whenever you activate a loyalty ability".into(),
        Trigger::ActivateNonmana => "Whenever you activate an ability, if it isn't a mana ability".into(),
        Trigger::ActivateEquipped => "Whenever an ability of equipped creature is activated, if it isn't a mana ability".into(),
        Trigger::ActivatePermanent { by, .. } | Trigger::ActivateAnyPermanent(by) => {
            let who = match by {
                Who::You => "you activate",
                Who::Opponent => "an opponent activates",
                Who::Any => "a player activates",
            };
            if let Trigger::ActivatePermanent { of, .. } = t {
                format!("Whenever {who} an ability of {} on the battlefield, if it isn't a mana ability", with_article(&types(of, "or")))
            } else {
                format!("Whenever {who} a nonmana ability of a permanent")
            }
        }
        Trigger::DamagedBySource=>"Whenever a source deals damage to this permanent".into(),
        Trigger::OpponentSourceDamage=>"Whenever a source an opponent controls deals damage to you or a permanent you control".into(),
        Trigger::OpponentDealsDamageToYou=>"Whenever a source an opponent controls deals damage to you".into(),
        Trigger::DamagePreventedToYou => "Whenever damage that would be dealt to you is prevented".into(),
        Trigger::CastThisSacrificed => "When you sacrifice one or more creatures this way".to_string(),
        Trigger::CastThis => "When you cast this spell".to_string(),
        Trigger::CastThisReplicate => "When you cast this spell, if its replicate cost was paid".to_string(),
        Trigger::CastThisCasualty => "When you cast this spell, if its casualty cost was paid".to_string(),
        Trigger::CastThisKicker(required) => format!("When you cast this spell, if it was {}", required.label()),
        Trigger::CastThisKicked(paid) => format!("When you cast this spell, if it {} kicked", if *paid {"was"} else {"wasn't"}),
        // CR 106.6 (D-110): the delayed ability a unit of mana carries.
        Trigger::ManaSpentOnSpellOrAbility => "When you spend this mana to cast a spell or activate an ability".into(),
        Trigger::ManaSpent { .. } if t.spent_on_your_commander() =>
            "When you spend this mana to cast your commander".into(),
        Trigger::ManaSpent {
            spells,
            shares_type_with_commander,
        } => format!(
            "When that mana is spent to cast {}{}",
            if spells.iter().all(|s| *s == Selector::default()) {
                "a spell".to_string()
            } else {
                with_article(&format!(
                    "{} spell",
                    join(spells.iter().map(spell_kind).collect(), "or")
                ))
            },
            if *shares_type_with_commander {
                " that shares a creature type with your commander"
            } else {
                ""
            }
        ),
        // CR 603.12 (D-106).
        Trigger::Reflexive => "When you do".to_string(),
        Trigger::PaidModes => "When you pay this cost one or more times".to_string(),
        Trigger::FirstGraveyardLand =>
            "Whenever one or more land cards are put into your graveyard from anywhere for the first time each turn".to_string(),
        Trigger::GraveyardEntryGroup(what) => format!(
            "{}, if they entered or were cast from a graveyard",
            changes_zone(&[], &[AffectZone::Battlefield], what, true)
        ),
        Trigger::NoManaEntryGroup(what) => format!(
            "{}, if none of them were cast or no mana was spent to cast them",
            changes_zone(&[], &[AffectZone::Battlefield], what, true)
        ),
        Trigger::EntersExceptFrom { what, excluded } => format!(
            "{} from anywhere other than {}",
            changes_zone(&[], &[AffectZone::Battlefield], what, false),
            join(excluded.iter().map(|z| zone_words(*z,Who::Any).to_string()).collect(),"or")
        ),
        Trigger::GraveyardGroupWhileCounters{what,kind,at_least}=>{
            let count=match at_least.get(){
                1=>format!("a {} counter",counter(*kind)),
                n=>format!("{} or more {} counters",num(n),counter(*kind)),
            };
            format!("{} while this permanent has {count} on it",changes_zone(&[],&[AffectZone::Graveyard],what,true))
        },
        Trigger::UnplayedLandGroup(what) => format!(
            "{} without being played",
            changes_zone(&[], &[AffectZone::Battlefield], what, true)
        ),
        Trigger::LeavesWithoutDying { what, one_or_more } => format!(
            "{} without dying",
            changes_zone(&[AffectZone::Battlefield], &[], what, *one_or_more)
        ),
        // D-112.
        Trigger::ChangesZone {
            from,
            to,
            what,
            one_or_more,
        } => changes_zone(from, to, what, *one_or_more),
        Trigger::RolledDice { who } | Trigger::RolledDiceResult { who } | Trigger::RolledDie { who, .. } => {
            let who = match who {
                Who::Any => "a player",
                Who::You => "you",
                Who::Opponent => "an opponent",
            };
            let verb = verb_you(who, "roll", "rolls");
            let number = match t {
                Trigger::RolledDie { sides, natural, result, .. } => {
                    let die = sides.map_or_else(|| "die".to_string(), |s| format!("d{s}"));
                    let result_kind = if *natural { "natural result" } else { "result" };
                    match result {
                        None => format!("a {die}"),
                        Some(crate::DieFilter::Highest) => format!("a {die}'s highest {result_kind}"),
                        Some(crate::DieFilter::Compare(cmp, n)) => {
                            let condition = match cmp {
                                Cmp::AtLeast => format!("{n} or greater"),
                                Cmp::AtMost => format!("{n} or less"),
                                Cmp::Exactly => n.to_string(),
                                Cmp::Not => format!("any number except {n}"),
                            };
                            format!("a {die} with a {result_kind} of {condition}")
                        }
                    }
                }
                _ => "one or more dice".to_string(),
            };
            format!("Whenever {verb} {number}")
        }
        Trigger::FlippedCoin { who, won } => {
            let who = match who {
                Who::Any => "a player",
                Who::You => "you",
                Who::Opponent => "an opponent",
            };
            let act = if *won {
                verb_you(who, "win", "wins")
            } else {
                verb_you(who, "lose", "loses")
            };
            format!("Whenever {act} a coin flip")
        }
        Trigger::SpellCountered { by, cast_by_you } => {
            let spell = if *cast_by_you { "a spell you cast" } else { "a spell" };
            match by {
                Who::Any => format!("Whenever {spell} is countered"),
                Who::You => format!("Whenever a spell or ability you control counters {spell}"),
                Who::Opponent => format!("Whenever a spell or ability an opponent controls counters {spell}"),
            }
        }
        Trigger::CommitsCrime(who)=>match who{
            Who::You=>"Whenever you commit a crime".into(),
            Who::Opponent=>"Whenever an opponent commits a crime".into(),
            Who::Any=>"Whenever a player commits a crime".into(),
        },
        Trigger::SearchesOwnLibrary(who) => match who {
            Who::Any => "Whenever a player searches their library".into(),
            Who::You => "Whenever you search your library".into(),
            Who::Opponent => "Whenever an opponent searches their library".into(),
        },
        Trigger::Discovers(who) => match who {
            Who::You => "Whenever you discover".into(),
            Who::Opponent => "Whenever an opponent discovers".into(),
            Who::Any => "Whenever a player discovers".into(),
        },
        Trigger::ProliferatesWhileInGraveyard => "When you proliferate".into(),
        Trigger::Proliferates(who) => match who {
            Who::You => "Whenever you proliferate".into(),
            Who::Opponent => "Whenever an opponent proliferates".into(),
            Who::Any => "Whenever a player proliferates".into(),
        },
        Trigger::Investigates { who, first_only } => {
            let action = match who {
                Who::Any => "a player investigates",
                Who::You => "you investigate",
                Who::Opponent => "an opponent investigates",
            };
            let when = if *first_only {
                " for the first time each turn"
            } else {
                ""
            };
            format!("Whenever {action}{when}")
        }
        Trigger::TokensCreated {
            by,
            what,
            one_or_more,
        } => {
            let who = match by {
                Who::Any => "a player creates",
                Who::You => "you create",
                Who::Opponent => "an opponent creates",
            };
            let tokens = match what {
                ObjFilter::Matching(s) => {
                    let mut s = s.clone();
                    s.token = Some(true);
                    // (Created under its creator's control, CR 111.2.)
                    if s.controller == *by {
                        s.controller = Who::Any;
                    }
                    if s.owner == *by {
                        s.owner = Who::Any;
                    }
                    if *one_or_more {
                        format!("one or more {}", selector(&s, true))
                    } else {
                        with_article(&selector(&s, false))
                    }
                }
                f => obj_filter(f),
            };
            format!("Whenever {who} {tokens}")
        }
        Trigger::OpponentTargets{what,also_you}=>format!("Whenever {}{} becomes the target of a spell or ability an opponent controls",if *also_you {"you or "}else{""},obj_filter(what)),
        Trigger::PermanentTargeted{what,by,source}=>format!("Whenever {} becomes the target of {}{}",obj_filter(what),
            match source {
                crate::TargetingSource::SpellOrAbility=>"a spell or ability",
                crate::TargetingSource::Spell=>"a spell",
                crate::TargetingSource::InstantOrSorcery=>"an instant or sorcery spell",
            },
            match by {
                Who::Any=>"",
                Who::You=>" you control",
                Who::Opponent=>" an opponent controls",
            }),
        Trigger::Ward => "Whenever this permanent becomes the target of a spell or ability an opponent controls".into(),
        Trigger::FirstTargetThisTurn { valiant } => format!(
            "Whenever this permanent becomes the target of a spell or ability{} for the first time each turn",
            if *valiant { " you control" } else { "" }
        ),
        Trigger::BecomesTarget { by, only_spells } => format!(
            "Whenever this permanent becomes the target of a spell{}{}",
            if *only_spells { "" } else { " or ability" },
            match by {
                Who::Any => "",
                Who::You => " you control",
                Who::Opponent => " an opponent controls",
            }
        ),
        Trigger::SpellCopied(by) => {
            let actor = match by {
                Who::You => "you copy",
                Who::Opponent => "an opponent copies",
                Who::Any => "a player copies",
            };
            format!("Whenever {actor} a spell")
        }
        Trigger::CastWithTargets(by) => {
            let actor = match by {
                Who::You => "you cast",
                Who::Opponent => "an opponent casts",
                Who::Any => "a player casts",
            };
            format!("Whenever {actor} a spell with one or more targets")
        }
        Trigger::CastAfterFirst { by, kind } => {
            let what = kind.map_or_else(|| "spell".into(),|k| format!("{} spell",types(&[k],"or")));
            let (actor,whose) = match by {
                Who::You => ("you cast", "your"),
                Who::Opponent => ("an opponent casts", "their"),
                Who::Any => ("a player casts", "their"),
            };
            format!("Whenever {actor} {} other than {whose} first {what} each turn", with_article(&what))
        }
        Trigger::Cast {
            by,
            types: ts,
            spells,
            ..
        }
        | Trigger::CastTargeting {
            by,
            types: ts,
            spells,
            ..
        } => {
            // "a creature or artifact spell", "a noncreature spell", "a Spirit spell".
            let mut kinds: Vec<String> = Vec::new();
            if !ts.is_empty() {
                kinds.push(types(ts, "or"));
            }
            if !spells.is_empty() {
                let cards = card_list(spells, false);
                kinds.push(if spells[0].cast.is_some_and(|t| t.card_only) {
                    cards
                } else {
                    as_spells(&cards)
                });
            }
            let what = match kinds.as_slice() {
                [] => "spell".to_string(),
                _ if spells.is_empty() => format!("{} spell", kinds[0]),
                _ if ts.is_empty() => join(kinds, "or"),
                _ => format!("{} spell or {}", kinds[0], join(kinds[1..].to_vec(), "or")),
            };
            // D-175. A single origin shared by all spell alternatives.
            let what = match spells.first().and_then(|s| s.cast) {
                Some(test) => {
                    let except = if test.negated { "anywhere other than " } else { "" };
                    format!("{what} from {except}{}", cast_origin(test))
                }
                None => what,
            };
            let what = if let Trigger::CastTargeting { targets, only, .. } = t {
                let qualifier = if *only { "only " } else { "" };
                format!("{what} that targets {qualifier}{}", target_list(targets))
            } else {
                what
            };
            match t {
                // "Whenever you cast or copy an instant or sorcery spell" (magecraft).
                Trigger::Cast {
                    copies: true,
                    nth: None,
                    ..
                } => format!(
                    "Whenever {} {}",
                    match by {
                        Who::Any => "a player casts or copies",
                        Who::You => "you cast or copy",
                        Who::Opponent => "an opponent casts or copies",
                    },
                    with_article(&what)
                ),
                // "Whenever an opponent casts their first noncreature spell each turn".
                Trigger::Cast { nth: Some(n), .. } => format!(
                    "Whenever {} {} {what} each turn",
                    match by {
                        Who::Any => "a player casts their",
                        Who::You => "you cast your",
                        Who::Opponent => "an opponent casts their",
                    },
                    ordinal(*n)
                ),
                _ => format!(
                    "Whenever {} {}",
                    match by {
                        Who::Any => "a player casts",
                        Who::You => "you cast",
                        Who::Opponent => "an opponent casts",
                    },
                    with_article(&what)
                ),
            }
        }
    }
}

/// What an effect reaching other zones is about (D-091): "instant and sorcery cards in your
/// graveyard", "creatures you control and creature cards you own that aren't on the
/// battlefield".
fn in_zones(s: &Selector, zones: &[crate::AffectZone]) -> String {
    use crate::AffectZone as Z;
    if zones == [Z::Stack] {
        return spell_noun(s, true);
    }
    let yours = s.controller == Who::You || s.owner == Who::You;
    let whose = if yours { "your" } else { "a" };
    let mut off: Vec<String> = Vec::new();
    for z in zones {
        match z {
            Z::Battlefield => {}
            Z::Stack => off.push("on the stack".into()),
            Z::Hand => off.push(format!("in {whose} hand")),
            Z::Graveyard => off.push(format!("in {whose} graveyard")),
            Z::Library => off.push(format!("in {whose} library")),
            Z::Exile => off.push("in exile".into()),
            Z::Command => off.push("in the command zone".into()),
        }
    }
    let mut plain = s.clone();
    plain.controller = Who::Any;
    plain.owner = Who::Any;
    // CR 108.2. "Card" already excludes tokens in these zones.
    if !zones.contains(&Z::Battlefield) && plain.token == Some(false) {
        plain.token = None;
    }
    let cards = card_list(core::slice::from_ref(&plain), true);
    let everywhere = off.len() == 6;
    let elsewhere = if everywhere {
        format!(
            "{cards}{} that aren't on the battlefield",
            if yours { " you own" } else { "" }
        )
    } else {
        format!("{cards} {}", join(off, "or"))
    };
    if s.includes_owned_spells(zones) {
        return format!(
            "{}, {} you control and {elsewhere}",
            selector(s, true),
            as_spells(&cards)
        );
    }
    if zones.contains(&Z::Battlefield) {
        // (On the battlefield every object is a permanent: "noninstant" says nothing.)
        let mut on = s.clone();
        on.not_types
            .retain(|t| !matches!(t, CardType::Instant | CardType::Sorcery));
        if zones.len() == 2 && zones.contains(&Z::Stack) {
            // CR 110.4b. A land cannot be cast.
            let mut spell = s.clone();
            spell.not_types.retain(|t| *t != CardType::Land);
            return format!("{} and {}", selector(&on, true), spell_noun(&spell, true));
        }
        if everywhere && s.controller == Who::You {
            return format!(
                "{}, {} you control, and {elsewhere}",
                selector(&on, true),
                as_spells(&cards)
            );
        }
        if everywhere && s.controller == Who::Any && s.owner == Who::Any {
            // CR 112.1a. A spell copy is a spell but is not
            // represented by a card off the battlefield.
            return format!(
                "{}, {}, and {elsewhere}",
                selector(&on, true),
                as_spells(&cards)
            );
        }
        format!("{} and {elsewhere}", selector(&on, true))
    } else {
        elsewhere
    }
}

/// "activated or triggered", "triggered", "activated".
fn ability_kind(activated: bool, triggered: bool) -> &'static str {
    match (activated, triggered) {
        (true, true) => "activated or triggered",
        (false, true) => "triggered",
        _ => "activated",
    }
}

/// "creature card with mana value 4" -> "creature spell with mana value 4".
fn as_spells(cards: &str) -> String {
    cards
        .split(' ')
        .map(|w| match w {
            "card" => "spell".to_string(),
            "cards" => "spells".to_string(),
            "card," => "spell,".to_string(),
            "cards," => "spells,".to_string(),
            w => w.to_string(),
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// What the object is (an artifact, blue) or has (two counters).
fn object_phrase(s: &Selector) -> (bool, String) {
    // "Is enchanted or equipped": remove the implied permanent
    // noun on each alternative when they take the same verb.
    if !s.one_of.is_empty()
        && *s
            == (Selector {
                one_of: s.one_of.clone(),
                ..Selector::default()
            })
    {
        let parts: Vec<_> = s.one_of.iter().map(object_phrase).collect();
        let has = parts[0].0;
        if parts.iter().all(|(verb, _)| *verb == has) {
            return (
                has,
                join(parts.into_iter().map(|(_, phrase)| phrase).collect(), "or"),
            );
        }
    }
    let text = selector(s, false);
    let typeless = s.types.is_empty() && s.all_types.is_empty();
    match (typeless, text.strip_prefix("permanent with ")) {
        (true, Some(rest)) => (true, rest.to_string()),
        _ => match text.strip_suffix(" permanent") {
            Some(adjectives) if typeless => (false, adjectives.to_string()),
            _ => (false, with_article(&text)),
        },
    }
}

/// CR 611.3a, 613.6: this one object must qualify, even if there are other
/// matching permanents. The host name is filled in by rules_text.
fn qualification(filter: &Selector, attachment: Option<crate::AttachmentTest>) -> String {
    use crate::AttachmentTest;
    if attachment.is_none()
        && *filter
            == (Selector {
                token: Some(true),
                ..Selector::default()
            })
    {
        return "it's a token".to_string();
    }
    if attachment.is_none() && *filter == Selector::was_cast() {
        return "it was cast".to_string();
    }
    let mut parts = Vec::new();
    if filter != &Selector::default() {
        let (has, phrase) = object_phrase(filter);
        parts.push(match phrase.as_str() {
            "nonattacking, nonblocking" => "it isn't attacking or blocking".to_string(),
            "nonattacking" => "it isn't attacking".to_string(),
            "nonblocking" => "it isn't blocking".to_string(),
            _ if has => format!("it has {phrase}"),
            _ => format!("it's {phrase}"),
        });
    }
    if let Some(test) = attachment {
        parts.push(
            match test {
                AttachmentTest::Equipment => "it's equipped",
                AttachmentTest::Aura => "it's enchanted",
                AttachmentTest::OtherAura => "it's enchanted by another Aura",
                AttachmentTest::MultipleEquipment => "two or more Equipment are attached to it",
            }
            .to_string(),
        );
    }
    join(parts, "and")
}

fn monarch_clause(who: Who) -> &'static str {
    match who {
        Who::You => "you are the monarch",
        Who::Opponent => "an opponent is the monarch",
        Who::Any => "a player is the monarch",
    }
}
fn morbid_count(a: &Amount) -> bool {
    matches!(a, Amount::EnteredThisTurn {
        to: AffectZone::Graveyard, from:Some(AffectZone::Battlefield), what
    } if what.as_slice()==[Selector {types:alloc::vec![CardType::Creature],..Selector::default()}])
}

/// "Can't attack unless you control three creatures" is a
/// prohibition for zero to two. Invert only closed, nonnegative
/// integer bounds with a representable adjacent value.
fn restriction_condition(c: &Condition) -> String {
    if let Condition::Compare {
        amount:
            Amount::IfAtLeast {
                test,
                at_least: 1,
                then,
                otherwise,
            },
        cmp,
        n,
    } = c
        && **test == Amount::CitysBlessing
        && !cmp.holds(*then, *n)
        && cmp.holds(*otherwise, *n)
    {
        return "unless you have the city's blessing".into();
    }
    if matches!(c, Condition::ExtraTurn) {
        return "during extra turns".into();
    }
    let inverse = match c {
        Condition::ControlAtMost { what, at_most } => {
            at_most.checked_add(1).map(|at_least| Condition::Control {
                what: what.clone(),
                at_least,
            })
        }
        Condition::Compare { amount, cmp, n } => {
            let reversed = match (cmp, *n) {
                (Cmp::Exactly, n @ 0..=1) if matches!(amount, Amount::Calc(_, Calc::Remainder(d)) if d.get() == 2) => {
                    Some((Cmp::Exactly, 1 - n))
                }
                (Cmp::AtMost, _) | (Cmp::Exactly, 0) => n.checked_add(1).map(|k| (Cmp::AtLeast, k)),
                (Cmp::AtLeast, _)
                    if matches!(
                        amount,
                        Amount::HandSize
                            | Amount::CardsIn {
                                zone: crate::CardZone::Hand,
                                ..
                            }
                    ) =>
                {
                    n.checked_sub(1).map(|k| (Cmp::AtMost, k))
                }
                _ => None,
            };
            reversed.map(|(cmp, n)| Condition::Compare {
                amount: amount.clone(),
                cmp,
                n,
            })
        }
        _ => None,
    };
    if let Some(positive) = inverse
        && let Some(text) = condition(&positive).strip_prefix("if ")
    {
        return format!("unless {text}");
    }
    condition(c)
}

fn attack_destination(on: crate::Taxed) -> &'static str {
    match on {
        crate::Taxed::You => " you",
        crate::Taxed::YouOrYourPlaneswalkers => " you or planeswalkers you control",
        crate::Taxed::YourPlaneswalkers => " planeswalkers you control",
        crate::Taxed::Anyone => "",
    }
}

fn triggering_test(matches: &[Selector], departed: bool) -> String {
    if !departed && matches == [Selector::attacking_an_opponent()] {
        return "if it's attacking one of your opponents".into();
    }
    if departed && matches.len() == 1 && matches[0].attacking == Some(true) {
        return "if it was attacking".into();
    }
    let text = condition(&Condition::Is {
        what: ObjRef::Triggering,
        matches: matches.to_vec(),
        negated: false,
    });
    if departed {
        text.replace("it's ", "it was ")
            .replace("it has ", "it had ")
    } else {
        text
    }
}

fn condition(c: &Condition) -> String {
    if matches!(
        c,
        Condition::Compare {
            amount: Amount::LifeThisTurn {
                players: Who::Opponent,
                gained: false
            },
            cmp: Cmp::AtLeast,
            n: 1
        }
    ) {
        return "if an opponent lost life this turn".into();
    }
    if let Condition::Compare {
        amount:
            Amount::CastThisTurn {
                by: Who::You,
                spells,
                from_your_hand: false,
                card_types: false,
            },
        cmp: Cmp::AtLeast,
        n: 2,
    } = c
        && spells.is_empty()
    {
        return "if you've cast at least two spells this turn".into();
    }
    if let Condition::Compare {
        amount: Amount::Calc(count, Calc::Remainder(d)),
        cmp: Cmp::Exactly,
        n: n @ 0..=1,
    } = c
        && d.get() == 2
    {
        let parity = if *n == 0 { "even" } else { "odd" };
        if matches!(count.as_ref(), Amount::AllCountersOnThis) {
            return format!("if this permanent has an {parity} number of counters on it");
        }
        return format!("if {} is {parity}", amount(count));
    }
    if let Condition::Compare {
        amount: Amount::IfForetold { then, otherwise },
        cmp,
        n,
    } = c
        && cmp.holds(*then, *n) != cmp.holds(*otherwise, *n)
    {
        return if cmp.holds(*then, *n) {
            "if this spell was foretold"
        } else {
            "if this spell wasn't foretold"
        }
        .into();
    }
    if let Condition::Compare {
        amount: Amount::IfBlighted { then, otherwise },
        cmp,
        n,
    } = c
        && cmp.holds(*then, *n) != cmp.holds(*otherwise, *n)
    {
        return if cmp.holds(*then, *n) {
            "if the blight cost was paid"
        } else {
            "if the blight cost wasn't paid"
        }
        .into();
    }
    if let Condition::Compare {
        amount: Amount::IfWaterbent { then, otherwise },
        cmp,
        n,
    } = c
        && cmp.holds(*then, *n) != cmp.holds(*otherwise, *n)
    {
        return if cmp.holds(*then, *n) {
            "if the waterbend cost was paid"
        } else {
            "if the waterbend cost wasn't paid"
        }
        .into();
    }
    if let Condition::Compare {
        amount:
            Amount::IfBargained {
                then,
                otherwise,
                times_x: false,
            },
        cmp,
        n,
    } = c
        && cmp.holds(*then, *n) != cmp.holds(*otherwise, *n)
    {
        return if cmp.holds(*then, *n) {
            "if this spell was bargained"
        } else {
            "if this spell wasn't bargained"
        }
        .into();
    }
    if let Condition::Compare {
        amount: Amount::IfKicked { then, otherwise },
        cmp,
        n,
    } = c
        && cmp.holds(*then, *n) != cmp.holds(*otherwise, *n)
    {
        return if cmp.holds(*then, *n) {
            "if this spell was kicked"
        } else {
            "if this spell wasn't kicked"
        }
        .into();
    }
    // D-144. Describe a test of the two possible answers directly:
    // testing whether a 1-or-0 expression equals 1 asks the original
    // question. Asking whether it equals 0 negates the question.
    if let Condition::Compare {
        amount:
            Amount::IfAtLeast {
                test,
                at_least,
                then,
                otherwise,
            },
        cmp,
        n,
    } = c
        && *at_least > 0
        && cmp.holds(*then, *n) != cmp.holds(*otherwise, *n)
    {
        let (cmp, n) = if cmp.holds(*then, *n) {
            (Cmp::AtLeast, *at_least)
        } else {
            (Cmp::AtMost, *at_least - 1)
        };
        return condition(&Condition::Compare {
            amount: *test.clone(),
            cmp,
            n,
        });
    }
    match c {
        Condition::Compare{amount:Amount::IfCastFrom{zone,then,otherwise:0},cmp:Cmp::AtLeast,n:1}
            if **then==Amount::Fixed(1) => format!("if this spell was cast from {}",zone_words(*zone,Who::Any)),
        Condition::Compare{amount:Amount::CastManaType(kind),cmp:Cmp::AtLeast,n:1}=>format!(
            "if {} mana was spent to cast this spell",mana_name(*kind)),
        Condition::Compare{amount:Amount::CastManaType(kind),cmp:Cmp::Exactly,n:0}=>format!(
            "if no {} mana was spent to cast this spell",mana_name(*kind)),
        Condition::Compare{amount:Amount::CastManaType(kind),cmp:Cmp::AtLeast,n}=>format!(
            "if at least {} {} mana was spent to cast this spell",number_word(*n),mana_name(*kind)),
        Condition::Compare {
            amount: Amount::Noted(cards),
            cmp: Cmp::AtLeast,
            n,
        } if cards.as_slice()==[Selector{controller:Who::You,token:Some(false),..Selector::default()}] =>
            format!("if at least {} of those permanents were nontoken permanents you controlled",num(*n)),
        Condition::Compare {
            amount: Amount::Noted(cards),
            cmp: Cmp::AtLeast,
            n: 1,
        } if cards.as_slice() == [Selector {
            declared: Some(crate::DeclarationTest::Attacked(true)),
            ..Selector::default()
        }] => "if one or more of those cards attacked this turn".into(),
        Condition::Compare {amount: Amount::DiscardsThisTurn(who),cmp:Cmp::AtLeast,n:1}=>
            format!("if {} discarded a card this turn",match who {
                Who::You => "you", Who::Opponent => "an opponent", Who::Any => "a player",
            }),
        Condition::Compare {amount:Amount::SacrificedThisTurn(kind),cmp:Cmp::AtLeast,n:1}=>
            format!("if you sacrificed {} this turn",with_article(sacrifice_noun(*kind))),
        Condition::Compare {amount:Amount::SacrificedThisTurn(kind),cmp:Cmp::AtLeast,n}=>
            format!("if you sacrificed {} or more {}s this turn",num(*n),sacrifice_noun(*kind)),
        Condition::Compare {amount:Amount::PlaneswalkerActivationsThisTurn,cmp:Cmp::Exactly,n:0}=>"if you didn't activate a loyalty ability of a planeswalker this turn".into(),
        Condition::Compare { amount: Amount::PlayersWithHandAtMost(n), cmp: Cmp::AtLeast, n: 1 } => {
            format!("if a player has {} or fewer cards in hand", num(*n))
        }
        Condition::Compare { amount: Amount::HandOf(PlayerRef::TriggeringPlayer), cmp, n } => {
            let Some(count) = hand_count_phrase(*cmp, *n) else {
                return format!("if the number of cards in that player's hand isn't {n}");
            };
            format!("if that player has {count} in hand")
        }
        Condition::Compare {
            amount: Amount::AllCardsInExile,
            cmp: Cmp::AtLeast,
            n,
        } => format!("if there are {} or more cards in exile", num(*n)),
        Condition::Compare { amount: Amount::HandSize, cmp, n } => {
            let Some(count) = hand_count_phrase(*cmp, *n) else {
                return format!("if the number of cards in your hand isn't {n}");
            };
            format!("if you have {count} in your hand")
        }
        Condition::Compare {
            amount: Amount::TriggeringPlayerLifeShortfall(n),
            cmp: Cmp::AtLeast,
            n: 1,
        } => format!("if that player lost less than {n} life this turn"),
        Condition::Compare {
            amount: Amount::TriggeringSpellManaShortfall,
            cmp: Cmp::AtLeast,
            n: 1,
        } => "if the amount of mana spent to cast that spell was less than its mana value".into(),
        Condition::Compare {
            amount: Amount::TriggeringSpellManaSpent,
            cmp: Cmp::Exactly | Cmp::AtMost,
            n: 0,
        } => "if no mana was spent to cast that spell".into(),
        Condition::Compare {
            amount: Amount::TriggeringSpellManaSpent,
            cmp: Cmp::AtLeast,
            n,
        } => format!("if at least {} mana was spent to cast that spell", num(*n)),
        Condition::Compare {
            amount: Amount::Party,
            cmp: Cmp::AtLeast | Cmp::Exactly,
            n: 4,
        } => "if you have a full party".into(),
        Condition::Compare {
            amount: Amount::HaveRingBearer,
            cmp: Cmp::Exactly,
            n: 0,
        } => "if you don't control a Ring-bearer".into(),
        Condition::Compare {
            amount: Amount::TemptationsAsBearer,
            cmp: Cmp::AtLeast,
            n,
        } if *n > 0 => format!("if this permanent is your Ring-bearer and the Ring has tempted you {} or more times this game", num(*n)),
        Condition::Compare {
            amount: Amount::CountersPlacedThisTurn(which),
            cmp: Cmp::AtLeast, n: 1,
        } => {
            use crate::CounterHistory::*;
            match which {
                AnyOnCreatures => "if you've put a counter on a creature this turn",
                PlusOnCreatures => "if you've put a +1/+1 counter on a creature this turn",
                PlusOnYourCreatures => "if you've put a +1/+1 counter on a creature under your control this turn",
                PlusOnYourPermanents => "if a +1/+1 counter was put on a permanent under your control this turn",
            }.into()
        }
        Condition::Compare {
            amount: Amount::EnergyRemovedThisTurn,
            cmp: Cmp::AtLeast,
            n,
        } => format!("if you've paid or lost {} or more {{E}} this turn",num(*n)),
        Condition::Compare {
            amount: Amount::EnduringStory,
            cmp: Cmp::AtLeast | Cmp::Exactly,
            n: 1,
        } => "if you have an enduring story".into(),
        Condition::Compare {
            amount: Amount::EnduringStory,
            cmp: Cmp::AtMost | Cmp::Exactly,
            n: 0,
        } => "if you don't have an enduring story".into(),
        Condition::Compare {
            amount: Amount::CitysBlessing,
            cmp: Cmp::AtLeast | Cmp::Exactly,
            n: 1,
        } => "if you have the city's blessing".into(),
        Condition::Compare {
            amount: Amount::CitysBlessing,
            cmp: Cmp::AtMost | Cmp::Exactly,
            n: 0,
        } => "if you don't have the city's blessing".into(),
        Condition::Compare {
            amount: Amount::Monarch(who),
            cmp: Cmp::AtLeast | Cmp::Exactly,
            n: 1,
        } => format!("if {}", monarch_clause(*who)),
        Condition::Compare {
            amount: Amount::Monarch(Who::You),
            cmp: Cmp::AtMost | Cmp::Exactly,
            n: 0,
        } => "if you aren't the monarch".into(),
        Condition::Compare {
            amount: Amount::Monarch(Who::Any),
            cmp: Cmp::AtMost | Cmp::Exactly,
            n: 0,
        } => "if there is no monarch".into(),
        Condition::Compare {
            amount: Amount::AttackersDeclared,
            cmp: Cmp::AtLeast,
            n: 1,
        } => "if you attacked this turn".into(),
        Condition::Compare {
            amount: Amount::NoncombatDamageOfColor(c),
            cmp: Cmp::AtLeast,
            n,
        } if *n > 0 => format!("if {} sources you controlled dealt {n} or more noncombat damage this turn", color(*c)),
        Condition::Compare {
            amount: Amount::SourceDamageReceivedThisTurn,
            cmp: Cmp::AtLeast,
            n,
        } => format!("if {n} or more damage was dealt to it this turn"),
        Condition::Compare {
            amount: Amount::MaxOpponentDamageThisTurn,
            cmp: Cmp::AtLeast,
            n,
        } if *n > 0 => format!("if an opponent was dealt {n} or more damage this turn"),
        Condition::Compare {
            amount: Amount::AttackersDeclared,
            cmp: Cmp::AtMost | Cmp::Exactly,
            n: 0,
        } => "if you didn't attack this turn".into(),
        Condition::Compare {
            amount: Amount::AttackersDeclared,
            cmp: Cmp::AtLeast,
            n,
        } => format!(
            "if you attacked with {} or more creatures this turn",
            num(*n)
        ),
        Condition::Compare {
            amount: a,
            cmp: Cmp::AtLeast,
            n: 1,
        } if morbid_count(a) => "if a creature died this turn".into(),
        Condition::Compare {
            amount: a,
            cmp: Cmp::AtMost,
            n: 0,
        } if morbid_count(a) => "if no creature died this turn".into(),
        Condition::Compare { amount: Amount::Void,cmp:Cmp::AtLeast,n:1 } =>
            "if a nonland permanent left the battlefield this turn or a spell was warped this turn".into(),
        Condition::Compare { amount: Amount::Void,cmp:Cmp::AtMost,n:0 } =>
            "if no nonland permanent left the battlefield this turn and no spell was warped this turn".into(),
        Condition::Compare {
            amount: Amount::Revolt,
            cmp: Cmp::AtLeast,
            n: 1,
        } => "if a permanent you controlled left the battlefield this turn".into(),
        Condition::Compare {
            amount: Amount::Revolt,
            cmp: Cmp::AtMost,
            n: 0,
        } => "if no permanent you controlled left the battlefield this turn".into(),
        Condition::Compare {
            amount: Amount::TriggeringPlayerCounters(kind),
            cmp: Cmp::Exactly | Cmp::AtMost, n:0,
        } => format!("if that player has no {} counters",counter(*kind)),
        // "If an opponent has three or more poison counters" (corrupted), "if you have
        // three or more {E}" (CR 122.1).
        Condition::Compare {
            amount:
                Amount::PlayerCounters {
                    players,
                    kind,
                    highest,
                },
            cmp: Cmp::AtLeast,
            n,
        } if *n > 0 && (*highest || *players == Who::You) => {
            let what = if *kind == CounterKind::ENERGY {
                "{E}".to_string()
            } else if *n == 1 {
                format!("{} counter", counter(*kind))
            } else {
                format!("{} counters", counter(*kind))
            };
            let who = match players {
                Who::You => "you have",
                Who::Opponent => "an opponent has",
                Who::Any => "a player has",
            };
            if *n == 1 && *kind != CounterKind::ENERGY {
                format!("if {who} a {what}")
            } else {
                format!("if {who} {} or more {what}", num(*n))
            }
        }
        Condition::Compare {
            amount: Amount::CountersOnThis(kind),
            cmp: Cmp::AtLeast,
            n,
        } if *n > 1 => format!("if this permanent has {} or more {} counters on it", num(*n), counter(*kind)),
        // "If this creature has no +1/+1 counters on it" (CR 701.46a, Adapt).
        Condition::Compare {
            amount: Amount::CountersOnThis(kind),
            cmp: Cmp::Exactly,
            n: 0,
        } => format!("if this permanent has no {} counters on it", counter(*kind)),
        Condition::Compare {
            amount: Amount::TriggeringMatches { matches, departed },
            cmp: Cmp::AtLeast | Cmp::Exactly,
            n: 1,
        } => triggering_test(matches,*departed),
        Condition::Compare { amount: Amount::Outcome(crate::Outcome::CountersRemoved), cmp: Cmp::AtLeast, n: 1 } =>
            "if you removed any counters this way".into(),
        Condition::Compare { amount: Amount::Outcome(crate::Outcome::CountersRemoved), cmp: Cmp::AtLeast, n } =>
            format!("if you removed {} or more counters this way", num(*n)),
        Condition::Compare { amount: Amount::Outcome(crate::Outcome::CountersRemoved), cmp: Cmp::Exactly, n:0 } =>
            "if you didn't remove any counters this way".into(),
        Condition::Compare { amount: Amount::LifeTotal, cmp: Cmp::AtMost, n: 0 } =>
            "if your life total is 0 or less".into(),
        Condition::Compare{amount:Amount::FewestControlled{players:Who::Opponent,of},cmp:Cmp::Exactly|Cmp::AtMost,n:0}=>format!("if an opponent controls no {}",selector(of,true)),
        Condition::Compare{amount:Amount::FewestControlled{players:Who::Any,of},cmp:Cmp::Exactly|Cmp::AtMost,n:0}=>format!("if a player controls no {}",selector(of,true)),
        Condition::Compare { amount: Amount::PaidDiscard(test), cmp: Cmp::AtLeast, n: 1 } => {
            use crate::DiscardTest as D;
            let word = match test {
                D::Type(t)=>card_type(*t),
                D::OfType(t)=>t.name(),
                D::Land=>"land",
                D::Nonland=>"nonland",
            };
            format!("if the discarded card was {} card",with_article(word))
        }
        Condition::Compare { amount: Amount::PaidSacrifice(s), cmp: Cmp::AtLeast, n: 1 }
            if let Some(what) = {
                use crate::SacrificeMeasure as S;
                match s {
                    S::Legendary => Some("legendary permanent".into()),
                    S::LegendaryCreature => Some("legendary creature".into()),
                    S::OfType(t) => Some(t.name().into()),
                    S::Outlaw => Some("outlaw".into()),
                    S::Color(c) => Some(format!("{} permanent",color(*c))),
                    S::Type(t) => Some(card_type(*t).into()),
                    S::Vehicle => Some("Vehicle".into()),
                    S::Treasure => Some("Treasure".into()),
                    S::Modified => Some("modified permanent".into()),
                    _ => None,
                }
            } => format!("if you sacrificed {} this way", with_article(&what)),
        Condition::Compare { amount: a, cmp, n } => {
            let what = amount(a);
            match cmp {
                Cmp::AtLeast => format!("if {what} is {n} or more"),
                Cmp::AtMost if *n == 0 => format!("if {what} is 0"),
                Cmp::AtMost => format!("if {what} is {n} or less"),
                Cmp::Exactly => format!("if {what} is exactly {n}"),
                Cmp::Not => format!("if {what} is not {n}"),
            }
        }
        test @ Condition::SourceMatches { .. } if *test == crate::attached_to_creature() =>
            "if this permanent is attached to a creature".into(),
        Condition::SourceMatches { what, or_control } => {
            let mut text = if let Some(token) = what.token
                && *what == (Selector { token: Some(token), ..Selector::default() }) {
                if token { "if this permanent is a token" } else { "if this permanent isn't a token" }.to_string()
            } else if what.entered == Some(Entered::ThisTurn)
                && *what
                    == (Selector {
                        entered: what.entered,
                        ..Selector::default()
                    }) {
                "if this permanent entered this turn".to_string()
            } else {
                let (has, description) = object_phrase(what);
                let verb = if has { "has" } else { "is" };
                format!("if this permanent {verb} {description}")
            };
            if let Some(other) = or_control {
                let mut kind = other.as_ref().clone();
                kind.controller = Who::Any;
                text.push_str(&format!(
                    " or you control {}",
                    with_article(&selector(&kind, false))
                ));
            }
            text
        }
        Condition::PlayerComparison(test) => {
            use crate::PlayerComparison::*;
            match test {
                LifeAtLeastStartingPlus(0) => {
                    "if your life total is at least your starting life total".into()
                }
                LifeAtLeastStartingPlus(1) => {
                    "if your life total is greater than your starting life total".into()
                }
                LifeAtLeastStartingPlus(n) => {
                    format!("if you have at least {n} life more than your starting life total")
                }
                LifeBelowStarting => "if your life total is less than your starting life total".into(),
                LifeAtMostHalfStarting => {
                    "if your life total is less than or equal to half your starting life total"
                        .into()
                }
                LostLifeThisTurn { opponent, at_least } => {
                    let who = if *opponent { "an opponent" } else { "a player" };
                    format!("if {who} lost {at_least} or more life this turn")
                }
                YourFirstTurns(1) => "if it's your first turn of the game".into(),
                YourFirstTurns(2) => "if it's your first or second turn of the game".into(),
                YourFirstTurns(3) => "if it's your first, second, or third turn of the game".into(),
                YourFirstTurns(n) => format!("if it's one of your first {n} turns of the game"),
                OpponentHasLessLife => "if you have more life than an opponent".into(),
                MoreCardsInHandThanEachOpponent => "if you have more cards in hand than each opponent".into(),
                OpponentHasMoreCardsInHand => {
                    "if an opponent has more cards in hand than you".into()
                }
            }
        }
        Condition::DeclaredAttackingYouOrWalker { at_least } => format!(
            "if {} or more of those creatures are attacking you and/or planeswalkers you control",
            num(*at_least)
        ),
        Condition::ReturnedUnderYou => "if it entered under your control".into(),
        Condition::NoneAttackedYou => "if none of those creatures attacked you".into(),
        Condition::LibraryAtMost(limit) => format!(
            "if {} is greater than or equal to the number of cards in your library",
            amount(limit)
        ),
        Condition::TriggeringPlayerControlsMore(of) => format!(
            "if that player controls more {} than you", selector(of, true)
        ),
        Condition::TriggeringPlayerOwnsMarkedExile{kind,at_least} => format!("that player owns {} or more cards in exile with {} counters on them",num(*at_least),counter(*kind)),
        Condition::TriggeringPlayerLifeAtMost(n) => format!("if that player has {n} or less life"),
        Condition::TriggeringPlayerMost(what) => match what {
            crate::PlayerMeasure::HandSize => "if that player has more cards in hand than each other player".into(),
            crate::PlayerMeasure::Lands => "if that player controls more lands than each other player".into(),
            crate::PlayerMeasure::Life => "if that player has more life than each other player".into(),
        },
        Condition::TriggeringPlayerNotActive => "if it isn't that player's turn".into(),
        Condition::TriggeringPlayerCount { permanents, cmp, n } => {
            let count = match cmp {
                Cmp::AtLeast => format!("at least {}", num(*n)),
                Cmp::AtMost => format!("at most {}", num(*n)),
                Cmp::Exactly if *n == 0 => "no".into(),
                Cmp::Exactly => format!("exactly {}", num(*n)),
                Cmp::Not => format!("a number other than {}", num(*n)),
            };
            match permanents {
                Some(s) => format!("if that player controls {count} {}", selector(s, *n != 1)),
                None => format!(
                    "if that player has {count} {} in hand",
                    if *n == 1 { "card" } else { "cards" }
                ),
            }
        }
        Condition::ManaSpent { colors, paid } => {
            let symbols = colors
                .iter()
                .map(|c| crate::ManaType::from_color(*c).symbol())
                .collect::<String>();
            let verb = if *paid { "was" } else { "wasn't" };
            format!("if {symbols} {verb} spent to cast it")
        }
        Condition::EnteringPowerLessThanSource => "if that creature's power is less than this permanent's power".into(),
        Condition::EnteringPowerGreater => "if its power is greater than each other creature's power".into(),
        Condition::ControlGreatestPower => "if you control a creature with the greatest power among creatures on the battlefield".into(),
        Condition::ControlGreatestToughness => "if you control a creature with the greatest toughness among creatures on the battlefield".into(),
        Condition::ControlGreatestManaValue(ty) => format!(
            "if you control the {} with the greatest mana value or tied for the greatest mana value",
            card_type(*ty)
        ),
        Condition::EnteringNameUnique => "if it doesn't have the same name as another creature you control or a creature card in your graveyard".into(),
        Condition::Unprepared => "if this permanent isn't prepared".into(),
        Condition::Harnessed => "if this permanent is harnessed".into(),
        Condition::ChosenWord(word) => format!("if you chose {}",word.text()),
        Condition::MeldPartner { kind, name, graveyard_lands } => {
            let lands=graveyard_lands.map_or_else(String::new,|n|
                format!("there are {} or more land cards in your graveyard and ",num(n)));
            format!("if {lands}you both own and control this permanent and {} named {name}",with_article(card_type(*kind)))
        }
        Condition::ClassLevel { level, at_least } => {
            let higher = if *at_least { " or higher" } else { "" };
            format!("if this permanent is level {level}{higher}")
        }
        Condition::FromHandAndAnotherNamed(name)=>format!("if this spell was cast from your hand and you've cast another spell named {name} this game"),
        Condition::SpellWasCast { test, main_phase } => {
            let action = match (test.by, test.negated) {
                (Who::You, true) => "you didn't cast this spell",
                (Who::You, false) => "you cast this spell",
                (_, true) => "this spell wasn't cast",
                (_, false) => "this spell was cast",
            };
            let from = if test.from.is_some() {
                format!(" from {}", cast_origin(*test))
            } else {
                String::new()
            };
            let when = if *main_phase {
                " during your main phase"
            } else {
                ""
            };
            format!("if {action}{from}{when}")
        }
        Condition::TargetAtMost { what, count } => {
            let property = match what {
                crate::Measure::Power => "power",
                crate::Measure::Toughness => "toughness",
                crate::Measure::ColorCount => "number of colors",
                crate::Measure::ManaValue => "mana value",
            };
            format!(
                "if its {property} is less than or equal to {}",
                amount(count)
            )
        }
        Condition::OpponentHasMoreLife => "if an opponent has more life than you".into(),
        Condition::OpponentControlsMore(of) => format!(
            "if an opponent controls more {} than you",
            selector(of, true)
        ),
        Condition::LifeAtMost(n) => format!("if you have {n} or less life"),
        Condition::LifeAtLeast(n) => format!("if you have {n} or more life"),
        Condition::CardsInGraveyard { cards, at_least } => format!(
            "if you have {} or more {}s in your graveyard",
            num(*at_least),
            card_noun(cards)
        ),
        Condition::AttackingHighestLifePlayer=>"if it's attacking the player with the most life or tied for most life".into(),
        Condition::DuringTurn { yours, other } => {
            let turn = if *yours { "it's your turn" } else { "it's not your turn" };
            let next = condition(other);
            format!("if {turn} and {}", next.strip_prefix("if ").unwrap_or(&next))
        }
        Condition::MaxSpeed(true)=>"if you have max speed".into(),
        Condition::MaxSpeed(false)=>"if your speed is less than 4".into(),
        Condition::ActivePlayerAttackedYou=>"if that player attacked you this turn".into(),
        Condition::IncompleteTomb=>"if you haven't completed Tomb of Annihilation".into(),
        Condition::CompletedDungeon=>"if you've completed a dungeon".into(),
        Condition::HasInitiative=>"if you have the initiative".into(),
        Condition::PoisonedPlayerUnderAttack=>"if one or more players being attacked are poisoned".into(),
        Condition::OpponentHitByLegendaryCreature=>"if an opponent was dealt combat damage by a legendary creature this turn".into(),
        Condition::CombatDamageBy(kind)=>format!("if a player was dealt combat damage by {} this turn",with_article(kind.name())),
        Condition::AttackedWithToken=>"if you attacked with a token this turn".into(),
        Condition::OpponentPermanentExcess=>"if a creature or planeswalker an opponent controlled was dealt excess damage this turn".into(),
        Condition::SourceMonstrous => "if this creature is monstrous".into(),
        Condition::PutLoreOnSourceThisTurn=>"if you put a lore counter on this permanent this turn".into(),
        Condition::SourceReceivedCounterThisTurn=>"if a counter was put on this permanent this turn".into(),
        Condition::DescendedThisTurn=>"if you descended this turn".into(),
        Condition::OpponentSearchedOwnLibrary=>"if an opponent searched their library this turn".into(),
        Condition::YourEndStep => "if it's your end step".to_string(),
        Condition::YourTurn => "if it's your turn".to_string(),
        Condition::YourMainPhase => "if it's your main phase".to_string(),
        Condition::DuringCombat => "if it's a combat phase".to_string(),
        Condition::GainedAndLostLife => "if you gained and lost life this turn".to_string(),
        Condition::BentAllThisTurn => "if you've done all four this turn".to_string(),
        Condition::GraveyardDepartures{minimum,or_sacrificed}=>{
            let mut text=if *minimum==1{
                "if a card left your graveyard this turn".to_string()
            }else{
                format!("if {} or more cards left your graveyard this turn",num(*minimum))
            };
            if let Some(kind)=or_sacrificed{
                text.push_str(&format!(" or if you sacrificed {} this turn",with_article(sacrifice_noun(*kind))));
            }
            text
        }
        Condition::NoCombatDamageSinceLastTurn => "if you haven't been dealt combat damage since your last turn".to_string(),
        Condition::AnotherCreatureEnteredLastTurn => "if another creature entered under your control last turn".to_string(),
        Condition::NoSpellsLastTurn => "if no spells were cast last turn".to_string(),
        Condition::OpponentCastAtLeast(1) => "if an opponent cast a spell this turn".into(),
        Condition::OpponentCastAtLeast(n) => format!("if an opponent cast {} or more spells this turn",num(*n)),
        Condition::PlayerCastTwoLastTurn => {
            "if a player cast two or more spells last turn".to_string()
        }
        Condition::ExtraTurn => "if it's an extra turn".into(),
        Condition::NotYourTurn => "if it's not your turn".to_string(),
        Condition::Evolve => "if that creature has greater power or toughness than this creature".into(),
        Condition::AttackedOpponentMoreLife => "if that opponent has more life than another of your opponents".into(),
        Condition::NoOtherAttackerAtPlayer => "if no other creatures are attacking that player".into(),
        Condition::AttackedOpponentHighestLife => "if no other opponent has more life than that player".into(),
        Condition::DefenderControlsMore(kind)=>format!(
            "if defending player controls more {} than you",types_plural(&[*kind],"or")
        ),
        Condition::DefendingThisAttack => "if you're the defending player".into(),
        Condition::EquippedInCombatWith(kinds)=>format!(
            "if it's blocking or blocked by {}",with_article(&join(kinds.clone(),"or"))
        ),
        Condition::RollBeatsDamageOrEquals(n)=>format!("if the result is greater than the damage dealt or the result is {n}"),
        Condition::SourceCountersOrHand{counters,cards}=>format!(
            "if there are {} or more counters on it or you have {} or more cards in hand",num(*counters),num(*cards)
        ),
        Condition::ToSolveWithoutSuspected(kind) => format!("if this Case isn't solved and you control no suspected {}",pluralize(kind.name())),
        Condition::ToSolve { count, threshold } => format!("if this Case isn't solved and {} is {threshold} or more",amount(count)),
        Condition::Solved => "if this Case is solved".into(),
        Condition::CanPair=>"if both creatures are unpaired and you control them".into(),
        Condition::TargetsAnotherYouControl=>"if it targets one or more other permanents you control".into(),
        Condition::HasLinkedExile=>"if there are cards exiled with this permanent".into(),
        Condition::SharesCardTypeWithLinkedExile=>"if it shares a card type with the exiled card".into(),
        Condition::CastWithManaFromThis=>"if mana from this permanent was spent to cast it".into(),
        Condition::CastTreasureMana=>"if mana from a Treasure was spent to cast it".into(),
        Condition::CastCreatureMana(n)=>format!("if {} or more mana from creatures was spent to cast it",n),
        Condition::Increment => "if this is a creature and the amount of mana spent to cast that spell is greater than its power or toughness".into(),
        Condition::CastPaymentExceedsPower => "if the amount of mana spent to cast that spell is greater than this permanent's power".into(),
        Condition::SourceOnBattlefield => "if it's on the battlefield".to_string(),
        Condition::SourceSaddled(true) => "if this creature is saddled".to_string(),
        Condition::SourceSaddled(false) => "if this creature isn't saddled".to_string(),
        Condition::EvidenceCollected => "if evidence was collected".into(),
        Condition::PlayedOutsideHandThisTurn => "if you played a land or cast a spell this turn from anywhere other than your hand".into(),
        Condition::SourceDamagedAnotherCreature => "if this permanent dealt damage to another creature this turn".into(),
        Condition::SourceInYourGraveyard => "if this card is in your graveyard".to_string(),
        Condition::SourceInCommand => "if this card is in the command zone".to_string(),
        Condition::SourceInCommandOrBattlefield => "if it's in the command zone or on the battlefield".to_string(),
        Condition::OpponentsTurn => "if it's an opponent's turn".to_string(),
        Condition::ControlAtMost { what, at_most } => {
            let there = if what.controller == Who::You {
                "you control"
            } else {
                "there are"
            };
            let things = selector(what, true).replace(" you control", "");
            if *at_most == 0 {
                format!("if {there} no {things}")
            } else {
                format!("if {there} {} or fewer {things}", num(*at_most))
            }
        }
        Condition::HandAtMost(0) => "if you have no cards in hand".to_string(),
        Condition::HandAtMost(n) => format!("if you have {} or fewer cards in hand", num(*n)),
        Condition::ControlExceptEntering { what, at_least } => {
            let mut other = what.clone();
            other.controller = Who::Any;
            other.other = true;
            if *at_least == 1 {
                format!("if you control {}", selector(&other, false))
            } else {
                format!("if you control at least {} {}", num(*at_least), selector(&other, true))
            }
        }
        Condition::ControlPair(pair)=>{
            let [first,second]=pair.each_ref().map(|what|condition(&Condition::Control{what:what.clone(),at_least:1}));
            format!("{first} and {}",second.trim_start_matches("if "))
        }
        Condition::CreatureDiedOtherThanTarget=>"if another creature died this turn".into(),
        Condition::ControlExceptTarget(what)=>{
            let bare=Selector{other:false,controller:Who::Any,..what.clone()};
            format!("if you control {} other than that creature or this permanent",with_article(&selector(&bare,false)))
        }
        Condition::Control { what, at_least } => {
            // "you control a Swamp" / "an opponent controls an Island" / "there is a Wall".
            let mut bare = what.clone();
            bare.controller = Who::Any;
            let (things, plural) = if *at_least == 1 {
                (with_article(&selector(&bare, false)), false)
            } else {
                (
                    format!("{} or more {}", num(*at_least), selector(&bare, true)),
                    true,
                )
            };
            match what.controller {
                Who::You => format!("if you control {things}"),
                // Counted over all of them together.
                Who::Opponent if plural => format!("if your opponents control {things}"),
                Who::Opponent => format!("if an opponent controls {things}"),
                Who::Any if plural => format!("if there are {things} on the battlefield"),
                Who::Any => format!("if there is {things} on the battlefield"),
            }
        }
        Condition::ControlCommander { own: false } => "if you control a commander".to_string(),
        Condition::ControlCommander { own: true } => "if you control your commander".to_string(),
        Condition::CastFor(crate::AltKindName::Evoke) => "if its evoke cost was paid".to_string(),
        Condition::CastFor(crate::AltKindName::Rather) => "if this spell's alternative cost was paid".into(),
        Condition::CastFor(crate::AltKindName::Prowl) => "if its prowl cost was paid".into(),
        Condition::CastFor(crate::AltKindName::Escape) => "if it escaped".into(),
        Condition::CastFor(crate::AltKindName::Dash) => "if its dash cost was paid".to_string(),
        Condition::CastFor(crate::AltKindName::Blitz) => "if its blitz cost was paid".to_string(),
        Condition::Impending => "if its impending cost was paid and it has a time counter on it".to_string(),
        // D-119: "if it's an artifact creature", "if this permanent isn't a creature".
        Condition::Is{what:ObjRef::Triggering,matches,negated:false}
            if matches.as_slice()==[Selector{controller:Who::You,..Default::default()}]=>"if you control that permanent".into(),
        Condition::Is {
            what,
            matches,
            negated,
        } => {
            let phrases: Vec<(bool, String)> = matches.iter().map(object_phrase).collect();
            let subject = if *what == ObjRef::This {
                "this permanent"
            } else {
                "it"
            };
            let (has, is): (Vec<_>, Vec<_>) = phrases.into_iter().partition(|(has, _)| *has);
            let list = |v: Vec<(bool, String)>| join(v.into_iter().map(|(_, p)| p).collect(), "or");
            let mut parts = Vec::new();
            if !is.is_empty() {
                parts.push(match (*negated, subject) {
                    (false, "it") => format!("it's {}", list(is)),
                    (false, _) => format!("{subject} is {}", list(is)),
                    (true, _) => format!("{subject} isn't {}", list(is)),
                });
            }
            if !has.is_empty() {
                parts.push(if *negated {
                    format!("{subject} doesn't have {}", list(has))
                } else {
                    format!("{subject} has {}", list(has))
                });
            }
            format!("if {}", join(parts, if *negated { "and" } else { "or" }))
        }
    }
}

/// "unless you control two or fewer lands" for a land that enters: the lands it counts
/// are the *other* ones, since it is not on the battlefield yet.
fn counting_others(c: &Condition) -> Condition {
    let plain_lands = |s: &Selector| {
        s.types == [CardType::Land]
            && s.subtypes.is_empty()
            && s.supertypes.is_empty()
            && s.not_supertypes.is_empty()
            && s.historic.is_none()
            && !s.other
    };
    match c {
        Condition::ControlAtMost { what, at_most }
            if plain_lands(what) && what.controller == Who::You =>
        {
            Condition::ControlAtMost {
                what: Selector {
                    other: true,
                    ..what.clone()
                },
                at_most: *at_most,
            }
        }
        Condition::Control { what, at_least }
            if plain_lands(what) && what.controller == Who::You =>
        {
            Condition::Control {
                what: Selector {
                    other: true,
                    ..what.clone()
                },
                at_least: *at_least,
            }
        }
        c => c.clone(),
    }
}

/// What a player may do as a permanent enters: "pay 2 life", "reveal an Island card from
/// your hand".
fn as_enters(act: &AsEnters) -> String {
    match act {
        AsEnters::PayLife(n) => format!("pay {n} life"),
        AsEnters::Reveal(s) => format!("reveal {} from your hand", with_article(&card_noun(s))),
        AsEnters::Discard(s) => format!("discard {}", with_article(&card_noun(s))),
        AsEnters::SacrificeLands {
            count,
            subtype,
            untapped,
        } => {
            let land = format!(
                "{}{}",
                if *untapped { "untapped " } else { "" },
                subtype.map_or("land", |kind| kind.name())
            );
            if *count == 1 {
                format!("sacrifice {}", with_article(&land))
            } else {
                format!("sacrifice {} {}", num(*count), pluralize(&land))
            }
        }
        AsEnters::RevealOrControl(kind) => {
            format!("reveal {} card from your hand", with_article(kind.name()))
        }
    }
}

/// The loyalty symbol of a loyalty ability's cost (CR 209.1): "+1", "−2", "0", "−X".
pub fn loyalty_cost(c: &Cost) -> String {
    match (c.add_counters, c.remove_counters, c.remove_x_counters) {
        (Some((_, 0)), None, None) => "0".to_string(),
        (Some((_, n)), None, None) => format!("+{n}"),
        (None, Some((_, n)), None) => format!("\u{2212}{n}"),
        (None, None, Some(_)) => "\u{2212}X".to_string(),
        _ => cost(c),
    }
}

fn reduction_text(spells: &Selector, n: u32, anyone: bool) -> String {
    reduction_symbols(spells, &format!("{{{n}}}"), anyone)
}
fn reduction_symbols(spells: &Selector, symbols: &str, anyone: bool) -> String {
    let cast = if anyone { "" } else { " you cast" };
    if let Some(has) = spells.has_adventure {
        let mut base = spells.clone();
        base.has_adventure = None;
        let kind = capitalize(&spell_kinds(core::slice::from_ref(&base), true));
        let test = if has { "have" } else { "don't have" };
        return format!("{kind}{cast} that {test} an Adventure cost {symbols} less to cast");
    }
    // "Colorless spells you cast with mana value 7 or greater cost {1} less".
    let text = selector(spells, false);
    // "… spells you cast with power 4 or greater", "… of the chosen type".
    let split = [" with ", " of the chosen ", " that isn't "]
        .iter()
        .filter_map(|w| text.find(w))
        .min();
    let (kind, with) = match split {
        Some(i) => (&text[..i], &text[i..]),
        None => (text.as_str(), ""),
    };
    let kind = kind.replace("permanent", "");
    let kind = kind.trim();
    let spells = if kind.is_empty() {
        "Spells".to_string()
    } else {
        format!("{} spells", capitalize(kind))
    };
    format!("{spells}{cast}{with} cost {symbols} less to cast")
}

/// CR 702.181a. Name only the full keyword expansion. A similar
/// attack trigger might make the same tokens but keep them.
fn mobilize(def: &CardDef, a: &AbilityDef) -> Option<String> {
    let AbilityDef::Triggered {
        when: Trigger::Attacks(ObjFilter::This),
        intervening_if: None,
        once_each_turn: false,
        body:
            Body::Effect(Mode {
                targets,
                effect: Effect::Seq(steps),
                ..
            }),
    } = a
    else {
        return None;
    };
    let [
        Effect::Note(first),
        Effect::DelayedTrigger {
            ability,
            window: DelayWindow::Next,
            objects: Some(ObjRef::Noted),
            player: None,
            amount: None,
            every_time: false,
            ..
        },
    ] = steps.as_slice()
    else {
        return None;
    };
    let Effect::CreateAttackingToken {
        token,
        count,
        who: PlayerRef::You,
        tapped: true,
    } = first.as_ref()
    else {
        return None;
    };
    let Some(AbilityDef::Triggered {
        when:
            Trigger::BeginningOf {
                step: TriggerStep::EndStep,
                whose: Who::Any,
            },
        body:
            Body::Effect(Mode {
                effect:
                    Effect::SacrificeIt {
                        what: ObjRef::Noted,
                    },
                targets: later,
                ..
            }),
        intervening_if: None,
        once_each_turn: false,
    }) = def.granted.get(usize::from(*ability))
    else {
        return None;
    };
    if token != "r_1_1_warrior" || !targets.is_empty() || !later.is_empty() {
        return None;
    }
    let (keyword, n, suffix, pronoun) = match count {
        Amount::Fixed(1) => ("Mobilize 1".into(), "a".into(), "", "it"),
        Amount::Fixed(n) => (format!("Mobilize {n}"), n.to_string(), "s", "them"),
        _ => (
            format!("Mobilize X, where X is {}.", amount(count)),
            "X".into(),
            "s",
            "them",
        ),
    };
    Some(format!(
        "{keyword} (Whenever this creature attacks, create {n} tapped and attacking 1/1 red Warrior creature token{suffix}. Sacrifice {pronoun} at the beginning of the next end step.)"
    ))
}

/// CR 113.6n. Also checks the redundant upper bound on a Forge DeckLimit line.
pub fn deck_limit_text(limit: Option<u32>, name: &str) -> String {
    match limit {
        Some(n) => format!("A deck can have up to {} cards named {name}.", num(n)),
        None => format!("A deck can have any number of cards named {name}."),
    }
}

fn emblem_text(abilities: &[u16], who: &str) -> String {
    let parts = abilities
        .iter()
        .map(|i| format!("{EMBLEM}{GRANTED}{i}{GRANTED}"))
        .collect();
    format!("{who} an emblem with {}", join(parts, "and"))
}

fn is_level_up(a: &AbilityDef) -> bool {
    matches!(a, AbilityDef::Activated {
        cost: Cost { mana: Some(mana), .. },
        body: Body::Effect(Mode { effect: Effect::PutCounters { kind: CounterKind::LEVEL, .. }, .. }),
        ..
    } if *a == AbilityDef::level_up(mana.clone()))
}

/// CR 711.2. Only a self-grant beside a level symbol is a printed
/// ability. Something granted to other permanents stays quoted.
fn level_symbol(def: &CardDef, affected: &Affected, only_if: Option<&Condition>) -> Option<String> {
    use crate::CounterTest;
    let Condition::SourceMatches {
        what,
        or_control: None,
    } = only_if?
    else {
        return None;
    };
    if *affected != Affected::This
        || *what
            != (Selector {
                counters: what.counters.clone(),
                ..Selector::default()
            })
        || !def.abilities.iter().any(is_level_up)
    {
        return None;
    }
    match what.counters.as_slice() {
        [
            CounterTest {
                kind: CounterKind::LEVEL,
                min,
                max: None,
            },
        ] if *min > 0 => Some(format!("LEVEL {min}+")),
        [
            CounterTest {
                kind: CounterKind::LEVEL,
                min,
                max: None,
            },
            CounterTest {
                kind: CounterKind::LEVEL,
                min: 0,
                max: Some(max),
            },
        ] if *min > 0 && min <= max => Some(format!("LEVEL {min}–{max}")),
        _ => None,
    }
}

fn gift_instruction(gift: crate::Gift) -> &'static str {
    match gift {
        crate::Gift::ExtraTurn => "get an extra turn after this one",
        crate::Gift::Card => "draw a card",
        crate::Gift::TappedFish => "create a tapped 1/1 blue Fish creature token",
        crate::Gift::Food => "create a Food token",
        crate::Gift::Treasure => "create a Treasure token",
        crate::Gift::Octopus => "create an 8/8 blue Octopus creature token",
    }
}

fn ability(def: &CardDef, a: &AbilityDef) -> String {
    if let AbilityDef::Triggered {
        when: Trigger::Dies(ObjFilter::This),
        body:
            Body::Effect(Mode {
                effect:
                    Effect::CreateToken {
                        token,
                        count: Amount::Fixed(n),
                        ..
                    },
                ..
            }),
        ..
    } = a
        && token == crate::AFTERLIFE_TOKEN
        && *a == crate::afterlife(*n)
    {
        return format!("Afterlife {n}");
    }
    if let AbilityDef::Triggered {
        body: Body::Effect(Mode {
            effect: Effect::Renown(n),
            ..
        }),
        ..
    } = a
        && *a == crate::renown(*n)
    {
        return format!("Renown {n}");
    }
    // CR 303.4b, 603.2c. The dealer is the creature destroyed.
    // Keep the permanent it hit distinct even if both are creatures.
    if let AbilityDef::Triggered {
        when:
            Trigger::Damage {
                by: Some(ObjFilter::Matching(dealer)),
                to: DamageTo::Permanent(receiver),
                combat,
                per: DamagePer::Source,
            },
        body: Body::Effect(mode),
        intervening_if: None,
        once_each_turn: false,
    } = a
        && *dealer
            == (Selector {
                types: alloc::vec![CardType::Creature],
                ..Selector::default()
            })
        && mode.targets.is_empty()
        && mode.groups.is_empty()
        && mode.effect
            == (Effect::Destroy {
                what: ObjRef::Triggering,
            })
    {
        if *combat == Some(true) && *receiver == ObjFilter::This {
            return "Whenever a creature deals combat damage to this permanent, destroy that creature.".into();
        }
        if combat.is_none()
            && let ObjFilter::Matching(host) = receiver
            && let [kind @ (CardType::Creature | CardType::Planeswalker)] = host.types.as_slice()
            && *host
                == (Selector {
                    types: alloc::vec![*kind],
                    attachment: Some(crate::AttachmentFilter::Host),
                    ..Selector::default()
                })
        {
            return format!(
                "Whenever a creature deals damage to enchanted {}, destroy that creature.",
                card_type(*kind)
            );
        }
    }
    if *a == AbilityDef::token_exile_return() {
        return "When this permanent leaves the battlefield, return the exiled card to its owner's graveyard.".into();
    }
    if let AbilityDef::Triggered {
        when: Trigger::Cast {
            by: Who::You,
            spells,
            ..
        },
        intervening_if: Some(Condition::SourceInCommandOrBattlefield),
        body: effect,
        ..
    } = a
        && let [s] = spells.as_slice()
        && let [kind] = s.subtypes.as_slice()
    {
        return format!(
            "Eminence — Whenever you cast another {kind} spell, if this card is in the command zone or on the battlefield, {}",
            lower_first(&body(effect))
        );
    }
    if let AbilityDef::Triggered {
        when: when @ (Trigger::Enters(_) | Trigger::BeginningOf { .. }),
        intervening_if: Some(Condition::SourceInCommandOrBattlefield),
        body: effect,
        ..
    } = a
    {
        return format!(
            "Eminence — {}, if this card is in the command zone or on the battlefield, {}",
            trigger(when),
            lower_first(&body(effect))
        );
    }
    if a.rebound_grant(def).is_some() {
        if let AbilityDef::Triggered { when, .. } = a {
            return format!("{}, that spell gains rebound.", trigger(when));
        }
        return "Instant and sorcery spells you control have rebound.".into();
    }
    if let AbilityDef::Triggered {
        when: when @ Trigger::Cast { .. },
        intervening_if: None,
        once_each_turn: false,
        body:
            Body::Effect(Mode {
                targets,
                effect:
                    Effect::Apply {
                        what: ObjRef::Triggering,
                        effects,
                        until_end_of_turn: false,
                    },
                ..
            }),
    } = a
        && targets.is_empty()
        && let [ContinuousEffect::GrantAbilities(indices)] = effects.as_slice()
        && let [i] = indices.as_slice()
        && matches!(
            def.granted.get(usize::from(*i)),
            Some(AbilityDef::Replacement {
                replaces: Replaces::ThisEnters,
                with: ReplaceWith::Sunburst
            })
        )
    {
        return format!("{}, that spell gains sunburst.", trigger(when));
    }
    if matches!(
        a,
        AbilityDef::Triggered {
            when: Trigger::Leaves(ObjFilter::Remembered),
            ..
        }
    ) {
        if *a == crate::token_departure_return() {
            return "When that token leaves the battlefield, put the exiled card into your hand."
                .into();
        }
        if *a == crate::token_departure_battlefield() {
            return "When that token leaves the battlefield, return all other cards exiled to pay this cost to the battlefield tapped under their owners' control.".into();
        }
    }
    if let Some(words) = mobilize(def, a) {
        return words;
    }
    // CR 702.84a: name the keyword only for its full expansion, including
    // the two separate effects set up by resolution.
    if let AbilityDef::Activated {
        from: ActivationZone::Graveyard,
        cost,
        body: Body::Effect(Mode {
            effect: Effect::Seq(seq),
            ..
        }),
        ..
    } = a
        && let [
            _,
            _,
            Effect::DelayedTrigger { ability: delay, .. },
            Effect::Lasting { abilities, .. },
        ] = seq.as_slice()
        && let [replacement] = abilities.as_slice()
        && let [activation, end, leave] = crate::unearth(cost.clone(), *delay, *replacement)
        && a == &activation
        && def.granted.get(*delay as usize) == Some(&end)
        && def.granted.get(*replacement as usize) == Some(&leave)
    {
        return format!(
            "{} (Return this card from your graveyard to the battlefield. It gains haste. \
             Exile it at the beginning of the next end step or if it would leave the battlefield. \
             Unearth only as a sorcery.)",
            keyword_cost("Unearth", cost)
        );
    }
    match a {
        AbilityDef::ChooseAsAttached => "As this Equipment becomes attached to a creature, choose a creature card name and a creature type.".into(),
        AbilityDef::MorphSacrifice(cost) => keyword_cost("Morph",cost),
        AbilityDef::TurnUp { kind, cost } => {
            let keyword = match kind {
                crate::TurnUpKind::Morph => "Morph",
                crate::TurnUpKind::Megamorph => "Megamorph",
                crate::TurnUpKind::Disguise => "Disguise",
                crate::TurnUpKind::ManaCost => "Mana cost",
            };
            format!("{keyword} {}", cost.to_text())
        }
        AbilityDef::Triggered { when:Trigger::Enters(ObjFilter::This), body:Body::Effect(m @ Mode {effect:Effect::Backup{count,..},..}),.. } =>
            format!("Backup {count} (When this creature enters, {}.)",effect(m,&m.effect)),
        AbilityDef::Triggered { when:Trigger::Enters(ObjFilter::This), body:Body::Effect(m @ Mode {effect:Effect::Hideaway(n),..}),.. } =>
            format!("Hideaway {n} (When this permanent enters, {}. Its controller may look at the exiled card.)",effect(m,&m.effect)),
        AbilityDef::CastTiming(t) => format!("Cast this spell only {}.", restricted_time(*t)),
        AbilityDef::CastIf(crate::PlayerComparison::LostLifeThisTurn { opponent: true, at_least: 1 }) => {
            "You can't cast this spell unless an opponent lost life this turn.".into()
        }
        AbilityDef::CastIf(test) => format!("Cast this spell only {}.", condition(&Condition::PlayerComparison(*test))),
        AbilityDef::CastOnlyFromYourGraveyard => "You can't cast this card from anywhere except your graveyard.".into(),
        AbilityDef::CantCastIf(test) => format!("You can't cast this spell {}.", condition(&Condition::PlayerComparison(*test))),
        AbilityDef::Triggered { when: Trigger::EntersGift(gift), .. } =>
            format!("Gift {} (You may choose an opponent as you cast this spell. If you do, when this permanent enters, they {}.)",gift.name(),gift_instruction(*gift)),
        AbilityDef::Gift { gift, promised } => {
            let give = gift_instruction(*gift);
            let timing = if *gift==crate::Gift::ExtraTurn { "" } else { " before its other effects" };
            format!("Gift {} (You may choose an opponent as you cast this spell. If you do, they {give}{timing}.)\nIf the gift was promised, {}", gift.name(), lower_first(&body(promised)))
        }
        AbilityDef::KickedSpell(b) => format!("If this spell was kicked, {}",lower_first(&body(b))),
        AbilityDef::Spell(b) if def.kicked_spell().is_some_and(Body::is_modal) =>
            body(b).replacen("Choose one —", "Choose one. If this spell was kicked, choose any number instead.", 1),
        AbilityDef::Spell(b) if def.kicked_spell().is_some() => format!("If this spell wasn't kicked, {}",lower_first(&body(b))),
        AbilityDef::Spell(b) if def.gift().is_some() => {
            format!("If the gift wasn't promised, {}",lower_first(&body(b)))
        }
        AbilityDef::Spell(b) => body(b),
        AbilityDef::Activated {
            from: ActivationZone::Graveyard,
            cost: c @ Cost {exile_self:true,..},
            timing: Timing::Sorcery,
            body: Body::Effect(mode @ Mode { effect: Effect::Embalm | Effect::Eternalize, .. }),
            ..
        } => {
            let name = if matches!(mode.effect, Effect::Embalm) {"Embalm"} else {"Eternalize"};
            let keyword = keyword_cost(name,&Cost {exile_self:false,..c.clone()});
            format!("{keyword} ({}: {}. Activate only as a sorcery.)",cost(c),capitalize(&effect(mode,&mode.effect)))
        }
        AbilityDef::Activated {..} if a.embalm_at_mana_cost() =>
            "Embalm for this card's mana cost".into(),
        AbilityDef::Activated {..} if a.encore_at_mana_value() =>
            "Encore {X}, where X is this card's mana value".into(),
        AbilityDef::Activated {
            from: ActivationZone::Graveyard,
            cost: Cost { mana: Some(mana), exile_self: true, .. },
            timing: crate::Timing::Sorcery,
            body: Body::Effect(mode @ Mode { effect: Effect::Seq(steps), .. }),
            ..
        } if matches!(steps.first(), Some(Effect::Note(inner)) if matches!(inner.as_ref(),Effect::Encore)) =>
            format!("Encore {} ({}, Exile this card from your graveyard: {}. Sacrifice them at the beginning of the next end step. Activate only as a sorcery.)", mana.to_text(), mana.to_text(), effect(mode,&Effect::Encore)),
        AbilityDef::Triggered {
            when: Trigger::Attacks(ObjFilter::This),
            body: Body::Effect(Mode { targets, effect: Effect::ApplyAll { affected, effects, until_end_of_turn: true }, .. }),
            intervening_if: None,
            once_each_turn: false,
        } if targets.is_empty() && effects==&[ContinuousEffect::ModifyPT(1,0)]
            && affected==&Selector{types:alloc::vec![CardType::Creature],attacking:Some(true),other:true,..Selector::default()} =>
            "Battle cry (Whenever this creature attacks, each other attacking creature gets +1/+0 until end of turn.)".to_string(),
        AbilityDef::Triggered {
            when: Trigger::Attacks(ObjFilter::This),
            body: Body::Effect(Mode { effect: Effect::Apply { what: ObjRef::This, effects, until_end_of_turn: true }, .. }),
            intervening_if: None,
            once_each_turn: false,
        } if matches!(effects.as_slice(), [ContinuousEffect::ModifyPTBy { power, toughness }]
            if power == toughness && !power.negative && power.amount == Amount::OpponentsAttackedThisCombat) =>
            "Melee (Whenever this creature attacks, it gets +1/+1 until end of turn for each opponent you attacked this combat.)".to_string(),
        AbilityDef::Triggered{
            when:Trigger::Attacks(ObjFilter::This),
            body:Body::Effect(mode @ Mode{effect:Effect::PersistentMana(m),..}),
            ..
        } if a.is_firebending()=>{
            let n=match &m.add{
                Effect::AddMana{amount:Amount::Fixed(n),..}=>n.to_string(),
                _=>"X".to_string(),
            };
            format!("Firebending {n} (Whenever this creature attacks, {}.)",effect(mode,&mode.effect))
        }
        AbilityDef::Triggered {
            when: Trigger::Attacks(ObjFilter::This),
            body: Body::Effect(mode @ Mode { effect: Effect::Seq(steps), .. }),
            ..
        } if matches!(steps.first(), Some(Effect::Note(inner)) if matches!(inner.as_ref(),Effect::Myriad)) =>
            format!("Myriad (Whenever this creature attacks, {}. Exile those tokens at end of combat.)", effect(mode, &Effect::Myriad)),
        AbilityDef::Triggered{body:Body::Effect(Mode{effect:Effect::SolveCase,..}),intervening_if:Some(Condition::ToSolveWithoutSuspected(kind)),..} =>
            format!("To solve — You control no suspected {}. (If unsolved, solve at the beginning of your end step.)",pluralize(kind.name())),
        AbilityDef::Triggered{body:Body::Effect(Mode{effect:Effect::SolveCase,..}),intervening_if:Some(Condition::ToSolve{count,threshold}),..} => {
            let check = match count {
                Amount::CastThisTurn { .. } => format!("You've cast {threshold} or more instant and sorcery spells this turn"),
                Amount::LifeThisTurn { .. } => format!("You've gained {threshold} or more life this turn"),
                _ => format!("You control {threshold} or more lands"),
            };
            format!("To solve — {check}. (If unsolved, solve at the beginning of your end step.)")
        }
        AbilityDef::Triggered{body:Body::Effect(Mode{effect:Effect::Soulbond,..}),..} =>
            "Soulbond (When this or another creature enters under your control, you may pair them if both are unpaired. They stay paired as long as both are creatures under your control.)".into(),
        AbilityDef::Triggered {
            when:Trigger::Enters(ObjFilter::This),
            body:Body::Effect(mode @ Mode {effect:Effect::Fabricate(n),..}),
            intervening_if:None,
            once_each_turn:false,
        } => format!("Fabricate {n} (When this permanent enters, {}.)",effect(mode,&mode.effect)),
        AbilityDef::Triggered {
            when:Trigger::Enters(ObjFilter::This),
            body:Body::Effect(mode @ Mode {effect:Effect::Exploit,..}),
            ..
        } => format!("Exploit (When this creature enters, {}.)",effect(mode,&mode.effect)),
        AbilityDef::Triggered {
            when: Trigger::Cast { .. },
            body: Body::Effect(mode @ Mode { effect: Effect::Extort, .. }),
            ..
        } => format!("Extort (Whenever you cast a spell, {}.)", effect(mode, &mode.effect)),
        AbilityDef::Triggered {
            when: Trigger::CastThisReplicate, ..
        } => "When you cast this spell, if its replicate cost was paid, copy it for each time you paid that cost. You may choose new targets for the copies.".into(),
        AbilityDef::Triggered {
            when: Trigger::CastThisSacrificed,
            body: Body::Effect(Mode { effect: Effect::CopySpell {what:ObjRef::This,count:Amount::X,new_targets:false,copier:None,except,..}, .. }),
            ..
        } if except.is_empty() => "When you do, copy this spell for each creature sacrificed this way.".into(),
        AbilityDef::Triggered {
            when: Trigger::CastThis,
            body: Body::Effect(Mode{effect:Effect::May(inner),..}),
            ..
        } if matches!(inner.as_ref(),Effect::IfDone{then,..}
            if matches!(then.as_ref(),Effect::ChooseOpponent(crate::OpponentAction::CopyThisSpell))) =>
            "Demonstrate (When you cast this spell, you may copy it and choose new targets for the copy. If you copy it, choose an opponent. That player copies the original spell and may choose new targets for their copy.)".into(),
        AbilityDef::Triggered {
            when: Trigger::CastThis,
            body: Body::Effect(mode @ Mode{effect:Effect::May(inner),..}),
            ..
        } if let Effect::LibraryCast(crate::LibraryCast::Ripple(n))=**inner =>
            format!("Ripple {n} (When you cast this spell, you may {}.)",effect(mode,inner)),
        AbilityDef::Triggered {
            when: Trigger::CastThis,
            body: Body::Effect(mode @ Mode { effect: Effect::Cascade, .. }),
            ..
        } => format!("Cascade (When you cast this spell, {}.)", effect(mode, &mode.effect)),
        // CR 702.30a: make both the cost and the historical condition visible.
        AbilityDef::Triggered {
            when: Trigger::Echo,
            body:
                Body::Effect(Mode {
                    effect: Effect::Pay { cost, .. },
                    ..
                }),
            ..
        } => format!(
            "{} ({}, sacrifice it unless you pay its echo cost.)",
            keyword_cost("Echo", cost),
            trigger_event(&Trigger::Echo)
        ),
        AbilityDef::Triggered{when:Trigger::Ward,..} if *a==crate::ward_life_for_power()=>
            "Ward—Pay life equal to this permanent's power".into(),
        AbilityDef::Triggered{when:Trigger::Ward,body:Body::Effect(Mode{effect:Effect::Seq(parts),..}),..}
            if let [Effect::SetX(count @ Amount::PlayerCounters{kind,..}),_] = parts.as_slice()
                && *a == crate::ward_per_player_counter(*kind) =>
        {
            format!("Ward {{X}}, where X is {}",amount(count))
        }
        // CR 702.21a: "Ward [cost]" means "Whenever this permanent becomes the target of a
        // spell or ability an opponent controls, counter that spell or ability unless that
        // player pays [cost]."
        AbilityDef::Triggered {
            when: Trigger::Ward,
            intervening_if: None,
            body:
                Body::Effect(Mode {
                    targets,
                    effect:
                        Effect::Pay {
                            who: PlayerRef::TriggeringPlayer,
                            cost: c,
                            paid,
                            unpaid,
                        },
                    ..
                }),
            once_each_turn: false,
        } if targets.is_empty()
            && matches!(&**paid, Effect::Seq(v) if v.is_empty())
            && matches!(
                &**unpaid,
                Effect::CounterIt {
                    what: ObjRef::Triggering
                }
            ) =>
        {
            let only_mana = Cost {
                mana: c.mana.clone(),
                ..Cost::default()
            } == *c;
            if only_mana {
                format!("Ward {}", cost(c))
            } else {
                format!("Ward—{}", cost(c))
            }
        }
        // CR 702.29a: "Cycling [cost]" means "[Cost], Discard this card: Draw a card."
        AbilityDef::Activated {
            cost: c,
            body: b,
            cycling: true,
 equip:false,
            ..
        } if body(b) == "Draw a card." => {
            let rest = cost(&Cost {
                discard_self: false,
                ..c.clone()
            });
            if c.mana.is_some() && c.life == 0 && c.discard.is_none() && c.sacrifice.is_none() {
                format!("Cycling {rest}")
            } else {
                format!("Cycling—{rest}")
            }
        }
        // CR 606.2, 209.1: a loyalty ability, "[+1]: …", "[−2]: …", "[0]: …", "[−X]: …".
        AbilityDef::Activated {
            cost: c,
            timing: Timing::Loyalty,
            body: b,
            ..
        } => format!("[{}]: {}", loyalty_cost(c), body(b)),
        AbilityDef::Activated { cost: c, body: b, .. } if is_level_up(a) =>
            format!("Level up {} ({}: {} Activate only as a sorcery.)",cost(c),cost(c),body(b)),
        AbilityDef::Activated { cost: c, body: b, .. } if a.station_threshold().is_some() => {
            format!("Station ({}: {} Activate only as a sorcery.)", cost(c), body(b))
        }
        AbilityDef::Activated { cost:c,body:Body::Effect(Mode{effect:Effect::Lasting{abilities,about:Some(ObjRef::Noted),..},..}),.. }
            if matches!(abilities.as_slice(),[permission] if *a==crate::play_face_down_exile(*permission)) =>
            format!("{} face up: You may play that card this turn.",cost(c)),
        AbilityDef::Activated { cost:c,.. } if let Some(materials) = c.craft_materials() => {
            format!("{} {} ({}: Return this card to the battlefield transformed under its owner's control. Activate only as a sorcery.)",if c.craft_at_least() { craft_minimum_keyword(materials) } else { craft_keyword(materials) }.expect("craft materials"), c.mana.as_ref().expect("craft price").to_text(), cost(c))
        }
        AbilityDef::Activated { cost:c,body:b,.. } if let Some(n)=c.saddle => {
            format!("Saddle {n} ({}: {} Activate only as a sorcery.)", cost(c), body(b))
        }
        // CR 702.122a: "Crew N" means "Tap any number of other untapped creatures you
        // control with total power N or greater: This permanent becomes an artifact creature
        // until end of turn."
        AbilityDef::Activated {
            cost: Cost { crew: Some(n), .. },
            body:
                Body::Effect(Mode {
                    effect:
                        Effect::Apply {
                            what: ObjRef::This,
                            effects,
                            until_end_of_turn: true,
                        },
                    targets,
                    ..
                }),
            timing: Timing::Instant,
            only_if: None,
            from: ActivationZone::Battlefield,
            reduce: None,
            ..
        } if targets.is_empty()
            && matches!(effects.as_slice(), [ContinuousEffect::AddTypes {
                card_types,
                subtypes,
                land_types,
            }] if subtypes.is_empty()
                && land_types.is_empty()
                && card_types.as_slice() == [CardType::Artifact, CardType::Creature]) =>
        {
            format!("Crew {n}")
        }
        AbilityDef::Activated {
            cost: Cost { mana: Some(mana), .. },
            body: Body::Effect(Mode { effect: Effect::Ninjutsu, .. }),
            from,
            ..
        } => {
            let (name, zone) = if *from == ActivationZone::HandOrCommand {
                ("Commander ninjutsu", "your hand or the command zone")
            } else {
                ("Ninjutsu", "your hand")
            };
            format!("{name} {} (Reveal this card from {zone} and return an unblocked attacker you control to its owner's hand to put this card onto the battlefield tapped and attacking the same defender.)", mana.to_text())
        }
        AbilityDef::Activated {
            cost: c,
            body: b @ Body::Effect(Mode { effect: Effect::Reconfigure { target }, .. }),
            timing, only_if, ..
        } => format!("Reconfigure — {}: {}{}{}",match a.activation_alternative(){
                Some(other)=>format!("{} or {}",payment_text(c),lower_first(&payment_text(other))),
                None=>cost(c),
            }, body(b),
            activation_instructions(*timing, only_if.as_ref(), None),
            if target.is_some() { " While attached, this permanent isn't a creature." } else { "" }),
        AbilityDef::Activated {
            cost: c,
            timing,
            only_if,
            body: b,
            from,
            cycling: _,
            equip: _,
            reduce,
            limit,
        } => format!(
            "{}{}: {}{}{}{}{}",
            if matches!(only_if,Some(Condition::Solved)){"Solved — "}
            else if limit.is_some_and(|l|l.boast){"Boast — "}
            else if limit.is_some_and(|l|l.exhaust){"Exhaust — "}
            else if matches!(b,Body::Effect(Mode{effect:Effect::Parley(_),..})){"Parley — "}else{""},
            match a.activation_alternative(){
                Some(other)=>format!("{} or {}",payment_text(c),lower_first(&payment_text(other))),
                None if *from==ActivationZone::Hand && c.exile_self=>cost(c).replace("from your graveyard","from your hand"),
                None=>cost(c),
            },
            // Where the ability works from, unless its cost already says (CR 113.6).
            match from {
                ActivationZone::Command if !a.emblem_activation() => "Put this card onto the battlefield from the command zone.".into(),
                ActivationZone::Graveyard if !c.exile_self => {
                    let text = body(b);
                    if text.contains("this card") {
                        text.replace("this card", "this card from your graveyard")
                    } else {
                        format!("{text} Activate only if this card is in your graveyard.")
                    }
                }
                ActivationZone::Hand if !c.discard_self && !c.exile_self => {
                    let text=body(b);
                    if matches!(b,Body::Effect(Mode{effect:Effect::PutInto{what:ObjRef::ThisCard,to:CardDest::Battlefield{..},..},..})){
                        text.replace("this card","this card from your hand")
                    }else{
                        format!("{text} Activate only if this card is in your hand.")
                    }
                }
                _ => match c.spend_x_color {
                    Some(hue) => format!("Spend only {} mana on X. {}",color(hue),body(b)),
                    None => body(b),
                },
            },
            if a.uncopyable_activation(){" This ability can't be copied."}else{""},
            if c.spend_chosen{" Spend only mana of the chosen color to activate this ability."}else if c.positive_x{" X can't be 0."}else{""},
            activation_instructions(*timing, only_if.as_ref().filter(|c| !matches!(c, Condition::Solved)), *limit),
            // CR 602.2b, 601.2f: "This ability costs {1} less to activate for each …".
            match reduce {
                None => String::new(),
                Some(crate::ActivationCut::EquipAlternative(_) | crate::ActivationCut::TapAlternative(_) | crate::ActivationCut::EnergyAlternative(_))=>String::new(),
                Some(crate::ActivationCut::YourTurn) => " This ability costs {1} less to activate during your turn.".into(),
                Some(crate::ActivationCut::EquipTargetColors) => " This ability costs {1} less to activate for each color of the creature it targets.".into(),
                Some(crate::ActivationCut::EquipTargetPower) => " This ability costs {X} less to activate, where X is the power of the creature it targets.".into(),
                Some(crate::ActivationCut::EquipTargetCounters(kind)) => format!(" This ability costs {{1}} less to activate for each {} counter on the creature it targets.",counter(*kind)),
                Some(crate::ActivationCut::Count(a)) => match a.as_ref() {
                Amount::Monarch(Who::You) => " This ability costs {1} less to activate if you're the monarch.".into(),
                Amount::IfAtLeast {test, at_least:1,then,otherwise:0} if **test==Amount::Monarch(Who::You) =>
                    format!(" This ability costs {{{then}}} less to activate if you're the monarch."),
                Amount::Count(s) => {
                    let each = selector(s, false);
                    let each = each
                        .strip_prefix("another ")
                        .map_or(each.clone(), |rest| format!("other {rest}"));
                    format!(" This ability costs {{1}} less to activate for each {each}.")
                }
                _ => format!(
                    " This ability costs {{X}} less to activate, where X is {}.",
                    amount(a)
                ),
                },
            }
        ),
        AbilityDef::DevotionBonus=>"Increase your devotion to each color and each combination of colors by one.".into(),
        AbilityDef::RevealOpening{trigger}=>{
            let mut text=String::from("You may reveal this card from your opening hand.");
            if let Some((when,mode))=def.granted.get(usize::from(*trigger)).and_then(AbilityDef::opening_trigger){
                let time=match when{
                    Trigger::BeginningOf{step:TriggerStep::PrecombatMain,..}=>"your first main phase",
                    Trigger::BeginningOf{whose:Who::You,..}=>"your first upkeep",
                    _=>"the first upkeep",
                };
                text.push_str(&format!(" If you do, at the beginning of {time}, {}.", lower_first(&effect(mode,&mode.effect))));
            }
            text
        }
        AbilityDef::BeginOnBattlefield { not_first, counter_then_exile } => {
            let restriction = if *not_first { " and you're not the starting player" } else { "" };
            let with = counter_then_exile.map_or(String::new(), |k| format!(
                " with {} on it. If you do, exile a card from your hand",
                counters_phrase(&Amount::Fixed(1), k)
            ));
            format!("If this card is in your opening hand{restriction}, you may begin the game with it on the battlefield{with}.")
        }
        AbilityDef::ExileHandForMana(t)=>format!("Exile this card from your hand: Add {}.",t.symbol()),
        AbilityDef::Mana {
            cost: c,
            instant_speed,
            once_each_turn,
            produce,
            only_if,
            spend,
            then,
            riders,
        } => format!(
            "{}: {} {}.{}{}{}{}{}{}",
            cost(c),
            match produce {
                ManaProduce::CounterThenMana(_) => "Put",
                ManaProduce::DoublePool => "Double",
                ManaProduce::ForPlayer(_) => "A player of your choice adds",
                ManaProduce::AnyForPlayer => "Select a player. That player adds",
                ManaProduce::RevealForColorless {..} => "Reveal any number of",
                _=>"Add",
            },
            match produce {
                ManaProduce::One(t) | ManaProduce::ForPlayer(t) => t.symbol().to_string(),
                ManaProduce::AnyForPlayer => "one mana of a color they choose".into(),
                ManaProduce::StoredType => "one mana of this permanent's last noted type".into(),
                ManaProduce::DoublePool => "the amount of each type of unspent mana you have".into(),
                ManaProduce::CounterThenMana(kind) => format!(
                    "{} on this permanent. Add X mana of any one color, where X is the number of {} counters on this permanent",
                    counters_phrase(&Amount::Fixed(1),*kind), counter(*kind)
                ),
                ManaProduce::RevealForColorless {kind,each} => format!(
                    "{} cards in your hand. Add {} for each card revealed this way",
                    card_type(*kind),"{C}".repeat(usize::from(*each))
                ),
                ManaProduce::AnyColor => "one mana of any color".to_string(),
                ManaProduce::ExiledCreaturePlusOne => "X mana of any one color, where X is 1 plus the exiled creature’s mana value".into(),
                ManaProduce::IfLinked{mana,with,without}=>format!("{}. If a card is exiled with this permanent, add {} instead",mana.symbol().repeat(usize::from(*without)),mana.symbol().repeat(usize::from(*with))),
                ManaProduce::ImprintedColor => "one mana of any of the exiled card's colors".into(),
                ManaProduce::ExiledColors => "one mana of any of the exiled cards' colors".into(),
                ManaProduce::LandPlayed{before,after}=>format!("{}. If you played a land this turn, add {} instead",before.symbol(),after.symbol()),
                ManaProduce::AnyColorIfCounter(k) => format!(
                    "{{C}}. If this permanent has {} on it, instead add one mana of any color",
                    counters_phrase(&Amount::Fixed(1), *k)
                ),
                ManaProduce::Devotion => "an amount of mana of any one color equal to your devotion to that color".into(),
                ManaProduce::CommanderIdentity =>
                    "one mana of any color in your commander's color identity".to_string(),
                ManaProduce::OneOf(of) =>
                    join(of.iter().map(|t| t.symbol().to_string()).collect(), "or",),
                ManaProduce::Times { of, count } => match of.as_slice() {
                    [t] => t.symbol().repeat(*count as usize),
                    _ if of.len() == 5 => format!("{count} mana of any one color"),
                    _ => format!(
                        "{count} mana of one of {}",
                        join(of.iter().map(|t| t.symbol().to_string()).collect(), "or")
                    ),
                },
                ManaProduce::Fixed(v) => v.iter().map(|t| t.symbol()).collect::<String>(),
                ManaProduce::DifferentPair=>"two mana of different colors".into(),
                ManaProduce::Combination { of, count } if of.len() == 5 =>
                    format!("{} mana in any combination of colors", count),
                ManaProduce::Combination { of, count } => format!(
                    "{} mana in any combination of {}",
                    count,
                    join(
                        of.iter().map(|t| t.symbol().to_string()).collect(),
                        "and/or"
                    )
                ),
                ManaProduce::Counted { of, amount: a } => match (of.as_slice(), a) {
                    ([t], Amount::Count(s)) => format!("{} for each {}", t.symbol(), each_of(s)),
                    ([t], Amount::X) => format!("an amount of {} equal to X",t.symbol()),
                    (_, Amount::X) if of.len()==5 => "X mana of any one color".to_string(),
                    ([t], a) => format!("an amount of {} equal to {}", t.symbol(), amount(a)),
                    _ if of.len() == 5 =>
                        format!("X mana of any one color, where X is {}", amount(a)),
                    _ => format!(
                        "X mana of one of {}, where X is {}",
                        join(of.iter().map(|t| t.symbol().to_string()).collect(), "or"),
                        amount(a)
                    ),
                },
                ManaProduce::ReflectedCounted { from, types, amount:a } => {
                    let a=a.as_ref();
                    let kind = if *types {"type"} else {"color"};
                    let chosen = if *types {"the chosen type"} else {"that color"};
                    let source=with_article(&selector(from,false));
                    if let Amount::IfAtLeast{test,at_least,then,otherwise}=a
                        && let Amount::CountersOnThis(k)=test.as_ref(){
                        let threshold = if *at_least==1 {
                            with_article(&format!("{} counter",counter(*k)))
                        } else {
                            format!("{} or more {} counters",num(*at_least),counter(*k))
                        };
                        format!("{} mana of any {kind} that {source} could produce. If this permanent has {threshold} on it, add {} mana of {chosen} instead",num(*otherwise),num(*then))
                    }else if let Amount::Fixed(n)=a {
                        format!("{} mana of any one {kind} that {source} could produce",num(*n))
                    }else{
                        format!("X mana of any one {kind} that {source} could produce, where X is {}",amount(a))
                    }
                }
                ManaProduce::SacrificedLand => "one mana of any type the sacrificed land could produce".into(),
                ManaProduce::Reflected { from, types } => format!(
                    "one mana of any {} that {} could produce",
                    if *types { "type" } else { "color" },
                    { with_article(&selector(from, false)) }
                ),
                ManaProduce::Chosen { also, count } => {
                    let chosen = match count {
                        1 => "one mana of the chosen color".to_string(),
                        n => format!("{} mana of the chosen color", number_word(*n)),
                    };
                    if also.is_empty() {
                        chosen
                    } else {
                        let mut parts: Vec<String> =
                            also.iter().map(|t| t.symbol().to_string()).collect();
                        parts.push(chosen);
                        join(parts, "or")
                    }
                }
                ManaProduce::SourceColor => "one mana of any of this permanent's colors".into(),
                ManaProduce::GraveyardColor { from } => {
                    format!("one mana of any color among {} in your graveyard", card_words(from, true))
                }
                ManaProduce::ColorAmong { from } => {
                    format!("one mana of any color among {}", selector(from, true))
                }
                ManaProduce::EachColorAmong { from } => {
                    format!("one mana of each color among {}", selector(from, true))
                }
                ManaProduce::CombinationCounted { of, amount: Amount::X } if of.len()==5 => "X mana in any combination of colors".into(),
                ManaProduce::CombinationCounted { of, amount: Amount::X } =>
                    format!("X mana in any combination of {}",join(of.iter().map(|t| t.symbol().to_string()).collect(),"and/or")),
                ManaProduce::CombinationCounted { of, amount: a } if of.len() == 5 => format!(
                    "X mana in any combination of colors, where X is {}",
                    amount(a)
                ),
                ManaProduce::CombinationCounted { of, amount: a } => format!(
                    "X mana in any combination of {}, where X is {}",
                    join(
                        of.iter().map(|t| t.symbol().to_string()).collect(),
                        "and/or"
                    ),
                    amount(a)
                ),
            },
            then.as_ref().map_or(String::new(), |e| {
                let text = effect(
                    &Mode {
                        targets: Vec::new(),
                        groups: Vec::new(),
                        effect: Effect::Seq(Vec::new()),
                    },
                    e,
                );
                format!(" {}.", capitalize(&text))
            }),
            spend.as_ref().map_or(String::new(), |r| {
                if r.cant_pay_generic {
                    return " This mana can't pay generic costs.".to_string();
                }
                if let Some(origin) = r.cast_origin {
                    return format!(" Spend this mana only to cast a spell from {}.", origin_words(origin));
                }
                if r.cost_contains_x {
                    return " Spend this mana only on costs that contain {X}.".to_string();
                }
                if r.cant_cast_nonartifact {
                    return " This mana can't be spent to cast a nonartifact spell.".to_string();
                }
                let mut uses: Vec<String> = Vec::new();
                let one = riders.uncounterable.as_ref() == Some(&Selector::default());
                if !one
                    && r.spells
                        == [Selector {
                            commander: Some(true),
                            owner: Who::You,
                            ..Selector::default()
                        }]
                {
                    uses.push("cast your commander".into());
                } else if r.spells.iter().any(|s|s.mana_test.is_some() || s.owner!=Who::Any || s.with_abilities.is_some()){
                    let names=r.spells.iter().map(|s|{
                        let mut noun=spell_noun(s,!one);
                        match s.owner {
                            Who::Opponent=>noun.push_str(" you don't own"),
                            Who::You=>noun.push_str(" you own"),
                            Who::Any=>{}
                        }
                        if one{with_article(&noun)}else{noun}
                    }).collect();
                    uses.push(format!("cast {}",join(names,"or")));
                } else if !r.spells.is_empty() && one {
                    // "Cast a creature spell of the chosen type, and that spell can't be
                    // countered" (D-110): one spell, as printed.
                    uses.push(format!(
                        "cast {}{}",
                        with_article(&format!(
                            "{} spell",
                            join(r.spells.iter().map(spell_kind).collect(), "or")
                        )),
                        r.spells.first().map_or("", |s| of_chosen(s, true))
                    ));
                } else if !r.spells.is_empty() {
                    // "Cast Elf or Goblin spells", "cast creature spells of the chosen type".
                    let kinds=join(r.spells.iter().map(spell_kind).collect(), "or");
                    uses.push(format!(
                        "cast{}{} spells{}",
                        if kinds.is_empty(){""}else{" "},kinds,
                        r.spells.first().map_or("", |s| of_chosen(s, true))
                    ));
                }
                if r.freerunning {uses.push("cast spells with freerunning".into());}
                if r.devoid {uses.push("cast spells with devoid".into());}
                if r.equip {uses.push("activate an equip ability".into());}
                if r.turn_face_up {uses.push("turn permanents face up".into());}
                if r.class_level_up {
                    uses.push("gain a Class level".into());
                }
                if !r.abilities.is_empty() {
                    uses.push(format!(
                        "activate abilities of {}",
                        join(
                            r.abilities.iter().map(|s| selector(s, true)).collect(),
                            "or"
                        )
                    ));
                }
                if r.sources.iter().any(|s| *s == Selector::default()) {
                    uses.push("activate an ability".to_string());
                } else if !r.sources.is_empty() {
                    let kinds=join(r.sources.iter().map(spell_kind).collect(), "or");
                    uses.push(format!(
                        "activate abilities of{}{} sources{}",
                        if kinds.is_empty(){""}else{" "},kinds,
                        r.sources.first().map_or("", |s| of_chosen(s, true))
                    ));
                }
                // "…, and that spell can't be countered" (D-110): the mana can only be
                // spent on such a spell anyway.
                let and = if riders.uncounterable.as_ref() == Some(&Selector::default()) {
                    ", and that spell can't be countered"
                } else {
                    ""
                };
                format!(" Spend this mana only to {}{and}.", join(uses, "or"))
            }),
            mana_riders(riders, spend.is_some()),
            only_if.as_ref().map_or(String::new(), |c| format!(
                " Activate only {}.",
                condition(c)
            )),
            if *instant_speed { " Activate only as an instant." } else { "" },
            if *once_each_turn {" Activate only once each turn."}else{""}
        ),
        AbilityDef::Triggered { when: Trigger::ManaSpentOnSpellOrAbility, .. } =>
            "When you spend this mana to cast a spell or activate an ability, copy that spell or ability. You may choose new targets for the copy. Mana abilities can't be copied.".into(),
        AbilityDef::Triggered { when: Trigger::EntersSquad, .. } =>
            "When this permanent enters, if its squad cost was paid, create a token that's a copy of it for each time its squad cost was paid.".into(),
        AbilityDef::Triggered {
            when: Trigger::BecomesBlocked(ObjFilter::This),
            intervening_if:None,
            body: Body::Effect(Mode{targets,groups,effect: Effect::LoseLife{
                who: PlayerRef::TriggeringPlayer, amount: Amount::Fixed(n)
            }}),
            once_each_turn:false,
        } if targets.is_empty() && groups.is_empty() && *n>0 => format!("Whenever this creature becomes blocked, defending player loses {n} life."),
        AbilityDef::Triggered {
            when: Trigger::Attacks(ObjFilter::This),
            intervening_if: None,
            body: Body::Effect(Mode { targets, groups, effect: Effect::Sacrifice {
                who: PlayerRef::TriggeringPlayer, what, amount:Amount::CountersOnThis(CounterKind::PlusOne)
            }}),
            once_each_turn: false,
        } if targets.is_empty() && groups.is_empty() && *what==Selector::default() =>
            "Annihilator X, where X is the number of +1/+1 counters on this creature.".into(),
        AbilityDef::Triggered {
            when: Trigger::Attacks(ObjFilter::This),
            intervening_if: None,
            body: Body::Effect(Mode { targets, groups, effect: Effect::Sacrifice {
                who: PlayerRef::TriggeringPlayer, what, amount: Amount::Fixed(n)
            }}),
            once_each_turn: false,
        } if targets.is_empty() && groups.is_empty() && *what==Selector::default() && *n>0 =>
            format!("Annihilator {n} (Whenever this creature attacks, defending player sacrifices {}.)",
                if *n==1 {"a permanent".to_string()}else{format!("{n} permanents")}),
        AbilityDef::Triggered {
            when: Trigger::Attacks(ObjFilter::This),
            intervening_if: None,
            body: Body::Effect(Mode { targets, groups, effect: Effect::PutCounters {
                what: ObjRef::Target(0), kind: CounterKind::PlusOne, count: Amount::Fixed(1)
            }}),
            once_each_turn: false,
        } if targets == &[TargetFilter::AttackingWithLesserPower] && groups.is_empty() =>
            "Mentor (Whenever this creature attacks, put a +1/+1 counter on target attacking creature with lesser power.)".into(),
        AbilityDef::Triggered {
            when: Trigger::Enters(_),
            intervening_if: Some(Condition::Evolve),
            body: Body::Effect(Mode { effect: Effect::EvolveCounter, .. }),
            once_each_turn: false,
        } => "Evolve (Whenever a creature you control enters, if it has greater power or toughness than this creature, put a +1/+1 counter on this creature.)".into(),
        AbilityDef::Triggered {
            when,
            intervening_if,
            body: b,
            once_each_turn,
        } => {
            let cond = intervening_if
                .as_ref()
                .map_or(String::new(), |c| format!(", {}", condition(c)));
            let text = describe_body(b, false);
            // CR 715.2a: a chapter symbol, "III — [effect]".
            if let Trigger::Chapter(n) = when
                && intervening_if.is_none()
            {
                return format!("{} — {text}", roman(*n));
            }
            let mut lower = text.clone();
            // ("X is its power": X stays a capital.)
            if !text.starts_with("X ")
                && let Some(first) = lower.chars().next()
            {
                let l: String = first.to_lowercase().collect();
                lower.replace_range(..first.len_utf8(), &l);
            }
            if when.own_graveyard_entry()
                && matches!(b, Body::Effect(Mode {
                    effect: Effect::MoveAll {
                        from: CardZone::Graveyard,
                        whose: PlayerRef::TriggeringPlayer,
                        cards,
                        to: CardDest::LibraryTop,
                        shuffle: true, ..
                    }, ..
                }) if cards == &[Selector::default()])
            {
                lower = "its owner shuffles their graveyard into their library.".into();
            }
            if let Some(effects) = a.declared_attackers_bonus() {
                let bonus = continuous(effects, true).replacen("have ", "gain ", 1);
                lower = format!("those creatures {bonus} until end of turn.");
            }
            if let Trigger::PlayersDamaged { opponents_only, .. } = when
                && (lower.contains("that many") || lower.contains("that much"))
                && let Some(action) = lower.strip_suffix('.')
            {
                let players = if *opponents_only { "opponents" } else { "players" };
                lower = format!("{}, where X is the number of {players} dealt damage this way.", action.replace("that many","X").replace("that much","X"));
            }
            if let Trigger::Milled { cards: crate::MillFilter::Nonland, group: crate::MillGroup::Batch, .. } = when
                && lower.contains("up to that many target")
                && let Some(action)=lower.strip_suffix('.')
            {
                lower = format!("{}, where X is the number of nonland cards milled this way.", action.replace("up to that many target","up to X target"));
            }
            if matches!(when,Trigger::AttackEachPlayer{..}) && matches!(b,Body::Effect(Mode{
                effect:Effect::CreateAttackersPerOpponent{assignment:crate::AttackAssignment::AttackedOpponent,..},..
            })) {
                lower=lower.replacen("the attacking player creates ", "create ", 1).replace("that opponent","that player");
            }
            if matches!(when,Trigger::OpponentAttacked(_))
                || matches!(when,Trigger::PlayerAttacksWhen{by:Who::Any,check}
                    if matches!(check.as_ref(),crate::AttackCheck::Against(_))){
                lower=lower.replace("that player","that attacking player");
            }
            if matches!(when,Trigger::PlayerAttacksWhen{by:Who::Opponent,..}){
                lower=lower.replace("that player exiles the top card of their library","exile the top card of that player's library");
            }
            if matches!(intervening_if, Some(Condition::PoisonedPlayerUnderAttack)) {
                lower=lower.replace("that player","the attacking player");
            }
            if matches!(intervening_if, Some(Condition::DefendingThisAttack)) {
                lower = lower.replace("unless its controller pays", "unless that creature's controller pays");
            }
            if matches!(when,Trigger::DamagedBySource|Trigger::OpponentSourceDamage){
                lower=lower.replace("its controller","that source's controller");
                if matches!(when,Trigger::OpponentSourceDamage) {
                    lower=lower.replace("unless that source's controller pays","unless they pay");
                }
            }
            if matches!(when,Trigger::CastOrActivateWithX|Trigger::NextCastOrActivateWithX) || when.watches_spell_or_loyalty(){
                lower=lower.replace("copy that spell","copy that spell or ability");
            }
            if matches!(when, Trigger::ActivateNonmana | Trigger::ActivateEquipped | Trigger::ActivatePermanent { .. } | Trigger::ActivateAnyPermanent(_) | Trigger::CreatureAbilityTriggered { .. }) {
                lower = lower.replace("copy that spell", "copy that ability");
            }
            if matches!(when,Trigger::MilledWhileInGraveyard{..}) {
                lower=lower.replace("return this card to its owner's hand","return it to your hand");
            } else if when.returns_from_graveyard()
                && !matches!(b, Body::Effect(Mode{effect:Effect::Pay{cost,..},..}) if cost.exile_self) {
                lower = lower.replace("put this card onto", "return this card to")
                    .replace("this card", "this card from your graveyard")
                    .replace("to its owner's hand", "to your hand");
            }
            let result = match when {
                Trigger::Scry => Some("the number of cards you looked at while scrying this way"),
                Trigger::RolledDice { .. } => Some("the highest result"),
                Trigger::RolledDie { .. } | Trigger::RolledDiceResult { .. } => Some("the result"),
                // CR 120.9. Only the qualifying damage in this
                // recipient's group supplies the amount.
                Trigger::Damage {
                    to: DamageTo::Player(Who::Any | Who::Opponent),
                    per: DamagePer::Recipient,
                    ..
                } => Some("the amount of that damage dealt to that player"),
                _ => None,
            };
            if let Some(result) = result {
                lower = lower.replace("if that much is", &format!("if {result} is"))
                    .replace("where X is that much", &format!("where X is {result}"))
                    .replace("mana value less than or equal to that much", &format!("mana value less than or equal to {result}"));
            }
            // D-1474. CR 120.9. Name the recipient without
            // changing which player looks at their library.
            if matches!(when, Trigger::Damage {
                by: Some(ObjFilter::This),
                to: DamageTo::Player(Who::Any | Who::Opponent),
                combat: Some(true),
                per: DamagePer::Each,
            }) && matches!(b, Body::Effect(Mode {
                effect: Effect::Surveil { who: PlayerRef::You, amount: Amount::TriggeringAmount },
                ..
            })) {
                lower = lower.replacen("surveil that much", "surveil X, where X is the damage this creature dealt to that player", 1);
            }
            if matches!(when, Trigger::Damage { per: DamagePer::RecipientWithSources, .. }) {
                lower = lower.replace("on those cards", "on each of those creatures");
            }
            if matches!(when, Trigger::Scry) {
                lower = lower.replace("that much life", "life equal to the number of cards you looked at this way");
                if lower.contains("up to that many target") && let Some(action)=lower.strip_suffix('.') {
                    lower = format!("{}, where X is the number of cards you looked at while scrying this way.", action.replace("up to that many target","up to X target"));
                }
            }
            if matches!(when, Trigger::ManaAbilityResolves)
                && let Body::Effect(Mode {
                    effect: Effect::PutCounters { what: ObjRef::This, kind, count: Amount::TriggeringAmount },
                    ..
                }) = b
            {
                lower = format!("put a number of {} counters on this permanent equal to the amount of mana it produced.", counter(*kind));
            }
            if matches!(when, Trigger::RolledDiceResult { .. })
                && let Body::Effect(Mode {
                    effect: Effect::PutCounters { what: ObjRef::This, kind, count: Amount::TriggeringAmount },
                    ..
                }) = b
            {
                lower = format!("put a number of {} counters on this permanent equal to the result.", counter(*kind));
            }
            // The same player investigating once more in response to an
            // investigation ("investigate an additional time").
            if matches!(when, Trigger::Investigates { who: Who::You, .. })
                && let Body::Effect(Mode {
                    effect:
                        Effect::Investigate {
                            count: Amount::Fixed(1),
                            who: PlayerRef::You,
                            ..
                        },
                    ..
                }) = b
            {
                lower = lower.replacen("investigate", "investigate an additional time", 1);
            }
            // D-1822. A cast trigger may also change its source's
            // power. Name the spell when testing that other object.
            if matches!(when, Trigger::Cast { .. })
                && let Body::Effect(Mode { effect: Effect::Seq(steps), targets, .. }) = b
                && targets.is_empty()
                && steps.iter().any(|e| matches!(e, Effect::If {
                    test: Condition::Is { what: ObjRef::Triggering, matches, .. }, ..
                } if matches.iter().any(|s| s.power_min.is_some())))
            {
                lower = lower.replace("if it has power ", "if that spell has power ");
            }
            // CR 508.5. The player for this attack is the defender.
            if matches!(when, Trigger::Unblocked(_) | Trigger::Attacks(ObjFilter::This))
                && let Some(rest) = lower.strip_prefix("that player ")
            {
                lower = format!("defending player {rest}");
            }
            let once = if *once_each_turn {
                " This ability triggers only once each turn."
            } else if matches!(when,Trigger::UntilActionTaken(_)) {
                " Do this only once each turn."
            } else {
                ""
            };
            let mut intro = trigger(when);
            if matches!(when, Trigger::PaidModes) && let Some((_, bullets))=lower.split_once(" — "){
                lower=format!("choose up to that many — {bullets}");
            }
            if let Trigger::GraveyardEntryGroup(what) = when
                && matches!(b, Body::Effect(Mode{ effect: Effect::PutCountersAll { .. } | Effect::PutCounters { .. }, .. }))
            {
                intro = format!("{}, if one or more of them entered or were cast from a graveyard",
                    changes_zone(&[], &[AffectZone::Battlefield], what, true));
            }
            if matches!(when,Trigger::Reflexive) && matches!(b,Body::Effect(mode) if mode.targets==[TargetFilter::AnyExceptSource]){
                intro="When damage is prevented this way".into();
            }
            if let Trigger::PlayerAttacksWhen { check, .. } = when
                && matches!(check.as_ref(),crate::AttackCheck::Against(crate::Attacked::Player(Who::You)))
                && let Body::Effect(Mode{ effect: Effect::Seq(seq), .. })=b
                && let [Effect::SetX(Amount::Calc(base,Calc::Times(2))), Effect::PlayerCounters{ who: PlayerRef::TriggeringPlayer, kind: CounterKind::RAD, count: Amount::X }] = seq.as_slice()
                && **base == Amount::TriggeringAmount
            {
                intro.push_str(" with one or more creatures");
                lower="that attacking player gets twice that many rad counters.".into();
            }
            if matches!(b,Body::Effect(Mode{effect:Effect::Parley(_),..})){
                intro.insert_str(0,"Parley — ");
            }
            if matches!(when, Trigger::PlayerAttacks { with: None, at_least: 1, .. })
                && matches!(intervening_if, Some(Condition::DeclaredAttackingYouOrWalker { .. }))
            {
                intro.push_str(" with creatures");
            }
            format!("{intro}{cond}, {lower}{once}")
        }
        AbilityDef::Static {
            affected,
            effects,
            only_if,
        } => {
            if *affected==Affected::This && *only_if==Some(Condition::YourTurn)
                && def.creature_types.iter().any(|s|s=="Vehicle")
                && matches!(effects.as_slice(),[ContinuousEffect::AddTypes{card_types,subtypes,land_types}]
                    if card_types.as_slice()==[CardType::Creature] && subtypes.is_empty() && land_types.is_empty())
            {
                return "Living metal (During your turn, this Vehicle is also a creature.)".into();
            }
            if matches!(effects.as_slice(),[ContinuousEffect::AddLinkedCreatureTypes,ContinuousEffect::SetLinkedBase]){
                return "As long as a creature card is exiled with this permanent, it has the power and toughness of the last creature card exiled with it and has that card's creature types in addition to its other types.".into();
            }
            if a.read_ahead_grant(def).is_some() {
                return "Sagas you control have read ahead.".into();
            }
            if let Some((_,mana,kind))=a.hand_cycling_grant(def)
                && let Affected::InZones { cards, .. } = affected
            {
                if let Some(kind)=kind{
                    return format!("Each {} card in each player's hand has {}cycling {}.",kind.name(),kind.name().to_lowercase(),mana.to_text());
                }
                let mut filter=cards.clone();
                filter.controller=Who::Any;
                return format!("Each {} in your hand has cycling {}.",card_list(&[filter],false),mana.to_text());
            }
            if let Some((cards,i)) = a.fixed_miracle_grant()
                && let Some(AbilityDef::AlternativeCost(alt)) = def.granted.get(usize::from(i))
                && matches!(alt.kind, crate::AltKind::Miracle{..})
            {
                let filter=if cards.not_types.is_empty(){"instant and sorcery"}else{"nonland"};
                return format!("Each {filter} card in your hand has miracle {}.",cost(&alt.cost));
            }
            if let Some((kind,i)) = a.hand_miracle_grant()
                && let Some(AbilityDef::AlternativeCost(alt)) = def.granted.get(usize::from(i))
                && let crate::AltKind::ReducedMiracle{reduction,..}=alt.kind
            {
                return format!("Each {} card in your hand has miracle. Its miracle cost is equal to its mana cost reduced by {{{reduction}}}.",card_type(kind));
            }
            if let Some((kind,i)) = a.hand_evoke_grant()
                && let Some(AbilityDef::AlternativeCost(alt)) = def.granted.get(usize::from(i))
                && matches!(alt.kind, crate::AltKind::Evoke)
            {
                return format!("{} permanent spells you cast from your hand gain evoke {} as you cast them.",kind.name(),cost(&alt.cost));
            }
            if let Some(i) = a.hand_warp_grant()
                && let Affected::InZones { cards, .. } = affected
                && let Some(AbilityDef::AlternativeCost(alt)) = def.granted.get(usize::from(i))
                && matches!(alt.kind, crate::AltKind::Warp { .. })
            {
                let types=join(cards.one_of.iter().map(|s|card_list(core::slice::from_ref(s),true)).collect(),"and");
                return format!("{} in your hand have warp {}.",capitalize(&types),cost(&alt.cost));
            }
            if a.artifact_mana_grant() {
                return "Spells you cast with mana from an artifact have split second.".into();
            }
            if let Some(index) = a.stack_price_grant(def)
                && let Some(AbilityDef::AlternativeCost(alt)) = def.granted.get(usize::from(index))
            {
                match &alt.kind {
                    crate::AltKind::Freerunning => if let Affected::InZones{cards,..}=affected
                        && let Some(kind)=cards.spell_subtype_grant() {
                        return format!("{} spells you cast have freerunning {}.",kind.name(),cost(&alt.cost));
                    },
                    crate::AltKind::WebSlinging => if let Some(mana) = &alt.cost.mana {
                        return format!("Legendary spells you cast that are one or more colors have web-slinging {}.", mana.to_text());
                    },
                    crate::AltKind::Emerge(_) => return "Each creature spell you cast has emerge. The emerge cost is equal to its mana cost.".into(),
                    crate::AltKind::GrantedBlitz{minimum,..}=>return format!("Creature spells you cast with mana value {minimum} or greater have blitz for their mana cost."),
                    _ => {}
                }
            }
            if let Some((spells,count,_))=a.affinity_grant(def){
                let mut kind=count.clone();
                kind.controller=Who::Any;
                return format!("{} you cast have affinity for {}.",upper_first(&spell_noun(spells,true)),selector(&kind,true));
            }
            if a.casualty_grant(def).is_some() {
                return "Each instant and sorcery spell you cast has casualty 1.".into();
            }
            if let Some((kind,index)) = a.replicate_grant()
                && def.granted.get(usize::from(index))==Some(&crate::replicate_trigger()) {
                return format!("Each {} spell you cast has replicate. The replicate cost is equal to its mana cost.",kind.name());
            }
            if let Some(n)=a.ripple_grant()
                .and_then(|i|def.granted.get(i as usize))
                .and_then(AbilityDef::ripple_count) {
                return format!("Spells you cast have ripple {n}.");
            }
            if let Some((origin,index))=a.demonstrate_grant()
                && def.granted.get(usize::from(index))==Some(&crate::demonstrate()) {
                return format!("The first spell you cast from {} each turn has demonstrate.",origin_words(origin));
            }
            if a.storm_grant().is_some(){
                return "Instant and sorcery spells you cast have storm.".into();
            }
            if let Some((grant,_))=a.cascade_grants(){
                use crate::CascadeGrant::*;
                return match grant{
                    FirstSpell=>"The first spell you cast each turn has cascade.".into(),
                    FirstTreasure=>"The first spell you cast each turn that mana from a Treasure was spent to cast has cascade.".into(),
                    FirstExile=>"The first spell you cast from exile each turn has cascade.".into(),
                    EnchantmentFromHand=>"Enchantment spells you cast from your hand have cascade.".into(),
                    InstantOrSorceryFromHand=>"Instant and sorcery spells you cast from your hand have cascade.".into(),
                    ColorlessFromHandAtLeast(n)=>format!("Colorless spells you cast from your hand with mana value {n} or greater have cascade and cascade."),
                    AtLeast(n)=>format!("Spells you cast with mana value {n} or greater have cascade."),
                    Subtype(kind)=>format!("{kind} spells you cast have cascade."),
                };
            }
            if let Some((spells,k))=a.tap_payment_grant(){
                let mut s=spells.clone();
                s.controller=Who::Any;
                let kinds=upper_first(&spell_noun(&s,true));
                let origin=spells.cast.filter(|t|t.from.is_some()).map_or_else(String::new,|t| format!(" from {}",cast_origin(t)));
                let name=if k==Keyword::Improvise{"improvise"}else{"convoke"};
                return format!("{kinds} you cast{origin} have {name}.");
            }
            // CR 702.178. Max speed abilities are printed
            // directly. Preserve their costs and options in
            // the comparison with printed rules text.
            if matches!(only_if,Some(Condition::MaxSpeed(true))) && *affected==Affected::This
                && let [ContinuousEffect::GrantAbilities(indices)]=effects.as_slice(){
                return indices.iter().map(|i|format!("Max speed — {LASTING}{i}|{LASTING}.")).collect::<Vec<_>>().join(" ");
            }
            // CR 702.186. The symbol marks the conditional grant.
            if matches!(only_if, Some(Condition::Harnessed))
                && let [ContinuousEffect::GrantAbilities(indices)] = effects.as_slice()
            {
                return indices.iter().map(|i| format!("∞ — {LASTING}{i}|{LASTING}.")).collect::<Vec<_>>().join(" ");
            }
            if let Some(Condition::ChosenWord(word)) = only_if
                && let [ContinuousEffect::GrantAbilities(indices)] = effects.as_slice()
            {
                let text = indices.iter().map(|i| format!("{LASTING}{i}|{LASTING}.")).collect::<Vec<_>>().join(" ");
                return format!("• {} — {text}",word.text());
            }
            if let Some(Condition::Solved) = only_if
                && let [ContinuousEffect::GrantAbilities(indices)] = effects.as_slice()
            {
                let text = indices.iter().map(|i| format!("{LASTING}{i}|{LASTING}.")).collect::<Vec<_>>().join(" ");
                return format!("Solved — {text}");
            }
            if let [ContinuousEffect::GrantAbilities(ids)]=effects.as_slice()
                && let [index]=ids.as_slice()
                && *a==AbilityDef::graveyard_creature_grant(*index)
                && let Some(AbilityDef::AlternativeCost(crate::AltCost{
                    kind:crate::AltKind::Sneak,cost,..}))=def.granted.get(usize::from(*index))
                && let Some(mana)=&cost.mana {
                return format!("Level 3+ — Creature cards in your graveyard have sneak {}.",mana.to_text());
            }
            // CR 717.2. A Class prints its granted text directly beside
            // the level bar. The abilities continue to apply at higher levels.
            if let Some(Condition::ClassLevel {level, at_least:true}) = only_if
                && let [ContinuousEffect::GrantAbilities(indices)] = effects.as_slice()
            {
                let text = indices.iter().map(|i| format!("{LASTING}{i}|{LASTING}.")).collect::<Vec<_>>().join(" ");
                return format!("Level {level}+ — {text}");
            }
            // CR 711.2, 722.2. Level and station symbols print their abilities directly,
            // like a chapter on a Saga. Keep their rules words outside
            // quotation marks for the Oracle comparison too.
            let symbol=a.charge_threshold()
                .filter(|_|def.abilities.iter().any(|a| a.station_threshold().is_some()))
                .map(|n| format!("Station {n}+"))
                .or_else(|| level_symbol(def,affected,only_if.as_ref()));
            if let Some(symbol) = symbol
            {
                let mut parts = Vec::new();
                let mut direct = Vec::new();
                for effect in effects {
                    match effect {
                        ContinuousEffect::GrantAbilities(indices) => {
                            parts.extend(indices.iter().map(|i| format!("{LASTING}{i}|{LASTING}.")));
                        }
                        other => direct.push(other.clone()),
                    }
                }
                if !direct.is_empty() {
                    parts.insert(0, format!("This permanent {}.", continuous(&direct, false)));
                }
                return format!("{symbol} — {}", parts.join(" "));
            }
            // "… as long as you control a Swamp."
            let mut conditions = Vec::new();
            if let Some(c) = only_if {
                let c = condition(c);
                conditions.push(c.strip_prefix("if ").unwrap_or(&c).to_string());
            }
            let (subject, plural) = match affected {
                Affected::Qualified {
                    host,
                    filter,
                    attachment,
                } => {
                    let clause = qualification(filter, *attachment);
                    if !clause.is_empty() {
                        conditions.push(clause);
                    }
                    (
                        if *host && effects.iter().any(|e| matches!(e,
                            ContinuousEffect::AddTypes { card_types, .. } if card_types.contains(&CardType::Creature)
                        )) {
                            "Enchanted permanent"
                        } else if *host {
                            "Enchanted creature"
                        } else {
                            "This permanent"
                        }
                        .to_string(),
                        false,
                    )
                }
                Affected::This => ("This permanent".to_string(), false),
                Affected::Pair => ("As long as this creature is paired with another creature, both creatures".to_string(), true),
                Affected::Remembered => ("That permanent".to_string(), false),
                Affected::Enchanted => ("Enchanted creature".to_string(), false),
                Affected::All(s) if effects.iter().any(|e| matches!(e, ContinuousEffect::ModifyEach {..} | ContinuousEffect::SetBaseEqual(_))) =>
                    (format!("Each {}", each_of(s)), false),
                Affected::All(s) => (
                    sentence(selector(s, true))
                        .trim_end_matches('.')
                        .to_string(),
                    true,
                ),
                Affected::InZones { cards, zones } => (
                    sentence(in_zones(cards, zones))
                        .trim_end_matches('.')
                        .to_string(),
                    true,
                ),
            };
            let when = if conditions.is_empty() {
                String::new()
            } else if *affected==Affected::This
                && matches!(effects.as_slice(),[ContinuousEffect::RemoveTypes(kinds)] if kinds==&[CardType::Creature])
                && let Some(test@Condition::ControlAtMost{..}) = only_if
            {
                format!(" {}", restriction_condition(test))
            } else {
                format!(" as long as {}", join(conditions, "and"))
            };
            // "You control enchanted creature." reads better than "is under your control".
            if matches!(effects.as_slice(), [ContinuousEffect::GainControl]) {
                return format!("You control {}{when}.", subject.to_lowercase());
            }
            format!("{subject} {}{when}.", continuous(effects, plural))
        }
        AbilityDef::Replacement {
            replaces:
                Replaces::Damage {
                    by,
                    by_zone,
                    unblocked,
                    untapped,
                    to,
                    combat,
                    your_turn, delirium,
                },
            with,
        } => {
            let kind = match combat {
                Some(true) => "combat damage",
                Some(false) => "noncombat damage",
                None => "damage",
            };
            let dealt_to = damaged(to);
            let recipient = match to {
                DamageTo::Either { .. } => " to that player or permanent",
                DamageTo::Player(Who::Any | Who::Opponent) | DamageTo::EnchantedPlayer => " to that player",
                _ => "",
            };
            let to = match to {
                DamageTo::Anything => String::new(),
                DamageTo::RememberedPlayer => " to that player".to_string(),
                DamageTo::Player(Who::Any) => " to players".to_string(),
                DamageTo::Player(Who::You) => " to you".to_string(),
                DamageTo::Player(Who::Opponent) => " to your opponents".to_string(),
                DamageTo::Permanent(ObjFilter::Matching(s)) => {
                    format!(" to {}", selector(s, true))
                }
                DamageTo::Permanent(f) => format!(" to {}", obj_filter(f)),
                DamageTo::Either { .. }|DamageTo::EnchantedPlayer|DamageTo::PlayerWithMoreLands|DamageTo::RememberedPlayerOrPermanents|DamageTo::GrantingCaster|DamageTo::OneOfChosenPlayers|DamageTo::ChosenPlayerOrPermanents => format!(" to {}", damaged(to)),
            };
            let source = match by {
                _ if *unblocked => "an unblocked creature".to_string(),
                Some(ObjFilter::Matching(s)) if *by_zone == Some(crate::AffectZone::Stack) => {
                    with_article(&selector(s, false).replacen("sorcery", "sorcery spell", 1))
                }
                None if *by_zone == Some(crate::AffectZone::Stack) => "a spell".to_string(),
                None => "a source".to_string(),
                Some(ObjFilter::Matching(s)) if s.types.is_empty() && s.subtypes.is_empty() => {
                    with_article(&selector(s, false).replacen("permanent", "source", 1))
                }
                Some(ObjFilter::Matching(s)) => with_article(&selector(s, false)),
                Some(f @ ObjFilter::AnyOf(_)) => obj_filter(f).replace("permanent", "source"),
                Some(f) => obj_filter(f),
            };
            let by = match by {
                _ if *unblocked => " by unblocked creatures".to_string(),
                None if *by_zone == Some(crate::AffectZone::Stack) => " by spells".to_string(),
                None => String::new(),
                Some(ObjFilter::Matching(s)) if !s.not_subtypes.is_empty() || !s.colors.is_empty() => {
                    format!(" by {}", selector(s, true).replacen("permanents", "sources", 1))
                }
                Some(ObjFilter::Matching(s)) => format!(" by {}", selector(s, true)),
                Some(f) => format!(" by {}", obj_filter(f)),
            };
            let during = if *delirium {
                " while there are four or more card types among cards in your graveyard".to_string()
            }else{
                your_turn.map_or_else(String::new, |yours| format!(" {}", turn_limit(yours)))
            };
            match with {
                ReplaceWith::DamageMill => format!(
                    "If {source} would deal {kind} to {dealt_to}{during}, that player mills that many cards instead."
                ),
                ReplaceWith::DamageCounters(k) if by.is_empty() => format!(
                    "If {kind} would be dealt to {dealt_to}{during}, put that many {} counters on it instead.",
                    counter(*k)
                ),
                ReplaceWith::PreventThen { effect, per_source, always } => {
                    let subject = if *per_source {
                        format!("{source} would deal {kind} to {dealt_to}")
                    } else {
                        format!("{kind} would be dealt to {dealt_to}{by}")
                    };
                    let action = match effect {
                        crate::AfterPrevention::GiveControl => {
                            return format!("If {subject}{during}, prevent that damage and an opponent of your choice gains control of it.");
                        }
                        crate::AfterPrevention::DrawHalfEach => {
                            return "If this creature would deal combat damage to a player, prevent that damage. Its controller and that player each draw half that many cards, rounded down.".to_string();
                        }
                        crate::AfterPrevention::ReturnDamage => {
                            return format!("If {subject}{during}, prevent that damage. For each source, this spell deals that much damage to that creature if it was a creature source or to that source's controller otherwise.");
                        }
                        crate::AfterPrevention::ReflexiveDamage(_) => {
                            return format!("If {subject}{during}, prevent that damage. When damage is prevented this way, {dealt_to} deals that much damage to any other target.");
                        }
                        crate::AfterPrevention::ExileTop => "exile that many cards from the top of your library".to_string(),
                        crate::AfterPrevention::RemoveAndRadiate { kind } => format!(
                            "remove that many {} counters from it, then give each player a rad counter for each counter removed this way", counter(*kind)
                        ),
                        crate::AfterPrevention::RemoveAndCreate { kind, token } if *always => format!(
                            "remove that many {} counters from it, then create {TOKEN}one|{token}{TOKEN} for each 1 damage that would be dealt", counter(*kind)
                        ),
                        crate::AfterPrevention::RemoveAndCreate { kind, token } => format!(
                            "remove that many {} counters from it, then create {TOKEN}one|{token}{TOKEN} for each 1 damage prevented this way", counter(*kind)
                        ),
                        crate::AfterPrevention::GainLife if !always => "gain life equal to the damage prevented this way".to_string(),
                        crate::AfterPrevention::GainLife => "gain that much life".to_string(),
                        crate::AfterPrevention::DrawDealer if !always => "have that source’s controller draw cards equal to the damage prevented this way".to_string(),
                        crate::AfterPrevention::DrawDealer => "have that source’s controller draw that many cards".to_string(),
                        crate::AfterPrevention::Tokens(token) if *always => format!("create {TOKEN}one|{token}{TOKEN} for each 1 damage that would be dealt"),
                        crate::AfterPrevention::Tokens(token) => format!("create {TOKEN}one|{token}{TOKEN} for each 1 damage prevented this way"),
                        crate::AfterPrevention::Mill { opponents, twice } => {
                            let who = if *opponents { "have each opponent mill" } else { "have that player mill" };
                            let how = if *twice { "twice that many" } else { "that many" };
                            format!("{who} {how} cards")
                        }
                        crate::AfterPrevention::CounterOnThis(kind)=>format!("put {} counter on this permanent",with_article(&counter(*kind))),
                        crate::AfterPrevention::Counters { kind, remove, one: false } if !always => {
                            let verb = if *remove { "remove" } else { "put" };
                            let place = if *remove { "from" } else { "on" };
                            format!("{verb} a {} counter {place} it for each 1 damage prevented this way", counter(*kind))
                        }
                        crate::AfterPrevention::Counters { kind, remove, one } => {
                            let count = if *one { "a" } else { "that many" };
                            let noun = if *one { "counter" } else { "counters" };
                            let what = format!("{count} {} {noun}", counter(*kind));
                            if *remove { format!("remove {what} from it") } else { format!("put {what} on it") }
                        }
                    };
                    let prefix = if *untapped { "As long as this permanent is untapped, if" } else { "If" };
                    format!("{prefix} {subject}{during}, prevent that damage and {action}.")
                }
                ReplaceWith::DamageCounters(k) => format!(
                    "If {source} would deal {kind} to {dealt_to}{during}, put that many {} counters on it instead.",
                    counter(*k)
                ),
                ReplaceWith::Redirect(dest) => {
                    use crate::DamageRedirect as Redirect;
                    let new = match dest {
                        Redirect::This => "this permanent",
                        Redirect::Host => "enchanted or equipped permanent",
                        Redirect::Remembered => "that permanent",
                        Redirect::You => "you",
                        Redirect::SourceController => "its controller",
                        Redirect::RecipientController => "its controller",
                    };
                    if *dest == Redirect::RecipientController {
                        let prefix = if *untapped { "As long as this permanent is untapped, all" } else { "All" };
                        format!("{prefix} {kind} that would be dealt to {dealt_to}{by}{during} is dealt to {new} instead.")
                    } else {
                        let prefix = if *untapped { "As long as this permanent is untapped, if" } else { "If" };
                        format!("{prefix} {source} would deal {kind} to {dealt_to}{during}, it deals that damage to {new} instead.")
                    }
                }
                ReplaceWith::PreventWithFullParty => format!("As long as you have a full party, prevent all {kind} that would be dealt{to}{by}{during}."),
                ReplaceWith::Prevent => {
                    format!("Prevent all {kind} that would be dealt{to}{by}{during}.")
                }
                ReplaceWith::PreventAmount(limit) => {
                    use crate::PreventionAmount;
                    let amount = match limit {
                        PreventionAmount::Fixed(n) => format!("{n} of that damage"),
                        PreventionAmount::HalfUp => "half that damage, rounded up".to_string(),
                        PreventionAmount::AllBut(n) => format!("all but {n} of that damage"),
                        PreventionAmount::Count(sel) => format!(
                            "X of that damage, where X is the number of {}", selector(sel, true)
                        ),
                    };
                    let prefix = if *untapped { "As long as this permanent is untapped, if" } else { "If" };
                    format!("{prefix} {source} would deal {kind} to {dealt_to}{during}, prevent {amount}.")
                }
                ReplaceWith::DamagePlus(value) => {
                    let bonus = match value {
                        crate::DamageBonus::Revolt(n) => return format!(
                            "Revolt — As long as a permanent you controlled left the battlefield this turn, if {source} would deal {kind} to {dealt_to}{during}, it deals that much damage plus {n}{recipient} instead."
                        ),
                        crate::DamageBonus::Power => "this permanent's power".to_string(),
                        crate::DamageBonus::Counters(k) => format!("the number of {} counters on this permanent", counter(*k)),
                    };
                    format!("If {source} would deal {kind} to {dealt_to}{during}, it deals that much damage plus {bonus}{recipient} instead.")
                }
                ReplaceWith::HealOtherDamage => "If damage would be dealt to this permanent, that damage is dealt and all damage already marked on it is healed.".into(),
                ReplaceWith::RaiseDamageToPower => format!(
                    "If {source} would deal an amount of {kind} less than this permanent's power to {dealt_to}{during}, it deals damage equal to this permanent's power{recipient} instead."
                ),
                // "If a source you control would deal damage to an opponent, it deals
                // double that damage to that player instead."
                ReplaceWith::Scale(c) => format!(
                    "If {source} would deal {kind} to {dealt_to}{during}, it deals {}{recipient} instead.",
                    match c {
                        Calc::Times(2) => "double that damage".to_string(),
                        Calc::Times(3) => "triple that damage".to_string(),
                        Calc::Plus(n) => format!("that much damage plus {n}"),
                        Calc::Minus(n) => format!("that much damage minus {n}"),
                        Calc::HalfDown => "half that damage, rounded down,".to_string(),
                        Calc::ThirdUp => "one third of that damage, rounded up,".to_string(),
                        Calc::HalfUp => "half that damage, rounded up,".to_string(),
                        c => format!("{} damage", scaled(*c, "that much")),
                    }
                ),
                other => format!("If {kind} would be dealt{to}{by}: {other:?}."),
            }
        }
        AbilityDef::Replacement { replaces, with } => {
            if let Some(count) = a.bloodthirst() {
                return match count {
                    Amount::Fixed(n) => format!("Bloodthirst {n}"),
                    _ => "Bloodthirst X".into(),
                };
            }
            let others;
            let what = match replaces {
                Replaces::Untap => "Players skip their untap steps",
                Replaces::Upkeep => "Players skip their upkeep steps",
                Replaces::ExtraTurn(Who::Any) => "If a player would begin an extra turn, that player skips that turn instead",
                Replaces::ExtraTurn(Who::Opponent) => "If an opponent would begin an extra turn, that player skips that turn instead",
                Replaces::ExtraTurn(Who::You) => "If you would begin an extra turn, skip that turn instead",
                Replaces::YourDrawStep => "Skip your draw step",
                Replaces::TurnPart(crate::TurnPart::Draw) => "That player skips each draw step",
                Replaces::TurnPart(crate::TurnPart::Main) => "That player skips each main phase",
                Replaces::TurnPart(crate::TurnPart::Combat) => "That player skips each combat phase",
                Replaces::DamageLifeLoss { needs_creature } => if *needs_creature {
                    "If you control a creature, damage"
                } else {
                    "Damage"
                },
                Replaces::OpponentLosesLifeOnYourTurn => "If an opponent would lose life during your turn",
                Replaces::ToGraveyard{owner,what}=>{
                    use crate::GraveyardObject::*;
                    let colored;
                    let subject=match what{
                        EitherColor([a,b])=>{
                            colored=format!("a {} or {} permanent, spell, or card not on the battlefield",color(*a),color(*b));
                            colored.as_str()
                        }
                        CardOrToken=>"a card or token",
                        Card=>"a card",
                        CreatureCard=>"a nontoken creature or creature card",
                        InstantOrSorceryCard=>"an instant or sorcery card",
                    };
                    let whose=match owner{Who::You=>"your",Who::Any=>"a",Who::Opponent=>"an opponent's"};
                    let origin=if matches!(what,EitherColor(_)){""}else{" from anywhere"};
                    others=format!("If {subject} would be put into {whose} graveyard{origin}");
                    others.as_str()
                }
                Replaces::YourGameLoss=>"If you would lose the game",
                Replaces::Draw(crate::DrawCondition::NextOfRemembered)=>"The next time that player would draw a card this turn",
                Replaces::Draw(crate::DrawCondition::Each)=>"If you would draw a card",
                Replaces::Draw(crate::DrawCondition::EmptyLibrary) =>
                    "If you would draw a card while your library has no cards in it",
                Replaces::Draw(crate::DrawCondition::EmptyHand) =>
                    "If you would draw a card while you have no cards in hand",
                Replaces::Draw(crate::DrawCondition::Extra) =>
                    "If you would draw a card except the first one you draw in each of your draw steps",
                Replaces::DrawWithSmallHand(n) => {
                    others = format!("As long as you have {} or fewer cards in hand, if you would draw one or more cards", num(*n));
                    others.as_str()
                },
                Replaces::OpponentDrawsMultiple => "If an opponent would draw two or more cards",
                Replaces::Draw(crate::DrawCondition::OpponentExtra) =>
                    "If an opponent would draw a card except the first one they draw in each of their draw steps",
                Replaces::GainLifeAtMost(n) => {
                    others = format!("If you would gain life while you have {n} or less life");
                    others.as_str()
                }
                Replaces::OtherEnters(s) if s.cast.is_some() && *with==ReplaceWith::Exile =>
                    "If a nontoken creature would enter and it wasn't cast",
                Replaces::OtherEnters(s) => {
                    // "Each other creature you control enters …", not "each another".
                    let bare = Selector {
                        other: false,
                        ..s.clone()
                    };
                    others = format!(
                        "Each {}{}",
                        if s.other { "other " } else { "" },
                        selector(&bare, false)
                    );
                    others.as_str()
                }
                Replaces::OpponentMills=>"If an opponent would mill one or more cards",
                Replaces::FlipCoin=>"If you would flip a coin",
                Replaces::RollDice=>"If you would roll one or more dice",
                Replaces::LoseMana=>"If you would lose unspent mana",
                Replaces::Proliferate=>"If you would proliferate",
                Replaces::CreateTokens => "If an effect would create tokens under your control",
                Replaces::PutCountersOnYourPermanents => {
                    "If an effect would put counters on a permanent you control"
                }
                Replaces::CardToGraveyard => {
                    "If a card would be put into a graveyard from anywhere"
                }
                Replaces::UncontrolledOpponentCardToGraveyard=>"If a card you didn't control would be put into an opponent's graveyard from anywhere",
                Replaces::OpponentCardToGraveyard =>
                    "If a card would be put into an opponent's graveyard from anywhere",
                Replaces::ThisDies => "If this creature would die",
                Replaces::ThisLeaves => "If this permanent would leave the battlefield",
                Replaces::EnchantedDestroyed => "If enchanted permanent would be destroyed",
                Replaces::RememberedLeaves => "If that permanent would leave the battlefield",
                Replaces::RememberedDies => "If it would die",
                Replaces::RememberedDamagedDies {creature_only:true}=>"If a creature dealt damage this way would die",
                Replaces::RememberedDamagedDies {creature_only:false}=>"If a permanent dealt damage this way would die",
                Replaces::RememberedSpellToGraveyard => "If that spell would be put into a graveyard",
                Replaces::RememberedInstantOrSorceryToGraveyard => "If that instant or sorcery spell would be put into your graveyard",
                Replaces::RememberedEnters{..} => "That permanent",
                Replaces::ThisEnters => "This permanent",
                Replaces::ThisTurnsFaceUp => "As this permanent is turned face up",
                Replaces::Dies(s) => {
                    others = format!("If {} would die", with_article(&selector(s, false)));
                    others.as_str()
                }
                Replaces::EffectDiscard => "If an effect causes you to discard a card",
                Replaces::ThisToGraveyard => {
                    "If this card would be put into a graveyard from anywhere"
                }
                // Written out by the arm above.
                Replaces::Damage { .. } => "If damage would be dealt",
                Replaces::LandProducesMultiple => "If a land is tapped for two or more mana",
                Replaces::ProduceMana{basic_land_only:true}=>"If you tap a basic land for mana",
                Replaces::ProduceMana{basic_land_only:false}=>"If you tap a permanent for mana",
                Replaces::GainLife(w) => match w {
                    Who::You => "If you would gain life",
                    Who::Opponent => "If an opponent would gain life",
                    Who::Any => "If a player would gain life",
                },
                Replaces::Tokens { token, effect_only } => {
                    others = tokens_would(token, *effect_only);
                    others.as_str()
                }
                Replaces::Counters { by: Some(by), players, on, kind, .. } => {
                    let actor = match by {
                        Who::You => "you",
                        Who::Opponent => "an opponent",
                        Who::Any => "a player",
                    };
                    let kind = kind.map_or(String::new(), |k| format!("{} ", counter(k)));
                    let on = with_article(&selector(on, false));
                    let also = match players {
                        Some(Who::Any) => " or player",
                        Some(Who::You) => " or on yourself",
                        Some(Who::Opponent) => " or on an opponent",
                        None => "",
                    };
                    others = format!("If {actor} would put one or more {kind}counters on {on}{also}");
                    others.as_str()
                }
                Replaces::Counters {
                    on,
                    kind,
                    effect_only,
                    ..
                } => {
                    let kind = kind.map_or(String::new(), |k| format!("{} ", counter(k)));
                    let on = with_article(&selector(on, false));
                    others = if *effect_only {
                        format!("If an effect would put one or more {kind}counters on {on}")
                    } else {
                        format!("If one or more {kind}counters would be put on {on}")
                    };
                    others.as_str()
                }
                Replaces::PlayerCounters { who, kind } => {
                    let what = match kind {
                        Some(k) if *k == CounterKind::ENERGY => "{E}".to_string(),
                        Some(k) => format!("{} counters", counter(*k)),
                        None => "counters".to_string(),
                    };
                    others = match who {
                        Who::You => format!("If you would get one or more {what}"),
                        Who::Opponent => format!("If an opponent would get one or more {what}"),
                        Who::Any => format!("If a player would get one or more {what}"),
                    };
                    others.as_str()
                }
            };
            match with {
                ReplaceWith::Skip => format!("{what}."),
                ReplaceWith::UmbraArmor => format!("Umbra armor ({what}, instead remove all damage marked on it and destroy this Aura.)"),
                ReplaceWith::DrawInstead(crate::DrawAction::ChooseLandOrNonland) => format!("{what}, you may instead choose land or nonland and reveal cards from the top of your library until you reveal a card of the chosen kind. Put that card into your hand and the rest on the bottom of your library in any order."),
                ReplaceWith::DrawInstead(crate::DrawAction::ExileHidden) => format!("{what}, exile the top card of your library face down instead."),
                ReplaceWith::DrawInstead(crate::DrawAction::ExileForTurn { count, .. }) => {
                    if *count == 1 {
                        format!("{what}, exile the top card of your library instead. You may play it this turn.")
                    } else {
                        format!("{what}, exile the top {} cards of your library instead. You may play those cards this turn.", num(*count))
                    }
                }
                ReplaceWith::DrawInstead(crate::DrawAction::ExileForPlay(_)) => format!("{what}, instead they exile the top card of their library. They may play it this turn."),
                ReplaceWith::DrawInstead(crate::DrawAction::ReturnCreatureOrLose) => format!("{what}, instead return a creature card from your graveyard to the battlefield. If you can't, you lose the game."),
                ReplaceWith::DrawInstead(crate::DrawAction::KeepOneOfThree) => format!("{what}, instead look at the top three cards of your library, then put one into your hand and the rest into your graveyard."),
                ReplaceWith::WinGame => format!("{what}, you win the game instead."),
                ReplaceWith::DrawForYou(1)
                    if matches!(replaces, Replaces::Draw(crate::DrawCondition::OpponentExtra)) =>
                {
                    format!("{what}, instead that player skips that draw and you draw a card.")
                }
                ReplaceWith::DrawOneMore => format!("{what}, you draw that many cards plus one instead."),
                ReplaceWith::DrawTogether => format!("{what}, instead you and that player each draw a card."),
                ReplaceWith::ChooseTokensInstead(choices)=> {
                    let descriptions=choices.iter().map(|key|instead_marker(key)).collect();
                    format!("If you would create one or more tokens, you may instead create {}.",join(descriptions,"or"))
                }
                ReplaceWith::FirstTokensAsOtherCreature => "The first time you would create one or more tokens during each of your turns, you may instead choose another creature and create that many tokens that are copies of that creature.".into(),
                ReplaceWith::FirstTokensAsEnchanted => "The first time you would create one or more tokens each turn, you may instead create that many tokens that are copies of enchanted permanent.".into(),
                ReplaceWith::FirstTokensAsEquipped => "As long as this Equipment is attached to a creature, the first time you would create one or more tokens each turn, you may instead create that many tokens that are copies of equipped creature.".into(),
                ReplaceWith::DrawForYou(1) => format!("{what}, draw a card instead."),
                ReplaceWith::DrawForYou(n) => {
                    format!("{what}, draw {} cards instead.", number_word(u32::from(*n)))
                }
                ReplaceWith::DoubleCoins=>format!("{what}, instead flip two coins and ignore one."),
                ReplaceWith::ExtraDie => format!("{what}, instead roll that many dice plus one and ignore the lowest roll."),
                ReplaceWith::ConvertMana(mana) => format!("{what}, that mana becomes {} instead.", mana_name(*mana)),
                ReplaceWith::Twice if matches!(replaces,Replaces::Proliferate)=>format!("{what}, proliferate twice instead."),
                ReplaceWith::Twice => format!("{what}, it does so twice as many instead."),
                ReplaceWith::Scale(c) if matches!(replaces,Replaces::OpponentMills)=>{
                    let n=match c {
                        Calc::Plus(n)=>format!("that many cards plus {}",number_word(*n)),
                        _=>scaled(*c,"that many cards"),
                    };
                    format!("{what}, they mill {n} instead.")
                }
                ReplaceWith::ExileAndSetLife(total) => {
                    let value=total.map_or_else(||"equal to your starting life total".into(),|n|n.to_string());
                    format!("{what}, instead exile this permanent and your life total becomes {value}.")
                }
                ReplaceWith::LifeFloor(n) => {
                    let mut text = format!("{what} that would reduce your life total to less than {n} reduces it to {n} instead.");
                    if *n > 1 {
                        text = format!("As long as you have {n} or more life, {}", lower_first(&text));
                    }
                    text
                }
                ReplaceWith::Scale(c) if matches!(replaces, Replaces::OpponentLosesLifeOnYourTurn) => {
                    format!("{what}, they lose {} life instead.", scaled(*c, "that much"))
                }
                ReplaceWith::OneColorless => format!("{what}, it produces {{C}} instead of any other type and amount."),
                ReplaceWith::Scale(Calc::Times(n)) if matches!(replaces,Replaces::ProduceMana{..})=>{
                    let how=if *n==2{"twice"}else{"three times"};
                    format!("{what}, it produces {how} as much of that mana instead.")
                }
                ReplaceWith::LoseLifeInstead => {
                    let who = match replaces {
                        Replaces::GainLife(Who::You) | Replaces::GainLifeAtMost(_) => "you lose",
                        _ => "that player loses",
                    };
                    format!("{what}, {who} that much life instead.")
                }
                // "If you would gain life, you gain twice that much life instead."
                ReplaceWith::Scale(c) if matches!(replaces, Replaces::GainLife(_) | Replaces::GainLifeAtMost(_)) => {
                    let gain = match replaces {
                        Replaces::GainLife(Who::You) | Replaces::GainLifeAtMost(_) => "you gain",
                        _ => "that player gains",
                    };
                    let much = match c {
                        Calc::Times(0) => String::from("no life"),
                        Calc::Plus(n) => format!("that much life plus {n}"),
                        c => format!("{} life", scaled(*c, "that much")),
                    };
                    format!("{what}, {gain} {much} instead.")
                }
                // "If you would get one or more {E}, you get twice that many {E} instead."
                ReplaceWith::Scale(c) if let Replaces::Counters { by: Some(by), players, kind, .. } = replaces => {
                    let put = if *by == Who::You { "put" } else { "they put" };
                    let noun = kind.map_or_else(|| "of each of those kinds of counters".to_string(), |k| format!("{} counters", counter(k)));
                    let target = if players.is_some() { "that permanent or player" } else { "that permanent" };
                    let (n, suffix) = match c {
                        Calc::HalfDown => ("half that many".to_string(), ", rounded down"),
                        Calc::ThirdUp => ("one third that many".to_string(), ", rounded up"),
                        Calc::HalfUp => ("half that many".to_string(), ", rounded up"),
                        _ => (scaled(*c, "that many"), ""),
                    };
                    format!("{what}, {put} {n} {noun} on {target} instead{suffix}.")
                }
                ReplaceWith::Scale(c) if let Replaces::PlayerCounters { who, kind } = replaces => {
                    let get = if *who == Who::You {
                        "you get"
                    } else {
                        "that player gets"
                    };
                    let noun = match kind {
                        Some(k) if *k == CounterKind::ENERGY => "{E}".to_string(),
                        Some(k) => format!("{} counters", counter(*k)),
                        None => "of each of those kinds of counters".to_string(),
                    };
                    format!("{what}, {get} {} {noun} instead.", scaled(*c, "that many"))
                }
                ReplaceWith::Scale(c) => {
                    let noun = match replaces {
                        Replaces::Tokens { .. } => "of those tokens are created",
                        Replaces::Counters { .. } => "of those counters are put on it",
                        Replaces::GainLife(_) => "life is gained",
                        _ => "happen",
                    };
                    format!("{what}, {} {noun} instead.", scaled(*c, "that many"))
                }
                ReplaceWith::AddTokens { tokens, n } => {
                    let n = n.map_or("that many".to_string(), num);
                    format!(
                        "{what}, those tokens plus {n} {} tokens are created instead.",
                        token_names(tokens)
                    )
                }
                ReplaceWith::ReplaceTokens(tokens) => format!(
                    "{what}, that many {} tokens are created instead.",
                    token_names(tokens)
                ),
                ReplaceWith::LinkedExile if matches!(replaces,Replaces::RememberedSpellToGraveyard) =>
                    "Exile that spell instead of putting it into a graveyard as it resolves.".into(),
                ReplaceWith::Exile | ReplaceWith::LinkedExile => format!("{what}, exile it instead."),
                ReplaceWith::ExileUntilEndStep { .. } if matches!(replaces,Replaces::RememberedSpellToGraveyard) =>
                    "Exile that card instead of putting it into your graveyard as it resolves. If you do, return it to your hand at the beginning of the next end step.".into(),
                ReplaceWith::ExileUntilEndStep { .. } => format!("{what}, exile it instead. Return it to the battlefield under its owner’s control at the beginning of the next end step."),
                ReplaceWith::ExileThenTrigger { trigger } => match def.granted.get(usize::from(*trigger)) {
                    Some(AbilityDef::Triggered { body:Body::Effect(mode),.. }) =>
                        format!("{what}, exile it instead. When you do, {}.",effect(mode,&mode.effect)),
                    _ => format!("{what}, exile it instead."),
                },
                ReplaceWith::ExileAndTakeExtraTurn => "If this permanent would be put into a graveyard from the battlefield, instead exile it and take an extra turn after this one.".into(),
                ReplaceWith::ExileAndCreateToken(token)=>format!("{what}, instead exile it and create {TOKEN}one|{token}{TOKEN}."),
                ReplaceWith::LinkedExileGainLife(n)=>format!("{what}, instead exile it and you gain {n} life."),
                ReplaceWith::ExileWithCounter(kind) => format!("{what}, instead exile it with a {} counter on it.", counter(*kind)),
                ReplaceWith::ShuffleIntoLibrary => {
                    format!("{what}, shuffle it into its owner's library instead.")
                }
                ReplaceWith::OptionalLibraryTop=>format!("{what}, you may discard it to the top of your library instead of to your graveyard."),
                ReplaceWith::RevealShuffleIntoLibrary => {
                    format!("{what}, reveal it and shuffle it into its owner's library instead.")
                }
                ReplaceWith::PreventWithFullParty => format!("{what}, prevent it if you have a full party."),
                ReplaceWith::Prevent | ReplaceWith::PreventAmount(_) | ReplaceWith::PreventThen { .. } => format!("{what}, prevent it."),
                ReplaceWith::DamageMill => format!("{what}, that player mills that many cards instead."),
                ReplaceWith::DamageCounters(k) => format!("{what}, put that many {} counters on it instead.",counter(*k)),
                ReplaceWith::Redirect(_) => format!("{what}, redirect that damage."),
                ReplaceWith::DamagePlus(crate::DamageBonus::Revolt(n)) => format!("{what}, add {n} to that damage if a permanent you controlled left the battlefield this turn."),
                ReplaceWith::DamagePlus(crate::DamageBonus::Power) => format!("{what}, add this permanent's power to that damage."),
                ReplaceWith::DamagePlus(crate::DamageBonus::Counters(k)) => format!("{what}, add the number of {} counters on this permanent to that damage.", counter(*k)),
                ReplaceWith::HealOtherDamage => format!("{what}, deal that damage and heal all other damage already marked on it."),
                ReplaceWith::RaiseDamageToPower => format!("{what}, raise that damage to this permanent's power."),
                ReplaceWith::EntersAsCreature(v) => format!(
                    "{what} enters as {} in addition to its other types.",
                    with_article(&format!("{}/{} {} creature",v.power,v.toughness,v.subtype.name()))),
                ReplaceWith::EntersWithPowerAndSubtype(subtype) => format!(
                    "{what} enters with a number of additional +1/+1 counters on it equal to this permanent's power and as {} in addition to its other types.",with_article(subtype)),
                ReplaceWith::Riot => "Riot".to_string(),
                ReplaceWith::Sunburst=>"Sunburst".to_string(),
                ReplaceWith::Compleated=>"Compleated (This permanent enters with two fewer loyalty counters for each Phyrexian mana symbol you paid life for.)".to_string(),
                ReplaceWith::EntersPrepared => format!("{what} enters prepared."),
                ReplaceWith::EntersEmblem { abilities } => format!("As this permanent enters, {}.",emblem_text(abilities,"you get")),
                ReplaceWith::NoteLife => "As this permanent enters, note your life total.".into(),
                ReplaceWith::StartDay => "If it's neither day nor night, it becomes day as this permanent enters.".into(),
                ReplaceWith::Daybound => "Daybound (This permanent enters transformed at night.)".to_string(),
                ReplaceWith::EntersUnderOpponent => format!("{what} enters under the control of an opponent of your choice."),
                ReplaceWith::EntersTapped => format!("{what} enters tapped."),
                ReplaceWith::EntersUntapped => format!("{what} enters untapped."),
                ReplaceWith::EntersTappedUnless(c) => {
                    // The land is not on the battlefield yet: "other lands" (CR 614.1d).
                    let c = condition(&counting_others(c));
                    format!(
                        "{what} enters tapped unless {}.",
                        c.strip_prefix("if ").unwrap_or(&c)
                    )
                }
                ReplaceWith::EntersTappedUnlessYou(act @ AsEnters::RevealOrControl(kind))=>format!(
                    "As {} enters, you may {}. It enters tapped unless you revealed {} card this way or you control {}.",
                    what.to_lowercase(),as_enters(act),with_article(kind.name()),with_article(kind.name())
                ),
                ReplaceWith::EntersTappedUnlessYou(act) => format!(
                    "As {} enters, you may {}. If you don't, it enters tapped.",
                    what.to_lowercase(),
                    as_enters(act)
                ),
                ReplaceWith::EntersOnlyIfYou(act) => format!(
                    "If {} would enter, {}{} instead. If you do, put it onto the \
                     battlefield. If you don't, put it into its owner's graveyard.",
                    what.to_lowercase(),
                    if matches!(act, AsEnters::SacrificeLands{..}) {""}else{"you may "},
                    as_enters(act)
                ),
                ReplaceWith::EntersByRemovingCounters {types, n} => format!(
                    "As {} enters, remove all counters from any number of {}. It enters with {} on it for each counter removed this way.",
                    what.to_lowercase(),types_plural(types,"and"),counters_phrase(&Amount::Fixed(*n),crate::CounterKind::PlusOne)),
                ReplaceWith::Devour {n, quality} => {
                    use crate::DevourQuality::*;
                    let (extra, kind) = match quality {
                        Creature => ("","creature"),
                        Artifact => (" artifact","artifact"),
                        Food => (" Food","Food"),
                        Land => (" land","land"),
                    };
                    let counters = counters_phrase(&Amount::Fixed(*n), crate::CounterKind::PlusOne);
                    format!("Devour{extra} {n} (As {} enters, you may sacrifice any number of {kind}s. It enters with {counters} on it for each {kind} sacrificed this way.)", what.to_lowercase())
                }
                ReplaceWith::ChooseLandThenPayLife(n) => format!(
                    "As {} enters, choose a basic land type. Then you may pay {n} life. If you don’t, it enters tapped.",
                    what.to_lowercase()
                ),
                ReplaceWith::ChooseTypeWithCounters { kind, count } => format!(
                    "As {} enters, choose a creature type. {what} enters with {} on it for each {}.",
                    what.to_lowercase(),
                    counters_phrase(&Amount::Fixed(1), *kind),
                    selector(count, false)
                ),
                ReplaceWith::ChooseCreatureType(list) => format!(
                     "As {} enters, choose {}.",
                     what.to_lowercase(),
                     join(list.iter().map(|t| t.name().to_string()).collect(),"or")
                ),
                ReplaceWith::Choose(c) => format!(
                    "As {} enters, choose {}.",
                    what.to_lowercase(),
                    choice_of(*c)
                ),
                ReplaceWith::EntersWithIf { kind, n, test } => {
                    let counters = match (n, replaces) {
                        (1, Replaces::OtherEnters(_)) => format!("an additional {} counter", counter(*kind)),
                        (n, Replaces::OtherEnters(_)) => format!("{} additional {} counters", num(*n), counter(*kind)),
                        _ => counters_phrase(&Amount::Fixed(*n), *kind),
                    };
                    let check = match test {
                        crate::EntryCondition::CastByYou => "if you cast it".into(),
                        crate::EntryCondition::CastFromYourHand => {
                            "if you cast it from your hand".into()
                        }
                        crate::EntryCondition::Check(c) => condition(c),
                        crate::EntryCondition::Escaped => "if it escaped".into(),
                        crate::EntryCondition::Impending => "if its impending cost was paid".into(),
                        crate::EntryCondition::Kicked(true) => "if it was kicked".into(),
                        crate::EntryCondition::Kicked(false) => "if it wasn't kicked".into(),
                    };
                    format!("{what} enters with {counters} on it {check}.")
                }
                ReplaceWith::ReadAhead => "Read ahead (Choose a starting chapter. This Saga enters with that many lore counters. Skipped chapters don't trigger this turn.)".into(),
                ReplaceWith::EntersWithCounters{..} if matches!(replaces,Replaces::RememberedEnters{per_command_cast:true}) => format!("{what} enters with an additional +1/+1 counter for each time it was cast from the command zone this game."),
                ReplaceWith::EntersWithCountersFromSpellValue { subtract } =>
                    format!("{what} enters with X additional +1/+1 counters on it, where X is its mana value minus {subtract}."),
                ReplaceWith::EntersWithCountersFromSource(kind)=>format!("{what} enters with an additional +1/+1 counter on it for each {} counter on this permanent.",counter(*kind)),
                ReplaceWith::EntersWithCountersForTypes(types) => format!("{what} enters with an additional +1/+1 counter on it for each {} you control.",join(types.iter().map(|t| t.name().to_string()).collect(),"and/or")),
                ReplaceWith::EntersWithCountersAndKeyword { n, keyword: kw } => {
                    let counters = match n {
                        1 => "an additional +1/+1 counter".to_string(),
                        n => format!("{} additional +1/+1 counters", num(*n)),
                    };
                    format!("{what} enters with {counters} on it and gains {} until your next turn.",lower_first(&keyword(*kw)))
                }
                ReplaceWith::MayEnterTappedForCounters{kind,n}=>format!(
                    "You may have {} enter tapped. If you do, you get {}.",
                    what.to_lowercase(),player_counters_phrase(&Amount::Fixed(*n),*kind)
                ),
                ReplaceWith::EntersTappedWithCounters{kind,n}=>format!("{what} enters tapped with {} on it.",counters_phrase(&Amount::Fixed(*n),*kind)),
                ReplaceWith::EntersWithCounters { kind, n } => {
                    // Another permanent's counters are put on it besides its own.
                    let extra = matches!(replaces, Replaces::OtherEnters(_) | Replaces::RememberedEnters{..});
                    let counters = match (n, extra) {
                        (1, true) => format!("an additional {} counter", counter(*kind)),
                        (n, true) => format!("{} additional {} counters", num(*n), counter(*kind)),
                        (n, false) => counters_phrase(&Amount::Fixed(*n), *kind),
                    };
                    format!("{what} enters with {counters} on it.")
                }
                ReplaceWith::ExchangeText => "As this creature enters, you may exchange its text box and another creature's.".into(),
                ReplaceWith::ExileTwoToCopy => format!(
                    "As {} enters, you may exile two creature cards from graveyards. If you do, it enters as a copy of one of those cards with a number of additional +1/+1 counters on it equal to the power of the other card.",
                    what.to_lowercase()
                ),
                ReplaceWith::EntersAsRememberedCopy => "Choose that permanent. The next time one or more creatures or planeswalkers enter, they enter as copies of the chosen creature.".into(),
                ReplaceWith::CopyUntilTurnedDown {except,..} => {
                    let when=if matches!(replaces,Replaces::ThisEnters) { "As this permanent enters" } else { what };
                    format!("{when}, you may have it become a copy of another creature until it is turned face down{}.",copy_except(except))
                }
                ReplaceWith::EntersAsCopyWithEmbalm {of} => format!(
                    "You may have {} enter as a copy of {} on the battlefield, except if it was embalmed, it has no mana cost, it's white, and it's a Zombie in addition to its other types.",
                    what.to_lowercase(), with_article(&selector(&Selector {other:false,..of.clone()},false))
                ),
                ReplaceWith::EntersAsCopy { of, except, tapped, counters, until_end_of_turn,graveyard,origin_trigger } => format!(
                    "You may have {} enter{} as a copy of {}{}{}.{}",
                    what.to_lowercase(),
                    if *tapped { " tapped" } else { "" },
                    match of.controller {
                        _ if *graveyard => format!("any {} in a graveyard",card_list(&[Selector{other:false,..of.clone()}],false)),
                        Who::Any if matches!(of.mana_value_at_most.as_deref(),Some(Amount::CastTotalManaSpent))
                            => format!("any {} on the battlefield{}",
                              selector(&Selector{other:false,mana_value_at_most:None,..of.clone()},false),mana_value(of)),
                        Who::Any => format!(
                            "any {} on the battlefield",
                            selector(
                                &Selector {
                                    other: false,
                                    ..of.clone()
                                },
                                false
                            )
                        ),
                        _ => with_article(&selector(
                            &Selector {
                                other: false,
                                ..of.clone()
                            },
                            false
                        )),
                    },
                    if *until_end_of_turn { " until end of turn" } else { "" },
                    copy_exceptions(except, counters.as_ref()),
                    if origin_trigger.is_some() && *graveyard {
                        " When you do, exile the copied card."
                    }else if origin_trigger.is_some(){
                        " When you do, tap the copied creature. It doesn't untap during its controller's untap step for as long as you control this permanent."
                    }else{""}
                ),
                ReplaceWith::EntersWithCountersByManaValue { kind, cmp, threshold, then, otherwise } => {
                    let extra = |n| if n == 1 {
                        format!("an additional {} counter", counter(*kind))
                    } else {
                        format!("{} additional {} counters", num(n), counter(*kind))
                    };
                    let test=match cmp {
                        Cmp::AtLeast => format!("{threshold} or greater"),
                        Cmp::AtMost => format!("{threshold} or less"),
                        Cmp::Exactly => threshold.to_string(),
                        Cmp::Not => format!("not {threshold}"),
                    };
                    format!("{what} enters with {} on it if its mana value is {test}. Otherwise, it enters with {} on it.", extra(*then), extra(*otherwise))
                }
                ReplaceWith::EntersWithSourceMana{kind,source} => format!(
                    "{what} enters with an additional {} counter on it for each mana from {} spent to cast it.",
                    counter(*kind),match source {
                        crate::PaidSource::Artifact => "an artifact source",
                        crate::PaidSource::Creature => "a creature source",
                        crate::PaidSource::Treasure => "a Treasure",
                    }
                ),
                ReplaceWith::MayAttachOnTurnUp => format!("{what}, you may attach it to a creature."),
                ReplaceWith::TurnUpCounters(n) => format!("{what}, put {} on it.",counters_phrase(n,CounterKind::PlusOne)),
                ReplaceWith::EntersWithReturnedManaValue=>format!("If {} was cast using web-slinging, it enters with a number of +1/+1 counters equal to the returned creature's mana value.",what.to_lowercase()),
                ReplaceWith::EntersWithDelvedSpells=>format!("{what} enters with a +1/+1 counter on it for each instant and sorcery card exiled with it."),
                ReplaceWith::EntersWithRolledCounters{kind,sides}=>format!("As {} enters, roll X d{sides}. It enters with a number of {} counters on it equal to the total of those results.",what.to_lowercase(),counter(*kind)),
                ReplaceWith::EntersWithCounted { kind, amount: a } => {
                    let extra = if matches!(replaces, Replaces::OtherEnters(_)) {
                        "additional "
                    } else {
                        ""
                    };
                    match a {
                        a if a.entry_x_multiplier().is_some() => format!(
                            "{what} enters with {} {extra}{} counters on it.",
                            amount(a), counter(*kind)
                        ),
                        Amount::SourcePower | Amount::SourceToughness => {
                            let stat=if matches!(a,Amount::SourcePower) {"power"} else {"toughness"};
                            format!("{what} enters with a number of additional {} counters on it equal to this permanent's {stat}.",counter(*kind))
                        }
                        a => format!(
                            "{what} enters with X {extra}{} counters on it, where X is {}.",
                            counter(*kind),
                            amount(a)
                        ),
                    }
                }
            }
        }
        AbilityDef::CantCopyThisSpell => "This spell can't be copied.".into(),
        AbilityDef::CantBeCountered { spells: None } => "This spell can't be countered.".into(),
        AbilityDef::CantBeCounteredAtX(n) => format!("If X is {n} or more, this spell can't be countered."),
        AbilityDef::CantPreventDamageAtX(n) => format!("If X is {n} or more, damage dealt by this spell can't be prevented."),
        AbilityDef::ManaTrigger {
            tapped,
            by,
            adds,
            to,
            monarch,
        } => {
            let what = match tapped {
                Affected::Qualified { .. } => return "[invalid qualified effect]".to_string(),
                Affected::This => "this permanent".to_string(),
                // (Made into what the Aura enchants below: "enchanted land / Forest".)
                Affected::Enchanted => "enchanted creature".to_string(),
                Affected::Pair => "both paired creatures".to_string(),
                Affected::Remembered => "that permanent".to_string(),
                Affected::All(s) | Affected::InZones { cards: s, .. } => {
                    with_article(&selector(s, false))
                }
            };
            let what = if matches!(adds, ManaExtra::SameTypeIfLinkedName) {
                format!("{what} with the same name as the exiled card")
            } else {
                what
            };
            // CR 106.12a: "that land" only where it is necessarily a land.
            let land = match tapped {
                Affected::All(s) => {
                    s.types == [CardType::Land]
                        || (s.types.is_empty()
                            && !s.subtypes.is_empty()
                            && s.subtypes.iter().all(|t| {
                                matches!(
                                    t.as_str(),
                                    "Plains" | "Island" | "Swamp" | "Mountain" | "Forest"
                                )
                            }))
                }
                _ => false,
            };
            let (when, whose) = match (by, to) {
                (Who::You, _) => (format!("Whenever you tap {what} for mana"), "you add"),
                // "Whenever a player taps a land for mana, that player adds …".
                (_, ManaTo::Activator) => (
                    format!("Whenever a player taps {what} for mana"),
                    "that player adds",
                ),
                _ => (
                    format!("Whenever {what} is tapped for mana"),
                    match to {
                        ManaTo::You => "you add",
                        ManaTo::TappedController => "its controller adds",
                        ManaTo::Activator => "that player adds",
                    },
                ),
            };
            let whose = match (by, to) {
                (Who::You, ManaTo::You | ManaTo::Activator) => "add",
                (Who::You, ManaTo::TappedController) => "its controller adds",
                _ => whose,
            };
            let when=match adds{
                ManaExtra::Matching(t)=>format!("{}{}",when.trim_end_matches("mana"),t.symbol()),
                ManaExtra::MatchingChosen=>format!("{when} of the chosen color"),
                _=>when
            };
            let mana = match adds {
                ManaExtra::Matching(t)=>t.symbol().to_string(),
                ManaExtra::MatchingChosen=>"one mana of that color".to_string(),
                ManaExtra::Types(v) => v.iter().map(|t| t.symbol()).collect::<String>(),
                ManaExtra::PerSubtype{mana,kind}=>format!("{} for each {} on the battlefield",mana.symbol(),kind.name()),
                ManaExtra::AnyColor | ManaExtra::Combination(1) => {
                    "one mana of any color".to_string()
                }
                ManaExtra::Combination(n) => {
                    format!("{} mana in any combination of colors", number_word(*n))
                }
                ManaExtra::Chosen => "one mana of the chosen color".to_string(),
                ManaExtra::SameTypeIfLinkedName => "one mana of any type that land produced".to_string(),
                ManaExtra::SameType if land => {
                    "one mana of any type that land produced".to_string()
                }
                ManaExtra::SameType => "one mana of any type that permanent produced".to_string(),
            };
            let extra = if matches!(adds, ManaExtra::SameType|ManaExtra::MatchingChosen|ManaExtra::SameTypeIfLinkedName) {
                ""
            } else {
                "an additional "
            };
            let condition =
                monarch.map_or_else(String::new, |w| format!(" while {}", monarch_clause(w)));
            format!("{when}{condition}, {whose} {extra}{mana}.")
        }
        AbilityDef::DrawDuringOpponentsDrawSteps=>"You draw a card during each opponent's draw step.".into(),
        AbilityDef::UntapOtherPlayer { what, only_if } => {
            use crate::UntapSubject::*;
            let objects = match what {
                This => "this permanent".to_string(),
                Matching(s) => format!("all {}", selector(s, true)),
                _ => return "[invalid untap subject]".to_string(),
            };
            let mut line = format!("Untap {objects} during each other player's untap step");
            if let Some(c) = only_if {
                line.push(' ');
                line.push_str(&condition(c));
            }
            sentence(line)
        }
        AbilityDef::DoesntUntap { what, only_if } => {
            use crate::UntapSubject::*;
            let mut line = match what {
                This => "This permanent doesn't untap during your untap step".to_string(),
                Enchanted { unless_monarch } => format!(
                    "Enchanted creature doesn't untap during its controller's untap step{}",
                    if *unless_monarch { " unless that player is the monarch" } else { "" },
                ),
                Equipped => "Equipped creature doesn't untap during its controller's untap step".to_string(),
                AttackedLastTurn(scope) => match scope {
                    crate::PriorAttacker::This => "This permanent doesn't untap during your untap step if it attacked during your last turn",
                    crate::PriorAttacker::Enchanted => "Enchanted creature doesn't untap during its controller's untap step if it attacked during its controller's last turn",
                    crate::PriorAttacker::Creature => "Creatures that attacked during their controllers' last turns don't untap during their controllers' untap steps",
                }.to_string(),
                Matching(s) => format!(
                    "{} don't untap during their controllers' untap steps",
                    capitalize(&selector(s, true)),
                ),
            };
            if let Some(c) = only_if {
                line.push(' ');
                if matches!(c.as_ref(),Condition::Compare{amount:Amount::EnduringStory,..}) {
                    line.push_str(&restriction_condition(c));
                } else {
                    line.push_str(&condition(c));
                }
            }
            sentence(line)
        }
        AbilityDef::AsTransformsChooseOpponent => format!("As this permanent transforms into {}, choose an opponent.",def.name),
        AbilityDef::AsTransformsEmblem{abilities}=>format!("As this permanent transforms into {}, {}.",def.name,emblem_text(abilities,"you get")),
        AbilityDef::KeepMarkedDamage { creatures } => {
            let what = match creatures {
                None => "this creature",
                Some(Who::You) => "creatures you control",
                Some(Who::Opponent) => "creatures your opponents control",
                Some(Who::Any) => "creatures",
            };
            format!("Damage isn't removed from {what} during cleanup steps.")
        }
        AbilityDef::CantPreventDamage(scope) => {
            use crate::Unpreventable;
            let damage = match scope {
                Unpreventable::All => "Damage",
                Unpreventable::Combat => "Combat damage",
                Unpreventable::YourCreaturesCombat => "Combat damage that would be dealt by creatures you control",
                Unpreventable::ByThis => "Damage that would be dealt by this permanent",
            };
            format!("{damage} can't be prevented.")
        }
        AbilityDef::CantEnterFrom{cards,libraries}=>{
            let which=match cards{
                crate::EntryBan::Creature=>"Creature",
                crate::EntryBan::Permanent=>"Permanent",
                crate::EntryBan::NonlandPermanent=>"Nonland permanent",
            };
            let extra=if *libraries {" and libraries"} else {""};
            format!("{which} cards in graveyards{extra} can't enter the battlefield.")
        }
        AbilityDef::CantRemoveStunCounters(who)=>{
            let scope=match who {
                Who::You => " you control",
                Who::Opponent => " your opponents control",
                Who::Any => "",
            };
            format!("Stun counters can't be removed from permanents{scope}.")
        }
        AbilityDef::CantPutCounters{on,kind}=>{
            let which=kind.map_or_else(String::new,|k|format!("{} ",counter(k)));
            match on{
                None=>format!("This permanent can't have {which}counters put on it."),
                Some(s) if s.controller==Who::Any=>format!("{} can't be put on {}.",upper_first(&format!("{which}counters")),selector(s,true)),
                Some(s)=>format!("{} can't have {which}counters put on them.",upper_first(&selector(s,true))),
            }
        }
        AbilityDef::DamageAsWither => "All damage is dealt as though its source had wither.".into(),
        AbilityDef::OpponentsCantCauseSacrifice => "Spells and abilities your opponents control can't cause you to sacrifice permanents.".into(),
        AbilityDef::CantMoveFromTrigger{on,exile}=>{
            let action = if *exile {"exile"} else {"sacrifice"};
            format!("Triggered abilities you control can't cause you to {action} {}.",selector(on,true))
        }
        AbilityDef::EquipMinimumPower(minimum) => format!("This Equipment can be attached only to a creature with power {minimum} or greater."),
        AbilityDef::CantSacrifice{equipped}=>if *equipped{"Equipped creature can't be sacrificed.".into()}else{"This permanent can't be sacrificed.".into()},
        AbilityDef::DoesntUntapDuringStep => "That permanent doesn't untap during its controller's untap step.".into(),
        AbilityDef::DoesntUntapAtTargetStep => "That permanent doesn't untap during the targeted player's next untap step.".into(),
        AbilityDef::DoesntUntapNext => {
            "That permanent doesn't untap during its controller's next untap step.".to_string()
        }
        AbilityDef::SkipNextUntapStep => "You skip your next untap step.".to_string(),
        AbilityDef::AllNonbasicLandTypes => "This land is every nonbasic land type.".into(),
        AbilityDef::CreatureOutsideBattlefield{subtype,power,toughness}=>format!(
            "As long as this card isn't on the battlefield, it's {} {} creature in addition to its other types.",
            with_article(&format!("{power}/{toughness}")),subtype.name()
        ),
        AbilityDef::AdditionalCreatureTypes(ts) => {
            let names = join(ts.iter().map(|t| t.name().to_string()).collect(), "and");
            format!("This creature is also {}.", with_article(&names))
        }
        AbilityDef::Exert { first_only, trigger } => {
            let mut line = if *first_only {
                "If this creature hasn't been exerted this turn, you may exert it as it attacks."
            } else {
                "You may exert this creature as it attacks."
            }.to_string();
            if let Some(linked @ AbilityDef::Triggered { when: Trigger::ExertedByThisCost, .. })
                = trigger.and_then(|i| def.granted.get(usize::from(i)))
            {
                line.push(' ');
                line.push_str(&ability(def, linked));
            }
            line.push_str(" (An exerted creature won't untap during your next untap step.)");
            line
        }
        AbilityDef::ManaLifeTax(n) => format!(
            "Mana abilities of this permanent cost an additional {n} life to activate."
        ),
        AbilityDef::TargetTax { targets, amount, activated } => {
            use crate::TaxTargets::*;
            let what = match targets {
                This => "this permanent".into(),
                Commanders => "one or more commanders you control".into(),
                Subtype(kind) => format!("{} you control", with_article(kind.name())),
                YouOrYourPermanents => "you or a permanent you control".into(),
                CreaturesOrPlaneswalkers => "a creature or planeswalker you control".into(),
            };
            if *activated {
                format!("Abilities your opponents activate that target {what} cost {{{amount}}} more to activate.")
            } else {
                format!("Spells your opponents cast that target {what} cost {{{amount}}} more to cast.")
            }
        }
        AbilityDef::TargetLife(n) => format!(
            "Spells your opponents cast that target this permanent cost an additional {n} life to cast."
        ),
        AbilityDef::CrewPower(value) => {
            let subject = if def.token { "This token" } else { "This creature" };
            match value {
                crate::CrewPower::CrewAndSaddleBonus(n) => format!("{subject} saddles Mounts and crews Vehicles as though its power were {n} greater."),
                crate::CrewPower::Bonus(n) => format!("{subject} crews Vehicles as though its power were {n} greater."),
                crate::CrewPower::CrewAndSaddleToughness => format!("{subject} saddles Mounts and crews Vehicles using its toughness."),
                crate::CrewPower::Toughness => format!("{subject} crews Vehicles using its toughness rather than its power."),
            }
        }
        AbilityDef::IgnoreLegendRule(s) => {
            if **s == Selector::default() {
                "The legend rule doesn't apply.".into()
            } else {
                format!("The legend rule doesn't apply to {}.", selector(s, true))
            }
        }
        AbilityDef::Commander(rule) => {
            use crate::CommanderRule::*;
            match rule {
                Partner => "Partner".into(),
                CharacterSelect => "Partner—Character select".into(),
                FatherAndSon => "Partner—Father & son".into(),
                FriendsForever => "Partner—Friends forever".into(),
                Survivors => "Partner—Survivors".into(),
                PartnerWith(name) => format!("Partner with {name}"),
                ChooseBackground => "Choose a Background".into(),
                DoctorsCompanion => "Doctor's companion".into(),
                CanBeCommander => "This card can be your commander.".into(),
                DeckLimit(n) => deck_limit_text(*n,&def.name),
                ExemptAllColors => "Being all colors doesn't affect this card's color identity.".into(),
                Companion(requirement) => format!("Companion—{} (You may reveal this card before the game. Once, as a sorcery, pay {{3}} to put your revealed companion into your hand.)",requirement.description()),
            }
        }
        AbilityDef::Suspend { n, mana, .. } => format!("Suspend {n}—{} (Pay this cost and exile this card from your hand with {n} time {} on it. At the beginning of your upkeep, remove a time counter. When the last is removed, you may cast it without paying its mana cost. A creature spell cast this way gains haste until you lose control of it.)", mana.to_text(), if *n == 1 {"counter"} else {"counters"}),
        AbilityDef::FlashWithSacrifice { .. } => "You may cast this spell as though it had flash. If you cast it any time a sorcery couldn't have been cast, the controller of the permanent it becomes sacrifices it at the beginning of the next cleanup step.".to_string(),
        AbilityDef::JumpStart => "Jump-start (You may cast this card from your graveyard by discarding a card in addition to its other costs. Then exile it.)".into(),
        AbilityDef::Aftermath if def.layout==crate::Layout::Split=>"The second half has aftermath.".to_string(),
        AbilityDef::LandManaBonus=>"Whenever a land's ability causes you to add one or more mana of the chosen color, add an additional one mana of that color.".into(),
        AbilityDef::SpliceArcane(cost)=>format!("Splice onto Arcane {}",cost.to_text()),
        AbilityDef::Aftermath => "Aftermath (Cast this half only from your graveyard. Then exile it.)".to_string(),
        AbilityDef::GraveyardWarp => "You may cast this card from your graveyard using its warp ability.".into(),
        AbilityDef::GraveyardLifeDiscard { life } => format!(
            "You may cast this card from your graveyard by paying {life} life and discarding a card in addition to its other costs."
        ),
        AbilityDef::GraveyardCounterCost(pay) => format!(
            "You may cast this card from your graveyard by removing {} in addition to paying its other costs.", counter_payment(pay)
        ),
        AbilityDef::MayhemPlay => "Mayhem (You may play this card from your graveyard if you discarded it this turn.)".to_string(),
        AbilityDef::Cipher{..}=>"Cipher (Then you may exile this spell card encoded on a creature you control. Whenever that creature deals combat damage to a player, its controller may cast a copy of the encoded card without paying its mana cost.)".into(),
        AbilityDef::Paradigm{..}=>"Paradigm (Exile this spell. After you first resolve a spell with this name, at the beginning of each of your precombat main phases, create a copy in exile. You may cast that copy without paying its mana cost.)".into(),
        AbilityDef::Rebound { .. } => "Rebound (If this spell was cast from your hand, exile it as it resolves. At the beginning of your next upkeep, you may cast that card from exile without paying its mana cost.)".to_string(),
        AbilityDef::CantBeRegenerated(affected) => {
            let subject = match affected {
                Affected::Qualified { .. } => return "[invalid qualified effect]".to_string(),
                Affected::This => "This permanent".to_string(),
                Affected::Pair => "Both paired creatures".to_string(),
                Affected::Remembered => "That permanent".to_string(),
                Affected::Enchanted => "Enchanted creature".to_string(),
                Affected::All(s) => sentence(selector(s, true))
                    .trim_end_matches('.')
                    .to_string(),
                Affected::InZones { cards, zones } => sentence(in_zones(cards, zones))
                    .trim_end_matches('.')
                    .to_string(),
            };
            format!("{subject} can't be regenerated.")
        }
        AbilityDef::CantTurnEnchantedFaceUp=>"As long as enchanted creature is face down, it can't be turned face up.".into(),
        AbilityDef::OpponentsCantTargetEnchanted=>"Enchanted creature can't be the target of spells or abilities your opponents control.".into(),
        AbilityDef::OpponentsCantTarget=>"That permanent can't be the target of spells or abilities your opponents control.".into(),
        AbilityDef::CantCounterOrTargetWithSpells(colors)=>{
            let names=join(colors.iter().map(|&c|color(c).into()).collect(),"or");
            format!("Spells you control can't be countered by {names} spells, and creatures you control can't be the targets of {names} spells.")
        }
        AbilityDef::SpellsAndAbilitiesCantBeCountered=>"Spells and abilities can't be countered.".into(),
        AbilityDef::CantBeCountered { spells: Some(s) } => {
            if s.cast.is_some() && s.types==[CardType::Creature] {
                return "Creature spells you cast can't be countered.".into();
            }
            if s.cast.is_some() {
                return if let Some(n)=s.mana_value_min {
                    format!("Spells you cast with mana value {n} or greater can't be countered.")
                }else{
                    "Spells with flash you cast can't be countered.".into()
                };
            }
            // "Creature spells you control can't be countered."
            let whose = match s.controller {
                Who::Any => "",
                Who::You => " you control",
                Who::Opponent => " your opponents control",
            };
            let text = selector(
                &Selector {
                    controller: Who::Any,
                    ..s.clone()
                },
                false,
            );
            let (kind, with) = match text.find(" with ") {
                Some(i) => (&text[..i], &text[i..]),
                None => (text.as_str(), ""),
            };
            let kind = kind.replace("permanent", "");
            let kind = kind.trim();
            let spells = if kind.is_empty() {
                "Spells".to_string()
            } else {
                format!("{} spells", capitalize(kind))
            };
            format!("{spells}{with}{whose} can't be countered.")
        }
        AbilityDef::SuppressCreatureDeathTriggers=>"Creatures dying don't cause abilities to trigger.".into(),
        AbilityDef::SuppressEntryTriggers(limit)=>match limit {
            crate::EntryTriggerLimit::Creatures=>"Creatures entering don't cause abilities to trigger.",
            crate::EntryTriggerLimit::ArtifactsOrCreatures=>"Artifacts and creatures entering don't cause abilities to trigger.",
            crate::EntryTriggerLimit::OpposingPermanents=>"Permanents entering don't cause abilities of permanents your opponents control to trigger.",
        }.into(),
        AbilityDef::CommanderLifeTax => "Rather than pay {2} for each previous time you've cast this spell from the command zone this game, pay 2 life that many times.".into(),
        AbilityDef::DrawBeforeConnive => "If a creature you control would connive, instead you draw a card, then that creature connives.".into(),
        AbilityDef::DoubleExplore => "If a creature you control would explore, it explores twice instead.".into(),
        AbilityDef::AdditionalSpellCopy => "If you would copy a spell one or more times, instead copy it that many times plus an additional time. You may choose new targets for the additional copy.".into(),
        AbilityDef::AdditionalTrigger { sources, cause:None, include_spells:false, include_emblems:false, requires_story:false }
            if *sources==ObjFilter::equipped_or_equipment()=>
            "As long as this permanent is equipped, if an ability of this permanent or an Equipment attached to it triggers, that ability triggers an additional time.".into(),
        AbilityDef::AdditionalTrigger { sources, cause, include_spells, include_emblems, requires_story } => {
            let sources = match sources {
                ObjFilter::This if *include_emblems => "this permanent or an emblem you own".into(),
                ObjFilter::Matching(s) if *include_spells => format!(
                    "{} or {}",
                    with_article(&spell_noun(s, false)),
                    with_article(&selector(s, false)),
                ),
                ObjFilter::Matching(s) => with_article(&selector(s, false)),
                f => obj_filter(f),
            };
            let cause = if let Some(c) = cause {
                let (s, verb) = match c {
                    crate::TriggerCause::WhileYouControl{what,at_least} => {
                        let mut noun=what.clone();
                        noun.controller=Who::Any;
                        return format!("If an ability of {sources} triggers while you control {} or more {}, that ability triggers an additional time.",num(*at_least),selector(&noun,true));
                    }
                    crate::TriggerCause::Enters(s) => (s, "entering"),
                    crate::TriggerCause::Dies(s) => (s, "dying"),
                    crate::TriggerCause::Leaves { what, also_enters } => (
                        what, if *also_enters { "entering or leaving the battlefield" } else { "leaving the battlefield" }
                    ),
                    crate::TriggerCause::Attacks(s) => (s, "attacking"),
                    crate::TriggerCause::CombatDamageToPlayer(s) => (s, "dealing combat damage to a player"),
                    crate::TriggerCause::Damaged(s) => (s, "being dealt damage"),
                    crate::TriggerCause::Draw => return format!("If a player drawing a card causes a triggered ability of {sources} to trigger, that ability triggers an additional time."),
                    crate::TriggerCause::CastOrCopy { by, types: ts } => {
                        let who = match by {
                            Who::You => "you",
                            Who::Opponent => "an opponent",
                            Who::Any => "a player",
                        };
                        return format!(
                            "If {who} casting or copying {} causes a triggered ability of {sources} to trigger, that ability triggers an additional time.",
                            with_article(&format!("{} spell", types(ts, "or"))),
                        );
                    }
                };
                Some(format!("{} {verb}", with_article(&selector(s, false))))
            } else {None};
            if *requires_story {
                return format!("As long as you have an enduring story, if an ability of {sources} triggers, that ability triggers an additional time.");
            }
            match cause {
                Some(c) => format!(
                    "If {c} causes a triggered ability of {sources} to trigger, that ability \
                     triggers an additional time."
                ),
                None => format!(
                    "If a triggered ability of {sources} triggers, that ability triggers an \
                     additional time."
                ),
            }
        }
        AbilityDef::ActivationReduction {group,amount,minimum_one}=>{
            use crate::{ActivationGroup as G,EquipGroup as E};
            let mut prefix="";
            let what=match group{
                G::Cycling=>"cycling abilities you activate".into(),
                G::Ninjutsu=>"ninjutsu abilities you activate".into(),
                G::FirstTargetingYourCreature=>"the first activated ability you activate during your turn that targets a creature you control".into(),
                G::FirstArtifact=>"the first activated ability of an artifact you activate each turn".into(),
                G::YourNonmana=>"nonmana abilities you activate".into(),
                G::Equip{which,your_turn}=>{
                    if *your_turn{prefix="during your turn, ";}
                    match which{
                        E::All=>"equip abilities you activate",
                        E::OtherEquipment=>"equip abilities you activate of other Equipment",
                        E::TargetingThis=>"equip abilities you activate that target this permanent",
                        E::TargetingEnchanted=>"equip abilities you activate that target enchanted creature",
                        E::ThisTargetingColorless=>"this permanent’s equip abilities that target a colorless creature",
                        E::ThisEquipment=>"this permanent’s equip abilities",
                    }.into()
                }
                G::Permanents(s)=>format!("activated abilities of {}",selector(s,true)),
                G::EnchantedArtifact=>"activated abilities of enchanted artifact".into(),
                G::YourGraveyard{creatures,with_commander}=>{
                    if *with_commander{prefix="as long as you control a commander you own, ";}
                    let kind=if *creatures{"creature "}else{""};
                    format!("activated abilities of {kind}cards in your graveyard")
                }
            };
            let by=amount.map_or_else(||"X".into(),|n|n.to_string());
            let power=if amount.is_none(){", where X is this permanent’s power"}else{""};
            let limit=if *minimum_one{" This effect can’t reduce the mana in that cost to less than one mana."}else{""};
            let verb=if matches!(group,G::FirstArtifact | G::FirstTargetingYourCreature){"costs"}else{"cost"};
            upper_first(&format!("{prefix}{what} {verb} {{{by}}} less to activate{power}.{limit}"))
        }
        AbilityDef::FlashTargetingControlledPermanent => "You may cast this spell as though it had flash if it targets a permanent you control.".to_string(),
        AbilityDef::FlashTargetingCommander => "You may cast this spell as though it had flash if it targets a commander.".to_string(),
        AbilityDef::Offering(kind) => {
            let name = match kind {
                crate::Offering::Artifact => "artifact",
                crate::Offering::CreatureType(t) => t.name(),
            };
            format!("{} offering (You may sacrifice {} as an additional cost to cast this spell. If you do, you may cast it as though it had flash and its total cost is reduced by that permanent's mana cost.)", capitalize(name), with_article(name))
        }
        AbilityDef::SacrificeNonlandDiscount => "As an additional cost to cast this spell, you may sacrifice any number of nonland permanents. This spell costs {1} less to cast for each permanent sacrificed this way.".into(),
        AbilityDef::ExileDiscount { color: c, each } => format!(
            "As an additional cost to cast this spell, you may exile any number of {} cards from your hand. This spell costs {{{each}}} less to cast for each card exiled this way.", color(*c)
        ),
        AbilityDef::LifeForColor(c)=>{
            let name=color(*c);
            let symbol=crate::ManaType::from_color(*c).symbol();
            format!("As an additional cost to cast {name} permanent spells, you may pay 2 life. A spell costs {symbol} less to cast if you paid life this way. This reduces only the amount of {name} mana you pay.")
        }
        AbilityDef::FirstInstantSorceryReduction{color,for_each}=>{
            let symbol=crate::ManaType::from_color(*color).symbol();
            format!("The first instant or sorcery spell you cast each turn costs {symbol} (or {{1}}) less to cast for each {}.",selector(for_each,false))
        }
        AbilityDef::FlexibleSpellReduction(colors)=>{
            let symbols:String=colors.iter().map(|&c|crate::ManaType::from_color(c).symbol()).collect();
            format!("Spells you cast cost {symbols} less to cast. (This can reduce generic costs.)")
        }
        AbilityDef::ColoredReduction{spells,colors}=>{
            let symbols:String=colors.iter().map(|&c|crate::ManaType::from_color(c).symbol()).collect();
            format!("{}. This effect reduces only the amount of colored mana you pay.",reduction_symbols(spells,&symbols,false))
        }
        AbilityDef::UntappedSpellMinimum(n) => format!(
            "As long as this permanent is untapped, each spell that would cost less than {0} mana to cast costs {0} mana to cast.",num(*n)
        ),
        AbilityDef::PriorSpellTax => "Each spell a player casts costs {1} more to cast for each other spell that player has cast this turn.".into(),
        AbilityDef::SpellTax{caster,spells,amount}=>{
            use crate::{TaxCaster as C,TaxSpells as S};
            let kind=match spells{
                S::Any=>"Spells".into(),
                S::Noncreature|S::NoncreatureAtLeast(_)=>"Noncreature spells".into(),
                S::GraveyardOrExile=>"Spells".into(),
                S::ChosenName=>"Spells with the chosen name".into(),
                S::WithoutType(kind)=>format!("Non{} spells",card_type(*kind)),
                S::Types(ts)=>format!("{} spells",capitalize(&types(ts,"and"))),
            };
            let (cast,when)=match caster{
                C::Anyone=>("",""),
                C::You=>(" you cast",""),
                C::Opponent=>(" your opponents cast",""),
                C::OutsideOwnTurn=>(""," except during their controller's turn"),
                C::OpponentOnYourTurn=>(" your opponents cast during your turn",""),
            };
            let origin=if matches!(spells,S::GraveyardOrExile) {" from graveyards or from exile"}else{""};
            let minimum=match spells { S::NoncreatureAtLeast(n)=>format!(" with mana value {n} or greater"),_=>String::new() };
            format!("{kind}{cast}{origin}{minimum} cost {{{amount}}} more to cast{when}.")
        }
        AbilityDef::EnchantedAuraDiscount(amount) => format!("Aura spells you cast that target enchanted creature cost {{{amount}}} less to cast."),
        AbilityDef::UnlockReduction(amount) => format!("Unlock costs you pay cost {{{amount}}} less."),
        AbilityDef::PlotReduction(amount) => format!("Plotting cards from your hand costs {{{amount}}} less."),
        AbilityDef::OriginReductionX(origin) => format!("Spells you cast from {} cost {{X}} less to cast.", origin_words(*origin)),
        AbilityDef::OriginReduction { origin, amount } => {
            let from = origin_words(*origin);
            format!("Spells you cast from {from} cost {{{amount}}} less to cast.")
        }
        AbilityDef::FirstSpellCounterReduction{spells,kind}=>{
            let spell=spell_kinds(core::slice::from_ref(spells),false);
            format!("The first {spell} you cast each turn costs {{1}} less to cast for each {} counter on this permanent.",counter(*kind))
        }
        AbilityDef::CountedReduction{spells,count,your_turn:false}
            if matches!(**count,Amount::LifeThisTurn{players:Who::You,gained:true})=>{
            let colors=join(spells.colors.iter().map(|&c|color(c).to_string()).collect(),"or");
            format!("Let X be the amount of life you gained this turn as this ability resolves. Spells you cast that are {colors} cost {{X}} less to cast.")
        }
        AbilityDef::CountedReduction{spells,count,your_turn}
            if matches!(**count,Amount::SourcePower) || **count == Amount::equipped_power() => {
            let mut text=reduction_symbols(spells,"{X}",false);
            if *your_turn{text=format!("During your turn, {}",lower_first(&text));}
            let source = if matches!(**count, Amount::SourcePower) { "this permanent" } else { "equipped creature" };
            format!("{text}, where X is {source}'s power.")
        }
        AbilityDef::CountedReduction{spells,count,your_turn}=>{
            let mut text=reduction_text(spells,1,false);
            if *your_turn{text=format!("During your turn, {}",lower_first(&text));}
            let unit=match &**count{
                Amount::CountersOnThis(kind)=>format!("{} counter on this permanent",counter(*kind)),
                Amount::PlayerCounters{players:Who::You,kind,highest:false}=>format!("{} counter you have",counter(*kind)),
                Amount::OpponentDrawsThisTurn => "card your opponents have drawn this turn".into(),
                Amount::LifeThisTurn { players: Who::Opponent, gained: false } => "1 life your opponents have lost this turn".into(),
                Amount::Count(s)=>selector(s,false),
                _=>unreachable!("counted spell reduction"),
            };
            format!("{text} for each {unit}.")
        }
        AbilityDef::CommandReduction{spells,amount}=>{
            let mut scope=spells.clone();
            scope.other=false;
            format!("As long as this card is in the command zone or on the battlefield, other {}.",reduction_text(&scope,*amount,false))
        }
        AbilityDef::SharedExiledTypeReduction => "Spells you cast cost {1} less to cast for each card type they share with cards exiled with this permanent.".into(),
        AbilityDef::ImprintReduction(amount)=>format!("Spells you cast cost {{{amount}}} less to cast if they share a card type with the exiled card."),
        AbilityDef::CostReduction {
            spells,
            amount,
            anyone,
        } => format!("{}.", reduction_text(spells, *amount, *anyone)),
        AbilityDef::ReduceByCommanderCasts(kind)=>{
            let price=match kind{
                crate::AltKindName::Blitz=>"Blitz",
                crate::AltKindName::Dash=>"Dash",
                _=>"[invalid alternative]",
            };
            format!("{price} costs you pay are reduced by {{1}} for each time you've cast your commander from the command zone this game.")
        }
        AbilityDef::ConditionalReduction { spells: Some(_), amount, only_if }
            if **only_if == Condition::CastFor(crate::AltKindName::Dash) =>
        {
            format!("Dash costs you pay cost {{{amount}}} less.")
        }
        AbilityDef::ConditionalReduction {
            spells,
            amount,
            only_if,
        } => {
            if let Some(filter) = spells
                && let Condition::DuringTurn{yours,other}=only_if.as_ref()
                && let Condition::Compare {
                    amount:Amount::CastThisTurn {by:Who::You,spells:prior,from_your_hand:false,card_types:false},
                    cmp:Cmp::Exactly,n:0
                }=other.as_ref()
                && prior.as_slice()==core::slice::from_ref(filter)
                && filter.keywords==[Keyword::Flying]
            {
                let turn=if *yours{"each of your turns"}else{"each other player's turn"};
                return format!("The first {} spell with flying you cast during {turn} costs {{{amount}}} less to cast.",spell_kind(filter));
            }
            if let Some(filter) = spells && let Condition::Compare {
                amount: Amount::CastThisTurn { by: Who::You, spells: prior, from_your_hand: false, card_types: false },
                cmp: Cmp::Exactly,
                n: 0,
            } = only_if.as_ref()
                && prior.as_slice() == core::slice::from_ref(filter)
            {
                let kind = spell_kind(filter);
                let kind = if kind.is_empty() { kind } else { format!("{kind} ") };
                return format!("The first {kind}spell you cast each turn costs {{{amount}}} less to cast.");
            }
            let base = match spells {
                Some(s) => reduction_text(s, *amount, false),
                None => format!("This spell costs {{{amount}}} less to cast"),
            };
            format!("{base} {}.", condition(only_if))
        }
        AbilityDef::CombatRule { affected, rule } => {
            if let Affected::All(s)=affected
                && let Some(max)=s.power_max
                && *s==(Selector {types:alloc::vec![CardType::Creature],attachment:Some(crate::AttachmentFilter::Host),
                    power_max:Some(max),..Selector::default()})
                && def.creature_types.iter().any(|t| t=="Equipment")
                && let CombatRule::CantBeBlocked {by}=rule
            {
                let blockers=by.as_ref().map(|s|format!(" by {}",selector(s,true))).unwrap_or_default();
                return format!("Equipped creature can't be blocked{blockers} as long as its power is {max} or less.");
            }
            let (subject, plural) = match affected {
                Affected::All(s) if matches!(rule, CombatRule::CantAttack | CombatRule::CantBlock)
                    && def.creature_types.iter().any(|t| t=="Aura")
                    && *s == (Selector {
                        types: alloc::vec![CardType::Creature],
                        controller: crate::Who::Opponent,
                        attachment: Some(crate::AttachmentFilter::Host),
                        ..Selector::default()
                    }) => ("As long as an opponent controls enchanted creature, it".to_string(), false),
                Affected::All(s) if matches!(rule, CombatRule::AttackCounterTax{..}) =>
                    (format!("Each {}", selector(s, false)),false),
                Affected::Qualified { .. } => return "[invalid qualified effect]".to_string(),
                Affected::This if matches!(rule,CombatRule::CantBeBlocked{..})
                    && def.has_type(CardType::Land)=>("This permanent".to_string(), false),
                Affected::This => ("This creature".to_string(), false),
                Affected::Pair => ("As long as this creature is paired with another creature, both creatures".to_string(), true),
                Affected::Remembered => ("That permanent".to_string(), false),
                Affected::Enchanted => (format!("Enchanted {}",enchanted_host(def)), false),
                Affected::All(s) => (
                    sentence(selector(s, true))
                        .trim_end_matches('.')
                        .to_string(),
                    true,
                ),
                Affected::InZones { cards, zones } => (
                    sentence(in_zones(cards, zones))
                        .trim_end_matches('.')
                        .to_string(),
                    true,
                ),
            };
            let s = |one: &str, many: &str| {
                if plural {
                    many.to_string()
                } else {
                    one.to_string()
                }
            };
            let object = subject
                .chars()
                .next()
                .map(|c| c.to_lowercase().collect::<String>() + &subject[c.len_utf8()..])
                .unwrap_or_default();
            match rule {
                CombatRule::Goad => format!("{subject} {} goaded.", s("is", "are")),
                CombatRule::GoadSameName => format!("{subject} with the same name as this permanent {} goaded.",s("is","are")),
                CombatRule::GoadLowerPower => format!("{subject} with power less than this permanent's power {} goaded.", s("is", "are")),
                CombatRule::AsUnblocked { while_attacking } => {
                    if matches!(affected,Affected::Enchanted) {
                        "Enchanted creature's controller may have it assign its combat damage as though it weren't blocked.".to_string()
                    } else if plural {
                        let prefix=if *while_attacking {"As long as this creature is attacking, you"} else {"You"};
                        format!("{prefix} may have any of the {object} assign their combat damage as though they weren't blocked.")
                    } else {
                        format!("You may have {object} assign its combat damage as though it weren't blocked.")
                    }
                }
                CombatRule::AdditionalBlocks(n) => {
                    let how=match n {
                       None=>"any number of creatures".to_string(),
                       Some(1)=>"an additional creature".to_string(),
                       Some(n)=>format!("an additional {} creatures",num(*n)),
                    };
                    format!("{subject} can {}block {how} each combat.", if plural {"each "} else {""})
                }
                CombatRule::MaxAttackingSource(max)=>format!("No more than {} {} can attack this planeswalker each combat.",num(*max), if *max==1 {"creature"}else{"creatures"}),
                CombatRule::MaxAttackers{max,you} => format!("No more than {} {} can attack{} each combat.",num(*max),if *max==1 {"creature"}else{"creatures"},if *you{" you"}else{""}),
                CombatRule::MaxBlockers(max) => format!("No more than {} {} can block each combat.",num(*max),if *max==1 {"creature"}else{"creatures"}),
                CombatRule::MaxOpponentBlockers(max) => format!("Each opponent can block with no more than {} {}.",num(*max),if *max==1 {"creature"}else{"creatures"}),
                CombatRule::MustJoinAttack => "If a creature an opponent controls attacks, all creatures that opponent controls attack if able.".into(),
                CombatRule::MustAttackYou => format!("{subject} {} you if able.", s("attacks", "attack")),
                CombatRule::MustAttackHighestLifeOpponent => format!("{subject} {} an opponent with the most life among your opponents each combat if able.", s("attacks", "attack")),
                CombatRule::MustAttackOtherPlayer => format!("{subject} {} a player other than you if able.", s("attacks", "attack")),
                CombatRule::MustAttack => {
                    format!("{subject} {} each combat if able.", s("attacks", "attack"))
                }
                CombatRule::MustBlock => {
                    format!("{subject} {} each combat if able.", s("blocks", "block"))
                }
                CombatRule::MustBlockSource => {
                    format!("{subject} {} this creature if able.", s("blocks", "block"))
                }
                CombatRule::MustBeBlocked => format!("{subject} must be blocked if able."),
                CombatRule::MustBeBlockedByAll => {
                    format!("All creatures able to block {object} do so.")
                }
                CombatRule::CantAttackAlone => format!("{subject} can't attack alone."),
                CombatRule::CantBlockAlone => format!("{subject} can't block alone."),
                CombatRule::ChosenAttackDirection => "Each player may attack only the nearest opponent in the chosen direction and planeswalkers controlled by that opponent.".into(),
                CombatRule::NearestDefender{right}=>format!(
                    "Each player may attack only the nearest opponent to their {} and planeswalkers controlled by that opponent.",
                    if *right{"right"}else{"left"}
                ),
                CombatRule::CanOnlyAttackAlone => format!("{subject} can only attack alone."),
                CombatRule::BlockTax(n) => format!("{subject} can't block unless their controller pays {{{n}}} for each creature they control that's blocking."),
                CombatRule::AttackTax { on, .. } | CombatRule::AttackCounterTax{on} | CombatRule::AttackPhyrexian { on, .. } => {
                    let (sym, tail) = match rule {
                        CombatRule::AttackCounterTax {..} => ("{X}".to_string(), ", where X is the number of counters on that creature".to_string()),
                        CombatRule::AttackPhyrexian { color, .. } => (
                            crate::ManaCost { symbols: alloc::vec![crate::ManaSymbol::Phyrexian(*color)] }.to_text(),
                            String::new(),
                        ),
                        CombatRule::AttackTax { amount: Amount::Fixed(n), .. } => (format!("{{{n}}}"), String::new()),
                        CombatRule::AttackTax { amount: other, .. } => ("{X}".to_string(), format!(", where X is {}", amount(other))),
                        _ => unreachable!(),
                    };
                    let whose = if plural { "their" } else { "its" };
                    let each = if plural {
                        match on {
                            crate::Taxed::You => {
                                " for each creature they control that's attacking you"
                            }
                            crate::Taxed::Anyone => " for each of them",
                            _ => " for each of those creatures",
                        }
                    } else {
                        ""
                    };
                    let target = attack_destination(*on);
                    format!(
                        "{subject} can't attack{target} unless {whose} controller pays {sym}{each}{tail}."
                    )
                }
                CombatRule::CantAttackPlaneswalkersOfType(kind)=>format!("Creatures that player controls can't attack {kind} planeswalkers you control."),
                CombatRule::CantAttackPlayer => format!("{subject} can't attack the specified player this turn."),
                CombatRule::CantAttackPlayerOrWalkers => format!("{subject} can't attack the specified player or planeswalkers they control this combat."),
                CombatRule::CantAttackYouOrYourPermanents => format!("{subject} can't attack you or a permanent you control."),
                CombatRule::CantAttackPlayerOrPermanents => format!("{subject} can't attack the specified player or permanents they control during your next turn."),
                CombatRule::CantAttackAt { on, unless } => {
                    use crate::DefenderTest;
                    let destination = attack_destination(*on);
                    let restriction = match unless {
                        None => String::new(),
                        Some(DefenderTest::Controls { what, present }) => {
                            let test = if *present { "unless" } else { "if" };
                            let item = with_article(&selector(what, false));
                            format!(" {test} defending player controls {item}")
                        }
                        Some(DefenderTest::Poisoned) => " unless defending player is poisoned".to_string(),
                        Some(DefenderTest::Monarch) => " unless defending player is the monarch".to_string(),
                        Some(DefenderTest::GraveyardAtLeast(n)) => {
                            format!(" unless defending player has {n} or more cards in their graveyard")
                        }
                        Some(DefenderTest::FewerThanYou(kind)) => {
                            format!(" unless you control more {}s than defending player", card_type(*kind))
                        }
                    };
                    format!("{subject} can't attack{destination}{restriction}.")
                }
                CombatRule::Assignment(how) => {
                    use crate::CombatAssignment;
                    let verb = s("assigns", "assign");
                    let whose = s("its", "their");
                    let condition = match how {
                        CombatAssignment::NoDamage => return format!("{subject} {verb} no combat damage."),
                        CombatAssignment::Toughness => String::new(),
                        CombatAssignment::ToughnessIfGreater => format!(" if {whose} toughness is greater than {whose} power"),
                        CombatAssignment::ToughnessIfVigilant => format!(" if {} vigilance", s("it has", "they have")),
                    };
                    format!("{subject} {verb} combat damage equal to {whose} toughness rather than {whose} power{condition}.")
                }
                CombatRule::AttackAsThoughHaste { opponents_only } => {
                    let against = if *opponents_only { " your opponents and planeswalkers your opponents control" } else { "" };
                    let pronoun = if plural { "they" } else { "it" };
                    format!("{subject} can attack{against} as though {pronoun} had haste.")
                }
                CombatRule::CanAttackLastAttackersWithDefender => {
                    let pronoun = if plural { "they" } else { "it" };
                    format!("{subject} can attack players who attacked you during their last turn as though {pronoun} didn't have defender.")
                }
                CombatRule::CanAttackWithDefender => {
                    let pronoun = if plural { "they" } else { "it" };
                    format!("{subject} can attack as though {pronoun} didn't have defender.")
                }
                CombatRule::BlockerLimit(limit) => match limit {
                    crate::BlockerLimit::AtLeast(n) => format!("{subject} can't be blocked except by {} or more creatures.",num(*n)),
                    crate::BlockerLimit::AtMost(1) => format!("{subject} can't be blocked by more than one creature."),
                    crate::BlockerLimit::AtMost(n) => format!("{subject} can't be blocked by more than {} creatures.",num(*n)),
                    crate::BlockerLimit::All => format!("{subject} can't be blocked unless all creatures defending player controls block it."),
                },
                CombatRule::CantAttackSource=>"This permanent can't be attacked.".to_string(),
                CombatRule::CantAttackOwnerOrWalkers=>format!("{subject} can't attack its owner or planeswalkers its owner controls."),
                CombatRule::CantAttackOwner=>format!("{subject} can't attack its owner."),
                CombatRule::CantRepeatPlayer => format!("{subject} can't attack a player it has already attacked this turn."),
                CombatRule::CantAttackAfterCasting =>
                    format!("{subject} can't attack if their controller has cast a spell this turn."),
                CombatRule::CantAttackAfterAttackingLastTurn => {
                    if plural {
                        "Creatures that attacked during their controller's last turn can't attack.".to_string()
                    } else {
                        format!("{subject} can't attack if it attacked during your last turn.")
                    }
                }
                CombatRule::CantAttackAboveHandSize => format!("{subject} with power greater than the number of cards in your hand can't attack."),
                CombatRule::CantBeBlockedByPower { greater } => {
                    let relation = if *greater { "greater" } else { "less" };
                    format!("{subject} can't be blocked by creatures with power {relation} than this creature's power.")
                }
                CombatRule::CantBlockStronger => format!("{subject} can't block creatures with power greater than its power."),
                CombatRule::CantAttack => format!("{subject} can't attack."),
                CombatRule::CantBlockIfGoaded => format!("Goaded {} can't block.",lower_first(&subject)),
                CombatRule::CantBlock => format!("{subject} can't block."),
                CombatRule::Conditional { test, rule } => {
                    let nested = AbilityDef::CombatRule {
                        affected: affected.clone(),
                        rule: (**rule).clone(),
                    };
                    let text = ability(def, &nested);
                    let when = restriction_condition(test);
                    if matches!(**rule, CombatRule::Assignment(_) | CombatRule::CantAttackSource | CombatRule::MustAttack | CombatRule::MustAttackYou | CombatRule::MustAttackOtherPlayer | CombatRule::MustAttackHighestLifeOpponent | CombatRule::MustBlock | CombatRule::MaxAttackers { .. } | CombatRule::MaxBlockers(_) | CombatRule::AttackTax { .. } | CombatRule::AttackCounterTax{..} | CombatRule::AttackPhyrexian { .. } | CombatRule::BlockTax(_))
                        && let Some(test) = when.strip_prefix("if ")
                    {
                        format!("As long as {test}, {}", lower_first(&text))
                    } else {
                        format!("{} {when}.", text.trim_end_matches('.'))
                    }
                }
                CombatRule::CantBlockUnlessYouControlMore(kind) => {
                    format!("{subject} can't block unless you control more {}s than attacking player.", card_type(*kind))
                }
                CombatRule::CantBeBlockedIfDefenderHasCounter(kind) => format!(
                    "{subject} can't be blocked as long as defending player has {}.",
                    counters_phrase(&Amount::Fixed(1),*kind)
                ),
                CombatRule::CantBeBlockedIfDefenderControls { by, what, at_least } => {
                    let who = by.as_ref().map(|s| format!(" by {}", selector(s, true))).unwrap_or_default();
                    let things = if *at_least == 1 {
                        with_article(&selector(what, false))
                    } else {
                        format!("{} or more {}", num(*at_least), selector(what, true))
                    };
                    format!("{subject} can't be blocked{who} if defending player controls {things}.")
                }
                CombatRule::CantBeBlockedIf { by, test } => {
                    let who = by.as_ref().map(|s| format!(" by {}", selector(s, true))).unwrap_or_default();
                    if **test==Condition::one_attacking_creature(){
                        return format!("{subject} can't be blocked{who} while it's attacking alone.");
                    }
                    format!("{subject} can't be blocked{who} {}.", condition(test))
                }
                CombatRule::CantBeBlocked { by: None } => format!("{subject} can't be blocked."),
                CombatRule::CantBeBlocked { by: Some(s) } => {
                    format!("{subject} can't be blocked by {}.", selector(s, true))
                }
                CombatRule::CantBlockAttackers(s) => {
                    format!("{subject} can't block {}.", selector(s, true))
                }
                CombatRule::CantBlockSource => format!("{subject} can't block this creature."),
            }
        }
        AbilityDef::SacrificeHalfOnCast(kind) => format!(
            "As an additional cost to cast this spell, sacrifice half the {}s you control, rounded up.",
            card_type(*kind)
        ),
        AbilityDef::AdditionalCost(c) => {
            if c.choice_x.is_some() && def.abilities.iter().any(|a|matches!(a,AbilityDef::Triggered{when: Trigger::CastThisSacrificed,..})){
                return "As an additional cost to cast this spell, you may sacrifice one or more creatures.".into();
            }
            let text = lower_first(&cost(c));
            format!("As an additional cost to cast this spell, {text}.")
        }
        AbilityDef::KickerPair([a,b]) => format!("Kicker {} and/or {}", a.to_text(), b.to_text()),
        AbilityDef::OptionalCost { kind, cost: c } => {
            let name = match kind {
                crate::OptionalCostKind::RevealOrChoose => {
                    let kind = c.choose_permanent.expect("permanent type").name();
                    let one=with_article(kind);
                    return format!("As an additional cost to cast this spell, you may reveal {one} card from your hand or choose {one} you control.");
                }
                crate::OptionalCostKind::Buyback => "Buyback",
                crate::OptionalCostKind::PayForFlash => return format!("You may cast this spell as though it had flash if you {} as an additional cost to cast it.", cost_words(c)),
                crate::OptionalCostKind::BlightAllModes => return format!("As an additional cost to cast this spell, you may blight {}. If you do, choose all modes instead.", c.blight.expect("blight price")),
                crate::OptionalCostKind::Blight => return format!("As an additional cost to cast this spell, you may blight {}.", c.blight.expect("blight price")),
                crate::OptionalCostKind::Waterbend => return format!("As an additional cost to cast this spell, you may waterbend {}.", c.mana.as_ref().expect("waterbend price").to_text()),
                crate::OptionalCostKind::Gift(_) => "Gift",
                crate::OptionalCostKind::Casualty(n)=>return format!("Casualty {n} (You may sacrifice a creature with power {n} or greater as an additional cost to cast this spell.)"),
                crate::OptionalCostKind::CollectEvidence=>return format!("As an additional cost to cast this spell, you may {}.", lower_first(&cost(c))),
                crate::OptionalCostKind::Bargain=>return "Bargain".into(),
                crate::OptionalCostKind::Entwine => "Entwine",
                crate::OptionalCostKind::Kicker | crate::OptionalCostKind::KickerPair(_) => "Kicker",
                crate::OptionalCostKind::Multikicker(_)=>"Multikicker",
                crate::OptionalCostKind::Squad(_)=>"Squad",
                crate::OptionalCostKind::Replicate(_)=>"Replicate",
                crate::OptionalCostKind::Offspring => "Offspring",
            };
            let parts = cost_parts(c);
            if c.mana.is_some() && parts.len() == 1 {
                let suffix=if c.positive_x { ". X can't be 0." } else { "" };
                format!("{name} {}{suffix}", parts[0])
            } else {
                format!("{name}—{}.", parts.join(", "))
            }
        }
        AbilityDef::AdditionalCostChoice(options) => {
            let text = join(
                options
                    .iter()
                    .map(|c| lower_first(&payment_text(c)))
                    .collect(),
                "or",
            );
            format!("As an additional cost to cast this spell, {text}.")
        }
        AbilityDef::XMaxPlayers => "X can't be greater than the number of players in the game.".into(),
        AbilityDef::XMinimumOne => "X can't be 0.".into(),
        AbilityDef::ExtraTargetCost(cost)=>format!("This spell costs {} more to cast for each target beyond the first.",cost.to_text()),
        AbilityDef::Strive(cost)=>format!("Strive — This spell costs {} more to cast for each target beyond the first.",cost.to_text()),
        AbilityDef::AlternativeCost(a) => alt_cost(a, def),
        AbilityDef::TargetReduction{valid,amount}=>{
            let text=target_filter(valid);
            let object=with_article(text.trim_start_matches("target "));
            format!("This spell costs {{{amount}}} less to cast if it targets {object}.")
        }
        AbilityDef::OpposingLandReduction(kind) => format!("This spell costs {{1}} less to cast for each land your opponents control that could produce {}.",kind.symbol()),
        AbilityDef::SelfCostReduction(a) => match a {
            Amount::Players(Who::Opponent) => "This spell costs {1} less to cast for each opponent you have.".into(),
            Amount::Fixed(n) => format!("This spell costs {{{n}}} less to cast."),
            other => format!(
                "This spell costs {{X}} less to cast, where X is {}.",
                amount(other)
            ),
        },
        AbilityDef::Enchant(f) if *f == TargetFilter::graveyard_creature() => {
            "Enchant creature card in a graveyard".into()
        }
        AbilityDef::Enchant(f) => {
            format!("Enchant {}", target_filter(f).trim_start_matches("target "))
        }
        AbilityDef::FromZone { zone, ability: a } => {
            let place = match zone {
                ActivationZone::Graveyard => "in your graveyard",
                ActivationZone::Hand => "in your hand",
                ActivationZone::Command => "in the command zone",
                ActivationZone::HandOrCommand => "in your hand or the command zone",
                ActivationZone::Battlefield => "on the battlefield",
            };
            let text = ability(def, a);
            let mut chars = text.chars();
            let rest: String = match chars.next() {
                Some(first) => first.to_lowercase().chain(chars).collect(),
                None => String::new(),
            };
            format!("As long as this card is {place}, {rest}")
        }
        AbilityDef::PlayerRule { who, rule, only_if } => {
            if *who==Who::You && let crate::PlayerRule::CastAsThoughFlash{spells}=rule
              && let Some(Condition::Compare{amount:Amount::CastThisTurn{by:Who::You,spells:prior,from_your_hand:false,card_types:false},cmp:Cmp::Exactly,n:0})=only_if
              && spells.len()==1 && prior==spells {
                return format!("Each turn, you may cast your first {} as though it had flash.",spell_kinds(spells,false));
            }
            let text = player_rule(def,*who, rule);
            match only_if {
                Some(test) if *test==Condition::attached_to_creature() => format!("As long as this permanent is attached to a creature, {}.",lower_first(&text)),
                None => format!("{text}."),
                Some(Condition::DuringTurn { yours: true, other }) => {
                    let next = condition(other);
                    format!("{text} during your turn as long as {}.", next.strip_prefix("if ").unwrap_or(&next))
                }
                Some(Condition::DuringCombat) if matches!(rule,crate::PlayerRule::CantActivate{..}) =>
                    format!("During combat, {}.",lower_first(&text)),
                Some(Condition::DuringCombat) => format!("{text} during combat."),
                // A prohibition, as printed: "Your opponents can't cast spells during your
                // turn." (D-109)
                Some(Condition::YourTurn)
                    if matches!(
                        rule,
                        crate::PlayerRule::CantCast { .. } | crate::PlayerRule::CantActivate { .. }
                    ) =>
                {
                    format!("{text} during your turn.")
                }
                Some(Condition::PutLoreOnSourceThisTurn) => {
                    let rest = text.strip_prefix("You ").unwrap_or(&text);
                    format!("During any turn you put a lore counter on this permanent, you {rest}.")
                }
                Some(Condition::AttackedWithToken) => {
                    let rest = text.strip_prefix("You ").unwrap_or(&text);
                    format!("During any turn you attacked with a token, you {rest}.")
                }
                Some(Condition::YourTurn) if matches!(rule,crate::PlayerRule::CastLinkedWithFlash) =>
                    format!("During your turn, {}.",lower_first(&text)),
                // "During each of your turns, you may …"
                Some(Condition::YourTurn) => {
                    let mut chars = text.chars();
                    let rest: String = match chars.next() {
                        Some(first) => first.to_lowercase().chain(chars).collect(),
                        None => String::new(),
                    };
                    format!("During each of your turns, {rest}.")
                }
                Some(c) => {
                    let c = condition(c);
                    format!("{text} as long as {}.", c.strip_prefix("if ").unwrap_or(&c))
                }
            }
        }
    }
}

/// "two", "three" …: how many additional lands.
fn number_word(n: u32) -> String {
    match n {
        1 => "an".into(),
        2 => "two".into(),
        3 => "three".into(),
        4 => "four".into(),
        n => n.to_string(),
    }
}

/// D-1113. The same allowance in rules text and the player's view.
pub fn untap_allowance(what: &Selector, count: u32) -> String {
    format!("{} {}", num(count), selector(what, count != 1))
}

// D-2501. A prohibition can also apply to an artifact or a planeswalker.
fn enchanted_host(def: &CardDef) -> &'static str {
    if def.abilities.iter().any(|a|matches!(a,AbilityDef::Enchant(TargetFilter::Permanent(sels)) if sels.iter().any(|s|s.types!=[CardType::Creature]))) {
        "permanent"
    }else{
        "creature"
    }
}

/// A [`crate::PlayerRule`] for the players `who` names, without a full stop.
fn player_rule(def: &CardDef, who: Who, rule: &crate::PlayerRule) -> String {
    use crate::{PlayZone, PlayerRule as R};
    // (subject, possessive, verb "have", "may")
    let (subject, whose, has) = match who {
        Who::You => ("You", "your", "have"),
        Who::Opponent => ("Each opponent", "their", "has"),
        Who::Any => ("Each player", "their", "has"),
    };
    let possessive = match who {
        Who::You => "Your".to_string(),
        Who::Opponent => "Each opponent's".to_string(),
        Who::Any => "Each player's".to_string(),
    };
    match rule {
        R::UntapLimit{what,count} => format!("{subject} can't untap more than {} during {whose} untap step",untap_allowance(what,*count)),
        R::DrawLimit(0) => format!("{subject} can't draw cards"),
        R::DrawLimit(n) => format!(
            "{subject} can't draw more than {} {} each turn",
            num(*n),
            if *n == 1 { "card" } else { "cards" }
        ),
        R::ZoneSpell(scope)=>{
            use crate::ZoneSpell::*;
            let from=if scope.library(){"the top of your library"}else{"your graveyard"};
            let kind=match scope {
                LinkedCreatureFinality{kind,..}=>return format!("You may cast {} creature spells from among cards you own exiled with this permanent. A creature cast this way enters with a finality counter on it",kind.name()),
                LinkedCreatureCounters{count}=>return format!("During your turn, you may cast creature spells from among cards you own exiled with this permanent by removing {} in addition to paying their other costs",counter_payment(&crate::CounterCost::among_creatures(*count))),
                OwnedExile{opponent_more}=>return if *opponent_more==0{
                    "Each player may play the exiled cards they own".into()
                }else{
                    format!("Each player may play the exiled cards they own. An opponent casting a spell this way pays {{{opponent_more}}} more")
                },
                SharedExile=>return "During each player's turn, that player may play one land or cast one spell from among cards exiled with this permanent. They may spend mana as though it were mana of any color to cast that spell".into(),
                GraveyardPermanentSpell{max_mana_value}=>format!("a permanent spell with mana value {max_mana_value} or less"),
                GraveyardPermanent{max_mana_value,grant}=>return format!("You may play a land or cast a permanent spell with mana value {max_mana_value} or less from your graveyard once. If you do, it gains {GRANTED}{grant}{GRANTED}"),
                TopCreatureHaste{min_power}=>return format!("You may cast creature spells with power {min_power} or greater from the top of your library. A spell cast this way gains haste until end of turn"),
                TopCreature{max_power}=>format!("a creature spell with power {max_power} or less"),
                TopInstantOrSorcery=>"an instant or sorcery spell".into(),
                TopArtifact=>"an artifact spell".into(),
                GraveyardSubtype(kind) => return format!("You may cast {} spells from your graveyard", kind.name()),
                TopForCreatureCounter => return format!("You may cast spells from the top of your library by removing {} in addition to paying their other costs", counter_payment(&crate::CounterCost::among_creatures(1))),
                TopForNonland => return "You may cast spells from the top of your library by sacrificing a nonland permanent in addition to paying their other costs".into(),
                TopNoncreatureAsFlash => return "You may cast noncreature spells from the top of your library as though they had flash".into(),
                TopManaValueMinimum{min_mana_value}=>return format!("You may cast spells with mana value {min_mana_value} or greater from the top of your library"),
                AnyGraveyardSpellsThisTurn{..}=>return "You may cast instant and sorcery spells from any graveyard. If a spell cast this way would be put into a graveyard, exile it instead".into(),
                ExiledArtifactWithAffinity{..}=>return "You may cast one artifact spell from among those cards with affinity for artifacts".into(),
                ExiledThisTurn{..}=>return "You may cast that card this turn and spend mana as though it were mana of any type to cast it. Exile that spell instead of putting it into a graveyard".into(),
                RememberedGraveyardCard=>return "You may cast those cards".into(),
                GraveyardTargetThisTurn{..}=>return "You may cast those cards. If that spell would be put into your graveyard, exile it instead".into(),
                GraveyardCreatureFromOutsideBattlefield=>return "You may cast one creature spell from cards put into your graveyard this turn from anywhere except the battlefield".into(),
                GraveyardMilled=>return "You may cast one spell from among cards in your graveyard that were milled this turn".into(),
                AnyGraveyardFromLibrary{land} => return format!("You may {} from among cards in graveyards put there from libraries this turn",if *land {"play one land"} else {"cast one spell"}),
                GraveyardPermanentFromLibrary => return "You may play a land or cast a permanent spell from among cards in your graveyard put there from your library this turn. You may do this only once per turn".into(),
                MilledThisTurn=>return "You may cast one spell from among the cards milled this way".into(),
                GraveyardCreatureThisTurn=>return "You may cast one creature spell from your graveyard".into(),
                GraveyardCreatureForage{..}=>return "Until end of turn, you may cast creature spells from your graveyard by foraging in addition to paying their other costs. Creatures cast this way enter with a finality counter".into(),
                GraveyardCreatureFinality{kind,..}=>return format!("You may cast one creature spell from your graveyard (it is also {} and enters with a finality counter)",with_article(kind.name())),
                GraveyardInstantOrSorcery{..}=>return "You may cast one instant or sorcery spell from your graveyard. If a spell cast this way would be put into your graveyard, exile it instead".into(),
                GraveyardCreature(kind)=>format!("a {} creature spell",kind.name()),
                GraveyardAuraOrEquipment=>"an Aura or Equipment spell".into(),
                GraveyardCreatureForExile { others } => return format!("You may cast one creature spell from your graveyard by exiling {} other {} from your graveyard in addition to paying its other costs", number_word(*others),if *others==1 {"card"} else {"cards"}),
                GraveyardForLand=>return "You may cast one permanent spell from your graveyard by sacrificing a land in addition to paying its other costs".into(),
            };
            if scope.your_turn(){format!("You may cast {kind} from {from} once")}else{format!("You may cast {kind} from {from} once each turn")}
        }
        R::GraveyardPlay(CardType::Land) => "You may play a land from your graveyard once".into(),
        R::GraveyardPlay(kind) => format!(
            "You may cast one {} spell from your graveyard",
            card_type(*kind)
        ),
        R::CantPayLifeForActions{mana_abilities}=>format!("Players can't pay life to cast spells or activate {}abilities",if *mana_abilities{""}else{"nonmana "}),
        R::CantSacrificeForActions{nonland}=>format!("Players can't sacrifice {} to cast spells or activate abilities",if *nonland{"nonland permanents"}else{"creatures"}),
        R::PayLifeForBlack => {
            "For each {B} in a cost, you may pay 2 life rather than pay that mana".into()
        }
        R::SourceActivationMana(method)=>source_activation_mana(*method),
        R::CreatureActivationMana=>"You may spend mana as though it were mana of any color to activate abilities of creatures you control".into(),
        R::RadiationGain=>"You gain life from radiation instead of losing life".into(),
        R::PlaneswalkerSpellMana=>"You may spend mana as though it were mana of any color to cast planeswalker spells".into(),
        R::SpendManaAs {
            any_type,
            creature_spells,
        } => format!(
            "{} may spend mana as though it were mana of any {}{}",
            if who == Who::You { "You" } else { "Players" },
            if *any_type { "type" } else { "color" },
            if *creature_spells {
                " to cast creature spells"
            } else {
                ""
            }
        ),
        R::KeepUnspent(Some(c)) => format!(
            "You don't lose unspent {} mana as steps and phases end",
            color(*c)
        ),
        R::KeepUnspent(None) => "Players don't lose unspent mana as steps and phases end".into(),
        R::CastOnlyDuringOwnTurn | R::ActivateOnlyDuringOwnTurn => {
            let action = if matches!(rule,R::CastOnlyDuringOwnTurn) {"cast spells"} else {"activate abilities"};
            match who {
                Who::You=>format!("You can {action} only during your turn"),
                Who::Any=>format!("Players can {action} only during their own turns"),
                Who::Opponent=>format!("Your opponents can {action} only during their own turns"),
            }
        }
        R::CantCastAfterAttacking => match who {
            Who::Opponent => "Each opponent who attacked with a creature this turn can't cast spells",
            Who::Any => "Each player who attacked with a creature this turn can't cast spells",
            Who::You => "You can't cast spells if you attacked with a creature this turn",
        }.into(),
        R::ForbidManaValueAtMost(n)=>{
            let subject=match who{Who::You=>"You", Who::Opponent=>"Your opponents", Who::Any=>"Players"};
            format!("{subject} can't cast spells with mana value {n} or less")
        }
        R::ForbidChosenNoncreatureValue => {
            let subject=match who{Who::You=>"You", Who::Opponent=>"Your opponents", Who::Any=>"Players"};
            format!("{subject} can't cast noncreature spells with mana value equal to the chosen number")
        }
        R::NoncreatureManaLimit(n) => {
            let subject=match who{Who::You=>"You", Who::Opponent=>"Your opponents", Who::Any=>"Players"};
            format!("{subject} can't cast noncreature spells with mana value {} or greater",u64::from(*n)+1)
        }
        R::NoncreatureLandLimit => {
            let (player,controller)=match who {
                Who::You=>("You","you control"),
                Who::Opponent=>("Each opponent","that player controls"),
                Who::Any=>("Each player","that player controls"),
            };
            format!("{player} can't cast noncreature spells with mana value greater than the number of lands {controller}")
        }
        R::ChosenNameBan { action, .. } => match action {
            crate::NamedAction::Cast => "Spells with the chosen name can't be cast".into(),
            crate::NamedAction::Activate { except_mana } => {
                let except = if *except_mana { " unless they're mana abilities" } else { "" };
                format!("Activated abilities of sources with the chosen name can't be activated{except}")
            }
        },
        R::CantCastNamed(Some(name)) => format!("That player can't cast spells named {name}"),
        R::CantCastNamed(None) => "That creature's owner can't cast spells with the same name as that creature".into(),
        R::CreatureTargetDiscount(n)=>format!("Spells you cast that target a creature cost {{{n}}} less to cast"),
        R::AdditionalLoyalty(n)=>format!("You may activate a loyalty ability of each planeswalker you control {} as though none of its loyalty abilities had been activated",if *n==1 {"one additional time".into()} else {format!("{n} additional times")}),
        R::LoyaltyTwice{this}=>format!("You may activate the loyalty abilities of {} twice each turn",if *this {"this permanent"} else {"planeswalkers you control"}),
        R::LoyaltyInstant=>"You may activate loyalty abilities of this permanent any time you could cast an instant".into(),
        R::ForetellHand=>"Each nonland card in your hand without foretell has foretell. Its foretell cost is equal to its mana cost reduced by {2}".into(),
        R::LoyaltyInstantForSubtype(kind)=>format!("You may activate loyalty abilities of {kind} planeswalkers you control any time you could cast an instant"),
        R::KeepZeroLoyalty=>"Planeswalkers you control stay on the battlefield at zero loyalty".into(),
        R::PlaneswalkerLoyaltyInstant=>"You may activate loyalty abilities of planeswalkers you control any time you could cast an instant".into(),
        R::EquipInstant{your_turn}=>format!("{} may activate equip abilities any time you could cast an instant",if *your_turn{"During your turn, you"}else{"You"}),
        R::FirstEquipZero{your_turn}=>format!("You may pay {{0}} rather than pay the equip cost of the first equip ability you activate {}",if *your_turn{"during each of your turns"}else{"each turn"}),
        R::BoastTwice => {
            "Creatures you control can boast twice during each of your turns rather than once"
                .to_string()
        }
        R::NoMaximumHandSize => format!("{subject} {has} no maximum hand size"),
        R::MaximumHandSize(n) => format!("{possessive} maximum hand size is {n}"),
        R::MaximumHandSizeBy(n) if *n >= 0 => {
            format!("{possessive} maximum hand size is increased by {n}")
        }
        R::MaximumHandSizeBy(n) => {
            format!("{possessive} maximum hand size is reduced by {}", -n)
        }
        R::AdditionalLandPlaysX => format!("{subject} may play X additional lands"),
        R::AdditionalSpellLimit(0)=>format!("{subject} can't cast any more spells"),
        R::AdditionalSpellLimit(1)=>format!("{subject} can cast only one more spell"),
        R::AdditionalSpellLimit(n)=>format!("{subject} can cast only {} more spells",number_word(*n)),
        R::RaiseLoyaltyCost => "Planeswalkers' loyalty abilities you activate cost an additional [+1] to activate".into(),
        R::AdditionalSurveil(n) => format!("You may look at {} each time you surveil", if *n==1 {"an additional card".into()} else {format!("an additional {} cards",num(*n))}),
        R::AdditionalLandPlays(n) => format!(
            "{subject} may play {} additional land{} on each of {whose} turns",
            number_word(*n),
            if *n == 1 { "" } else { "s" }
        ),
        R::AnyNumberOfLandPlays => {
            format!("{subject} may play any number of lands on each of {whose} turns")
        }
        R::IgnoreHexproof {scope,anyone}=>{
            use crate::HexproofException::*;
            let targets=match scope{
                Creatures=>"Creatures your opponents control",
                PlayersAndCreatures=>"Your opponents and creatures your opponents control",
                PlayersAndPermanents=>"Your opponents and permanents your opponents control",
            };
            let by=if *anyone {""}else{" you control"};
            format!("{targets} can be the targets of spells and abilities{by} as though they didn't have hexproof")
        }
        R::DisableCreatureWard => "Ward abilities of creatures your opponents control don't trigger".into(),
        R::Hexproof => format!("{subject} {has} hexproof"),
        R::HexproofFrom(q) => format!("{subject} {has} hexproof from {}", quality(*q)),
        R::Shroud => format!("{subject} {has} shroud"),
        R::Protection(q) => format!("{subject} {has} protection from {}", quality(*q)),
        R::HandRevealed => match who {
            Who::You => "Play with your hand revealed",
            Who::Opponent => "Your opponents play with their hands revealed",
            Who::Any => "Players play with their hands revealed",
        }.into(),
        R::TopCardRevealed => match who {
            Who::You => "Play with the top card of your library revealed".to_string(),
            _ => format!("{subject} plays with the top card of their library revealed"),
        },
        R::CreatureOffspring { cost, .. } => format!("Creature spells you cast gain offspring {} as you cast them",cost.to_text()),
        R::RevealFirstDraw { own_turn } => if *own_turn {
            "Reveal the first card you draw on each of your turns"
        } else {
            "Reveal the first card you draw each turn"
        }.into(),
        R::CascadeLand => "As you cascade, you may put a land card from among the exiled cards onto the battlefield tapped".into(),
        R::PlotTop => "The top card of your library has plot with a plot cost equal to its mana cost. You may plot nonland cards from the top of your library".into(),
        R::PlayAffectedLibraryTop => "You may look at and play the top card of that player's library and spend mana as though it were mana of any color to cast spells this way".into(),
        R::LookAtTopCard => {
            format!("{subject} may look at the top card of {whose} library any time")
        }
        R::PlayFrom { zone, cards } => {
            if who == Who::You && *zone == PlayZone::Exile
                && let [s] = cards.as_slice()
                && s.only_counter_test()
                && s.counters[0].min == 1
                && s.counters[0].max.is_none()
            {
                let marker = with_article(&format!("{} counter", counter(s.counters[0].kind)));
                return format!("You may play cards you own in exile with {marker} on them");
            }
            let from = match zone {
                PlayZone::Graveyard => format!("{whose} graveyard"),
                PlayZone::LibraryTop => format!("the top of {whose} library"),
                PlayZone::Exile => "exile".to_string(),
            };
            let lands = Selector {
                types: alloc::vec![CardType::Land],
                ..Selector::default()
            };
            let what: Vec<String> = cards
                .iter()
                .map(|s| {
                    if *s == Selector::default() {
                        "play lands and cast spells".to_string()
                    } else if *s == lands {
                        "play lands".to_string()
                    } else if s.not_types.contains(&CardType::Land) {
                        let mut spell = s.clone();
                        spell.not_types.retain(|t| *t != CardType::Land);
                        let cards = card_list(core::slice::from_ref(&spell), true);
                        format!("cast {}", as_spells(&cards))
                    } else {
                        format!("play {}", card_list(core::slice::from_ref(s), true))
                    }
                })
                .collect();
            format!("{subject} may {} from {from}", join(what, "and"))
        }
        R::PlayThisGraveyardCard => format!("{subject} may play this card from {whose} graveyard"),
        R::PlayThisFrom(zones) => {
            let from: Vec<String> = zones
                .iter()
                .map(|z| match z {
                    PlayZone::Graveyard => format!("from {whose} graveyard"),
                    PlayZone::LibraryTop => format!("from the top of {whose} library"),
                    PlayZone::Exile => "from exile".to_string(),
                })
                .collect();
            format!("{subject} may cast this card {}", join(from, "or"))
        }
        // "You may play those cards" / "you may cast that card" (D-103).
        R::AdditionalVote{optional} => if *optional {
            "While voting, you may vote an additional time".into()
        } else {
            "While voting, you get an additional vote".into()
        },
        R::ChooseAttackers=>"You choose which creatures attack".into(),
        R::ChooseBlocks{attacking_player:true}=>"The attacking player chooses how each creature blocks each combat".into(),
        R::ChooseBlocks{attacking_player:false}=>if who==Who::Opponent{
            "You choose how creatures your opponents control block".into()
        }else{
            "You choose which creatures block and how those creatures block".into()
        },
        R::CantSearchLibraries => "Your opponents can't search libraries".into(),
        R::SearchBanUntilPaid(n) => format!("Players can't search libraries. Any player may pay {{{n}}}. If they do, that player ignores this restriction until end of turn"),
        R::CantCauseOwnSearch => "Spells and abilities your opponents control can't cause their controller to search their library".into(),
        R::SearchTopFour => "If an opponent would search a library, that player searches the top four cards of that library instead".into(),
        R::ControlSearch => "You control your opponents while they’re searching their libraries".into(),
        R::ExileFound => "While an opponent is searching their library, they exile each card they find. You may play those cards for as long as they remain exiled, and you may spend mana as though it were mana of any color to cast them".into(),
        R::CastOneExiledSpell => format!("{subject} may cast one instant or sorcery spell from among those cards"),
        R::PlayLatestExile => format!("{subject} may play that card until you exile another card with this permanent"),
        R::ClassExile => format!("{subject} may play cards exiled with this permanent, and you may spend mana as though it were mana of any color to cast those spells"),
        R::PlayEmblemExile => format!("{subject} may play cards exiled with the permanent that created this emblem and spend mana as though it were mana of any color to cast those spells"),
        R::PlayLinkedAnyColor => format!("{subject} may play cards exiled with this permanent and spend mana as though it were mana of any color to cast them"),
        R::CantCastLinkedName => "Your opponents can't cast spells sharing a name with a card exiled with this Equipment".into(),
        R::CastLinkedWithFlash => format!("{subject} may cast cards exiled with this permanent as though they had flash, spending mana of any type to cast them"),
        R::PlayLinked => format!("{subject} may play cards exiled with this permanent"),
        R::PlayWarped => {
            format!("{subject} may cast the warped card from exile after the turn it was exiled.")
        }
        R::PlayOthersMarked(kind)=>format!(
            "You may play cards you don't own with {} counters on them from exile, and mana of any type can be spent to cast those spells",counter(*kind)),
        R::PlayThose { colorless_as_color:true, .. } =>
            format!("{subject} may cast that card for as long as it remains exiled and spend colorless mana as though it were mana of any color to cast that spell"),
        R::PlayThose { cards,any_type,any_color, .. } => {
            let cast =
                !cards.is_empty() && cards.iter().all(|s| s.not_types.contains(&CardType::Land));
            let what = if cards.iter().all(|s| {
                let mut s = s.clone();
                s.not_types.retain(|t| *t != CardType::Land);
                s == Selector::default()
            }) {
                "those cards".to_string()
            } else {
                let mut kinds: Vec<Selector> = cards.clone();
                for s in &mut kinds {
                    s.not_types.retain(|t| *t != CardType::Land);
                }
                format!("those cards that are {}", card_list(&kinds, true))
            };
            format!(
                "{subject} may {} {what}{}",
                if cast { "cast" } else { "play" },
                if *any_type{" and spend mana as though it were mana of any type to cast spells this way"}
                else if *any_color {" and spend mana as though it were mana of any color to cast spells this way"}
                else{""}
            )
        }
        // D-109: "Your opponents can't cast noncreature spells", "Each player can't cast more
        // than one spell each turn", "Each opponent can cast spells only any time they could
        // cast a sorcery", "Players can't cast spells from graveyards or libraries".
        R::CantCast {
            spells,
            from,
            more_than,
            unless_sorcery_timing,
        } => {
            let (players, each, they) = match who {
                Who::You => ("You", "You", "you"),
                Who::Opponent => ("Your opponents", "Each opponent", "they"),
                Who::Any => ("Players", "Each player", "they"),
            };
            let from = cast_from(from, who);
            if let Some(n) = more_than {
                let kind = spell_kinds(spells, *n != 1);
                return format!(
                    "{each} can't cast more than {} {kind}{from} each turn",
                    match n {
                        1 => "one".to_string(),
                        n => number_word(*n),
                    }
                );
            }
            let kind = spell_kinds(spells, true);
            if *unless_sorcery_timing {
                return format!(
                    "{each} can cast {kind}{from} only any time {they} could cast a sorcery"
                );
            }
            format!("{players} can't cast {kind}{from}")
        }
        // D-109: "Activated abilities of artifacts can't be activated unless they're mana
        // abilities", "Your opponents can't activate abilities of artifacts, creatures, or
        // enchantments", "Players can't activate loyalty abilities of planeswalkers".
        R::CantActivate {
            sources,
            zones,
            abilities,
        } => {
            let of = match sources {
                Affected::Qualified { .. } => return "[invalid qualified effect]".to_string(),
                Affected::This => " of this permanent".to_string(),
                Affected::Enchanted => format!(" of enchanted {}",enchanted_host(def)),
                Affected::Pair => " of both paired creatures".to_string(),
                Affected::Remembered => " of that permanent".to_string(),
                Affected::All(s) if *s == Selector::default() => String::new(),
                Affected::All(s) => format!(" of {}", selector(s, true)),
                Affected::InZones { cards, zones } => format!(" of {}", in_zones(cards, zones)),
            };
            let of = match zones.as_slice() {
                [] | [crate::AffectZone::Battlefield] => of,
                [crate::AffectZone::Graveyard] if of.is_empty() => {
                    " of cards in graveyards".to_string()
                }
                zs => {
                    let words: Vec<String> = zs.iter().map(|z| zone_word(*z)).collect();
                    format!("{of} in {}", join(words, "or"))
                }
            };
            let unless = if *abilities == crate::Activations::NotMana {
                " unless they're mana abilities"
            } else {
                ""
            };
            let kind = if *abilities == crate::Activations::Loyalty {
                "loyalty"
            } else {
                "activated"
            };
            match who {
                Who::Any => {
                    format!(
                        "{} abilities{of} can't be activated{unless}",
                        capitalize(kind)
                    )
                }
                Who::You | Who::Opponent => {
                    let players = if who == Who::You {
                        "You"
                    } else {
                        "Your opponents"
                    };
                    let kind = if *abilities == crate::Activations::Loyalty {
                        "loyalty abilities"
                    } else {
                        "abilities"
                    };
                    format!("{players} can't activate {kind}{of}{unless}")
                }
            }
        }
        R::CantGetCounters(kind) => {
            let subject = match who {
                Who::You => "You",
                Who::Opponent => "Your opponents",
                Who::Any => "Players",
            };
            let restriction=kind.map_or_else(String::new, |k|format!("{} ",counter(k)));
            format!("{subject} can't get {restriction}counters")
        }
        R::GraveyardSneak => "You may cast creature spells from your graveyard using their sneak abilities".into(),
        R::DamageCausesNoLifeLoss => match who {
            Who::You => "Damage doesn't cause you to lose life".into(),
            Who::Opponent => "Damage doesn't cause your opponents to lose life".into(),
            Who::Any => "Damage doesn't cause players to lose life".into(),
        },
        R::InfectDamageAtNonpositiveLife => match who {
            Who::You => "As long as you have 0 or less life, all damage is dealt to you as though its source had infect".into(),
            _ => format!("{subject} with 0 or less life is dealt damage as though its source had infect")
        },
        R::CantWinGame | R::CantLoseGame { .. } => {
            let subject = match who {
                Who::You => "You",
                Who::Opponent => "Your opponents",
                Who::Any => "Players",
            };
            let phrase = match rule {
                R::CantWinGame => "can't win the game",
                R::CantLoseGame { life_only: true } => "don't lose the game for having 0 or less life",
                _ => "can't lose the game",
            };
            format!("{subject} {phrase}")
        }
        // D-111: "Your life total can't change", "You can't gain life".
        R::CantChangeLife {enchanted:true,gain:true,loss:true}=>"Enchanted player's life total can't change".into(),
        R::CantChangeLife {enchanted:true,gain,..}=>format!("Enchanted player can't {} life",if *gain{"gain"}else{"lose"}),
        R::CantChangeLife {
            gain: true,
            loss: true,..
        } => format!("{possessive} life total can't change"),
        R::CantChangeLife { gain, .. } => format!(
            "{} can't {} life",
            match who {
                Who::You => "You",
                Who::Opponent => "Your opponents",
                Who::Any => "Players",
            },
            if *gain { "gain" } else { "lose" }
        ),
        R::ActivateAsThoughHaste { other } => {
            let which = if *other { "other " } else { "" };
            format!(
                "You may activate abilities of {which}creatures you control as though those creatures had haste"
            )
        }
        // D-109: "You may cast noncreature spells as though they had flash".
        R::CastAsThoughFlash { spells } => {
            format!(
                "{subject} may cast {} as though they had flash",
                spell_kinds(spells, true)
            )
        }
    }
}

/// "spells", "noncreature spells", "instant or sorcery spells" (`plural`), "spell", ….
fn spell_kinds(spells: &[Selector], plural: bool) -> String {
    if spells.len() > 1 {
        return spells
            .iter()
            .map(|s| spell_kinds(core::slice::from_ref(s), plural))
            .collect::<Vec<_>>()
            .join(" or ");
    }
    let cards = card_list(spells, plural);
    let (noun, nouns) = ("card", "cards");
    let (spell, word) = if plural {
        ("spells", nouns)
    } else {
        ("spell", noun)
    };
    match (
        cards.strip_suffix(word),
        cards.strip_prefix(&format!("{word} ")),
    ) {
        (Some(kind), _) => format!("{kind}{spell}"),
        // "spells of the chosen color"
        (None, Some(rest)) => format!("{spell} {rest}"),
        (None, None) => cards.replacen(&format!(" {word} "), &format!(" {spell} "), 1),
    }
}

/// " from graveyards or libraries", " from anywhere other than their hands" (D-109).
fn cast_from(from: &[crate::AffectZone], who: Who) -> String {
    use crate::AffectZone as Z;
    if from.is_empty() {
        return String::new();
    }
    if from == [Z::Graveyard, Z::Library, Z::Exile, Z::Command] {
        return if who == Who::You {
            " from anywhere other than your hand".to_string()
        } else {
            " from anywhere other than their hands".to_string()
        };
    }
    let words: Vec<String> = from.iter().map(|z| zone_word(*z)).collect();
    format!(" from {}", join(words, "or"))
}

/// "graveyards", "libraries", "exile" … (of every player).
fn zone_word(z: crate::AffectZone) -> String {
    use crate::AffectZone as Z;
    match z {
        Z::Battlefield => "the battlefield",
        Z::Stack => "the stack",
        Z::Hand => "hands",
        Z::Graveyard => "graveyards",
        Z::Library => "libraries",
        Z::Exile => "exile",
        Z::Command => "the command zone",
    }
    .to_string()
}

/// Looks up a token definition by the key effects create it by ([`Effect::CreateToken`]).
/// Without one, a token is named by its key.
pub type TokenLookup<'c> = &'c dyn Fn(&str) -> Option<&'c CardDef>;

fn no_tokens<'c>(_: &str) -> Option<&'c CardDef> {
    None
}

/// What the card calls itself in its text: "creature", "Aura", "land", "token", "spell".
pub fn this_word(def: &CardDef) -> String {
    let is = |t: &str| def.creature_types.iter().any(|c| c == t);
    if def.token {
        return "token".to_string();
    }
    // CR 702.103. The same abilities can refer to this object
    // as a creature or as an Aura.
    if def.abilities.iter().any(|a| {
        matches!(
            a,
            AbilityDef::AlternativeCost(crate::AltCost {
                kind: crate::AltKind::Bestow { .. },
                ..
            })
        )
    }) {
        return "permanent".to_string();
    }
    // What an app draws for an emblem (CR 114.3: no types; named after its card).
    if def.card_types.is_empty() && def.name.starts_with("Emblem") {
        return "emblem".to_string();
    }
    for special in ["Aura", "Equipment", "Vehicle", "Saga", "Class", "Siege"] {
        if is(special) {
            return special.to_string();
        }
    }
    let t = &def.card_types;
    let has = |x: CardType| t.contains(&x);
    // ("This permanent isn't a creature as long as …" must not say "this creature".)
    let sometimes_not_creature = def.abilities.iter().any(|a| {
        matches!(a, AbilityDef::Static { effects, .. }
            if effects.iter().any(|e| matches!(e, ContinuousEffect::RemoveTypes(ts) if ts.contains(&CardType::Creature))))
    });
    if has(CardType::Creature) && !sometimes_not_creature {
        "creature".to_string()
    } else if (has(CardType::Instant) || has(CardType::Sorcery))
        && !t.iter().any(|x| {
            matches!(
                x,
                CardType::Artifact
                    | CardType::Enchantment
                    | CardType::Land
                    | CardType::Planeswalker
                    | CardType::Battle
            )
        })
    {
        "spell".to_string()
    } else {
        // Exactly one permanent type to name; otherwise just "permanent".
        let permanent: Vec<&CardType> = t
            .iter()
            .filter(|x| {
                matches!(
                    x,
                    CardType::Artifact
                        | CardType::Enchantment
                        | CardType::Land
                        | CardType::Planeswalker
                        | CardType::Battle
                )
            })
            .collect();
        match permanent.as_slice() {
            [one] => card_type(**one).to_string(),
            _ => "permanent".to_string(),
        }
    }
}

/// A selector after "each": "each other creature you control", not "each another".
fn each_of(s: &Selector) -> String {
    if !s.one_of.is_empty() {
        selector(s, false).replace("another ", "other ")
    } else if s.other {
        let bare = Selector {
            other: false,
            ..s.clone()
        };
        format!("other {}", selector(&bare, false))
    } else {
        selector(s, false)
    }
}

/// The text with its markers resolved: quoted abilities, the card's own type, and the
/// tokens an effect creates (described from `tokens`).
fn render(
    def: &CardDef,
    text: &str,
    tokens: TokenLookup<'_>,
    depth: u32,
    own: bool,
    seen: &mut Vec<String>,
) -> String {
    let mut text = quote_granted(def, text, own);
    if own && text.contains("nchanted") {
        text = host_words(def, text);
    }
    expand_tokens(&text, tokens, depth, seen)
}

/// Use the same host name on the card, the stack and in a mode choice (D-129).
fn host_words(def: &CardDef, mut line: String) -> String {
    // What an attached permanent calls the thing it is attached to.
    let host = if def.creature_types.iter().any(|t| t == "Equipment") {
        line = line.replace("nchanted permanent", "quipped permanent");
        Some("quipped creature")
    } else {
        def.abilities.iter().find_map(|a| match a {
            AbilityDef::Enchant(TargetFilter::Creature | TargetFilter::CardInGraveyard { .. }) => {
                Some("nchanted creature")
            }
            AbilityDef::Enchant(TargetFilter::Permanent(sels)) => Some(match sels.as_slice() {
                // "Enchant Forest": "enchanted Forest" (D-102).
                [s] if s.subtypes.len() == 1
                    && matches!(s.types.as_slice(), [] | [CardType::Land]) =>
                {
                    match s.subtypes[0].as_str() {
                        "Plains" => "nchanted Plains",
                        "Island" => "nchanted Island",
                        "Swamp" => "nchanted Swamp",
                        "Mountain" => "nchanted Mountain",
                        "Forest" => "nchanted Forest",
                        _ if s.types == [CardType::Land] => "nchanted land",
                        _ => "nchanted permanent",
                    }
                }
                [s] if s.types == [CardType::Land] => "nchanted land",
                [s] if s.types == [CardType::Artifact] => "nchanted artifact",
                [s] if s.types == [CardType::Enchantment] => "nchanted enchantment",
                [s] if s.types == [CardType::Creature] => "nchanted creature",
                [s] if s.types == [CardType::Planeswalker] => "nchanted planeswalker",
                _ => "nchanted permanent",
            }),
            _ => None,
        })
    };
    // "Whenever enchanted or equipped permanent dies" (`ObjFilter::Host`): an Equipment
    // equips only creatures (CR 301.5c), an Aura says what it enchants; a host that is not a
    // creature is put into a graveyard (CR 700.4).
    if let Some(host) = host {
        line = line
            .replace("nchanted creature", host)
            .replace("nchanted or equipped permanent", host);
        if !host.ends_with("creature") {
            line = line.replace(
                &format!("{host} dies"),
                &format!("{host} is put into a graveyard from the battlefield"),
            );
        }
    }
    line
}

fn instead_marker(key: &str) -> String {
    format!("{TOKEN}n:that many|{key}{TOKEN}")
}

/// The exact singular description of one ordinary token, including
/// its quoted abilities. Uses the same expansion as a create effect.
pub fn single_token(key: &str, tokens: TokenLookup<'_>) -> String {
    expand_tokens(
        &format!("{TOKEN}one|{key}{TOKEN}"),
        tokens,
        0,
        &mut Vec::new(),
    )
}

/// A single template offered by an optional token replacement.
pub fn token_instead(key: &str, tokens: TokenLookup<'_>) -> String {
    expand_tokens(&instead_marker(key), tokens, 0, &mut Vec::new())
}

/// Replace each token marker `effect` left with the token's description.
///
/// A predefined token (Treasure, Food …) is followed, the first time `seen` hasn't got it,
/// by Oracle's reminder, built from the token's own abilities: "(It's an artifact with
/// "{T}, Sacrifice this token: Add one mana of any color.")".
fn expand_tokens(
    text: &str,
    tokens: TokenLookup<'_>,
    depth: u32,
    seen: &mut Vec<String>,
) -> String {
    let mut out = String::new();
    let mut investigation = None;
    let mut parts = text.split(TOKEN);
    while let Some(plain) = parts.next() {
        // A quotation that ends a sentence ends it with its own full stop.
        let plain = match plain.strip_prefix('.') {
            Some(rest) if out.ends_with(".\"") => rest,
            _ => plain,
        };
        out.push_str(plain);
        let Some(marker) = parts.next() else { break };
        let (how, key) = marker.split_once('|').unwrap_or((marker, ""));
        // "Create a tapped … token" (the key carries a `|tapped` mark), "a token that's tapped
        // and attacking" (`|tapped+attacking`, `|attacking`).
        let (key, flags) = match key.split_once('|') {
            Some((key, flags)) => (key, flags),
            None => (key, ""),
        };
        let attacking = flags.contains("attacking");
        let tapped = flags.contains("tapped") && !attacking;
        let (before, after, reminder) = match tokens(key) {
            // CR 111.11. The name identifies all characteristics, including
            // the mana cost, whether or not the catalog is available.
            _ if let Some(name) = key.strip_prefix(crate::NAMED_TOKEN_PREFIX) => {
                (format!("{name} "), String::new(), None)
            }
            Some(def) => token_phrase(
                def,
                tokens,
                depth,
                flags.split('|').find_map(|f| f.strip_prefix("size=")),
            ),
            None => (format!("{key} "), String::new(), None),
        };
        if how == "investigate" {
            if let Some(items) = reminder
                && !seen.iter().any(|k| k == key)
            {
                seen.push(key.to_string());
                investigation = Some(items);
            }
            continue;
        }
        let before = if tapped {
            format!("tapped {before}")
        } else {
            before
        };
        let state = match (attacking, flags.contains("tapped")) {
            (false, _) => "",
            (true, false) => "attacking",
            (true, true) => "tapped and attacking",
        };
        let desc = |plural: bool| {
            let is = if plural { "that are" } else { "that's" };
            let state = if state.is_empty() {
                String::new()
            } else {
                format!(" {is} {state}")
            };
            format!(
                "{before}{}{after}{state}",
                if plural { "tokens" } else { "token" }
            )
        };
        if how == "nm" {
            out.push_str(before.trim_end());
            continue;
        }
        let plural = how != "one";
        match how.split_once(':') {
            Some(("n", count)) => out.push_str(&format!("{count} {}", desc(true))),
            Some((_, amount)) => {
                out.push_str(&format!("a number of {} equal to {amount}", desc(true)))
            }
            None => out.push_str(&with_article(&desc(false))),
        }
        if let Some(items) = reminder
            && !seen.iter().any(|k| k == key)
        {
            seen.push(key.to_string());
            out.push_str(&if plural {
                format!(" (They're artifacts with {items})")
            } else {
                format!(" (It's an artifact with {items})")
            });
        }
    }
    if let Some(items) = investigation {
        out.push_str(&format!(
            " (To investigate, create a Clue token. It's an artifact with {items})"
        ));
    }
    out
}

/// A token as Oracle text names it, around the word "token": "1/1 white Spirit creature
/// " + "token" + " with flying", or "Treasure " + "token" + "".
fn token_phrase(
    def: &CardDef,
    tokens: TokenLookup<'_>,
    depth: u32,
    size: Option<&str>,
) -> (String, String, Option<String>) {
    let subtypes: String = def
        .land_types
        .iter()
        .map(|t| format!("{t:?}"))
        .chain(def.creature_types.iter().cloned())
        .collect::<Vec<_>>()
        .join(" ");
    // Predefined artifact tokens (CR 111.10) are named by their type alone.
    const PREDEFINED: [&str; 9] = [
        "Treasure",
        "Food",
        "Clue",
        "Blood",
        "Gold",
        "Powerstone",
        "Map",
        "Junk",
        "Incubator",
    ];
    if def.card_types == [CardType::Artifact]
        && def.creature_types.len() == 1
        && def.land_types.is_empty()
        && PREDEFINED.contains(&subtypes.as_str())
    {
        let none: TokenLookup<'_> = &no_tokens;
        let tokens = if depth > 4 { none } else { tokens };
        let items: Vec<String> = def
            .abilities
            .iter()
            .map(|a| {
                let text = spells_only(
                    a,
                    render(
                        def,
                        &ability(def, a),
                        tokens,
                        depth + 1,
                        true,
                        &mut Vec::new(),
                    ),
                );
                format!("\"{text}\"")
            })
            .collect();
        let reminder = (!items.is_empty()).then(|| join(items, "and"));
        return (format!("{subtypes} "), String::new(), reminder);
    }
    let mut before = String::new();
    for st in &def.supertypes {
        before.push_str(&format!("{st:?} ").to_lowercase());
    }
    if let Some(size) = size {
        before.push_str(&format!("{size} "));
    } else if let (Some(p), Some(t)) = (def.power, def.toughness) {
        before.push_str(&format!("{p}/{t} "));
    }
    match &def.colors {
        Some(cs) if !cs.is_empty() => {
            before.push_str(&join(
                cs.iter().map(|c| color(*c).to_string()).collect(),
                "and",
            ));
            before.push(' ');
        }
        _ => before.push_str("colorless "),
    }
    // Named like its types, unless it has a name of its own.
    let name = def.name.strip_suffix(" Token").unwrap_or(&def.name);
    if subtypes.is_empty() {
        before.push_str(&format!("{name} "));
    } else {
        before.push_str(&format!("{subtypes} "));
    }
    let mut kinds: Vec<CardType> = def.card_types.clone();
    kinds.sort_by_key(|t| match t {
        CardType::Kindred => 0,
        CardType::Artifact => 1,
        CardType::Enchantment => 2,
        CardType::Land => 3,
        CardType::Creature => 5,
        _ => 4,
    });
    for t in &kinds {
        before.push_str(&format!("{} ", card_type(*t)));
    }
    let mut with: Vec<String> = keyword_list(&def.keywords);
    let none: TokenLookup<'_> = &no_tokens;
    let tokens = if depth > 4 { none } else { tokens };
    let mut remaining = def.abilities.as_slice();
    while let Some((a, tail)) = remaining.split_first() {
        // D-2571. Only collapse the complete keyword expansion.
        // An unrelated time counter grant has no implied sacrifice.
        if let AbilityDef::Replacement {
            replaces: Replaces::ThisEnters,
            with:
                ReplaceWith::EntersWithCounters {
                    kind: CounterKind::TIME,
                    n,
                },
        } = a
            && let Some(rest) = remaining.strip_prefix(crate::vanishing(Some(*n)).as_slice())
        {
            with.push(format!("vanishing {n}"));
            remaining = rest;
            continue;
        }
        remaining = tail;
        if let AbilityDef::Replacement {
            replaces: Replaces::ThisEnters,
            with:
                ReplaceWith::Devour {
                    quality: crate::DevourQuality::Creature,
                    n,
                },
        } = a
        {
            with.push(format!("devour {n}"));
            continue;
        }
        with.push(format!(
            "\"{}\"",
            spells_only(
                a,
                render(
                    def,
                    &ability(def, a),
                    tokens,
                    depth + 1,
                    true,
                    &mut Vec::new()
                )
            )
        ));
    }
    let mut after = String::new();
    if !subtypes.is_empty() && name != subtypes {
        after.push_str(&format!(" named {name}"));
    }
    if !with.is_empty() {
        after.push_str(&format!(" with {}", join(with, "and")));
    }
    (before, after, None)
}

/// One mode of a modal spell or ability, as a sentence (for the mode-choice UI).
/// `def` is the card the mode is written on.
pub fn mode_text(def: &CardDef, m: &Mode) -> String {
    mode_text_in(def, m, &no_tokens)
}

/// [`mode_text`], describing the tokens it creates from `tokens`.
pub fn mode_text_in(def: &CardDef, m: &Mode, tokens: TokenLookup<'_>) -> String {
    render(
        def,
        &sentence(mode_effect(m)),
        tokens,
        0,
        true,
        &mut Vec::new(),
    )
}

/// One ability as rules text ("Cycling {2}", "{T}: Add {G}."). `def` is the card the
/// ability is written on (for an ability another card grants: that card).
pub fn ability_text(def: &CardDef, a: &AbilityDef) -> String {
    ability_text_in(def, a, &no_tokens)
}

/// [`ability_text`], describing the tokens it creates from `tokens`.
/// A "becomes the target" trigger only spells can make, and a cast trigger, counter "that spell" (ward's own
/// words, CR 702.21a, are "that spell or ability": any spell or ability).
fn spells_only(a: &AbilityDef, text: String) -> String {
    match a {
        AbilityDef::Triggered {
            when: Trigger::BecomesTarget {
                only_spells: true, ..
            },
            body,
            ..
        } => {
            let text = text.replace("counter that spell or ability", "counter that spell");
            if matches!(
                body,
                Body::Effect(Mode {
                    effect: Effect::DealDamage {
                        to: TargetRef::Players(PlayerRef::TriggeringController),
                        ..
                    },
                    ..
                })
            ) {
                text.replace(
                    "damage to its controller",
                    "damage to that spell's controller",
                )
            } else {
                text
            }
        }
        // What a cast trigger counts is necessarily a spell.
        AbilityDef::Triggered {
            when:
                Trigger::Cast { .. }
                | Trigger::CastTargeting { .. }
                | Trigger::ActiveCast(_)
                | Trigger::OutsideOwnTurnCast
                | Trigger::CastUnowned(_)
                | Trigger::CastWhileAttacking
                | Trigger::CastDuringCombat
                | Trigger::EnchantedPlayerCasts { .. }
                | Trigger::OpponentCastChosenNumber { .. },
            ..
        } => text.replace("counter that spell or ability", "counter that spell"),
        _ => text,
    }
}

pub fn ability_text_in(def: &CardDef, a: &AbilityDef, tokens: TokenLookup<'_>) -> String {
    // CR 701.54c. These built-in abilities remember the current bearer.
    // Name it in the public text instead of referring to a previous action.
    if matches!(def.granted.first(),Some(AbilityDef::Static{effects,..}) if effects.as_slice()==[ContinuousEffect::MakeLegendary])
        && let Some(index) = def.granted.iter().position(|ability| ability == a)
    {
        let texts = [
            "Your Ring-bearer is legendary. Creatures with greater power can't block it.",
            "Whenever your Ring-bearer attacks, draw a card, then discard a card.",
            "Whenever a creature blocks your Ring-bearer, that creature's controller sacrifices it at end of combat.",
            "Whenever your Ring-bearer deals combat damage to a player, each opponent loses 3 life.",
            "At end of combat, the blocking creature's controller sacrifices it.",
        ];
        if let Some(s) = texts.get(index) {
            return (*s).into();
        }
    }
    // An ability the card gives to something else is about that something: "this
    // permanent" is not the card.
    let own = !(def.granted.contains(a) && !def.abilities.contains(a));
    spells_only(
        a,
        render(def, &ability(def, a), tokens, 0, own, &mut Vec::new()),
    )
}

/// The card's rules text, one line per keyword group / ability.
pub fn rules_text(def: &CardDef) -> Vec<String> {
    rules_text_in(def, &no_tokens)
}

/// CR 719. The inset describes a castable set of characteristics.
pub fn prototype_line(def: &CardDef) -> Option<String> {
    if def.layout != crate::Layout::Prototype {
        return None;
    }
    let inset = def.faces.first()?;
    Some(format!(
        "Prototype {} — {}/{}",
        inset.mana_cost.as_ref()?.to_text(),
        inset.power?,
        inset.toughness?
    ))
}

/// [`rules_text`], describing the tokens it creates from `tokens` (a token is created
/// by the key its definition has in the catalog).
pub fn rules_text_in(def: &CardDef, tokens: TokenLookup<'_>) -> Vec<String> {
    let mut lines = Vec::new();
    if let Some(line) = prototype_line(def) {
        lines.push(line);
    }
    if def.is_room() {
        lines.push("Cast either door to unlock it as this Room enters. As a sorcery, you may pay a locked door’s mana cost to unlock it.".into());
        for half in &def.faces {
            let cost = half
                .mana_cost
                .as_ref()
                .map_or_else(String::new, |m| m.to_text());
            lines.push(format!("{} {cost}", half.name));
            lines.extend(rules_text_in(half, tokens));
        }
        return lines;
    }
    if !def.token
        && def.colors.as_deref() == Some(&Color::ALL[..])
        && def.layout != crate::Layout::Split
    {
        lines.push("This card is all colors.".into());
    }
    // CR 702.114a: Devoid is recorded as "has no color" on a card with a mana cost.
    if !def.token
        && def.mana_cost.is_some()
        && def.colors.as_ref().is_some_and(Vec::is_empty)
        && !def.has_keyword(Keyword::Devoid)
    {
        lines.push("Devoid".to_string());
    }
    if !def.keywords.is_empty() {
        let names: Vec<String> = keyword_list(&def.keywords)
            .iter()
            .map(|k| upper_first(k))
            .collect();
        lines.push(names.join(", "));
    }
    // CR 305.6: basic land types grant intrinsic mana abilities.
    for t in &def.land_types {
        lines.push(format!(
            "{{T}}: Add {}.",
            crate::ManaType::from_color(t.produces()).symbol()
        ));
    }
    // What happens as the permanent enters first, as cards print it ("This land enters
    // tapped."), then the other abilities in their order.
    let enters = |a: &&AbilityDef| {
        matches!(
            a,
            AbilityDef::Replacement {
                replaces: Replaces::ThisEnters,
                ..
            }
        )
    };
    // (A token's reminder text is given the first time the card names it.)
    let mut seen = Vec::new();
    let ordered = def.abilities.iter().enumerate();
    for (i, a) in ordered
        .clone()
        .filter(|(_, a)| enters(a))
        .chain(ordered.filter(|(_, a)| !enters(a)))
    {
        // D-1027. The modal spell already shows both bounds.
        if matches!(a, AbilityDef::KickedSpell(Body::Modal { .. })) {
            continue;
        }
        // CR 702.58a. A graft marker belongs to the exact pair.
        if let AbilityDef::Replacement {
            with:
                ReplaceWith::EntersWithCounters {
                    kind: CounterKind::PlusOne,
                    n,
                },
            ..
        } = a
            && def.abilities[i..].starts_with(&crate::graft(*n))
        {
            let noun = this_word(def);
            let count = counters_phrase(&Amount::Fixed(*n), CounterKind::PlusOne);
            lines.push(format!("Graft {n} (This {noun} enters with {count} on it. Whenever another creature enters, if this {noun} has a +1/+1 counter on it, you may move a +1/+1 counter from this {noun} onto that creature.)"));
            continue;
        }
        if let Some(
            [
                AbilityDef::Replacement {
                    with:
                        ReplaceWith::EntersWithCounters {
                            kind: CounterKind::PlusOne,
                            n,
                        },
                    ..
                },
                AbilityDef::Triggered { .. },
            ],
        ) = def.abilities.get(i.saturating_sub(1)..=i)
            && def.abilities[..=i].ends_with(&crate::graft(*n))
        {
            continue;
        }
        // CR 702.156a. Only the exact neighboring pair is
        // printed as one keyword. Preserve any other counters.
        if matches!(
            a,
            AbilityDef::Replacement {
                with: ReplaceWith::EntersWithCounted {
                    amount: Amount::X,
                    ..
                },
                ..
            }
        ) && def.abilities[i..].starts_with(&crate::ravenous())
        {
            lines.push("Ravenous (This creature enters with X +1/+1 counters on it. If X is 5 or more, draw a card when it enters.)".into());
            continue;
        }
        if matches!(
            a,
            AbilityDef::Triggered {
                intervening_if: Some(Condition::Compare {
                    amount: Amount::X,
                    ..
                }),
                ..
            }
        ) && def.abilities[..=i].ends_with(&crate::ravenous())
        {
            continue;
        }
        // CR 702.95a. The printed keyword includes both entry triggers.
        if matches!(
            a,
            AbilityDef::Triggered {
                when: Trigger::Enters(ObjFilter::Matching(_)),
                body: Body::Effect(Mode {
                    effect: Effect::Soulbond,
                    ..
                }),
                ..
            }
        ) {
            continue;
        }
        // CR 702.145b. The printed keyword already names all three abilities.
        if matches!(
            a,
            AbilityDef::Replacement {
                with: ReplaceWith::Daybound,
                ..
            }
        ) {
            continue;
        }
        // A spell with only keyword abilities can have no instructions
        // to perform as it resolves (D-171).
        if matches!(a, AbilityDef::Spell(Body::Effect(Mode { effect: Effect::Seq(v), .. })) if v.is_empty())
        {
            continue;
        }
        lines.push(spells_only(
            a,
            render(def, &ability(def, a), tokens, 0, true, &mut seen),
        ));
    }
    lines
}

/// "Legendary Creature — Elf Warrior".
pub fn type_line(def: &CardDef) -> String {
    let mut left: Vec<String> = def.supertypes.iter().map(|s| format!("{s:?}")).collect();
    left.extend(def.card_types.iter().map(|t| format!("{t:?}")));
    let mut right: Vec<String> = def.land_types.iter().map(|t| format!("{t:?}")).collect();
    right.extend(def.creature_types.iter().cloned());
    if def.token {
        left.insert(0, "Token".into());
    }
    if right.is_empty() {
        left.join(" ")
    } else {
        format!("{} — {}", left.join(" "), right.join(" "))
    }
}

/// The activation instructions of an activated ability, as printed (CR 602.1b): "Activate
/// only as a sorcery.", "Activate only if …", and "… only once each turn" (D-119) joined to
/// the last of them ("Activate only as a sorcery and only once each turn."; "Activate no
/// more than twice each turn.").
fn activation_instructions(
    timing: Timing,
    only_if: Option<&Condition>,
    limit: Option<crate::ActivationLimit>,
) -> String {
    let mut out = String::new();
    match timing {
        Timing::Sorcery | Timing::Loyalty => out.push_str(" Activate only as a sorcery."),
        Timing::DuringTurn { .. } | Timing::DuringPhase { .. } => {
            out.push_str(&format!(" Activate only {}.", restricted_time(timing)))
        }
        Timing::OpponentSorcery => {
            out.push_str(" Only your opponents may activate this ability and only as a sorcery.")
        }
        Timing::AnyPlayer => out.push_str(" Any player may activate this ability."),
        Timing::Instant => {}
    }
    if let Some(c) = only_if {
        out.push_str(&format!(" Activate only {}.", condition(c)));
    }
    if let Some(l) = limit {
        if l.boast {
            out.push_str(
                " Activate only if this creature attacked this turn and only once each turn.",
            );
            return out;
        }
        // As printed: "only once each turn", "no more than twice each turn".
        let times = match l.times {
            1 => "only once".to_string(),
            2 => "no more than twice".to_string(),
            n => format!("no more than {} times", number_word(n)),
        };
        let each = if l.each_turn { " each turn" } else { "" };
        match out.strip_suffix('.') {
            Some(rest) => out = format!("{rest} and {times}{each}."),
            None => out = format!(" Activate {times}{each}."),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{DamageBy, DelayWindow};
    use alloc::boxed::Box;
    use alloc::vec;

    #[test]
    fn aftermath_identifies_the_half_in_combined_text() {
        let mut card = CardDef {
            layout: crate::Layout::Split,
            abilities: vec![AbilityDef::Aftermath],
            ..CardDef::default()
        };
        assert_eq!(rules_text(&card), ["The second half has aftermath."]);
        card.layout = crate::Layout::Normal;
        assert!(rules_text(&card)[0].contains("only from your graveyard"));
    }

    fn mode(effect: Effect) -> Mode {
        Mode {
            targets: Vec::new(),
            effect,
            groups: Vec::new(),
        }
    }

    fn with_targets(targets: Vec<TargetFilter>, effect: Effect) -> Mode {
        Mode {
            targets,
            effect,
            groups: Vec::new(),
        }
    }

    fn spell(m: Mode) -> CardDef {
        CardDef {
            name: "Test Spell".into(),
            card_types: vec![CardType::Instant],
            abilities: vec![AbilityDef::Spell(Body::Effect(m))],
            ..CardDef::default()
        }
    }

    fn text(def: &CardDef) -> String {
        rules_text(def).join(" / ")
    }

    fn creature(types: &[&str]) -> Selector {
        Selector {
            types: vec![CardType::Creature],
            subtypes: types.iter().map(|s| s.to_string()).collect(),
            ..Selector::default()
        }
    }

    #[test]
    fn articles_follow_the_sound() {
        for (word, expected) in [
            ("artifact", "an artifact"),
            ("enchantment", "an enchantment"),
            ("Aura", "an Aura"),
            ("Angel", "an Angel"),
            ("Elf", "an Elf"),
            ("Ox", "an Ox"),
            ("creature", "a creature"),
            ("Human", "a Human"),
            ("Unicorn", "a Unicorn"),
            ("untapped creature", "an untapped creature"),
            ("8/8 green Beast", "an 8/8 green Beast"),
            ("1/1 white Spirit", "a 1/1 white Spirit"),
            ("X/X Construct", "an X/X Construct"),
            ("another creature", "another creature"),
        ] {
            assert_eq!(with_article(word), expected);
        }
    }

    #[test]
    fn plurals_of_creature_types_and_lands() {
        // CR 205.3m: the irregular ones.
        for (one, many) in [
            ("Elf", "Elves"),
            ("Dwarf", "Dwarves"),
            ("Wolf", "Wolves"),
            ("Werewolf", "Werewolves"),
            ("Mouse", "Mice"),
            ("Fungus", "Fungi"),
            ("Cyclops", "Cyclopes"),
            ("Sphinx", "Sphinxes"),
            ("Octopus", "Octopuses"),
            ("Ally", "Allies"),
            ("Harpy", "Harpies"),
            ("Plains", "Plains"),
            ("Eldrazi", "Eldrazi"),
            ("Sheep", "Sheep"),
            ("Fish", "Fish"),
            ("Merfolk", "Merfolk"),
            ("Treefolk", "Treefolk"),
            ("Aurochs", "Aurochs"),
            ("Djinn", "Djinn"),
            ("Goblin", "Goblins"),
            ("Time Lord", "Time Lords"),
            ("artifact", "artifacts"),
            ("Island", "Islands"),
            ("Swamp", "Swamps"),
        ] {
            assert_eq!(pluralize(one), many);
        }
    }

    #[test]
    fn numbers_in_running_text_are_words() {
        assert_eq!(num(1), "one");
        assert_eq!(num(2), "two");
        assert_eq!(num(7), "seven");
        assert_eq!(num(10), "ten");
        assert_eq!(num(11), "11");
        let def = spell(mode(Effect::Draw {
            who: PlayerRef::You,
            amount: Amount::Fixed(7),
        }));
        assert_eq!(text(&def), "Draw seven cards.");
        let def = spell(mode(Effect::Draw {
            who: PlayerRef::You,
            amount: Amount::Fixed(1),
        }));
        assert_eq!(text(&def), "Draw a card.");
        // Life and damage keep their digits.
        let def = spell(mode(Effect::GainLife {
            who: PlayerRef::You,
            amount: Amount::Fixed(3),
        }));
        assert_eq!(text(&def), "You gain 3 life.");
    }

    #[test]
    fn counter_text_distinguishes_the_source_power_from_the_recipients() {
        let describe = |what, targets| {
            let mut card = trigger_def(
                vec![CardType::Creature],
                vec![],
                Trigger::Enters(ObjFilter::This),
            );
            let AbilityDef::Triggered { body, .. } = &mut card.abilities[0] else {
                unreachable!()
            };
            *body = Body::Effect(with_targets(
                targets,
                Effect::PutCounters {
                    what,
                    kind: CounterKind::PlusOne,
                    count: Amount::SourcePower,
                },
            ));
            text(&card)
        };
        assert_eq!(
            describe(ObjRef::This, vec![]),
            "When this creature enters, put a number of +1/+1 counters equal to its power on this creature."
        );
        assert_eq!(
            describe(ObjRef::Target(0), vec![TargetFilter::Creature]),
            "When this creature enters, put a number of +1/+1 counters equal to this creature's power on target creature."
        );
    }

    #[test]
    fn counter_selectors_use_cardinal_numbers_and_agree_with_the_count() {
        let words = |min, max, plural| {
            counter_words(
                &Selector {
                    counters: vec![crate::CounterTest {
                        kind: CounterKind::CHARGE,
                        min,
                        max,
                    }],
                    ..Selector::default()
                },
                plural,
            )
        };
        assert_eq!(words(1, None, false), " with a charge counter on it");
        assert_eq!(
            words(1, Some(1), false),
            " with exactly one charge counter on it"
        );
        assert_eq!(
            words(0, Some(1), true),
            " with no more than one charge counter on them"
        );
        assert_eq!(
            words(1, Some(2), false),
            " with between one and two charge counters on it"
        );
        assert_eq!(
            words(3, Some(3), true),
            " with exactly three charge counters on them"
        );
    }

    #[test]
    fn counters_and_amounts_read_as_cards_do() {
        let counters = |count| {
            text(&spell(mode(Effect::PutCounters {
                what: ObjRef::This,
                kind: CounterKind::PlusOne,
                count,
            })))
        };
        assert_eq!(
            counters(Amount::Fixed(1)),
            "Put a +1/+1 counter on this spell."
        );
        assert_eq!(
            counters(Amount::Fixed(2)),
            "Put two +1/+1 counters on this spell."
        );
        assert_eq!(counters(Amount::X), "Put X +1/+1 counters on this spell.");
        assert_eq!(
            counters(Amount::SourcePower),
            "Put a number of +1/+1 counters equal to its power on this spell."
        );
        // "that much", "life equal to": no "gain its power life".
        let life = |amount| {
            text(&spell(mode(Effect::GainLife {
                who: PlayerRef::You,
                amount,
            })))
        };
        assert_eq!(life(Amount::TriggeringAmount), "You gain that much life.");
        assert_eq!(
            life(Amount::SourcePower),
            "You gain life equal to its power."
        );
        let draw = |amount| {
            text(&spell(mode(Effect::Draw {
                who: PlayerRef::You,
                amount,
            })))
        };
        assert_eq!(draw(Amount::TriggeringAmount), "Draw that many cards.");
        assert_eq!(
            draw(Amount::SourcePower),
            "Draw a number of cards equal to its power."
        );
        let mill = text(&spell(mode(Effect::Mill {
            who: PlayerRef::EachOpponent,
            amount: Amount::TriggeringAmount,
        })));
        assert_eq!(mill, "Each opponent mills that many cards.");
        let lose = text(&spell(mode(Effect::LoseLife {
            who: PlayerRef::You,
            amount: Amount::NotedTotal(Measure::ManaValue),
        })));
        assert_eq!(
            lose,
            "You lose life equal to the total mana value of those cards."
        );
        // "X mana … where X is X" says it once.
        let mana = text(&spell(mode(Effect::AddMana {
            who: PlayerRef::You,
            mana: crate::ManaType::Red,
            amount: Amount::X,
        })));
        assert_eq!(mana, "Add X mana of type {R}.");
    }

    #[test]
    fn selectors_use_the_right_plural() {
        let both = Selector {
            types: vec![CardType::Artifact, CardType::Enchantment],
            ..Selector::default()
        };
        assert_eq!(selector(&both, true), "artifacts or enchantments");
        assert_eq!(selector(&both, false), "artifact or enchantment");
        assert_eq!(selector(&creature(&["Elf"]), true), "Elf creatures");
        let elves = Selector {
            subtypes: vec!["Elf".into(), "Dwarf".into()],
            ..Selector::default()
        };
        assert_eq!(selector(&elves, true), "Elves or Dwarves");
        let plains = Selector {
            subtypes: vec!["Plains".into()],
            ..Selector::default()
        };
        assert_eq!(selector(&plains, true), "Plains");
        assert_eq!(selector(&plains, false), "Plains");
        let tokens = Selector {
            types: vec![CardType::Creature],
            token: Some(true),
            ..Selector::default()
        };
        assert_eq!(selector(&tokens, true), "creature tokens");
        assert_eq!(selector(&tokens, false), "creature token");
        let any_token = Selector {
            token: Some(true),
            ..Selector::default()
        };
        assert_eq!(selector(&any_token, true), "tokens");
        let flying = Selector {
            keywords: vec![Keyword::Defender],
            ..creature(&[])
        };
        assert_eq!(selector(&flying, false), "creature with defender");
    }

    #[test]
    fn each_other_creature_not_each_another() {
        let def = CardDef {
            name: "Test Lord".into(),
            card_types: vec![CardType::Creature],
            abilities: vec![AbilityDef::Replacement {
                replaces: Replaces::OtherEnters(Selector {
                    other: true,
                    controller: Who::You,
                    ..creature(&["Angel"])
                }),
                with: ReplaceWith::EntersWithCounters {
                    kind: CounterKind::PlusOne,
                    n: 1,
                },
            }],
            ..CardDef::default()
        };
        assert_eq!(
            text(&def),
            "Each other Angel creature you control enters with an additional +1/+1 counter on it."
        );
    }

    #[test]
    fn each_other_creature_in_effects() {
        let each = Selector {
            other: true,
            controller: Who::You,
            ..creature(&[])
        };
        let def = spell(mode(Effect::PutCountersAll {
            controller: None,
            by_target: false,
            what: each.clone(),
            kind: CounterKind::PlusOne,
            count: Amount::Fixed(1),
        }));
        assert_eq!(
            text(&def),
            "Put a +1/+1 counter on each other creature you control."
        );
        let def = spell(mode(Effect::DamageEach {
            each,
            amount: Amount::Fixed(2),
        }));
        assert!(
            text(&def).ends_with("to each other creature you control."),
            "{}",
            text(&def)
        );
    }

    #[test]
    fn card_lists_keep_every_bound() {
        // Imperial Recruiter: "a creature card with power 2 or less".
        let small = Selector {
            types: vec![CardType::Creature],
            power_max: Some(2),
            ..Selector::default()
        };
        assert_eq!(
            card_list(core::slice::from_ref(&small), false),
            "creature card with power 2 or less"
        );
        let tough = Selector {
            toughness_max: Some(2),
            ..small.clone()
        };
        assert_eq!(
            card_list(core::slice::from_ref(&tough), false),
            "creature card with power 2 or less and toughness 2 or less"
        );
        let both = Selector {
            power_min: Some(3),
            toughness_min: Some(4),
            ..Selector::default()
        };
        assert_eq!(
            card_list(core::slice::from_ref(&both), true),
            "cards with power 3 or greater and toughness 4 or greater"
        );
        // The same bounds on a permanent selector.
        assert_eq!(
            selector(&both, true),
            "permanents with power 3 or greater and toughness 4 or greater"
        );
        assert_eq!(
            selector(&tough, false),
            "creature with power 2 or less and toughness 2 or less"
        );
    }

    #[test]
    fn card_lists_merge_what_differs_in_one_thing() {
        let spell_with = |v: u32| Selector {
            types: vec![CardType::Creature],
            mana_value_min: Some(v),
            mana_value_max: Some(v),
            ..Selector::default()
        };
        assert_eq!(
            card_list(&[spell_with(4), spell_with(5), spell_with(6)], false),
            "creature card with mana value 4, 5 or 6"
        );
        let kind = |t| Selector {
            types: vec![t],
            ..Selector::default()
        };
        assert_eq!(
            card_list(&[kind(CardType::Creature), kind(CardType::Land)], false),
            "creature or land card"
        );
        let def = CardDef {
            name: "Test Unsealing".into(),
            card_types: vec![CardType::Enchantment],
            abilities: vec![AbilityDef::Triggered {
                when: Trigger::Cast {
                    by: Who::You,
                    types: Vec::new(),
                    spells: vec![spell_with(4), spell_with(5), spell_with(6)],
                    nth: None,
                    copies: false,
                },
                intervening_if: None,
                body: Body::Effect(mode(Effect::Draw {
                    who: PlayerRef::You,
                    amount: Amount::Fixed(1),
                })),
                once_each_turn: false,
            }],
            ..CardDef::default()
        };
        assert_eq!(
            text(&def),
            "Whenever you cast a creature spell with mana value 4, 5 or 6, draw a card."
        );
    }

    fn search(to: CardDest, shuffle: bool, reveal: bool) -> CardDef {
        spell(mode(Effect::ChooseCards {
            who: PlayerRef::You,
            from: CardZone::Library,
            cards: Vec::new(),
            count: Amount::Fixed(1),
            must: false,
            to,
            reveal,
            shuffle,
            optional: false,
            share_land_type: false,
            selection: None,
            search_also: Vec::new(),
            from_all: false,
            gain_control: false,
            by: Picker::Owner,
            shown: HandShown::No,
        }))
    }

    #[test]
    fn searching_to_the_top_shuffles_first() {
        // CR 701.24b; the engine shuffles before it places the card.
        assert_eq!(
            text(&search(CardDest::LibraryTop, true, false)),
            "Search your library for a card, then shuffle and put that card on top of your library."
        );
        assert_eq!(
            text(&search(CardDest::LibraryTop, true, true)),
            "Search your library for a card, reveal it, then shuffle and put that card on top of your library."
        );
        // To the hand, the shuffle comes after the card has left.
        assert_eq!(
            text(&search(CardDest::Hand, true, true)),
            "Search your library for a card, reveal it, put it into your hand, then shuffle."
        );
        // A search that reveals cards it puts into the graveyard does reveal them.
        assert_eq!(
            text(&search(CardDest::Graveyard, true, true)),
            "Search your library for a card, reveal it, put it into your graveyard, then shuffle."
        );
    }

    #[test]
    fn digging_names_what_it_does_with_the_card() {
        let land = Selector {
            types: vec![CardType::Land],
            ..Selector::default()
        };
        let dig = |take, reveal_taken| {
            text(&spell(mode(Effect::Dig {
                attach_equipment: false,
                note_revealed: false,
                entry_counters: None,
                who: PlayerRef::You,
                count: Amount::Fixed(4),
                reveal: true,
                take,
                cards: vec![land.clone()],
                to: CardDest::Hand,
                reveal_taken,
                rest: CardDest::Graveyard,
                rest_random: false,
            })))
        };
        assert_eq!(
            dig(Take::UpTo(1), false),
            "Reveal the top four cards of your library. Then you may put a land card from among them into your hand. Put the rest into your graveyard."
        );
        assert_eq!(
            dig(Take::Any, true),
            "Reveal the top four cards of your library. Then you may put any number of land cards from among them into your hand. Put the rest into your graveyard."
        );
    }

    #[test]
    fn a_follow_up_on_the_same_target_says_that() {
        let creature_target = vec![TargetFilter::Creature];
        let m = with_targets(
            creature_target.clone(),
            Effect::Seq(vec![
                Effect::PutCounters {
                    what: ObjRef::Target(0),
                    kind: CounterKind::PlusOne,
                    count: Amount::Fixed(1),
                },
                Effect::Untap {
                    what: ObjRef::Target(0),
                },
            ]),
        );
        assert_eq!(
            text(&spell(m)),
            "Put a +1/+1 counter on target creature. Then untap that creature."
        );
        // A player target too.
        let m = with_targets(
            vec![TargetFilter::Player],
            Effect::Seq(vec![
                Effect::Draw {
                    who: PlayerRef::Target(0),
                    amount: Amount::Fixed(2),
                },
                Effect::LoseLife {
                    who: PlayerRef::Target(0),
                    amount: Amount::Fixed(2),
                },
            ]),
        );
        assert_eq!(
            text(&spell(m)),
            "Target player draws two cards. Then that player loses 2 life."
        );
        // Two different targets that would be called the same stay "target creature".
        let m = with_targets(
            vec![TargetFilter::Creature, TargetFilter::Creature],
            Effect::Seq(vec![
                Effect::Untap {
                    what: ObjRef::Target(0),
                },
                Effect::Tap {
                    what: ObjRef::Target(1),
                },
                Effect::Untap {
                    what: ObjRef::Target(0),
                },
            ]),
        );
        assert_eq!(
            text(&spell(m)),
            "Untap target creature. Then tap target creature. Then untap target creature."
        );
    }

    #[test]
    fn one_word_target_for_several_targets() {
        let mut m = with_targets(
            vec![TargetFilter::Creature, TargetFilter::Creature],
            Effect::Together(vec![
                Effect::Destroy {
                    what: ObjRef::Target(0),
                },
                Effect::Destroy {
                    what: ObjRef::Target(1),
                },
            ]),
        );
        m.groups = vec![crate::TargetGroup {
            pair: None,
            variable: None,
            one_graveyard: false,
            division: None,
            first: 0,
            count: 2,
            min: 0,
        }];
        assert_eq!(
            text(&spell(m.clone())),
            "Destroy each of up to two target creatures."
        );
        m.groups[0].min = 2;
        assert_eq!(
            text(&spell(m.clone())),
            "Destroy each of two target creatures."
        );
        // "One to two" keeps the word "targets": they are different ones.
        m.groups[0].min = 1;
        assert_eq!(
            text(&spell(m)),
            "Destroy each of one to two targets that are creatures."
        );
    }

    #[test]
    fn a_choice_for_another_player_is_something_you_may_have_them_do() {
        let m = with_targets(
            vec![TargetFilter::Opponent],
            Effect::May(Box::new(Effect::LoseLife {
                who: PlayerRef::Target(0),
                amount: Amount::Fixed(1),
            })),
        );
        assert_eq!(text(&spell(m)), "You may have target opponent lose 1 life.");
        let m = mode(Effect::May(Box::new(Effect::LoseLife {
            who: PlayerRef::TriggeringController,
            amount: Amount::Fixed(1),
        })));
        assert_eq!(text(&spell(m)), "You may have its controller lose 1 life.");
        let m = with_targets(
            vec![TargetFilter::Creature],
            Effect::May(Box::new(Effect::Apply {
                what: ObjRef::Target(0),
                effects: vec![ContinuousEffect::ModifyPT(2, 0)],
                until_end_of_turn: true,
            })),
        );
        assert_eq!(
            text(&spell(m)),
            "You may have target creature get +2/+0 until end of turn."
        );
        // For yourself it is just "you may".
        let m = mode(Effect::May(Box::new(Effect::Draw {
            who: PlayerRef::You,
            amount: Amount::Fixed(1),
        })));
        assert_eq!(text(&spell(m)), "You may draw a card.");
    }

    #[test]
    fn nested_steps_keep_their_order_and_sentence_boundaries() {
        // The compiler also renders nested instructions to check for
        // omitted text. Exercise that recursion on a test thread.
        let mut steps = Effect::Draw {
            who: PlayerRef::You,
            amount: Amount::Fixed(1),
        };
        for n in (1..=7).rev() {
            steps = Effect::Seq(vec![
                Effect::GainLife {
                    who: PlayerRef::You,
                    amount: Amount::Fixed(n),
                },
                steps,
            ]);
        }
        assert_eq!(
            mode_text(&CardDef::default(), &mode(steps)),
            "You gain 1 life. Then you gain 2 life. Then you gain 3 life. Then you gain 4 life. \
             Then you gain 5 life. Then you gain 6 life. Then you gain 7 life. Then draw a card."
        );
    }

    #[test]
    fn modal_spells_bullet_each_mode() {
        let draw = mode(Effect::Draw {
            who: PlayerRef::You,
            amount: Amount::Fixed(1),
        });
        let gain = mode(Effect::GainLife {
            who: PlayerRef::You,
            amount: Amount::Fixed(3),
        });
        let choices = |min, max, modes| {
            text(&CardDef {
                name: "Test Charm".into(),
                card_types: vec![CardType::Instant],
                abilities: vec![AbilityDef::Spell(Body::Modal {
                    repeat: false,
                    pawprints: Vec::new(),
                    min,
                    max,
                    modes,
                    more: None,
                    restriction: None,
                    mode_costs: Vec::new(),
                    escalate: None,
                    escalate_action: None,
                })],
                ..CardDef::default()
            })
        };
        let modal = |min, max| choices(min, max, vec![draw.clone(), gain.clone()]);
        assert_eq!(
            modal(1, 1),
            "Choose one — • Draw a card. • You gain 3 life."
        );
        assert_eq!(
            modal(2, 2),
            "Choose two — • Draw a card. • You gain 3 life."
        );
        assert_eq!(
            modal(1, 2),
            "Choose one or both — • Draw a card. • You gain 3 life."
        );
        assert_eq!(
            modal(0, 2),
            "Choose any number — • Draw a card. • You gain 3 life."
        );
        let life = mode(Effect::GainLife {
            who: PlayerRef::You,
            amount: Amount::Fixed(1),
        });
        assert_eq!(
            choices(0, 2, vec![draw, gain, life]),
            "Choose up to two — • Draw a card. • You gain 3 life. • You gain 1 life."
        );
    }

    fn token(name: &str, key: &str) -> CardDef {
        CardDef {
            name: name.into(),
            key: Some(key.into()),
            token: true,
            ..CardDef::default()
        }
    }

    #[test]
    fn tokens_are_described_by_their_definition() {
        let treasure = CardDef {
            card_types: vec![CardType::Artifact],
            creature_types: vec!["Treasure".into()],
            abilities: vec![AbilityDef::Mana {
                instant_speed: false,
                once_each_turn: false,
                cost: Cost {
                    tap: true,
                    sacrifice_self: true,
                    ..Cost::default()
                },
                produce: ManaProduce::AnyColor,
                only_if: None,
                spend: None,
                then: None,
                riders: Default::default(),
            }],
            ..token("Treasure Token", "c_a_treasure_sac")
        };
        let spawn = CardDef {
            card_types: vec![CardType::Creature],
            creature_types: vec!["Eldrazi".into(), "Spawn".into()],
            power: Some(0),
            toughness: Some(1),
            colors: Some(Vec::new()),
            abilities: vec![AbilityDef::Mana {
                instant_speed: false,
                once_each_turn: false,
                cost: Cost {
                    sacrifice_self: true,
                    ..Cost::default()
                },
                produce: ManaProduce::One(crate::ManaType::Colorless),
                only_if: None,
                spend: None,
                then: None,
                riders: Default::default(),
            }],
            ..token("Eldrazi Spawn Token", "c_0_1_eldrazi_spawn_sac")
        };
        let spirit = CardDef {
            card_types: vec![CardType::Creature],
            creature_types: vec!["Spirit".into()],
            power: Some(1),
            toughness: Some(1),
            colors: Some(vec![Color::White]),
            keywords: vec![Keyword::Flying],
            ..token("Spirit Token", "w_1_1_spirit_flying")
        };
        let dryad = CardDef {
            card_types: vec![CardType::Creature, CardType::Land],
            land_types: vec![crate::BasicLandType::Forest],
            creature_types: vec!["Dryad".into()],
            power: Some(1),
            toughness: Some(1),
            colors: Some(vec![Color::Green]),
            ..token("Forest Dryad Token", "g_1_1_forest_dryad")
        };
        let defs = [treasure, spawn, spirit, dryad];
        let lookup = |key: &str| defs.iter().find(|d| d.key.as_deref() == Some(key));
        let make = |key: &str, count| {
            let def = spell(mode(Effect::CreateToken {
                token: key.to_string(),
                count,
                who: PlayerRef::You,
            }));
            (text(&def), rules_text_in(&def, &lookup).join(" / "))
        };
        // Without definitions the key is all there is to say.
        let (bare, _) = make("c_a_treasure_sac", Amount::Fixed(1));
        assert_eq!(bare, "Create a c_a_treasure_sac token.");
        // A predefined token comes with Oracle's reminder, from its own abilities.
        assert_eq!(
            make("c_a_treasure_sac", Amount::Fixed(1)).1,
            "Create a Treasure token (It's an artifact with \"{T}, Sacrifice this token: Add one mana of any color.\")."
        );
        assert_eq!(
            make("c_a_treasure_sac", Amount::Fixed(3)).1,
            "Create three Treasure tokens (They're artifacts with \"{T}, Sacrifice this token: Add one mana of any color.\")."
        );
        // ... the first time only.
        let twice = spell(Mode {
            targets: Vec::new(),
            effect: Effect::Seq(vec![
                Effect::CreateToken {
                    token: "c_a_treasure_sac".into(),
                    count: Amount::Fixed(1),
                    who: PlayerRef::You,
                },
                Effect::CreateToken {
                    token: "c_a_treasure_sac".into(),
                    count: Amount::Fixed(1),
                    who: PlayerRef::You,
                },
            ]),
            groups: Vec::new(),
        });
        assert_eq!(
            rules_text_in(&twice, &lookup).join(" / "),
            "Create a Treasure token (It's an artifact with \"{T}, Sacrifice this token: Add one mana of any color.\"). Then create a Treasure token."
        );
        assert_eq!(
            make("c_0_1_eldrazi_spawn_sac", Amount::Fixed(1)).1,
            "Create a 0/1 colorless Eldrazi Spawn creature token with \"Sacrifice this token: Add {C}.\""
        );
        assert_eq!(
            make("w_1_1_spirit_flying", Amount::Fixed(2)).1,
            "Create two 1/1 white Spirit creature tokens with flying."
        );
        assert_eq!(
            make("w_1_1_spirit_flying", Amount::X).1,
            "Create X 1/1 white Spirit creature tokens with flying."
        );
        assert_eq!(
            make("w_1_1_spirit_flying", Amount::SourcePower).1,
            "Create a number of 1/1 white Spirit creature tokens with flying equal to its power."
        );
        // Land types are part of the name.
        assert_eq!(
            make("g_1_1_forest_dryad", Amount::Fixed(1)).1,
            "Create a 1/1 green Forest Dryad land creature token named Dryad."
                .replace(" named Dryad", "")
        );
    }

    #[test]
    fn devoid_is_said() {
        let def = CardDef {
            name: "Test Eldrazi".into(),
            mana_cost: crate::ManaCost::parse("{2}{U}").ok(),
            card_types: vec![CardType::Creature],
            colors: Some(Vec::new()),
            keywords: vec![Keyword::Flying],
            ..CardDef::default()
        };
        assert_eq!(rules_text(&def), ["Devoid", "Flying"]);
        // A token with no colors is just colorless.
        let spawn = CardDef {
            colors: Some(Vec::new()),
            token: true,
            ..CardDef::default()
        };
        assert!(rules_text(&spawn).is_empty());
    }

    fn trigger_def(card_types: Vec<CardType>, creature_types: Vec<&str>, when: Trigger) -> CardDef {
        CardDef {
            name: "Test Card".into(),
            card_types,
            creature_types: creature_types.into_iter().map(String::from).collect(),
            abilities: vec![AbilityDef::Triggered {
                when,
                intervening_if: None,
                body: Body::Effect(mode(Effect::Draw {
                    who: PlayerRef::You,
                    amount: Amount::Fixed(1),
                })),
                once_each_turn: false,
            }],
            ..CardDef::default()
        }
    }

    #[test]
    fn when_for_its_own_entering_and_the_card_by_its_type() {
        let c = |t, subtypes| trigger_def(t, subtypes, Trigger::Enters(ObjFilter::This));
        assert_eq!(
            text(&c(vec![CardType::Creature], vec![])),
            "When this creature enters, draw a card."
        );
        assert_eq!(
            text(&c(vec![CardType::Land], vec![])),
            "When this land enters, draw a card."
        );
        assert_eq!(
            text(&c(vec![CardType::Artifact], vec![])),
            "When this artifact enters, draw a card."
        );
        assert_eq!(
            text(&c(vec![CardType::Enchantment], vec!["Aura"])),
            "When this Aura enters, draw a card."
        );
        assert_eq!(
            text(&c(vec![CardType::Artifact], vec!["Equipment"])),
            "When this Equipment enters, draw a card."
        );
        // Two permanent types and no creature: no single word.
        assert_eq!(
            text(&c(vec![CardType::Artifact, CardType::Land], vec![])),
            "When this permanent enters, draw a card."
        );
        // Others entering are "whenever".
        let other = trigger_def(
            vec![CardType::Creature],
            vec![],
            Trigger::Enters(ObjFilter::Matching(creature(&[]))),
        );
        assert_eq!(text(&other), "Whenever a creature enters, draw a card.");
        // Entering or dying: once each; entering or attacking: any number of times.
        let both = trigger_def(
            vec![CardType::Creature],
            vec![],
            Trigger::Any(vec![
                Trigger::Enters(ObjFilter::This),
                Trigger::Dies(ObjFilter::This),
            ]),
        );
        assert_eq!(
            text(&both),
            "When this creature enters or dies, draw a card."
        );
        let attacks = trigger_def(
            vec![CardType::Creature],
            vec![],
            Trigger::Any(vec![
                Trigger::Enters(ObjFilter::This),
                Trigger::Attacks(ObjFilter::This),
            ]),
        );
        assert_eq!(
            text(&attacks),
            "Whenever this creature enters or attacks, draw a card."
        );
        // Only creatures "die".
        let artifact = trigger_def(
            vec![CardType::Artifact],
            vec![],
            Trigger::Dies(ObjFilter::This),
        );
        assert_eq!(
            text(&artifact),
            "When this artifact is put into a graveyard from the battlefield, draw a card."
        );
        // A spell is "this spell".
        let m = mode(Effect::SacrificeThis);
        assert_eq!(text(&spell(m)), "Sacrifice this spell.");
    }

    #[test]
    fn the_second_card_each_turn() {
        let def = trigger_def(
            vec![CardType::Creature],
            vec![],
            Trigger::Draws {
                who: Who::You,
                nth: Some(2),
            },
        );
        assert_eq!(
            text(&def),
            "Whenever you draw your second card each turn, draw a card."
        );
        let def = trigger_def(
            vec![CardType::Creature],
            vec![],
            Trigger::Draws {
                who: Who::Opponent,
                nth: Some(3),
            },
        );
        assert_eq!(
            text(&def),
            "Whenever an opponent draws their third card each turn, draw a card."
        );
    }

    #[test]
    fn a_land_that_enters_tapped_counts_the_other_lands() {
        let lands = |n| Condition::ControlAtMost {
            what: Selector {
                types: vec![CardType::Land],
                controller: Who::You,
                ..Selector::default()
            },
            at_most: n,
        };
        let def = CardDef {
            name: "Test Fastland".into(),
            card_types: vec![CardType::Land],
            abilities: vec![AbilityDef::Replacement {
                replaces: Replaces::ThisEnters,
                with: ReplaceWith::EntersTappedUnless(lands(2)),
            }],
            ..CardDef::default()
        };
        assert_eq!(
            text(&def),
            "This land enters tapped unless you control two or fewer other lands."
        );
        // Basic lands are not "other" lands: the battle lands do not say so.
        let basics = Condition::Control {
            what: Selector {
                types: vec![CardType::Land],
                supertypes: vec![crate::Supertype::Basic],
                controller: Who::You,
                ..Selector::default()
            },
            at_least: 2,
        };
        let def = CardDef {
            abilities: vec![AbilityDef::Replacement {
                replaces: Replaces::ThisEnters,
                with: ReplaceWith::EntersTappedUnless(basics),
            }],
            ..def
        };
        assert_eq!(
            text(&def),
            "This land enters tapped unless you control two or more basic lands."
        );
    }

    #[test]
    fn what_a_land_does_as_it_enters_comes_first() {
        let def = CardDef {
            name: "Test Gate".into(),
            card_types: vec![CardType::Land],
            abilities: vec![
                AbilityDef::Mana {
                    instant_speed: false,
                    once_each_turn: false,
                    cost: Cost {
                        tap: true,
                        ..Cost::default()
                    },
                    produce: ManaProduce::One(crate::ManaType::Green),
                    only_if: None,
                    spend: None,
                    then: None,
                    riders: Default::default(),
                },
                AbilityDef::Replacement {
                    replaces: Replaces::ThisEnters,
                    with: ReplaceWith::EntersTapped,
                },
            ],
            ..CardDef::default()
        };
        assert_eq!(
            rules_text(&def),
            ["This land enters tapped.", "{T}: Add {G}."]
        );
    }

    #[test]
    fn a_creature_that_sometimes_is_none_does_not_say_creature() {
        let def = CardDef {
            name: "Test God".into(),
            card_types: vec![CardType::Enchantment, CardType::Creature],
            abilities: vec![AbilityDef::Static {
                affected: Affected::This,
                effects: vec![ContinuousEffect::RemoveTypes(vec![CardType::Creature])],
                only_if: None,
            }],
            ..CardDef::default()
        };
        assert_eq!(text(&def), "This enchantment isn't a creature.");
    }

    #[test]
    fn an_ability_given_to_others_is_not_about_the_card_that_gives_it() {
        let ping = AbilityDef::Spell(Body::Effect(with_targets(
            vec![TargetFilter::AnyTarget],
            Effect::DealDamage {
                to: TargetRef::Target(0),
                amount: Amount::Fixed(1),
                by: DamageBy::This,
            },
        )));
        let aura = CardDef {
            name: "Test Aura".into(),
            card_types: vec![CardType::Enchantment],
            creature_types: vec!["Aura".into()],
            abilities: vec![ping.clone()],
            granted: vec![ping.clone()],
            ..CardDef::default()
        };
        // On the Aura itself it is the Aura; as the Aura gives it, it is whatever has it.
        let given = CardDef {
            abilities: Vec::new(),
            ..aura.clone()
        };
        assert_eq!(
            ability_text(&given, &given.granted[0]),
            "This permanent deals 1 damage to any target."
        );
        assert_eq!(
            ability_text(&aura, &aura.abilities[0]),
            "This Aura deals 1 damage to any target."
        );
    }

    #[test]
    fn equipment_and_other_subtypes_with_the_same_plural() {
        assert_eq!(pluralize("Equipment"), "Equipment");
        let dwarves = Selector {
            subtypes: vec!["Dwarf".into(), "Equipment".into()],
            ..Selector::default()
        };
        assert_eq!(selector(&dwarves, true), "Dwarves or Equipment");
    }

    #[test]
    fn a_whole_optional_sequence_starts_with_who_does_the_first_thing() {
        // Ob Nixilis: "you may have target player lose 3 life. If you do, put …".
        let m = with_targets(
            vec![TargetFilter::Player],
            Effect::May(Box::new(Effect::IfDone {
                first: Box::new(Effect::LoseLife {
                    who: PlayerRef::Target(0),
                    amount: Amount::Fixed(3),
                }),
                then: Box::new(Effect::PutCounters {
                    what: ObjRef::This,
                    kind: CounterKind::PlusOne,
                    count: Amount::Fixed(3),
                }),
            })),
        );
        assert_eq!(
            text(&spell(m)),
            "You may have target player lose 3 life. If you do, put three +1/+1 counters on this spell."
        );
    }

    #[test]
    fn shuffling_and_drawing_up_to_and_looking_at_the_top() {
        let text_of = |e| text(&spell(mode(e)));
        assert_eq!(
            text_of(Effect::Shuffle {
                who: PlayerRef::You
            }),
            "Shuffle your library."
        );
        assert_eq!(
            text_of(Effect::DrawUpTo {
                who: PlayerRef::You,
                amount: Amount::Fixed(2)
            }),
            "You may draw up to two cards."
        );
        assert_eq!(
            text_of(Effect::DrawUpTo {
                who: PlayerRef::You,
                amount: Amount::Fixed(1)
            }),
            "You may draw up to one card."
        );
        let look = |count| {
            text_of(Effect::Dig {
                attach_equipment: false,
                note_revealed: false,
                entry_counters: None,
                who: PlayerRef::You,
                count,
                reveal: false,
                take: Take::Exactly(0),
                cards: Vec::new(),
                to: CardDest::Hand,
                reveal_taken: false,
                rest: CardDest::LibraryTop,
                rest_random: false,
            })
        };
        assert_eq!(
            look(Amount::Fixed(3)),
            "Look at the top three cards of your library, then put them back in any order."
        );
        assert_eq!(
            look(Amount::Fixed(1)),
            "Look at the top card of your library."
        );
    }

    #[test]
    fn a_delayed_trigger_says_when_and_what_much() {
        let delayed = AbilityDef::Triggered {
            when: Trigger::BeginningOf {
                step: TriggerStep::Upkeep,
                whose: Who::Any,
            },
            intervening_if: None,
            body: Body::Effect(mode(Effect::Draw {
                who: PlayerRef::You,
                amount: Amount::Fixed(1),
            })),
            once_each_turn: false,
        };
        let def = CardDef {
            name: "Test Delay".into(),
            card_types: vec![CardType::Instant],
            abilities: vec![AbilityDef::Spell(Body::Effect(mode(
                Effect::DelayedTrigger {
                    ability: 0,
                    window: DelayWindow::NextTurn,
                    player: None,
                    amount: None,
                    objects: None,
                    one: false,
                    every_time: false,
                },
            )))],
            granted: vec![delayed],
            ..CardDef::default()
        };
        assert_eq!(
            text(&def),
            "At the beginning of the next turn's upkeep, draw a card."
        );
    }

    #[test]
    fn a_search_for_cards_that_share_a_land_type() {
        let basic = Selector {
            types: vec![CardType::Land],
            supertypes: vec![crate::Supertype::Basic],
            ..Selector::default()
        };
        let def = spell(mode(Effect::ChooseCards {
            who: PlayerRef::You,
            from: CardZone::Library,
            cards: vec![basic],
            count: Amount::Fixed(2),
            must: false,
            to: CardDest::Battlefield { tapped: true },
            reveal: false,
            shuffle: true,
            optional: false,
            share_land_type: true,
            selection: None,
            search_also: Vec::new(),
            from_all: false,
            gain_control: false,
            by: Picker::Owner,
            shown: HandShown::No,
        }));
        assert_eq!(
            text(&def),
            "Search your library for up to two basic land cards that share a land type, put them onto the battlefield tapped, then shuffle."
        );
    }

    // D-098. CR 700.4 (2026-11-06): "The term dies means 'is put into a graveyard from the
    // battlefield.'" Oracle text says "dies" only of creatures and the long form of every
    // other permanent; the two are the same event, so only the wording differs.
    #[test]
    fn only_creatures_are_said_to_die() {
        let dies = |s: Selector| {
            text(&trigger_def(
                vec![CardType::Land],
                vec![],
                Trigger::Dies(ObjFilter::Matching(s)),
            ))
        };
        let artifact = Selector {
            types: vec![CardType::Artifact],
            ..Selector::default()
        };
        assert_eq!(
            dies(artifact),
            "Whenever an artifact is put into a graveyard from the battlefield, draw a card."
        );
        let food = Selector {
            subtypes: vec!["Food".into()],
            ..Selector::default()
        };
        assert_eq!(
            dies(food),
            "Whenever a Food is put into a graveyard from the battlefield, draw a card."
        );
        let any = Selector {
            other: true,
            controller: Who::Opponent,
            ..Selector::default()
        };
        assert!(dies(any).ends_with("is put into a graveyard from the battlefield, draw a card."));
        assert_eq!(
            dies(creature(&[])),
            "Whenever a creature dies, draw a card."
        );
        let elf = Selector {
            subtypes: vec!["Elf".into()],
            ..Selector::default()
        };
        assert_eq!(dies(elf), "Whenever an Elf dies, draw a card.");
        // This card itself is told by what it is.
        let this = |ty| {
            text(&trigger_def(
                vec![ty],
                vec![],
                Trigger::Dies(ObjFilter::This),
            ))
        };
        assert_eq!(
            this(CardType::Artifact),
            "When this artifact is put into a graveyard from the battlefield, draw a card."
        );
        assert_eq!(
            this(CardType::Creature),
            "When this creature dies, draw a card."
        );
    }

    // An Equipment equips only creatures (CR 301.5c), so its host is "equipped creature".
    #[test]
    fn an_equipment_or_aura_names_its_host() {
        let host =
            |types: Vec<CardType>, creature_types: Vec<&str>, enchant: Option<TargetFilter>| {
                let mut def = trigger_def(types, creature_types, Trigger::Dies(ObjFilter::Host));
                def.abilities.extend(enchant.map(AbilityDef::Enchant));
                text(&def)
            };
        assert_eq!(
            host(vec![CardType::Artifact], vec!["Equipment"], None),
            "Whenever equipped creature dies, draw a card."
        );
        assert_eq!(
            host(
                vec![CardType::Enchantment],
                vec!["Aura"],
                Some(TargetFilter::Creature)
            ),
            "Whenever enchanted creature dies, draw a card. / Enchant creature"
        );
        let land = Selector {
            types: vec![CardType::Land],
            ..Selector::default()
        };
        assert_eq!(
            host(
                vec![CardType::Enchantment],
                vec!["Aura"],
                Some(TargetFilter::Permanent(vec![land]))
            ),
            "Whenever enchanted land is put into a graveyard from the battlefield, draw a card. / Enchant land"
        );
    }

    // The cards that go to a library are put there in an order their player chooses
    // (CR 401.4) unless the card says "random".
    #[test]
    fn the_rest_of_a_dig_says_its_order() {
        let dig = |rest_random, rest, count| {
            text(&spell(mode(Effect::Dig {
                attach_equipment: false,
                note_revealed: false,
                entry_counters: None,
                who: PlayerRef::You,
                count,
                reveal: false,
                take: Take::UpTo(1),
                cards: Vec::new(),
                to: CardDest::Hand,
                reveal_taken: false,
                rest,
                rest_random,
            })))
        };
        let three = Amount::Fixed(3);
        assert_eq!(
            dig(false, CardDest::LibraryBottom, three.clone()),
            "Look at the top three cards of your library. Then you may put a card from among them into your hand. Put the rest on the bottom of your library in any order."
        );
        assert_eq!(
            dig(true, CardDest::LibraryBottom, three.clone()),
            "Look at the top three cards of your library. Then you may put a card from among them into your hand. Put the rest on the bottom of your library in a random order."
        );
        assert!(!dig(false, CardDest::Graveyard, three).contains("order"));
        // Nothing to order among one card.
        assert!(!dig(false, CardDest::LibraryBottom, Amount::Fixed(1)).contains("order"));
    }

    // One card exiled, one copy of it: "that card", not "those cards".
    #[test]
    fn a_copy_of_one_noted_card_says_that_card() {
        let copy = |first: Effect| {
            text(&spell(with_targets(
                vec![TargetFilter::Creature],
                Effect::Seq(vec![
                    Effect::Note(Box::new(first)),
                    Effect::CopyPermanent {
                        what: CopyWhat::Obj(ObjRef::Noted),
                        count: Amount::Fixed(1),
                        except: Vec::new(),
                        gains: Vec::new(),
                        tapped: false,
                        attacking: false,
                    },
                ]),
            )))
        };
        let one = copy(Effect::Exile {
            what: ObjRef::Target(0),
        });
        assert!(one.contains("a copy of that card"), "{one}");
        assert!(!one.contains("those cards"), "{one}");
        let several = copy(Effect::DestroyAll(Selector::default()));
        assert!(several.contains("a copy of those cards"), "{several}");
    }

    // An amount that is a phrase is not a number before a noun.
    #[test]
    fn choosing_as_many_cards_as_were_noted() {
        let t = text(&spell(mode(Effect::Seq(vec![
            Effect::Note(Box::new(Effect::Draw {
                who: PlayerRef::You,
                amount: Amount::Fixed(2),
            })),
            Effect::ChooseCards {
                who: PlayerRef::You,
                from: CardZone::Graveyard,
                cards: Vec::new(),
                count: Amount::Noted(Vec::new()),
                must: true,
                to: CardDest::Hand,
                reveal: false,
                shuffle: false,
                optional: false,
                share_land_type: false,
                selection: None,
                search_also: Vec::new(),
                from_all: false,
                gain_control: false,
                by: Picker::Owner,
                shown: HandShown::No,
            },
        ]))));
        assert!(t.contains("a number of cards"), "{t}");
        assert!(t.contains("equal to the number of those cards"), "{t}");
        assert!(!t.contains("cards cards"), "{t}");
    }
}
