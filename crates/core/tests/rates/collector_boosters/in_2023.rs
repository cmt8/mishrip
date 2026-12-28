//! Compares the collector boosters of 2023 with what Wizards published about them.

use std::collections::HashSet;

use mishrip_core::{
    Card,
    Finish::{self, *},
    Rarity::{self, *},
};
use rand::{SeedableRng as _, rngs::StdRng};

use super::{check_contents, in_100_packs};
use crate::{agrees, percent, product, sheet};

/// <https://magic.wizards.com/en/news/feature/collecting-phyrexia-all-will-be-one>, which
/// rounds to whole numbers. The tokens are from
/// <https://magic.wizards.com/en/news/card-preview/the-tokens-of-phyrexia-all-will-be-one>.
#[test]
fn phyrexia_all_will_be_one_matches_the_published_list() {
    check_contents("one-collector", |slot| match slot {
        // With an emblem and a token of the Commander decks.
        ("Foil token", 1) => &[("Token", Extra, Foil, 12 + 1 + 1, "")],
        ("Foil commons", 4) => &[("", Common, Foil, 101, "")],
        ("Foil uncommons", 2) => &[("", Uncommon, Foil, 80, "")],
        ("Foil full-art land", 1) => &[
            ("Panorama land", Land, Foil, 5, ""),
            ("Phyrexianized land", Land, Foil, 5, ""),
        ],
        ("Foil rare or mythic", 1) => &[("", Rare, Foil, 60, "86"), ("", Mythic, Foil, 20, "14")],
        ("Extended-art rare", 1) => &[("Extended art", Rare, Nonfoil, 29, "")],
        ("Commander or Jumpstart rare or mythic", 1) => &[
            ("Extended art", Rare, Nonfoil, 28, "92"),
            ("Extended art", Mythic, Nonfoil, 5, "8"),
        ],
        ("Ichor", 1) => &[
            ("Ichor", Common, Nonfoil, 6, "63"),
            ("Ichor", Uncommon, Nonfoil, 7, "37"),
        ],
        ("Foil ichor", 1) => &[
            ("Ichor", Common, Foil, 6, ""),
            ("Ichor", Uncommon, Foil, 7, ""),
        ],
        // The percentages of this slot are in the test below. One of the 6 commons, Blightbelly
        // Rat, was printed with the symbol of an uncommon.
        ("Step-and-compleat foil", 1) => &[
            ("Ichor", Common, StepAndCompleat, 6 - 1, ""),
            ("Ichor", Uncommon, StepAndCompleat, 7 + 1, ""),
            ("Borderless ichor", Rare, StepAndCompleat, 16, ""),
            ("Borderless ichor", Mythic, StepAndCompleat, 11, ""),
            ("Borderless manga", Rare, StepAndCompleat, 10, ""),
            ("Borderless manga", Mythic, StepAndCompleat, 5 + 1, ""),
            ("Phyrexian language", Mythic, StepAndCompleat, 6, ""),
            ("Borderless concept Praetor", Mythic, StepAndCompleat, 5, ""),
        ],
        // Three of the lines have Elesh Norn as well, whom the page counts separately.
        ("Booster Fun", 1) => &[
            ("Borderless dual land", Rare, Nonfoil, 5, "13"),
            ("Borderless ichor", Rare, Nonfoil, 16, "41"),
            ("Borderless ichor", Mythic, Nonfoil, 10 + 1, "13"),
            ("Borderless manga", Rare, Nonfoil, 10, "25"),
            ("Borderless manga", Mythic, Nonfoil, 5 + 1, "3"),
            ("Phyrexian language", Mythic, Nonfoil, 5 + 1, "3"),
            ("Borderless concept Praetor", Mythic, Nonfoil, 5, ""),
        ],
        ("Foil Booster Fun", 1) => &[
            ("Extended art", Rare, Foil, 0, ""),
            ("Extended art", Mythic, Foil, 0, ""),
            ("Borderless dual land", Rare, Foil, 5, ""),
            ("Borderless ichor", Rare, Foil, 16, ""),
            ("Borderless ichor", Mythic, Foil, 10 + 1, ""),
            ("Borderless manga", Rare, Foil, 10, ""),
            ("Borderless manga", Mythic, Foil, 5 + 1, ""),
            ("Phyrexian language", Mythic, Foil, 5 + 1, ""),
            ("Borderless concept Praetor", Mythic, Foil, 5, ""),
        ],
        _ => &[],
    });
}

/// "There are 6 commons (38%), 7 uncommons (29%), 26 rares (22%), and 28 mythic rares (11%)":
/// <https://magic.wizards.com/en/news/feature/collecting-phyrexia-all-will-be-one>
#[test]
fn step_and_compleat_foils_have_the_published_rarities() {
    let booster = product("one-collector");
    // The rarity of a card's regular version, since one of the commons has another symbol here.
    let names = |sheet_name| -> HashSet<&str> {
        let cards = sheet(&booster, sheet_name).into_iter();
        cards.map(|card| card.name.as_str()).collect()
    };
    let (common, uncommon) = (names("common"), names("uncommon"));
    let mut found = [(0, 0.0); 4];
    for (index, card) in booster.cards.iter().enumerate() {
        let copies = booster.copies_per_pack(index, StepAndCompleat);
        if copies > 0.0 {
            let rarity = match card.rarity {
                _ if common.contains(card.name.as_str()) => 0,
                _ if uncommon.contains(card.name.as_str()) => 1,
                Rare => 2,
                _ => 3,
            };
            found[rarity].0 += 1;
            found[rarity].1 += copies * 100.0;
        }
    }
    let published = [(6, "38"), (7, "29"), (26, "22"), (28, "11")];
    for ((cards, chance), (listed, figure)) in found.into_iter().zip(published) {
        assert_eq!(cards, listed);
        assert!(agrees(chance, figure), "{chance:.3}%, published {figure}%");
    }
}

/// <https://magic.wizards.com/en/news/feature/collecting-phyrexia-all-will-be-one>
#[test]
fn phyrexian_mythics_with_several_versions_are_as_scarce_as_published() {
    let booster = product("one-collector");
    // "5 mythic rare borderless concept praetors (less than 2%)"
    let praetors = percent(&booster, "Booster Fun", |kind| {
        kind.treatment == "Borderless concept Praetor"
    });
    assert!(praetors < 2.0, "{praetors:.3}%");
    // Elesh Norn has three more versions, "each less than 1% of the time".
    for treatment in ["Borderless ichor", "Borderless manga", "Phyrexian language"] {
        let (_, chance) = in_100_packs(&booster, Nonfoil, |card| {
            card.name.starts_with("Elesh Norn") && card.treatment == treatment
        });
        assert!(agrees(chance, "<1"), "{treatment}: {chance:.3}%");
    }
}

/// "You get an extended-art rare or mythic rare in foil 49% of the time. The remaining 51% of
/// cards are distributed proportional to the rates described in the previous slot":
/// <https://magic.wizards.com/en/news/feature/collecting-phyrexia-all-will-be-one>
#[test]
fn half_of_the_best_phyrexian_foils_have_extended_art() {
    let booster = product("one-collector");
    let slot = "Foil Booster Fun";
    let extended = percent(&booster, slot, |kind| kind.treatment == "Extended art");
    assert!(agrees(extended, "49"), "{extended:.3}%");
    let rest = percent(&booster, slot, |kind| kind.treatment != "Extended art");
    assert!(agrees(rest, "51"), "{rest:.3}%");
    for treatment in [
        "Borderless dual land",
        "Borderless ichor",
        "Borderless manga",
    ] {
        let share = |slot| percent(&booster, slot, |kind| kind.treatment == treatment);
        let ratio = share(slot) / share("Booster Fun") / (rest / 100.0);
        assert!((ratio - 1.0).abs() < 1e-9, "{treatment}: {ratio}");
    }
}

/// <https://magic.wizards.com/en/news/feature/collecting-march-of-the-machine>, which has
/// percentages only for the finishes of the Multiverse Legends. The tokens are from
/// <https://magic.wizards.com/en/news/card-preview/the-tokens-of-march-of-the-machine>.
#[test]
fn march_of_the_machine_matches_the_published_list() {
    check_contents("mom-collector", |slot| match slot {
        // 18 tokens, 3 Incubators, 3 emblems and 2 Treasures.
        ("Foil token", 1) => &[("Token", Extra, Foil, 18 + 3 + 3 + 2, "")],
        // "including standard basic lands"
        ("Foil commons", 5) => &[("", Common, Foil, 0, ""), ("", Land, Foil, 0, "")],
        ("Foil uncommons", 2) => &[("", Uncommon, Foil, 0, "")],
        ("Foil full-art land", 1) => &[("Full-art land", Land, Foil, 10, "")],
        ("Foil rare or mythic", 1) => &[("", Rare, Foil, 0, ""), ("", Mythic, Foil, 0, "")],
        ("Booster Fun", 1) => &[
            ("Planar frame", Rare, Nonfoil, 18, ""),
            ("Planar frame", Mythic, Nonfoil, 10, ""),
            ("Borderless planeswalker", Mythic, Nonfoil, 3, ""),
            ("Extended art", Rare, Nonfoil, 31, ""),
            ("Extended art", Mythic, Nonfoil, 2, ""),
        ],
        ("Commander or Jumpstart rare or mythic", 1) => &[
            ("Extended art", Rare, Nonfoil, 42 + 5, ""),
            ("Extended art", Mythic, Nonfoil, 12, ""),
        ],
        ("Foil Multiverse Legends uncommon", 1) => {
            &[("Multiverse Legends", Uncommon, Foil, 20, "")]
        }
        ("Etched or halo Multiverse Legends uncommon", 1) => &[
            ("Multiverse Legends", Uncommon, Etched, 20, "75"),
            ("Multiverse Legends", Uncommon, Halo, 20, "24"),
            (
                "Serialized Multiverse Legends",
                Uncommon,
                DoubleRainbow,
                20,
                "<1",
            ),
        ],
        ("Foil Booster Fun", 1) => &[
            ("Planar frame", Rare, Foil, 18, ""),
            ("Planar frame", Mythic, Foil, 10, ""),
            ("Borderless planeswalker", Mythic, Foil, 3, ""),
            ("Extended art", Rare, Foil, 0, ""),
            ("Extended art", Mythic, Foil, 0, ""),
            ("Serialized Praetor", Mythic, DoubleRainbow, 5, "<1"),
        ],
        // The percentages of this slot are in the test below.
        ("Multiverse Legends rare or mythic", 1) => &[
            ("Multiverse Legends", Rare, Foil, 30, ""),
            ("Multiverse Legends", Mythic, Foil, 15, ""),
            ("Multiverse Legends", Rare, Etched, 30, ""),
            ("Multiverse Legends", Mythic, Etched, 15, ""),
            ("Multiverse Legends", Rare, Halo, 30, ""),
            ("Multiverse Legends", Mythic, Halo, 15, ""),
            ("Serialized Multiverse Legends", Rare, DoubleRainbow, 30, ""),
            (
                "Serialized Multiverse Legends",
                Mythic,
                DoubleRainbow,
                15,
                "",
            ),
        ],
        _ => &[],
    });
}

/// <https://magic.wizards.com/en/news/feature/collecting-march-of-the-machine> has these for
/// rares and mythics together.
#[test]
fn rare_multiverse_legends_have_the_published_finishes() {
    let booster = product("mom-collector");
    let published = [
        (Foil, "75"),
        (Etched, "14"),
        (Halo, "10"),
        (DoubleRainbow, "<1"),
    ];
    for (finish, figure) in published {
        let slot = "Multiverse Legends rare or mythic";
        let chance = percent(&booster, slot, |kind| kind.finish == finish);
        assert!(agrees(chance, figure), "{finish:?}: {chance:.3}%");
    }
}

/// 500 copies of each serialized card, and "less than 1% of Collector Boosters contain a
/// serialized Multiverse Legends card":
/// <https://magic.wizards.com/en/news/feature/collecting-march-of-the-machine>
///
/// That there are 3.3 million packs is an estimate from the numbers of the boosters around it:
/// <https://blog.mtgprice.com/2026/10/09/the-six-million-pack-question-and-some-potential-answers/>
#[test]
fn serialized_multiverse_legends_have_500_copies() {
    let booster = product("mom-collector");
    let draws = booster.slots.iter().flat_map(|slot| &slot.draws);
    let serialized: Vec<_> = draws.filter(|draw| draw.finish == DoubleRainbow).collect();
    assert_eq!(serialized.len(), 3);
    assert!(serialized.iter().all(|draw| draw.numbered == Some(500)));
    let mut cards = 0;
    for (index, card) in booster.cards.iter().enumerate() {
        let copies = booster.copies_per_pack(index, DoubleRainbow) * 3.3e6;
        if copies > 0.0 {
            cards += 1;
            assert!(
                (copies / 500.0 - 1.0).abs() < 0.03,
                "{}: {copies:.0}",
                card.name
            );
        }
    }
    assert_eq!(cards, 65 + 5);
    let (_, legends) = in_100_packs(&booster, DoubleRainbow, |card| {
        card.treatment == "Serialized Multiverse Legends"
    });
    assert!(agrees(legends, "<1"), "{legends:.3}%");
}

/// <https://magic.wizards.com/en/news/feature/collecting-the-lord-of-the-rings-tales-of-middle-earth>
#[test]
fn tales_of_middle_earth_matches_the_published_list() {
    // This article cuts some percentages off instead of rounding them.
    check_contents("ltr-collector", |slot| match slot {
        ("Foil commons", 3) => &[("", Common, Foil, 101, "")],
        // The article has a limit for each ring, which is checked below.
        ("Foil common or ring", 1) => &[
            ("", Common, Foil, 101, ""),
            ("Elven Sol Ring", Mythic, Nonfoil, 1, "<1"),
            ("Dwarven Sol Ring", Mythic, Nonfoil, 1, "<1"),
            ("Human Sol Ring", Mythic, Nonfoil, 1, "<1"),
            ("Serialized Elven Sol Ring", Mythic, DoubleRainbow, 1, "<1"),
            (
                "Serialized Dwarven Sol Ring",
                Mythic,
                DoubleRainbow,
                1,
                "<1",
            ),
            ("Serialized Human Sol Ring", Mythic, DoubleRainbow, 1, "<1"),
            ("One of one", Mythic, Foil, 1, "<1"),
        ],
        ("Foil uncommons", 2) => &[("", Uncommon, Foil, 79, "")],
        ("Foil map land", 1) => &[("Middle-earth map land", Land, Foil, 10, "")],
        ("Foil rare or mythic", 1) => {
            &[("", Rare, Foil, 60, "85.7"), ("", Mythic, Foil, 20, "14.3")]
        }
        ("Extended-art rare or mythic", 1) => &[
            ("Extended art", Rare, Nonfoil, 28, "86.1"),
            ("Extended art", Mythic, Nonfoil, 9, "13.9"),
        ],
        ("Commander rare or mythic", 1) => &[
            ("Extended art", Rare, Nonfoil, 81, "94.2"),
            ("Extended art", Mythic, Nonfoil, 10, "5.8"),
        ],
        ("Showcase uncommon or Nazgûl", 1) => &[
            ("Showcase Ring", Uncommon, Nonfoil, 10, "91"),
            ("", Uncommon, Nonfoil, 9, "9"),
        ],
        // Showcase cards and lands have one figure for both rarities, checked below. The article
        // has 31.3% for Realms and Relics, which is 31.25% rounded up.
        ("Booster Fun", 1) => &[
            ("Showcase Ring", Rare, Nonfoil, 14, ""),
            ("Showcase Ring", Mythic, Nonfoil, 6, ""),
            ("Borderless land", Rare, Nonfoil, 5, ""),
            ("Borderless land", Mythic, Nonfoil, 1, ""),
            ("Realms and Relics", Mythic, Nonfoil, 30, "31.25"),
        ],
        ("Borderless scene", 1) => &[
            ("Borderless scene", Common, Nonfoil, 9, "37.5"),
            ("Borderless scene", Uncommon, Nonfoil, 14, "29.2"),
            ("Borderless scene", Rare, Nonfoil, 21, "27.3…"),
            ("Borderless scene", Mythic, Nonfoil, 9, "6"),
        ],
        // "One of the listed cards": the numbers are those of the slots before.
        ("Foil Booster Fun common or uncommon", 1) => &[
            ("Showcase Ring", Uncommon, Foil, 10, "23.3"),
            ("Borderless scene", Common, Foil, 9, "41.8…"),
            ("Borderless scene", Uncommon, Foil, 14, "32.6"),
            ("", Uncommon, Foil, 9, "2.3"),
        ],
        ("Foil Booster Fun", 1) => &[
            ("Realms and Relics", Mythic, Surge, 30, "0.8"),
            ("Showcase Ring", Rare, Foil, 14, "24.8"),
            ("Showcase Ring", Mythic, Foil, 6, "5.0"),
            ("Borderless land", Rare, Foil, 5, "9.9"),
            ("Borderless land", Mythic, Foil, 1, "1.2"),
            ("Borderless scene", Rare, Foil, 21, "39.7"),
            ("Borderless scene", Mythic, Foil, 9, "8.7"),
            ("Extended art", Mythic, Foil, 8, "9.9"),
        ],
        // The article does not mention it. "The Tokens of The Lord of the Rings: Tales of
        // Middle-earth" has the number.
        ("Foil token", 1) => &[("Token", Extra, Foil, 12, "")],
        _ => &[],
    });

    let booster = product("ltr-collector");
    for (treatment, published) in [("Showcase Ring", "50"), ("Borderless land", "18.7…")] {
        let chance = percent(&booster, "Booster Fun", |kind| kind.treatment == treatment);
        assert!(agrees(chance, published), "{treatment}: {chance:.3}%");
    }

    // "5 new-to-Magic rares" from Jumpstart, "8 new rares and 2 new mythic rares" from the Starter
    // Kit, and "68 new rares" and "8 new mythic rares from the Commander decks".
    let commander = sheet(&booster, "commander");
    for (set, rarity, cards, copies) in [
        ("LTR", Rare, 5 + 8, 2),
        ("LTR", Mythic, 2, 1),
        ("LTC", Rare, 68, 2),
        ("LTC", Mythic, 8, 1),
    ] {
        let wanted = |card: &&&Card| card.set == set && card.rarity == rarity;
        assert_eq!(commander.iter().filter(wanted).count(), cards * copies);
    }
}

/// Wizards says how many copies of each ring there are, and what their odds are below:
/// <https://magic.wizards.com/en/news/feature/collecting-the-lord-of-the-rings-tales-of-middle-earth>.
///
/// The limit of the one of one means more than 3.33 million packs in English. MTGPrice has 3.3
/// million: <https://blog.mtgprice.com/2026/10/09/the-six-million-pack-question-and-some-potential-answers/>.
#[test]
fn tales_of_middle_earth_packs_hold_the_known_number_of_rings() {
    let booster = product("ltr-collector");
    let packs = 3.4e6;
    // Treatment, finish, number of copies, whether they are numbered, and the limit in percent.
    let rings = [
        ("Elven Sol Ring", Nonfoil, 3_000, false, 0.1),
        ("Dwarven Sol Ring", Nonfoil, 7_000, false, 0.25),
        ("Human Sol Ring", Nonfoil, 9_000, false, 0.3),
        ("Serialized Elven Sol Ring", DoubleRainbow, 300, true, 0.01),
        (
            "Serialized Dwarven Sol Ring",
            DoubleRainbow,
            700,
            true,
            0.025,
        ),
        ("Serialized Human Sol Ring", DoubleRainbow, 900, true, 0.03),
        ("One of one", Foil, 1, true, 0.000_03),
    ];
    for (treatment, finish, copies, is_numbered, limit) in rings {
        let chance = percent(&booster, "Foil common or ring", |kind| {
            kind.treatment == treatment
        });
        assert!(chance < limit, "{treatment}: {chance}%");
        let found = chance / 100.0 * packs;
        let difference = found / f64::from(copies) - 1.0;
        assert!(difference.abs() < 0.01, "{treatment}: {found:.2}");

        let draws = booster.slots.iter().flat_map(|slot| &slot.draws);
        let draw = draws.clone().find(|draw| {
            let first = booster.sheets[draw.sheet].positions[0];
            booster.cards[first].treatment == treatment
        });
        let draw = draw.unwrap();
        assert_eq!(draw.finish, finish, "{treatment}");
        assert_eq!(draw.numbered, is_numbered.then_some(copies), "{treatment}");
        assert!(draw.estimate, "{treatment}");
    }
}

/// "Printed in the Black Speech of Sauron", and "the language of the High Elves, Quenya":
/// <https://magic.wizards.com/en/news/feature/collecting-the-lord-of-the-rings-tales-of-middle-earth>
#[test]
fn only_the_rings_of_power_are_in_another_language() {
    for card in product("ltr-collector").cards {
        let expected = match card.treatment.as_str() {
            "One of one" => "the Black Speech",
            ring if ring.ends_with("Sol Ring") => "Quenya",
            _ => "",
        };
        assert_eq!(card.language, expected, "{} {}", card.set, card.number);
    }
}

/// "Each of the nine Nazgûl cards shows up at an equal rate":
/// <https://magic.wizards.com/en/news/feature/collecting-the-lord-of-the-rings-tales-of-middle-earth>
#[test]
fn all_nine_nazgul_are_equally_frequent() {
    let booster = product("ltr-collector");
    let cards = booster.cards.iter().enumerate();
    let nazgul = cards.filter(|(_, card)| card.name == "Nazgûl");
    let nazgul: Vec<usize> = nazgul.map(|(index, _)| index).collect();
    assert_eq!(nazgul.len(), 9);
    for finish in [Nonfoil, Foil] {
        let expected = booster.copies_per_pack(nazgul[0], finish);
        assert!(expected > 0.0);
        for &card in &nazgul {
            let copies = booster.copies_per_pack(card, finish);
            assert!((copies / expected - 1.0).abs() < 1e-9);
        }
    }
}

/// The part about the Special Edition Collector Booster in
/// <https://magic.wizards.com/en/news/feature/collecting-the-lord-of-the-rings-tales-of-middle-earth>
#[test]
fn the_lord_of_the_rings_holiday_matches_the_published_list() {
    check_contents("ltr-special", |slot| match slot {
        ("Commons", 2) => &[("Showcase scroll", Common, Nonfoil, 101, "")],
        // With the nine versions of Nazgûl.
        ("Uncommons", 2) => &[("Showcase scroll", Uncommon, Nonfoil, 79 + 9, "")],
        ("Silver foil commons", 2) => &[("Showcase scroll", Common, Silver, 101, "")],
        ("Silver foil uncommons", 2) => &[("Showcase scroll", Uncommon, Silver, 79 + 9, "")],
        ("Surge foil map land", 1) => &[("Middle-earth map land", Land, Surge, 10, "")],
        // These two have a figure for each set, checked below.
        ("Rare or mythic", 1) => &[
            ("Showcase scroll", Rare, Nonfoil, 60 + 72, ""),
            ("Showcase scroll", Mythic, Nonfoil, 20 + 8, ""),
        ],
        ("Silver foil rare or mythic", 1) => &[
            ("Showcase scroll", Rare, Silver, 60 + 72, ""),
            ("Showcase scroll", Mythic, Silver, 20 + 8, ""),
        ],
        ("Scene or Jumpstart rare or mythic", 1) => &[
            ("Borderless scene", Rare, Nonfoil, 20, "74"),
            ("Borderless scene", Mythic, Nonfoil, 4, "7"),
            ("Extended art", Rare, Nonfoil, 5, "19"),
        ],
        ("Surge foil extended-art rare or mythic", 1) => &[
            ("Extended art", Rare, Surge, 28, "86"),
            ("Extended art", Mythic, Surge, 9, "14"),
        ],
        ("Surge foil Booster Fun", 1) => &[
            // "Just under 0.2%", which is checked below.
            (
                "Serialized Realms and Relics",
                Mythic,
                DoubleRainbow,
                30,
                "0.2",
            ),
            ("Realms and Relics", Mythic, Surge, 30, "12.6"),
            ("Showcase Ring", Uncommon, Surge, 10, "50.0"),
            ("Showcase Ring", Rare, Surge, 14, "11.7"),
            ("Showcase Ring", Mythic, Surge, 6, "2.5"),
            ("Borderless land", Rare, Surge, 5, "4.2"),
            ("Borderless land", Mythic, Surge, 1, "0.4"),
            ("Borderless scene", Rare, Surge, 20, "16.7"),
            ("Borderless scene", Mythic, Surge, 4, "1.7"),
        ],
        // The cards of this slot are drawn in the one before, so their numbers are checked below.
        ("Brothers Hildebrandt or poster", 1) => &[
            (
                "Serialized borderless poster",
                Mythic,
                DoubleRainbow,
                0,
                "0.1",
            ),
            ("Borderless poster", Mythic, Nonfoil, 0, "11.1"),
            ("Borderless poster", Mythic, Foil, 0, "11.1"),
            (
                "Borderless Brothers Hildebrandt",
                Uncommon,
                Nonfoil,
                0,
                "25.0",
            ),
            (
                "Borderless Brothers Hildebrandt",
                Uncommon,
                Silver,
                0,
                "25.0",
            ),
            ("Borderless Brothers Hildebrandt", Rare, Nonfoil, 0, "11.1"),
            ("Borderless Brothers Hildebrandt", Rare, Silver, 0, "11.1"),
            ("Borderless Brothers Hildebrandt", Mythic, Nonfoil, 0, "2.8"),
            // 2.77%, the same as in the line above. Rounded up like there, it would be 2.8%, and
            // the figures of the slot would add up to 100.1%.
            ("Borderless Brothers Hildebrandt", Mythic, Silver, 0, "2.7…"),
        ],
        // The article says that they are the tokens of the June booster.
        ("Surge foil token", 1) => &[("Token", Extra, Surge, 12, "")],
        _ => &[],
    });

    let booster = product("ltr-special");
    let scrolls = sheet(&booster, "scroll rare or mythic");
    for (set, rarity, cards, published) in [
        ("LTR", Rare, 60, "41"),
        ("LTR", Mythic, 20, "7"),
        ("LTC", Rare, 72, "49"),
        ("LTC", Mythic, 8, "3"),
    ] {
        let wanted = |card: &&&Card| card.set == set && card.rarity == rarity;
        let found: Vec<_> = scrolls.iter().filter(wanted).collect();
        let chance = found.len() as f64 / scrolls.len() as f64 * 100.0;
        assert!(agrees(chance, published), "{set} {rarity:?}: {chance:.3}%");
        let numbers: HashSet<_> = found.iter().map(|card| &card.number).collect();
        assert_eq!(numbers.len(), cards, "{set} {rarity:?}");
    }

    for (name, rarity, cards) in [
        ("serialized poster", Mythic, 20),
        ("poster", Mythic, 20),
        ("foil poster", Mythic, 20),
        ("hildebrandt uncommon", Uncommon, 5),
        ("silver foil hildebrandt uncommon", Uncommon, 5),
        ("hildebrandt rare or mythic", Rare, 10),
        ("hildebrandt rare or mythic", Mythic, 5),
        ("silver foil hildebrandt rare or mythic", Rare, 10),
        ("silver foil hildebrandt rare or mythic", Mythic, 5),
    ] {
        let sheet = sheet(&booster, name).into_iter();
        let numbers = sheet.filter(|card| card.rarity == rarity);
        let numbers: HashSet<_> = numbers.map(|card| &card.number).collect();
        assert_eq!(numbers.len(), cards, "{name}, {rarity:?}");
    }
}

/// Wizards says that one of the last two cards is an uncommon and the other a rare or mythic rare:
/// <https://magic.wizards.com/en/news/feature/collecting-the-lord-of-the-rings-tales-of-middle-earth>.
///
/// The product sheet for shops therefore counts 5 uncommons, besides 4 commons, a land and 5 rares
/// or better, and 5 or 6 cards in silver foil:
/// <https://media.wizards.com/2023/wpn/marketing_materials/ltr/ltrholiday_pds_en.zip>.
#[test]
fn one_of_the_last_two_cards_of_a_holiday_pack_is_an_uncommon() {
    let booster = product("ltr-special");
    let mut rng = StdRng::seed_from_u64(6);
    for _ in 0..20_000 {
        let pack = booster.open(&mut rng);
        let rarities: Vec<_> = pack.iter().map(|p| booster.cards[p.card].rarity).collect();
        let number = |rarity| rarities.iter().filter(|&&found| found == rarity).count();
        assert_eq!((number(Common), number(Uncommon)), (4, 5));
        assert_eq!((number(Rare) + number(Mythic), number(Land)), (5, 1));
        let last = rarities[13..15]
            .iter()
            .filter(|&&rarity| rarity == Uncommon);
        assert_eq!(last.count(), 1, "{rarities:?}");
        assert_eq!(rarities[15], Extra);
        let silver = pack.iter().filter(|pull| pull.finish == Silver);
        assert!(matches!(silver.count(), 5 | 6));
    }
}

/// Wizards numbered 100 copies of each of these cards, and gives "just under 0.2%" and 0.1%:
/// <https://magic.wizards.com/en/news/feature/collecting-the-lord-of-the-rings-tales-of-middle-earth>.
///
/// With exactly 0.2%, MTGPrice comes to 1.5 million packs, so there are a few more:
/// <https://blog.mtgprice.com/2023/09/29/the-math-of-lord-of-the-rings-special-holiday-edition/>.
#[test]
fn holiday_packs_hold_a_hundred_copies_of_each_numbered_card() {
    let booster = product("ltr-special");
    let packs = 1.6e6;
    let mut numbered = 0;
    for draw in booster.slots.iter().flat_map(|slot| &slot.draws) {
        if draw.finish != DoubleRainbow {
            assert_eq!(draw.numbered, None);
            continue;
        }
        assert_eq!(draw.numbered, Some(100));
        assert!(draw.estimate);
        for &card in &booster.sheets[draw.sheet].positions {
            let copies = booster.copies_per_pack(card, DoubleRainbow) * packs;
            assert!((copies - 100.0).abs() < 1.0, "{copies:.2}");
            numbered += 1;
        }
    }
    assert_eq!(numbered, 30 + 20);
    let relics = percent(&booster, "Surge foil Booster Fun", |kind| {
        kind.finish == DoubleRainbow
    });
    assert!(relics < 0.2, "{relics:.4}%");
}

/// Wizards says that all nine together are as frequent as any other uncommon:
/// <https://magic.wizards.com/en/news/feature/collecting-the-lord-of-the-rings-tales-of-middle-earth>
#[test]
fn nine_nazgul_scrolls_share_the_place_of_one_uncommon() {
    let booster = product("ltr-special");
    for finish in [Nonfoil, Silver] {
        let (mut nazgul, mut others) = (0, 0);
        for (index, card) in booster.cards.iter().enumerate() {
            if card.treatment != "Showcase scroll" || card.rarity != Uncommon {
                continue;
            }
            let (count, share) = match card.name.as_str() {
                "Nazgûl" => (&mut nazgul, 1.0 / 9.0),
                _ => (&mut others, 1.0),
            };
            *count += 1;
            let copies = booster.copies_per_pack(index, finish);
            let expected = 2.0 / 80.0 * share;
            assert!((copies / expected - 1.0).abs() < 1e-9, "{}", card.number);
        }
        assert_eq!((nazgul, others), (9, 79));
    }
}

/// Wizards says that neither the Sol Rings nor the one-of-one are in this booster:
/// <https://magic.wizards.com/en/news/feature/collecting-the-lord-of-the-rings-tales-of-middle-earth>
#[test]
fn holiday_packs_have_no_rings_of_power() {
    for card in product("ltr-special").cards {
        assert_ne!(card.name, "Sol Ring");
        assert_eq!(card.language, "", "{} {}", card.set, card.number);
    }
}

/// <https://magic.wizards.com/en/news/feature/collecting-wilds-of-eldraine>. The tokens are from
/// <https://magic.wizards.com/en/news/card-preview/the-tokens-of-wilds-of-eldraine>.
#[test]
fn wilds_of_eldraine_matches_the_published_list() {
    check_contents("woe-collector", |slot| match slot {
        ("Foil token", 1) => &[("Token", Extra, Foil, 14, "")],
        ("Foil commons", 4) => &[("", Common, Foil, 101, "")],
        ("Foil uncommons", 3) => &[("", Uncommon, Foil, 80, "")],
        ("Foil storybook land", 1) => &[("Storybook land", Land, Foil, 5, "")],
        ("Enchanting Tales uncommon", 1) => &[("Enchanting Tales", Uncommon, Nonfoil, 18, "")],
        ("Foil Enchanting Tales uncommon", 1) => &[("Enchanting Tales", Uncommon, Foil, 18, "")],
        ("Foil rare or mythic", 1) => {
            &[("", Rare, Foil, 60, "85.7"), ("", Mythic, Foil, 20, "14.3")]
        }
        // The main set, Jumpstart, the Commander cards of Set Boosters, and two Commander decks
        // with 8 new rares and 2 new mythics each.
        ("Extended art", 1) => &[
            ("Extended art", Rare, Nonfoil, 39 + 5 + 6 + 2 * 8, ""),
            ("Extended art", Mythic, Nonfoil, 8 + 2 + 2 * 2, ""),
            ("Extended art", Rare, Foil, 6, ""),
            ("Extended art", Mythic, Foil, 6, ""),
        ],
        // The page counts Kellan, who has both versions, separately from the other mythics.
        ("Showcase or borderless", 1) => &[
            ("Showcase adventure", Rare, Nonfoil, 13, "54.2"),
            ("Showcase adventure", Mythic, Nonfoil, 6 + 1, ""),
            ("Borderless", Rare, Nonfoil, 5, "20.8"),
            ("Borderless", Mythic, Nonfoil, 5 + 1, ""),
        ],
        ("Enchanting Tales rare or mythic", 1) => &[
            ("Enchanting Tales", Rare, Nonfoil, 30, "73.3"),
            ("Enchanting Tales", Mythic, Nonfoil, 15, "10.0"),
            ("Anime borderless", Rare, Nonfoil, 5, "6.7"),
            ("Anime borderless", Mythic, Nonfoil, 15, "10.0"),
        ],
        ("Foil Booster Fun", 1) => &[
            ("Extended art", Rare, Foil, 39, "38.8"),
            ("Extended art", Mythic, Foil, 8, "4.0"),
            ("Showcase adventure", Rare, Foil, 13, ""),
            ("Showcase adventure", Mythic, Foil, 7, ""),
            ("Borderless", Rare, Foil, 5, ""),
            ("Borderless", Mythic, Foil, 6, ""),
            ("Enchanting Tales", Rare, Foil, 30, "24.4"),
            ("Enchanting Tales", Mythic, Foil, 15, "3.3"),
            ("Anime borderless", Rare, Foil, 5, "1.1"),
            ("Anime borderless", Mythic, Foil, 15, "1.7"),
            ("Anime borderless", Rare, Confetti, 5, "1.1"),
            ("Anime borderless", Mythic, Confetti, 15, "1.7"),
        ],
        _ => &[],
    });

    // What the page gives for several kinds together.
    let booster = product("woe-collector");
    let foils = percent(&booster, "Extended art", |kind| kind.finish == Foil);
    assert!(agrees(foils, "10.5"), "{foils:.3}%");
    let slot = "Foil Booster Fun";
    for (treatment, figure) in [("Showcase adventure", "16.2"), ("Borderless", "7.7")] {
        let chance = percent(&booster, slot, |kind| kind.treatment == treatment);
        assert!(agrees(chance, figure), "{treatment}: {chance:.3}%");
    }
    let confetti = percent(&booster, slot, |kind| kind.finish == Confetti);
    assert!(agrees(confetti, "2.8"), "{confetti:.3}%");
}

/// "Each version shows up half as often as a mythic rare in the equivalent treatment (2.1% in
/// total)": <https://magic.wizards.com/en/news/feature/collecting-wilds-of-eldraine>
#[test]
fn eldraine_mythics_are_as_frequent_as_published_without_kellan() {
    let booster = product("woe-collector");
    let treatments = ["Showcase adventure", "Borderless"];
    let mythics = |treatments: &[&str], kellan| {
        in_100_packs(&booster, Nonfoil, |card| {
            card.rarity == Mythic
                && treatments.contains(&card.treatment.as_str())
                && card.name.starts_with("Kellan") == kellan
        })
    };
    for (treatment, cards, published) in
        [(&treatments[..1], 6, "12.5"), (&treatments[1..], 5, "10.4")]
    {
        let (found, chance) = mythics(treatment, false);
        assert_eq!(found, cards, "{treatment:?}");
        assert!(agrees(chance, published), "{treatment:?}: {chance:.3}%");
    }
    let (versions, chance) = mythics(&treatments, true);
    assert_eq!(versions, 2);
    assert!(agrees(chance, "2.1"), "{chance:.3}%");
}

/// <https://magic.wizards.com/en/news/feature/collecting-the-lost-caverns-of-ixalan>
#[test]
fn lost_caverns_of_ixalan_matches_the_published_list() {
    // Where the article has one figure for several treatments, it is checked below.
    check_contents("lci-collector", |slot| match slot {
        ("Foil commons", 4) => &[("", Common, Foil, 108, "")],
        ("Foil uncommons", 3) => &[("", Uncommon, Foil, 92, "")],
        ("Foil full-art land", 1) => &[("Full-art land", Land, Foil, 5, "")],
        ("Foil Booster Fun uncommon", 1) => &[
            ("Legends of Ixalan", Uncommon, Foil, 8, "55"),
            ("Borderless dinosaur", Uncommon, Foil, 6, "41"),
            ("Special Guest", Uncommon, Foil, 5, "3"),
        ],
        ("Foil rare or mythic", 1) => {
            &[("", Rare, Foil, 64, "85.3"), ("", Mythic, Foil, 22, "14.7")]
        }
        ("Extended-art rare or mythic", 1) => &[
            ("Extended art", Rare, Nonfoil, 38, "97.4"),
            ("Extended art", Mythic, Nonfoil, 2, "2.6"),
        ],
        ("Commander rare or mythic", 1) => &[
            ("Extended art", Rare, Nonfoil, 0, ""),
            ("Extended art", Mythic, Nonfoil, 0, ""),
            ("Legends of Ixalan", Mythic, Nonfoil, 0, ""),
            ("Borderless dinosaur", Mythic, Nonfoil, 0, ""),
            ("Extended art", Rare, Foil, 6, ""),
            ("Extended art", Mythic, Foil, 0, ""),
            ("Legends of Ixalan", Mythic, Foil, 0, ""),
            ("Borderless dinosaur", Mythic, Foil, 0, ""),
        ],
        ("Booster Fun", 1) => &[
            ("Legends of Ixalan", Rare, Nonfoil, 8, "22.5"),
            ("Legends of Ixalan", Mythic, Nonfoil, 0, ""),
            ("Gods of Ixalan", Mythic, Nonfoil, 6, ""),
            ("Borderless dinosaur", Rare, Nonfoil, 0, ""),
            ("Borderless dinosaur", Mythic, Nonfoil, 0, ""),
            ("Borderless Oltec", Rare, Nonfoil, 0, ""),
            ("Borderless Oltec", Mythic, Nonfoil, 0, ""),
            ("Borderless land", Rare, Nonfoil, 0, ""),
        ],
        // Five basic lands and Command Tower, a common.
        ("Jurassic World Collection", 1) => &[
            ("Jurassic World Collection", Rare, Nonfoil, 20, "36.3"),
            ("Jurassic World land", Land, Nonfoil, 5, ""),
            ("Jurassic World land", Common, Nonfoil, 1, ""),
            ("Jurassic World Collection", Rare, Foil, 20, "8.9"),
            ("Jurassic World land", Land, Foil, 5, ""),
            ("Jurassic World land", Common, Foil, 1, ""),
            ("Emblem variant", Rare, Embossed, 19, "<1"),
        ],
        ("Foil Booster Fun", 1) => &[
            ("Extended art", Rare, Foil, 38, "46.7"),
            ("Extended art", Mythic, Foil, 2, "1.2"),
            ("Legends of Ixalan", Rare, Foil, 8, "9.8"),
            ("Legends of Ixalan", Mythic, Foil, 0, ""),
            ("Gods of Ixalan", Mythic, Foil, 6, ""),
            ("Borderless dinosaur", Rare, Foil, 0, ""),
            ("Borderless dinosaur", Mythic, Foil, 0, ""),
            ("Borderless Oltec", Rare, Foil, 0, ""),
            ("Borderless Oltec", Mythic, Foil, 0, ""),
            ("Borderless land", Rare, Foil, 0, ""),
            ("Special Guest", Rare, Foil, 0, ""),
            ("Special Guest", Mythic, Foil, 0, ""),
            ("Special Guest", Mythic, NeonInk, 6, "<1"),
            ("Borderless Oltec", Mythic, NeonInk, 5, "<1"),
        ],
        // "The Tokens of The Lost Caverns of Ixalan" has the number: 18 and 2 of Jurassic World.
        ("Foil token", 1) => &[("Token", Extra, Foil, 18 + 2, "")],
        _ => &[],
    });

    // One figure for several treatments. Among the non-foil cards Quintorius Kand has one of his
    // own. Among the foil ones the article counts him as the twelfth showcase mythic, but not as the
    // ninth borderless one, although the 4.9% only comes out with him.
    let booster = product("lci-collector");
    let showcase = |card: &Card| card.treatment.ends_with(" of Ixalan");
    let borderless = |card: &Card| card.treatment.starts_with("Borderless");
    let guest = |card: &Card| card.treatment == "Special Guest";
    let jurassic_land = |card: &Card| card.treatment == "Jurassic World land";
    let quintorius = |card: &Card| card.name == "Quintorius Kand";
    type Wanted<'a> = &'a dyn Fn(&Card) -> bool;
    let sums: [(Finish, &[Rarity], usize, &str, Wanted<'_>); 10] = [
        (Nonfoil, &[Land, Common], 6, "43.6", &jurassic_land),
        (Foil, &[Land, Common], 6, "10.7", &jurassic_land),
        (Nonfoil, &[Mythic], 11, "14.8", &|card| {
            showcase(card) && !quintorius(card)
        }),
        (Nonfoil, &[Rare], 18, "50.7", &borderless),
        (Nonfoil, &[Mythic], 8, "10.56", &|card| {
            borderless(card) && !quintorius(card)
        }),
        (Nonfoil, &[Mythic], 2, "1.4", &quintorius),
        (Foil, &[Mythic], 12, "6.7", &showcase),
        (Foil, &[Rare], 18, "22", &borderless),
        (Foil, &[Mythic], 8 + 1, "4.9", &borderless),
        (Foil, &[Rare, Mythic], 13, "8", &guest),
    ];
    for (finish, rarities, cards, published, wanted) in sums {
        // Commander cards in the same treatments have a slot of their own.
        let (found, chance) = in_100_packs(&booster, finish, |card| {
            card.set != "LCC" && rarities.contains(&card.rarity) && wanted(card)
        });
        assert!(
            found == cards && agrees(chance, published),
            "{finish:?} {rarities:?}: {found} cards, {chance:.3}%, published {cards} cards, \
             {published}%"
        );
    }
}

/// "12.5% of Collector Boosters contain a traditional foil card in this slot", and "in total,
/// there are 6 rares and 14 mythic rares in this slot found in traditional foil":
/// <https://magic.wizards.com/en/news/feature/collecting-the-lost-caverns-of-ixalan>.
///
/// How often each rarity comes up is not in the article. In four videos with 12 packs each, 8 of
/// the 48 cards were mythics: <https://www.youtube.com/watch?v=qZeGfveLIR8>,
/// <https://www.youtube.com/watch?v=dl3p-qZBhhk>, <https://www.youtube.com/watch?v=dAD9N-QHvFs>
/// and <https://www.youtube.com/watch?v=fD8NVflanpc>.
#[test]
fn one_ixalan_commander_card_in_eight_is_foil() {
    let booster = product("lci-collector");
    let slot = "Commander rare or mythic";
    let foil = percent(&booster, slot, |kind| kind.finish == Foil);
    assert!(agrees(foil, "12.5"), "{foil:.3}%");
    for (rarity, published) in [(Rare, 6), (Mythic, 14)] {
        let (cards, _) = in_100_packs(&booster, Foil, |card| {
            card.set == "LCC" && card.rarity == rarity
        });
        assert_eq!(cards, published, "{rarity:?}");
    }
    let mythic = percent(&booster, slot, |kind| kind.rarity == Mythic) / 100.0;
    let (packs, seen) = (48.0, 8.0);
    let sigma = (packs * mythic * (1.0 - mythic)).sqrt();
    let off = (seen - packs * mythic) / sigma;
    assert!(off.abs() < 1.0, "{mythic:.3}: {off:.1} sigma");
}

/// Wizards has "less than 1%" for them. The other percentages leave as much as MTGPrice has:
/// <https://blog.mtgprice.com/2023/11/10/33558/>
#[test]
fn emblem_variants_and_neon_ink_cards_fill_what_is_left_of_their_slots() {
    let booster = product("lci-collector");
    let slots: [(&str, Finish, &[f64]); 2] = [
        (
            "Jurassic World Collection",
            Embossed,
            &[36.3, 43.6, 8.9, 10.7],
        ),
        (
            "Foil Booster Fun",
            NeonInk,
            &[46.7, 1.2, 9.8, 6.7, 22.0, 4.9, 8.0],
        ),
    ];
    for (slot, finish, published) in slots {
        let left = 100.0 - published.iter().sum::<f64>();
        let chance = percent(&booster, slot, |kind| kind.finish == finish);
        assert!((chance - left).abs() < 0.01, "{slot}: {chance:.3}%");
    }
}

/// "In order from rarest to least rare: three-color, red, purple, blue, green, and yellow. (The
/// yellow Cavern of Souls is a WPN Premium store promo.)":
/// <https://magic.wizards.com/en/news/feature/collecting-the-lost-caverns-of-ixalan>
#[test]
fn neon_ink_colours_are_in_the_published_order() {
    let booster = product("lci-collector");
    // The letters on Scryfall, in the order of the article.
    let copies = |set: &str, number: u32| {
        ["a", "e", "d", "c", "f", "b"].map(|letter| {
            let number = format!("{number}{letter}");
            let (_, copies) = in_100_packs(&booster, NeonInk, |card| {
                card.set == set && card.number == number
            });
            copies
        })
    };
    let (crypts, caverns) = (copies("SPG", 17), copies("LCI", 410));
    assert!(crypts[0] > 0.0 && crypts.is_sorted_by(|a, b| a < b));
    assert!(caverns[0] > 0.0 && caverns[..5].is_sorted_by(|a, b| a < b));
    assert_eq!(caverns[5], 0.0);
}

/// "Available on 19 of the 20 mechanically unique cards", because "Welcome to . . . // Jurassic
/// Park does not have an emblem variant":
/// <https://magic.wizards.com/en/news/feature/collecting-the-lost-caverns-of-ixalan>
#[test]
fn one_jurassic_world_card_has_no_emblem_variant() {
    let booster = product("lci-collector");
    let names = |treatment: &str| -> HashSet<&str> {
        let cards = booster.cards.iter().filter(|c| c.treatment == treatment);
        cards.map(|card| card.name.as_str()).collect()
    };
    let (all, emblems) = (names("Jurassic World Collection"), names("Emblem variant"));
    assert!(emblems.is_subset(&all));
    let without = Vec::from_iter(all.difference(&emblems));
    assert!(without.len() == 1 && without[0].starts_with("Welcome to"));
}
