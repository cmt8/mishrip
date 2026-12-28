//! Compares the collector boosters of 2024 with what Wizards published about them.

use std::collections::HashSet;

use mishrip_core::{
    Card,
    Finish::{self, *},
    Rarity::{self, *},
};

use super::{check_contents, in_100_packs};
use crate::{agrees, percent, product, sheet};

/// <https://magic.wizards.com/en/news/feature/collecting-ravnica-remastered>
#[test]
fn ravnica_remastered_matches_the_published_list() {
    // The page has lines of their own for the retro frame cards that are only in this booster.
    // Here they are added to the others, and the next test looks at them one by one.
    check_contents("rvr-collector", |slot| match slot {
        ("Foil token", 1) => &[("Token", Extra, Foil, 0, "")],
        ("Foil Booster Fun", 1) => &[
            ("Retro frame", Rare, Foil, 51 + 7, "65.8"),
            ("Retro frame", Mythic, Foil, 13 + 3, "7.4"),
            ("Borderless anime", Rare, Foil, 17, "13.4"),
            ("Borderless anime planeswalker", Mythic, Foil, 2, "1.4"),
            ("Borderless anime", Mythic, Foil, 11, "4.0"),
            ("Borderless shock land", Rare, Foil, 10, "7.0"),
            ("Serialized retro frame", Rare, DoubleRainbow, 0, ""),
            ("Serialized retro frame", Mythic, DoubleRainbow, 0, ""),
        ],
        ("Borderless rare or mythic", 1) => &[
            // The page has 32 of these here and 17 in foil. Only 17 exist.
            ("Borderless anime", Rare, Nonfoil, 17, "52.0"),
            ("Borderless anime planeswalker", Mythic, Nonfoil, 2, "5.5"),
            ("Borderless anime", Mythic, Nonfoil, 11, "15.0"),
            ("Borderless shock land", Rare, Nonfoil, 10, "27.5"),
        ],
        ("Retro frame rare or mythic", 1) => &[
            ("Retro frame", Rare, Nonfoil, 51 + 7, "89.7"),
            ("Retro frame", Mythic, Nonfoil, 13 + 3, "10.3"),
        ],
        ("Foil rare or mythic", 1) => {
            &[("", Rare, Foil, 60, "88.0"), ("", Mythic, Foil, 20, "12.0")]
        }
        ("Foil retro frame common or uncommon", 1) => &[
            ("Retro frame", Common, Foil, 24 + 1, "58.14"),
            ("Retro frame", Uncommon, Foil, 26 + 10, "41.86"),
        ],
        ("Retro frame commons or uncommons", 2) => &[
            ("Retro frame", Common, Nonfoil, 24 + 1, "58.14"),
            ("Retro frame", Uncommon, Nonfoil, 26 + 10, "41.86"),
        ],
        ("Foil land or artifact", 1) => &[
            ("", Common, Foil, 10, "58"),
            ("", Uncommon, Foil, 10, "33"),
            ("", Rare, Foil, 11, "9"),
        ],
        ("Foil uncommons", 3) => &[("", Uncommon, Foil, 80, "")],
        ("Foil commons", 4) => &[("", Common, Foil, 100, "")],
        _ => &[],
    });
}

/// The same page has 21 retro frame cards that are only in this booster, with percentages of
/// their own, and one percentage for all serialized cards.
#[test]
fn ravnica_remastered_exclusives_are_as_frequent_as_published() {
    let booster = product("rvr-collector");
    // How many cards a slot has from a range of numbers, and how often one of them is in it.
    let found = |label: &str, rarity: Option<Rarity>, numbers: std::ops::RangeInclusive<u32>| {
        let slot = booster.slots.iter().find(|slot| slot.label == label);
        let slot = slot.unwrap();
        let mut cards = HashSet::new();
        let mut chance = 0.0;
        for draw in &slot.draws {
            let positions = &booster.sheets[draw.sheet].positions;
            for &card in positions {
                let (id, card) = (card, &booster.cards[card]);
                let number = card.number.trim_end_matches('z').parse();
                let serialized = card.number.ends_with('z') != rarity.is_none();
                if serialized || rarity.is_some_and(|rarity| rarity != card.rarity) {
                    continue;
                }
                if numbers.contains(&number.unwrap()) {
                    cards.insert(id);
                    chance += draw.weight / slot.total_weight() / positions.len() as f64;
                }
            }
        }
        (cards.len(), chance * 100.0)
    };

    // First the cards that Draft Boosters have as well, then the others.
    let lines = [
        ("Foil Booster Fun", Rare, [(51, "55.2"), (7, "10.6")]),
        ("Foil Booster Fun", Mythic, [(13, "5.3"), (3, "2.1")]),
        (
            "Retro frame rare or mythic",
            Rare,
            [(51, "76.1"), (7, "13.6")],
        ),
        (
            "Retro frame rare or mythic",
            Mythic,
            [(13, "7.3"), (3, "3.0")],
        ),
        (
            "Foil retro frame common or uncommon",
            Common,
            [(24, "55.81"), (1, "2.33")],
        ),
        (
            "Foil retro frame common or uncommon",
            Uncommon,
            [(26, "30.23"), (10, "11.63")],
        ),
        (
            "Retro frame commons or uncommons",
            Common,
            [(24, "55.81"), (1, "2.33")],
        ),
        (
            "Retro frame commons or uncommons",
            Uncommon,
            [(26, "30.23"), (10, "11.63")],
        ),
    ];
    for (label, rarity, published) in lines {
        for (numbers, (cards, figure)) in [302..=415, 446..=466].into_iter().zip(published) {
            let (count, chance) = found(label, Some(rarity), numbers);
            assert_eq!(count, cards, "{label}, {rarity:?}");
            assert!(
                agrees(chance, figure),
                "{label}, {rarity:?}: {chance:.3}%, published {figure}%"
            );
        }
    }

    let (count, chance) = found("Foil Booster Fun", None, 302..=415);
    assert_eq!(count, 64);
    assert!(agrees(chance, "1.0"), "serialized: {chance:.3}%");
}

/// Wizards says that a card with several versions "will appear less often in a specific slot".
/// Its percentages come out right if each special version, retro frame or borderless, halves the
/// share of the others: <https://magic.wizards.com/en/news/feature/collecting-ravnica-remastered>
#[test]
fn more_versions_make_a_ravnica_remastered_card_scarcer_in_each_slot() {
    let booster = product("rvr-collector");
    let versions = |card: &Card| {
        let same = |other: &&Card| other.name == card.name;
        let names: Vec<_> = booster.cards.iter().filter(same).collect();
        let has = |start: &str| names.iter().any(|other| other.treatment.starts_with(start));
        i32::from(has("Retro frame")) + i32::from(has("Borderless"))
    };
    for name in [
        "rare or mythic",
        "retro rare",
        "retro mythic",
        "anime rare",
        "anime mythic",
    ] {
        let cards = sheet(&booster, name);
        // Rares have twice the copies of mythics.
        let share = |card: &Card| {
            let copies = cards.iter().filter(|other| other.number == card.number);
            let rarity = if card.rarity == Rare { 2.0 } else { 1.0 };
            copies.count() as f64 / rarity * 2_f64.powi(versions(card))
        };
        let usual = share(cards[0]);
        for card in &cards {
            assert_eq!(share(card), usual, "{name}: {}", card.name);
        }
    }
}

/// <https://magic.wizards.com/en/news/feature/collecting-murders-at-karlov-manor>
#[test]
fn murders_at_karlov_manor_matches_the_published_list() {
    // The page does not mention the puzzle versions, which ten cards have. It has lines of their
    // own for guild leaders on a dossier and for Ransom Note. Here those are added to the others,
    // and the next test looks at them one by one.
    check_contents("mkm-collector", |slot| match slot {
        ("Foil token", 1) => &[("Token", Extra, Foil, 0, "")],
        ("Foil commons", 4) => &[
            ("", Common, Foil, 81, ""),
            ("Puzzle version", Common, Foil, 0, ""),
        ],
        ("Foil uncommons", 3) => &[
            ("", Uncommon, Foil, 100, ""),
            ("Puzzle version", Uncommon, Foil, 0, ""),
        ],
        ("Foil full-art land", 1) => &[("Full-art land", Land, Foil, 5, "")],
        ("Booster Fun common or uncommon", 1) => &[
            ("Magnified", Common, Nonfoil, 11, "62.3"),
            ("Magnified", Uncommon, Nonfoil, 10, ""),
            ("Dossier", Uncommon, Nonfoil, 10, ""),
        ],
        ("Foil Booster Fun common or uncommon", 1) => &[
            ("Magnified", Common, Foil, 11, "62.3"),
            ("Magnified", Uncommon, Foil, 10, ""),
            ("Dossier", Uncommon, Foil, 10, ""),
        ],
        ("Foil rare or mythic", 1) => &[
            ("", Rare, Foil, 60 + 10, ""),
            ("Puzzle version", Rare, Foil, 0, ""),
            ("", Mythic, Foil, 20, "12.5"),
        ],
        ("Extended-art rare or mythic", 1) => &[
            ("Extended art", Rare, Nonfoil, 29, "93.55"),
            ("Extended art", Mythic, Nonfoil, 4, "6.45"),
        ],
        ("Commander rare or mythic", 1) => &[
            ("Extended art", Rare, Nonfoil, 35 + 4, "82.57"),
            ("Extended art", Mythic, Nonfoil, 8, "8.93"),
            ("Extended art", Mythic, Foil, 8, "8.5"),
        ],
        ("Booster Fun", 1) => &[
            ("Magnified", Rare, Nonfoil, 8, "18.18"),
            ("Magnified", Mythic, Nonfoil, 1, "1.14"),
            ("Ravnica City", Rare, Nonfoil, 4, "4.55"),
            ("Ravnica City", Mythic, Nonfoil, 3, "1.7"),
            ("Dossier", Rare, Nonfoil, 13 + 4, "34.09"),
            ("Dossier", Mythic, Nonfoil, 11 + 3, "14.2"),
            ("Borderless", Rare, Nonfoil, 11, "25.0"),
            ("Borderless", Mythic, Nonfoil, 1, "1.14"),
        ],
        ("Foil Booster Fun", 1) => &[
            ("Serialized Ravnica City", Rare, DoubleRainbow, 4, "<1"),
            ("Serialized Ravnica City", Mythic, DoubleRainbow, 3, "<1"),
            ("Dossier", Mythic, InvisibleInk, 14, "8.4"),
            ("Magnified", Rare, Foil, 8, "9.5"),
            ("Magnified", Mythic, Foil, 1, "0.6"),
            ("Ravnica City", Rare, Foil, 4, "2.4"),
            ("Ravnica City", Mythic, Foil, 3, "0.9"),
            ("Dossier", Rare, Foil, 13 + 4, "17.8"),
            ("Dossier", Mythic, Foil, 11 + 3, "7.4"),
            ("Borderless", Rare, Foil, 11, "13.1"),
            ("Borderless", Mythic, Foil, 1, "0.6"),
            ("Special Guest", Mythic, Foil, 10, "3.0"),
            ("Extended art", Rare, Foil, 29, "33.3"),
            ("Extended art", Mythic, Foil, 4, "3.0"),
        ],
        _ => &[],
    });
}

/// The lines of the same page that a treatment and a rarity cannot tell apart.
#[test]
fn murders_at_karlov_manor_groups_are_as_frequent_as_published() {
    let booster = product("mkm-collector");
    let dual_lands = [
        "Commercial District",
        "Elegant Parlor",
        "Hedge Maze",
        "Lush Portico",
        "Meticulous Archive",
        "Raucous Theater",
        "Shadowy Backstreet",
        "Thundering Falls",
        "Undercity Sewers",
        "Underground Mortuary",
    ];
    // Guild leaders that are in the Ravnica City treatment as well.
    let leaders: HashSet<&str> = {
        let cards = booster.cards.iter();
        let city = cards.filter(|card| card.treatment == "Ravnica City");
        city.map(|card| card.name.as_str()).collect()
    };
    assert_eq!(leaders.len(), 7);

    // How many cards of a kind a slot has, and how often one of them is in it.
    let found = |label: &str, finish: Finish, wanted: &dyn Fn(&Card) -> bool| {
        let slot = booster.slots.iter().find(|slot| slot.label == label);
        let slot = slot.unwrap();
        let mut cards = HashSet::new();
        let mut chance = 0.0;
        for draw in slot.draws.iter().filter(|draw| draw.finish == finish) {
            let positions = &booster.sheets[draw.sheet].positions;
            for card in positions.iter().map(|&card| &booster.cards[card]) {
                if wanted(card) {
                    cards.insert(card.number.as_str());
                    chance += draw.weight / slot.total_weight() / positions.len() as f64;
                }
            }
        }
        (cards.len(), chance * 100.0)
    };
    let dossier = |rarity: Rarity, leader: bool| {
        let leaders = &leaders;
        move |card: &Card| {
            let is_leader = leaders.contains(card.name.as_str());
            card.treatment == "Dossier" && card.rarity == rarity && is_leader == leader
        }
    };
    let is_dual = |card: &Card| dual_lands.contains(&card.name.as_str());
    let is_note = |card: &Card| card.name == "Ransom Note";

    type Line<'a> = (&'a str, Finish, &'a dyn Fn(&Card) -> bool, usize, &'a str);
    let lines: [Line<'_>; 14] = [
        // 60 rares, one of them with a puzzle version.
        (
            "Foil rare or mythic",
            Foil,
            &|card| card.rarity == Rare && !is_dual(card),
            60 + 1,
            "75.0",
        ),
        ("Foil rare or mythic", Foil, &is_dual, 10, "12.5"),
        (
            "Commander rare or mythic",
            Nonfoil,
            &|card| card.rarity == Rare && !is_note(card),
            35,
            "78.11",
        ),
        ("Commander rare or mythic", Nonfoil, &is_note, 4, "4.46"),
        ("Booster Fun", Nonfoil, &dossier(Rare, false), 13, "29.54…"),
        ("Booster Fun", Nonfoil, &dossier(Mythic, false), 11, "12.5"),
        ("Booster Fun", Nonfoil, &dossier(Rare, true), 4, "4.55"),
        ("Booster Fun", Nonfoil, &dossier(Mythic, true), 3, "1.7"),
        ("Foil Booster Fun", Foil, &dossier(Rare, false), 13, "15.4"),
        ("Foil Booster Fun", Foil, &dossier(Mythic, false), 11, "6.5"),
        ("Foil Booster Fun", Foil, &dossier(Rare, true), 4, "2.4"),
        ("Foil Booster Fun", Foil, &dossier(Mythic, true), 3, "0.9"),
        (
            "Booster Fun common or uncommon",
            Nonfoil,
            &|card| card.rarity == Uncommon,
            20,
            "37.7",
        ),
        (
            "Foil Booster Fun common or uncommon",
            Foil,
            &|card| card.rarity == Uncommon,
            20,
            "37.7",
        ),
    ];
    for (label, finish, wanted, cards, published) in lines {
        let (count, chance) = found(label, finish, wanted);
        assert_eq!(count, cards, "{label}, published {published}%");
        assert!(
            agrees(chance, published),
            "{label}: {chance:.3}%, published {published}%"
        );
    }
}

/// Ten cards have a second version with one detail in another colour, and half of their copies are
/// that version, as in Play Boosters.
#[test]
fn karlov_manor_puzzle_versions_are_half_of_the_copies() {
    let booster = product("mkm-collector");
    let mut pairs = 0;
    for (index, card) in booster.cards.iter().enumerate() {
        let Some(number) = card.number.strip_suffix('†') else {
            continue;
        };
        let mut cards = booster.cards.iter();
        let other = cards.position(|other| (&other.set, &*other.number) == (&card.set, number));
        let copies = [index, other.unwrap()].map(|card| booster.copies_per_pack(card, Foil));
        assert!((copies[0] / copies[1] - 1.0).abs() < 1e-9, "{}", card.name);
        pairs += 1;
    }
    assert_eq!(pairs, 10);
}

/// <https://magic.wizards.com/en/news/feature/collecting-outlaws-of-thunder-junction>
#[test]
fn outlaws_of_thunder_junction_matches_the_published_list() {
    // The article has percentages for the foil Booster Fun slot only, without decimals, and one
    // for each kind of card with rares and mythics together. Those are checked below. Both
    // Thunder Junction and The Big Score have extended-art mythics.
    check_contents("otj-collector", |slot| match slot {
        // "The Tokens of Outlaws of Thunder Junction" has the numbers for the three sets.
        ("Foil token", 1) => &[("Token", Extra, Foil, 18 + 7 + 5, "")],
        ("Foil Booster Fun", 1) => &[
            ("Extended art", Rare, Foil, 50, ""),
            ("Extended art", Mythic, Foil, 11 + 30, ""),
            ("Breaking News", Rare, Foil, 30, ""),
            ("Breaking News", Mythic, Foil, 15, ""),
            ("Wanted poster", Rare, Foil, 5, ""),
            ("Wanted poster", Mythic, Foil, 8, ""),
            ("Vault frame", Mythic, Foil, 30, "5.…"),
            ("Borderless", Rare, Foil, 5, ""),
            ("Borderless", Mythic, Foil, 2, ""),
            ("Special Guest", Mythic, Foil, 10, "3.…"),
            ("Breaking News", Mythic, Textured, 15, "1"),
            ("Vault frame", Mythic, Raised, 5, "<1"),
        ],
        ("Breaking News rare or mythic", 1) => &[
            ("Breaking News", Rare, Nonfoil, 30, ""),
            ("Breaking News", Mythic, Nonfoil, 15, ""),
        ],
        ("Commander rare or mythic", 1) => &[
            ("Borderless", Mythic, Nonfoil, 4, ""),
            ("Extended art", Rare, Nonfoil, 32, ""),
            ("Extended art", Mythic, Nonfoil, 4, ""),
            ("Extended art", Mythic, Foil, 4, ""),
        ],
        ("Booster Fun", 1) => &[
            ("Wanted poster", Rare, Nonfoil, 5, ""),
            ("Wanted poster", Mythic, Nonfoil, 8, ""),
            ("Borderless", Rare, Nonfoil, 5, ""),
            ("Borderless", Mythic, Nonfoil, 2, ""),
            ("Vault frame", Mythic, Nonfoil, 30, ""),
            ("Extended art", Rare, Nonfoil, 50, ""),
            ("Extended art", Mythic, Nonfoil, 11 + 30, ""),
        ],
        ("Foil rare or mythic", 1) => &[("", Rare, Foil, 60, ""), ("", Mythic, Foil, 20 + 30, "")],
        ("Foil Breaking News uncommon", 1) => &[("Breaking News", Uncommon, Foil, 20, "")],
        ("Breaking News uncommon", 1) => &[("Breaking News", Uncommon, Nonfoil, 20, "")],
        ("Foil Western landscape land", 1) => &[("Western landscape land", Land, Foil, 5, "")],
        ("Foil uncommons", 3) => &[("", Uncommon, Foil, 100, "")],
        // The common dual lands come on top of the 81 commons, as in the play boosters.
        ("Foil commons", 4) => &[("", Common, Foil, 81 + 10, "")],
        _ => &[],
    });

    // The percentages add up to 95, and only a card in less than 1% of packs is missing there. So
    // they were cut off instead of rounded.
    let booster = product("otj-collector");
    let published = [
        ("OTJ", "Extended art", "42.…"),
        ("OTP", "Breaking News", "29.…"),
        ("OTJ", "Wanted poster", "6.…"),
        ("BIG", "Extended art", "5.…"),
        ("BIG", "Vault frame", "5.…"),
        ("OTJ", "Borderless", "4.…"),
        ("SPG", "Special Guest", "3.…"),
    ];
    for (set, treatment, figure) in published {
        // The foil uncommon Breaking News cards have a slot of their own.
        let (_, chance) = in_100_packs(&booster, Foil, |card| {
            card.set == set && card.treatment == treatment && card.rarity != Uncommon
        });
        assert!(
            agrees(chance, figure),
            "{set}, {treatment}: {chance:.3}%, published {figure}"
        );
    }
}

/// <https://magic.wizards.com/en/news/feature/collecting-modern-horizons-3>
///
/// Where the article has more than one line for the same treatment and rarity, the sum is here
/// and the lines are in the tests below.
#[test]
fn modern_horizons_3_matches_the_published_list() {
    check_contents("mh3-collector", |slot| match slot {
        ("Foil commons", 4) => &[("", Common, Foil, 80, "")],
        // Snow-Covered Wastes, one of the 81 uncommons, is a basic land.
        ("Foil uncommons", 3) => &[
            ("", Uncommon, Foil, 80 + 20 + 20, ""),
            ("", Land, Foil, 1, ""),
        ],
        ("Foil Eldrazi land", 1) => &[("Eldrazi land", Land, Foil, 5, "")],
        // 30.7% and 8.8% of commons. Snow-Covered Wastes is one of the 12 + 4 + 6 uncommons.
        ("Retro frame common or uncommon", 1) => &[
            ("Retro frame", Common, Nonfoil, 7 + 2, "39.5"),
            ("Retro frame", Uncommon, Nonfoil, 11 + 4 + 6, ""),
            ("Retro frame land", Land, Nonfoil, 1, ""),
            ("Full-art land", Land, Nonfoil, 1, "2.6"),
        ],
        // Wizards says that the cards and percentages are those of the slot above.
        ("Foil retro frame common or uncommon", 1) => &[
            ("Retro frame", Common, Foil, 7 + 2, "39.5"),
            ("Retro frame", Uncommon, Foil, 11 + 4 + 6, ""),
            ("Retro frame land", Land, Foil, 1, ""),
            ("Full-art land", Land, Foil, 1, "2.6"),
        ],
        // 66.7% and 20%, and 8.3%, 2.8% and 2.2%.
        ("Foil rare or mythic", 1) => &[
            ("", Rare, Foil, 60 + 18, "86.7"),
            ("", Mythic, Foil, 15 + 5 + 4, "13.3"),
        ],
        // The two kinds of rares are 78.9% together.
        ("Commander rare or mythic", 1) => &[
            ("Extended art", Rare, Nonfoil, 39, ""),
            ("", Rare, Nonfoil, 13, ""),
            ("Extended art", Mythic, Nonfoil, 7, "5.3"),
            ("Extended art", Mythic, Foil, 7, "3.0"),
            ("Borderless profile", Mythic, Nonfoil, 8, "6.1"),
            ("Borderless profile", Mythic, Foil, 8, "3.5"),
            ("", Mythic, Etched, 8, "3.3"),
        ],
        // The article gives its percentages for both cards together, so these are half of them:
        // 45.4%, 1.1%, 29.6 + 13.6%, 2.8 + 0.6%, 18.2 + 4.6%, 4.6 + 1.7%, 1.7%, 5.7 + 11.4%,
        // 1.1 + 5.7 + 1.1%, 28.4 + 4.6 + 4.5% and 5.7 + 1.1 + 6.8%.
        ("Booster Fun", 2) => &[
            ("Extended art", Rare, Nonfoil, 20, "22.70"),
            ("Extended art", Mythic, Nonfoil, 1, "0.55"),
            ("Borderless frame break", Rare, Nonfoil, 20 + 6, "21.60"),
            ("Borderless frame break", Mythic, Nonfoil, 3 + 1, "1.70"),
            ("Borderless profile", Rare, Nonfoil, 10 + 2, "11.40"),
            ("Borderless profile", Mythic, Nonfoil, 5 + 2, "3.15"),
            ("Borderless concept Eldrazi", Mythic, Nonfoil, 3, "0.85"),
            ("Borderless", Rare, Nonfoil, 5 + 5, "8.55"),
            ("Borderless", Mythic, Nonfoil, 1 + 5 + 1, "3.95"),
            ("Retro frame", Rare, Nonfoil, 24 + 2 + 2, "18.75"),
            ("Retro frame", Mythic, Nonfoil, 8 + 1 + 6, "6.80"),
        ],
        // The first eleven are what the other lines leave free. Wizards only says that they are
        // the cards of the slot above, with smaller percentages.
        ("Foil Booster Fun", 1) => &[
            ("Extended art", Rare, Foil, 20, ""),
            ("Extended art", Mythic, Foil, 1, ""),
            ("Borderless frame break", Rare, Foil, 20 + 6, ""),
            ("Borderless frame break", Mythic, Foil, 3 + 1, ""),
            ("Borderless profile", Rare, Foil, 10 + 2, ""),
            ("Borderless profile", Mythic, Foil, 5 + 2, ""),
            ("Borderless concept Eldrazi", Mythic, Foil, 3, ""),
            ("Borderless", Rare, Foil, 5 + 5, ""),
            ("Borderless", Mythic, Foil, 1 + 5 + 1, ""),
            ("Retro frame", Rare, Foil, 24 + 2 + 2, ""),
            ("Retro frame", Mythic, Foil, 8 + 1 + 6, ""),
            ("Serialized concept Eldrazi", Mythic, DoubleRainbow, 3, ""),
            ("", Rare, Etched, 12, "9.3"),
            ("", Mythic, Etched, 10, "3.9"),
            ("Special Guest", Mythic, Foil, 10, "4.4"),
            ("Special Guest", Mythic, Textured, 5, "1.9"),
            ("Borderless", Mythic, Textured, 5, "1.9"),
        ],
        ("Foil token", 1) => &[("Token", Extra, Foil, 34 + 1, "")],
        _ => &[],
    });
}

/// The lines that the list above adds up, for all cards of a kind in a pack:
/// <https://magic.wizards.com/en/news/feature/collecting-modern-horizons-3>
#[test]
fn modern_horizons_3_matches_every_published_line() {
    let booster = product("mh3-collector");
    let number = |card: &Card| card.number.parse::<u32>().unwrap_or(0);
    // The ones that are new to Modern are numbers 262 to 303 in their normal frame.
    let new_to_modern: HashSet<&str> = booster
        .cards
        .iter()
        .filter(|card| card.set == "MH3" && (262..=303).contains(&number(card)))
        .map(|card| card.name.as_str())
        .collect();
    assert_eq!(new_to_modern.len(), 20 + 18 + 4);
    let fetch_lands = [
        "Bloodstained Mire",
        "Flooded Strand",
        "Polluted Delta",
        "Windswept Heath",
        "Wooded Foothills",
    ];
    // Set, treatment, rarity, finish, what else there is to know, how many cards, and how many
    // of them are in 100 packs.
    type Line<'a> = (
        &'a str,
        &'a str,
        &'a [Rarity],
        Finish,
        &'a str,
        usize,
        &'a str,
    );
    let lines: [Line<'_>; 38] = [
        ("MH3", "Retro frame", &[Common], Nonfoil, "", 7, "30.7"),
        (
            "MH3",
            "Retro frame",
            &[Uncommon, Land],
            Nonfoil,
            "",
            12,
            "31.6",
        ),
        ("MH3", "Retro frame", &[Uncommon], Nonfoil, "new", 4, "10.5"),
        ("H2R", "Retro frame", &[Common], Nonfoil, "", 2, "8.8"),
        ("H2R", "Retro frame", &[Uncommon], Nonfoil, "", 6, "15.8"),
        ("MH3", "Full-art land", &[Land], Nonfoil, "", 1, "2.6"),
        ("MH3", "Retro frame", &[Common], Foil, "", 7, "30.7"),
        (
            "MH3",
            "Retro frame",
            &[Uncommon, Land],
            Foil,
            "",
            12,
            "31.6",
        ),
        ("MH3", "Retro frame", &[Uncommon], Foil, "new", 4, "10.5"),
        ("H2R", "Retro frame", &[Common], Foil, "", 2, "8.8"),
        ("H2R", "Retro frame", &[Uncommon], Foil, "", 6, "15.8"),
        ("MH3", "Full-art land", &[Land], Foil, "", 1, "2.6"),
        ("MH3", "", &[Rare], Foil, "", 60, "66.7"),
        ("MH3", "", &[Mythic], Foil, "", 15, "8.3"),
        ("MH3", "", &[Mythic], Foil, "double-faced", 5, "2.8"),
        ("MH3", "", &[Rare], Foil, "new", 18, "20.0"),
        ("MH3", "", &[Mythic], Foil, "new", 4, "2.2"),
        ("MH3", "Extended art", &[Rare], Nonfoil, "", 20, "45.4"),
        ("MH3", "Extended art", &[Mythic], Nonfoil, "", 1, "1.1"),
        (
            "MH3",
            "Borderless frame break",
            &[Rare],
            Nonfoil,
            "",
            20,
            "29.6",
        ),
        (
            "MH3",
            "Borderless frame break",
            &[Mythic],
            Nonfoil,
            "",
            3,
            "2.8",
        ),
        (
            "MH3",
            "Borderless frame break",
            &[Rare],
            Nonfoil,
            "new",
            6,
            "13.6",
        ),
        (
            "MH3",
            "Borderless frame break",
            &[Mythic],
            Nonfoil,
            "new",
            1,
            "0.6",
        ),
        (
            "MH3",
            "Borderless profile",
            &[Rare],
            Nonfoil,
            "",
            10,
            "18.2",
        ),
        (
            "MH3",
            "Borderless profile",
            &[Mythic],
            Nonfoil,
            "",
            5,
            "4.6",
        ),
        (
            "MH3",
            "Borderless profile",
            &[Rare],
            Nonfoil,
            "new",
            2,
            "4.6",
        ),
        (
            "MH3",
            "Borderless profile",
            &[Mythic],
            Nonfoil,
            "new",
            2,
            "1.7",
        ),
        (
            "MH3",
            "Borderless",
            &[Rare],
            Nonfoil,
            "fetch land",
            5,
            "5.7",
        ),
        (
            "MH3",
            "Borderless",
            &[Rare],
            Nonfoil,
            "other land",
            5,
            "11.4",
        ),
        ("MH3", "Borderless", &[Mythic], Nonfoil, "", 1, "1.1"),
        (
            "MH3",
            "Borderless",
            &[Mythic],
            Nonfoil,
            "double-faced",
            5,
            "5.7",
        ),
        ("MH3", "Borderless", &[Mythic], Nonfoil, "new", 1, "1.1"),
        ("MH3", "Retro frame", &[Rare], Nonfoil, "", 24, "28.4"),
        ("MH3", "Retro frame", &[Mythic], Nonfoil, "", 8, "5.7"),
        ("MH3", "Retro frame", &[Rare], Nonfoil, "new", 2, "4.6"),
        ("MH3", "Retro frame", &[Mythic], Nonfoil, "new", 1, "1.1"),
        ("H2R", "Retro frame", &[Rare], Nonfoil, "", 2, "4.5"),
        ("H2R", "Retro frame", &[Mythic], Nonfoil, "", 6, "6.8"),
    ];
    for (set, treatment, rarities, finish, kind, cards, published) in lines {
        let of_the_kind = |card: &Card| {
            let new = card.set == "MH3" && new_to_modern.contains(card.name.as_str());
            let fetch = fetch_lands.contains(&card.name.as_str());
            match kind {
                "new" => new,
                "double-faced" => card.double_faced,
                "fetch land" => fetch,
                "other land" => !new && !fetch,
                _ => !new && !card.double_faced,
            }
        };
        let wanted = |card: &Card| {
            // The page counts the land with a retro frame among the uncommons.
            let its_treatment = match card.treatment.as_str() {
                "Retro frame land" => "Retro frame",
                other => other,
            };
            card.set == set
                && its_treatment == treatment
                && rarities.contains(&card.rarity)
                && of_the_kind(card)
        };
        let (found, chance) = in_100_packs(&booster, finish, wanted);
        assert!(
            agrees(chance, published) && found == cards,
            "{set} {treatment} {rarities:?} {finish:?} {kind}: {found} cards, {chance:.3}%"
        );
    }
    // Of the three foil uncommons in a pack, 2 on average are among the 81 of the main set, 0.5
    // among the 20 double-faced ones, and 0.5 among the 20 that are new to Modern.
    let uncommons = sheet(&booster, "uncommon");
    let new = |card: &Card| new_to_modern.contains(card.name.as_str());
    let of_three = |wanted: &dyn Fn(&Card) -> bool| {
        let found = uncommons.iter().filter(|card| wanted(card)).count();
        (
            found,
            format!("{:.1}", 3.0 * found as f64 / uncommons.len() as f64),
        )
    };
    assert_eq!(
        of_three(&|card| !new(card) && !card.double_faced),
        (81, "2.0".into())
    );
    assert_eq!(of_three(&|card| card.double_faced), (20, "0.5".into()));
    assert_eq!(of_three(&|card| new(card)), (20, "0.5".into()));
    // The 39 extended-art rares and the 13 of the Eldrazi deck are 78.9% together.
    let rares = percent(&booster, "Commander rare or mythic", |kind| {
        kind.rarity == Rare
    });
    assert!(agrees(rares, "78.9"), "{rares:.3}%");
}

/// About one pack in 15.5 has a Special Guest:
/// <https://magic.wizards.com/en/news/feature/collecting-modern-horizons-3>
///
/// The percentages of the same article, 4.4% and 1.9%, are one in 15.9.
#[test]
fn one_modern_horizons_3_pack_in_sixteen_has_a_special_guest() {
    let booster = product("mh3-collector");
    let chance = percent(&booster, "Foil Booster Fun", |kind| {
        kind.treatment == "Special Guest"
    });
    assert!((100.0 / chance - 15.5).abs() < 0.5, "{chance:.3}%");
}

/// <https://magic.wizards.com/en/news/feature/collecting-assassins-creed>
#[test]
fn assassins_creed_matches_the_published_list() {
    check_contents("acr-collector", |slot| match slot {
        ("Foil uncommons", 3) => &[("", Uncommon, Foil, 54, "")],
        ("Foil memory corridor uncommon", 1) => {
            &[("Showcase memory corridor", Uncommon, Foil, 9, "")]
        }
        ("Etched uncommon", 1) => &[("", Uncommon, Etched, 49, "")],
        ("Foil land or scene card", 1) => &[
            ("Full-art land", Land, Foil, 10, "86.4"),
            ("Borderless scene", Rare, Foil, 5, "12.36"),
            ("Borderless scene", Mythic, Foil, 1, "1.24"),
        ],
        ("Foil rare or mythic", 1) => &[
            ("", Rare, Foil, 32, "82.05"),
            ("", Mythic, Foil, 14, "17.95"),
        ],
        ("Extended-art rare or mythic", 1) => &[
            ("Extended art", Rare, Nonfoil, 16, "97.0"),
            ("Extended art", Mythic, Nonfoil, 1, "3.0"),
        ],
        ("Foil Booster Fun", 1) => &[
            ("Borderless", Rare, Foil, 2, "4.95"),
            ("Borderless", Mythic, Foil, 8, "9.91"),
            ("Showcase memory corridor", Rare, Foil, 14, "34.67"),
            ("Showcase memory corridor", Mythic, Foil, 5, "6.19"),
            ("Extended art", Rare, Foil, 16, "39.62"),
            ("Extended art", Mythic, Foil, 1, "1.24"),
            ("Showcase memory corridor", Mythic, Textured, 5, "3.25"),
            // Four cards together, without a percentage.
            ("Serialized historical figure", Rare, DoubleRainbow, 0, ""),
            ("Serialized historical figure", Mythic, DoubleRainbow, 0, ""),
        ],
        ("Etched rare or mythic", 1) => &[
            ("", Rare, Etched, 32, "82.05"),
            ("", Mythic, Etched, 14, "17.95"),
        ],
        // "The Tokens of Magic: The Gathering - Assassin's Creed" has 8 of them.
        ("Foil token", 1) => &[("Token", Extra, Foil, 8, "")],
        _ => &[],
    });

    let booster = product("acr-collector");
    let scene = percent(&booster, "Foil land or scene card", |kind| {
        kind.treatment == "Borderless scene"
    });
    assert!(agrees(scene, "13.6"), "scene cards: {scene:.3}%");
}

/// "4 double rainbow serialized cards (500 of each)", which are "printed in the language that each
/// of the characters spoke": <https://magic.wizards.com/en/news/feature/collecting-assassins-creed>
#[test]
fn assassins_creed_has_four_serialized_cards_in_three_languages() {
    let booster = product("acr-collector");
    let serialized = booster.cards.iter().enumerate();
    let serialized = serialized.filter(|(_, c)| c.treatment == "Serialized historical figure");
    let mut found: Vec<(&str, &str)> = Vec::new();
    for (index, card) in serialized {
        found.push((&card.name, &card.language));
        // Each of them is as frequent as the others, since there are 500 of each.
        let packs = 1.0 / booster.copies_per_pack(index, DoubleRainbow);
        assert!(
            (2_200.0..2_500.0).contains(&packs),
            "{}: {packs}",
            card.name
        );
    }
    found.sort_unstable();
    assert_eq!(
        found,
        [
            ("Cleopatra, Exiled Pharaoh", "Ancient Greek"),
            ("Leonardo da Vinci", "Italian"),
            ("Mary Read and Anne Bonny", ""),
            ("Sokrates, Athenian Teacher", "Ancient Greek"),
        ]
    );
    let draws = booster.slots.iter().flat_map(|slot| &slot.draws);
    let numbered = draws.filter_map(|draw| Some((draw.finish, draw.numbered?)));
    assert_eq!(numbered.collect::<Vec<_>>(), [(DoubleRainbow, 500)]);

    // "Serialized card in <1% of boosters", and the other published figures leave 0.17%.
    let others = 4.95 + 9.91 + 34.67 + 6.19 + 39.62 + 1.24 + 3.25;
    let chance = percent(&booster, "Foil Booster Fun", |kind| {
        kind.finish == DoubleRainbow
    });
    assert!((chance - (100.0 - others)).abs() < 0.01, "{chance:.3}%");
}

/// <https://magic.wizards.com/en/news/feature/collecting-bloomburrow>
#[test]
fn bloomburrow_matches_the_published_list() {
    // The page has 14.4% for the foil mythics, which is 100.1% together with the rares. It calls
    // the four Commander cards of 5.63% and 2.8% borderless, but they have extended art, as the
    // name of the slot says.
    check_contents("blb-collector", |slot| match slot {
        // "The Tokens of Bloomburrow" has 29 tokens and an emblem.
        ("Foil token", 1) => &[("Token", Extra, Foil, 29 + 1, "")],
        ("Foil Booster Fun", 1) => &[
            ("Borderless", Mythic, Foil, 5, "3.07"),
            ("Borderless field notes", Rare, Foil, 1, "1.23"),
            // 3.68% for six cards and 0.31% for Lumra.
            ("Borderless field notes", Mythic, Foil, 6 + 1, "3.99"),
            ("Showcase woodland", Rare, Foil, 35, "42.95"),
            ("Showcase woodland", Mythic, Foil, 7, "4.30"),
            ("Borderless planeswalker", Mythic, Foil, 1, "0.61"),
            ("Extended art", Rare, Foil, 13, "15.95"),
            ("Imagine: Courageous Critters", Rare, Foil, 12, "14.73"),
            ("Imagine: Courageous Critters", Mythic, Foil, 8, "4.91"),
            ("Borderless Three Tree City", Rare, Foil, 4, "1.23"),
            ("Borderless by Mitsuhiro Arita", Mythic, Foil, 1, "0.31"),
            ("Special Guest", Mythic, Foil, 10, "3.07"),
            ("Anime", Rare, Raised, 0, ""),
            ("Anime", Mythic, Raised, 0, ""),
        ],
        // These percentages are for both cards together, so they are checked below.
        ("Booster Fun", 2) => &[
            ("Borderless", Mythic, Nonfoil, 5, ""),
            ("Borderless field notes", Rare, Nonfoil, 1, ""),
            ("Borderless field notes", Mythic, Nonfoil, 6 + 1, ""),
            ("Showcase woodland", Rare, Nonfoil, 35, ""),
            ("Showcase woodland", Mythic, Nonfoil, 7, ""),
            ("Borderless planeswalker", Mythic, Nonfoil, 1, ""),
            ("Extended art", Rare, Nonfoil, 13, ""),
            ("Imagine: Courageous Critters", Rare, Nonfoil, 12, ""),
            ("Imagine: Courageous Critters", Mythic, Nonfoil, 8, ""),
            ("Borderless Three Tree City", Rare, Nonfoil, 4, ""),
            ("Borderless by Mitsuhiro Arita", Mythic, Nonfoil, 1, ""),
        ],
        ("Commander rare or mythic", 1) => &[
            ("Borderless", Mythic, Nonfoil, 4, "5.63"),
            ("Imagine: Courageous Critters", Rare, Nonfoil, 1, "2.82"),
            ("Imagine: Courageous Critters", Mythic, Nonfoil, 3, "4.23"),
            ("Extended art", Mythic, Nonfoil, 4, "5.63"),
            ("Extended art", Rare, Nonfoil, 28, "78.9"),
            ("Extended art", Mythic, Foil, 4, "2.8"),
        ],
        ("Foil rare or mythic", 1) => {
            &[("", Rare, Foil, 60, "85.7"), ("", Mythic, Foil, 20, "14.3")]
        }
        ("Foil seasonal land", 1) => &[
            ("Spring land", Land, Foil, 5, "40.0"),
            ("Summer land", Land, Foil, 5, "30.0"),
            ("Autumn land", Land, Foil, 5, "20.0"),
            ("Winter land", Land, Foil, 5, "10.0"),
        ],
        ("Foil uncommons", 4) => &[("", Uncommon, Foil, 100, "")],
        ("Foil commons", 5) => &[("", Common, Foil, 81, "")],
        _ => &[],
    });

    let booster = product("blb-collector");
    let raised = percent(&booster, "Foil Booster Fun", |kind| kind.finish == Raised);
    assert!(agrees(raised, "3.66"), "raised foils: {raised:.3}%");

    // The two non-foil cards. The page adds up to 200%, with some of the figures cut off.
    let pair: [(&str, Rarity, &str); 10] = [
        ("Borderless", Mythic, "6.58"),
        ("Borderless field notes", Rare, "2.63"),
        ("Showcase woodland", Rare, "92.1"),
        ("Showcase woodland", Mythic, "9.21"),
        ("Borderless planeswalker", Mythic, "1.32"),
        ("Extended art", Rare, "34.2"),
        ("Imagine: Courageous Critters", Rare, "31.5…"),
        ("Imagine: Courageous Critters", Mythic, "10.53"),
        ("Borderless Three Tree City", Rare, "2.63"),
        ("Borderless by Mitsuhiro Arita", Mythic, "0.6…"),
    ];
    for (treatment, rarity, figure) in pair {
        let one = percent(&booster, "Booster Fun", |kind| {
            (kind.treatment, kind.rarity) == (treatment, rarity)
        });
        assert!(
            agrees(2.0 * one, figure),
            "{treatment}, {rarity:?}: {:.3}%, published {figure}",
            2.0 * one
        );
    }

    // Lumra's field notes card has a line of its own, since she has a second special version.
    let field_notes: [(Finish, &str, &str); 2] =
        [(Nonfoil, "7.89", "0.6…"), (Foil, "3.68", "0.31")];
    for (finish, six, lumra) in field_notes {
        let notes = |is_lumra| {
            in_100_packs(&booster, finish, |card| {
                card.treatment == "Borderless field notes"
                    && card.rarity == Mythic
                    && card.name.starts_with("Lumra") == is_lumra
            })
        };
        let ((others, chance), (_, her_chance)) = (notes(false), notes(true));
        assert_eq!(others, 6);
        assert!(agrees(chance, six), "{finish:?}: {chance:.3}%");
        assert!(
            agrees(her_chance, lumra),
            "{finish:?}, Lumra: {her_chance:.3}%"
        );
    }
}

/// "11 legends from the set, 5 Imagine: Courageous Critters cards, 4 Commander face cards, and 1
/// main set planeswalker card": <https://magic.wizards.com/en/news/feature/collecting-bloomburrow>
#[test]
fn bloomburrow_has_21_anime_cards() {
    // By their numbers it is 12 legends of the main set, with Lumra, and 4 Imagine cards.
    let cards = product("blb-collector").cards;
    let anime = |set: &str| {
        let wanted = cards
            .iter()
            .filter(|c| c.treatment == "Anime" && c.set == set);
        wanted.count()
    };
    assert_eq!((anime("BLB"), anime("BLC")), (12 + 1, 4 + 4));
    // English packs have them in English.
    assert!(cards.iter().all(|card| card.language.is_empty()));
}

/// <https://magic.wizards.com/en/news/feature/collecting-duskmourn>
#[test]
fn duskmourn_matches_the_published_list() {
    check_contents("dsk-collector", |slot| match slot {
        ("Foil commons", 5) => &[
            ("", Common, Foil, 81 + 10, ""),
            ("Lurking evil", Common, Foil, 2, ""),
        ],
        ("Foil uncommons", 4) => &[
            ("", Uncommon, Foil, 100, ""),
            ("Paranormal frame", Uncommon, Foil, 4, ""),
            ("Lurking evil", Uncommon, Foil, 4, ""),
        ],
        ("Foil manor land", 1) => &[("Manor land", Land, Foil, 5, "")],
        // The 60 and 20 are from the section about Play Boosters.
        ("Foil rare or mythic", 1) => &[
            ("", Rare, Foil, 60, "76.9"),
            ("", Mythic, Foil, 20, "12.8"),
            ("Lurking evil", Rare, Foil, 7, "9.0"),
            ("Lurking evil", Mythic, Foil, 2, "1.3"),
        ],
        ("Commander rare or mythic", 1) => &[
            ("Extended art", Rare, Nonfoil, 0, "81.9"),
            ("Borderless", Mythic, Nonfoil, 8, "12.1"),
            ("Borderless", Mythic, Foil, 8, "6.0"),
        ],
        ("Booster Fun", 2) => &[
            ("Extended art", Rare, Nonfoil, 13, "18.8"),
            ("Extended art", Mythic, Nonfoil, 5, "3.6"),
            ("Borderless", Rare, Nonfoil, 10, "14.4"),
            ("Borderless", Mythic, Nonfoil, 6, "4.0"),
            ("Paranormal frame", Rare, Nonfoil, 20, "29.0"),
            ("Paranormal frame", Mythic, Nonfoil, 2, "1.5"),
            ("Double exposure", Rare, Nonfoil, 12, "17.4"),
            ("Double exposure", Mythic, Nonfoil, 5, "3.3"),
            ("Mirror monster", Rare, Nonfoil, 4, "5.8"),
            ("Mirror monster", Mythic, Nonfoil, 3, "2.2"),
        ],
        // The first ten are 85.9% together, in the proportions of the slot above.
        ("Foil Booster Fun", 1) => &[
            ("Extended art", Rare, Foil, 13, ""),
            ("Extended art", Mythic, Foil, 5, ""),
            ("Borderless", Rare, Foil, 10, ""),
            ("Borderless", Mythic, Foil, 6, ""),
            ("Paranormal frame", Rare, Foil, 20, ""),
            ("Paranormal frame", Mythic, Foil, 2, ""),
            ("Double exposure", Rare, Foil, 12, ""),
            ("Double exposure", Mythic, Foil, 5, ""),
            ("Mirror monster", Rare, Foil, 4, ""),
            ("Mirror monster", Mythic, Foil, 3, ""),
            // 6% in English and 3% in Japanese.
            ("Japan Showcase", Mythic, Foil, 10, "9.0"),
            // 0.7% in English and 0.3% in Japanese.
            ("Japan Showcase", Mythic, Fracture, 10, "1.0"),
            ("Double exposure", Mythic, Textured, 5, "1.0"),
            ("Special Guest", Mythic, Foil, 10, "3.1"),
        ],
        ("Foil token", 1) => &[
            ("Token", Extra, Foil, 16 + 1, ""),
            ("Helper card", Extra, Foil, 1, ""),
        ],
        _ => &[],
    });
}

/// All foil commons are equally frequent, and so are all foil uncommons:
/// <https://magic.wizards.com/en/news/feature/collecting-duskmourn>
#[test]
fn duskmourn_foil_commons_and_uncommons_are_equally_frequent() {
    let booster = product("dsk-collector");
    for (rarity, in_a_pack, cards) in [(Common, 5.0, 81 + 10 + 2), (Uncommon, 4.0, 100 + 4 + 4)] {
        let all = booster.cards.iter().enumerate();
        let copies = all.filter(|(_, card)| card.rarity == rarity);
        let copies: Vec<f64> = copies
            .map(|(i, _)| booster.copies_per_pack(i, Foil))
            .collect();
        assert_eq!(copies.len(), cards);
        let expected = in_a_pack / cards as f64;
        assert!(
            copies.iter().all(|one| (one - expected).abs() < 1e-9),
            "{copies:?}"
        );
    }
}

/// Most of the time the foil card is one of those that are in the pack without foil as well, in
/// the same proportions:
/// <https://magic.wizards.com/en/news/feature/collecting-modern-horizons-3> and
/// <https://magic.wizards.com/en/news/feature/collecting-duskmourn>
#[test]
fn foil_special_versions_have_the_breakdown_of_the_others() {
    // What the other published percentages of the slot leave free. Modern Horizons 3 has
    // serialized cards as well, without a percentage.
    let boosters = [
        ("mh3-collector", 100.0 - 9.3 - 3.9 - 4.4 - 1.9 - 1.9, 0.05),
        ("dsk-collector", 85.9, 0.001),
    ];
    for (id, published, tolerance) in boosters {
        let booster = product(id);
        let slot = booster
            .slots
            .iter()
            .position(|slot| slot.label == "Booster Fun");
        let mut together = 0.0;
        let odds = booster.slot_odds(slot.unwrap());
        for kind in &odds {
            let foil = percent(&booster, "Foil Booster Fun", |other| {
                (other.treatment, other.rarity, other.finish) == (kind.treatment, kind.rarity, Foil)
            });
            let factor = foil / (kind.chance * 100.0);
            let (treatment, rarity) = (kind.treatment, kind.rarity);
            assert!(
                (factor / (published / 100.0) - 1.0).abs() < 1e-3,
                "{id}: {treatment} {rarity:?}: {factor}"
            );
            together += foil;
        }
        assert!((together - published).abs() < tolerance, "{id}: {together}");
    }
}

/// <https://magic.wizards.com/en/news/feature/collecting-foundations>
#[test]
fn foundations_matches_the_published_list() {
    check_contents("fdn-collector", |slot| match slot {
        ("Foil token", 1) => &[("Token", Extra, Foil, 23 + 2, "")],
        ("Foil Booster Fun", 1) => &[
            ("Borderless", Rare, Foil, 43, "34.5"),
            ("Borderless", Mythic, Foil, 17, "6.8"),
            ("Extended art", Rare, Foil, 37, "29.6"),
            ("Extended art", Mythic, Foil, 9, "3.6"),
            ("Borderless", Rare, Mana, 43, "8.4"),
            ("Borderless", Mythic, Mana, 17, "1.6"),
            ("Special Guest", Mythic, Foil, 10, "5.5"),
            ("Japan Showcase", Mythic, Foil, 10, "9.0"),
            ("Japan Showcase", Mythic, Fracture, 10, "1.0"),
        ],
        ("Booster Fun", 2) => &[
            ("Borderless", Rare, Nonfoil, 43, "46.2"),
            ("Borderless", Mythic, Nonfoil, 17, "9.2"),
            ("Extended art", Rare, Nonfoil, 37, "39.8"),
            ("Extended art", Mythic, Nonfoil, 9, "4.8"),
        ],
        ("Foil rares or mythics", 2) => {
            &[("", Rare, Foil, 60, "85.7"), ("", Mythic, Foil, 20, "14.3")]
        }
        ("Foil character land", 1) => &[("Character land", Land, Foil, 0, "")],
        // The article does not say here how many others there are. In the section about Play
        // Boosters it has 100, but the set has 101, and only with those it is 7.3%.
        ("Foil uncommons", 4) => &[
            ("", Uncommon, Foil, 0, ""),
            ("Borderless", Uncommon, Foil, 8, "7.3"),
        ],
        // 87% are from the main set and 10.9% are dual lands.
        ("Foil commons", 5) => &[
            ("", Common, Foil, 80 + 10, "97.9"),
            ("Borderless", Common, Foil, 2, "2.1"),
        ],
        _ => &[],
    });

    let booster = product("fdn-collector");
    let dual_lands = [
        "Bloodfell Caves",
        "Blossoming Sands",
        "Dismal Backwater",
        "Jungle Hollow",
        "Rugged Highlands",
        "Scoured Barrens",
        "Swiftwater Cliffs",
        "Thornwood Falls",
        "Tranquil Cove",
        "Wind-Scarred Crag",
    ];
    let all = booster.cards.iter().enumerate();
    let found = all.filter(|(_, card)| dual_lands.contains(&card.name.as_str()));
    let copies: Vec<f64> = found
        .map(|(i, _)| booster.copies_per_pack(i, Foil))
        .collect();
    assert_eq!(copies.len(), 10);
    let share = copies.iter().sum::<f64>() / 5.0 * 100.0;
    assert!(agrees(share, "10.9"), "{share:.3}%");
}

/// All borderless rares and mythics have a mana foil version:
/// <https://magic.wizards.com/en/news/feature/collecting-foundations>
#[test]
fn every_borderless_rare_of_foundations_is_a_mana_foil_as_well() {
    let booster = product("fdn-collector");
    let names = |finish| -> HashSet<(&str, Rarity)> {
        let cards = booster.cards.iter().enumerate();
        let wanted = cards.filter(|(index, card)| {
            card.treatment == "Borderless"
                && matches!(card.rarity, Rare | Mythic)
                && booster.copies_per_pack(*index, finish) > 0.0
        });
        wanted
            .map(|(_, card)| (card.name.as_str(), card.rarity))
            .collect()
    };
    assert_eq!(names(Mana).len(), 43 + 17);
    assert_eq!(names(Mana), names(Foil));
    assert_eq!(names(Mana), names(Nonfoil));
}

/// The cards of the Starter Collection and the Beginner Box have the same set code, from number
/// 488 on: <https://magic.wizards.com/en/news/feature/collecting-foundations>
#[test]
fn foundations_packs_have_no_cards_of_other_products() {
    let booster = product("fdn-collector");
    for card in booster.cards.iter().filter(|card| card.set == "FDN") {
        assert!(
            card.number.parse::<u32>().unwrap() < 488,
            "{} {}",
            card.number,
            card.name
        );
    }
}

/// Rares and mythics, uncommons, commons and lands in a pack, from Wizards' texts for shops:
/// <https://media.wizards.com/2024/wpn/marketing_materials/otj/otj_pds_en.zip>,
/// <https://media.wizards.com/2024/wpn/marketing_materials/blb/blb_pds_en.zip> and
/// <https://media.wizards.com/2024/wpn/marketing_materials/acr/acr_pds_en.zip>
#[test]
fn boosters_of_2024_have_the_rarities_named_on_the_box() {
    // The land of the last one can be a rare or mythic scene card instead.
    let boosters = [
        ("otj-collector", 5.0..=5.0, 5.0, 4.0, 1.0..=1.0),
        ("blb-collector", 5.0..=5.0, 4.0, 5.0, 1.0..=1.0),
        ("acr-collector", 4.0..=5.0, 5.0, 0.0, 0.0..=1.0),
    ];
    for (id, rares, uncommons, commons, lands) in boosters {
        let booster = product(id);
        let copies = |wanted: &[Rarity]| -> f64 {
            let slots = booster.slots.iter().enumerate();
            let copies = slots.flat_map(|(index, slot)| {
                let odds = booster.slot_odds(index).into_iter();
                let wanted = odds.filter(|kind| wanted.contains(&kind.rarity));
                wanted.map(|kind| kind.chance * slot.count as f64)
            });
            // Without the last digits, which are lost in the sum.
            (copies.sum::<f64>() * 1e6).round() / 1e6
        };
        assert!(rares.contains(&copies(&[Rare, Mythic])), "{id}");
        assert_eq!(copies(&[Uncommon]), uncommons, "{id}");
        assert_eq!(copies(&[Common]), commons, "{id}");
        assert!(lands.contains(&copies(&[Land])), "{id}");
    }
}
