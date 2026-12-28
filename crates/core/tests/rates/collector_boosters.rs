//! Compares collector boosters with what Wizards published about them.

use std::collections::{HashMap, HashSet};

use mishrip_core::{
    Card,
    Finish::{self, *},
    Product,
    Rarity::{self, *},
};
use rand::{SeedableRng as _, rngs::StdRng};

use crate::{agrees, percent, product, sheet};

mod in_2023;
mod in_2024;
mod in_2025;
mod in_2026;

/// A line of a published list: treatment, rarity, finish, how many different cards there
/// are, and which percentage of the slot they fill together.
///
/// The number of cards is 0 where the source does not give it. Wizards writes 5% for 5.0%, so
/// the zero is added here, except in lists that round to whole numbers.
type Kind = (&'static str, Rarity, Finish, usize, &'static str);

/// Compares all slots of a product with a published list, and names every difference.
///
/// `published` has the lines for a slot with this name and this many cards.
fn check_contents(id: &str, published: fn((&str, usize)) -> &'static [Kind]) {
    let booster = product(id);
    let mut wrong = Vec::new();
    for (index, slot) in booster.slots.iter().enumerate() {
        let label = slot.label.as_str();
        let kinds = published((label, slot.count));
        let (found, listed) = (booster.slot_odds(index).len(), kinds.len());
        if found != listed {
            let count = slot.count;
            wrong.push(format!(
                "{count} x {label}: {found} kinds, published {listed}"
            ));
        }
        for &(treatment, rarity, finish, cards, figure) in kinds {
            let actual = percent(&booster, label, |kind| {
                (kind.treatment, kind.rarity, kind.finish) == (treatment, rarity, finish)
            });
            let draws = slot.draws.iter().filter(|draw| draw.finish == finish);
            let positions = draws.flat_map(|draw| &booster.sheets[draw.sheet].positions);
            // A card in two languages is still one card, with one number.
            let numbers: HashSet<_> = positions
                .map(|&card| &booster.cards[card])
                .filter(|card| card.treatment == treatment && card.rarity == rarity)
                .map(|card| (&card.set, &card.number))
                .collect();
            let found = numbers.len();
            if !agrees(actual, figure) || (cards != 0 && cards != found) {
                wrong.push(format!(
                    "{label}: {treatment} {rarity:?} {finish:?}: {found} cards, {actual:.3}%, \
                     published {cards} cards, {figure}%"
                ));
            }
        }
    }
    assert!(wrong.is_empty(), "{id}:\n{}", wrong.join("\n"));
}

/// How many different cards of a kind there are, and how many of them lie in 100 packs. That is a
/// percentage if they are all from the same slot, and this has one card.
fn in_100_packs(booster: &Product, finish: Finish, wanted: impl Fn(&Card) -> bool) -> (usize, f64) {
    let cards = booster.cards.iter().enumerate();
    let wanted = cards.filter(|(_, card)| wanted(card));
    let copies = wanted.map(|(index, _)| booster.copies_per_pack(index, finish));
    let copies: Vec<f64> = copies.filter(|&copies| copies > 0.0).collect();
    (copies.len(), copies.iter().sum::<f64>() * 100.0)
}

/// Four of the lists end like this. Three of them give 35% for all art cards, stamped or not.
const TOKEN_OR_ART_CARD: &[Kind] = &[
    ("Token", Extra, Foil, 0, "65.0"),
    ("Art card", Extra, Nonfoil, 54, "30.0"),
    ("Art card", Extra, GoldStamped, 54, "5.0"),
];

/// Wizards says about cards with two special versions that "each of those versions typically
/// shows up half as often": <https://magic.wizards.com/en/news/feature/collecting-modern-horizons-3>.
/// The published percentages of these boosters only come out right that way.
#[test]
fn two_special_versions_are_as_frequent_together_as_one() {
    // The slot with the special versions, how many cards have two of them, and what they are.
    let boosters: [(&str, &str, usize, &[&str]); 15] = [
        (
            "ltr-collector",
            "Foil Booster Fun",
            14 + 1,
            &["Showcase Ring", "Borderless scene", "Borderless land"],
        ),
        (
            "woe-collector",
            "Showcase or borderless",
            1,
            &["Showcase adventure", "Borderless"],
        ),
        (
            "lci-collector",
            "Booster Fun",
            2,
            &[
                "Legends of Ixalan",
                "Gods of Ixalan",
                "Borderless dinosaur",
                "Borderless Oltec",
                "Borderless land",
            ],
        ),
        (
            "mkm-collector",
            "Booster Fun",
            7,
            &["Magnified", "Dossier", "Ravnica City", "Borderless"],
        ),
        // Oko, and all cards of The Big Score.
        (
            "otj-collector",
            "Booster Fun",
            1 + 30,
            &["Wanted poster", "Borderless", "Extended art", "Vault frame"],
        ),
        // Five of them are fetch lands.
        (
            "mh3-collector",
            "Booster Fun",
            25 + 5,
            &[
                "Borderless",
                "Borderless frame break",
                "Borderless profile",
                "Borderless concept Eldrazi",
                "Retro frame",
            ],
        ),
        // Three Tree City even has four versions, one for each season.
        (
            "blb-collector",
            "Booster Fun",
            1,
            &[
                "Borderless",
                "Borderless field notes",
                "Showcase woodland",
                "Borderless Three Tree City",
                "Borderless by Mitsuhiro Arita",
            ],
        ),
        (
            "dsk-collector",
            "Booster Fun",
            1,
            &[
                "Borderless",
                "Paranormal frame",
                "Double exposure",
                "Mirror monster",
            ],
        ),
        (
            "tdm-collector",
            "Booster Fun",
            6,
            &["Draconic frame", "Borderless clan", "Reversible"],
        ),
        (
            "spm-collector",
            "Booster Fun",
            4,
            &["Borderless scene", "Web-slinger"],
        ),
        (
            "tla-collector",
            "Booster Fun",
            7,
            &["Borderless scene", "Battle pose", "Elemental frame"],
        ),
        (
            "tmt-collector",
            "Booster Fun or Commander",
            4,
            &["Borderless scene", "Sewer frame"],
        ),
        (
            "msh-collector",
            "Booster Fun",
            18,
            &["Borderless scene", "Logo", "Panel"],
        ),
        (
            "hob-collector",
            "Booster Fun",
            2,
            &["Borderless scene", "Dragon hoard frame", "Book cover"],
        ),
        (
            "trk-collector",
            "Booster Fun",
            11,
            &[
                "Borderless scene",
                "Borderless land",
                "LCARS frame",
                "Classic Enterprise",
                "Klingon frame",
            ],
        ),
    ];
    for (id, slot, twice, special) in boosters {
        let booster = product(id);
        let slot = booster.slots.iter().find(|s| s.label == slot).unwrap();
        let foil = slot.label.starts_with("Foil");
        // Name and rarity of each card, and how often its versions come up in this slot.
        let mut versions: HashMap<(&str, Rarity), HashMap<usize, f64>> = HashMap::new();
        for draw in slot.draws.iter().filter(|d| (d.finish == Foil) == foil) {
            let positions = &booster.sheets[draw.sheet].positions;
            for &index in positions {
                let card = &booster.cards[index];
                if matches!(card.rarity, Rare | Mythic)
                    && special.contains(&card.treatment.as_str())
                {
                    let versions = versions.entry((&card.name, card.rarity)).or_default();
                    *versions.entry(index).or_default() += draw.weight / positions.len() as f64;
                }
            }
        }
        for rarity in [Rare, Mythic] {
            let cards = || versions.iter().filter(|((_, r), _)| *r == rarity);
            let single = cards().filter(|(_, versions)| versions.len() == 1);
            let single: Vec<f64> = single.flat_map(|(_, one)| one.values().copied()).collect();
            let usual = single.iter().sum::<f64>() / single.len() as f64;
            for ((name, _), versions) in cards() {
                // The percentages of Tales of Middle-earth only come out if he is an exception.
                let expected = if *name == "Frodo, Sauron's Bane" {
                    2.0
                } else {
                    1.0
                };
                let together = versions.values().sum::<f64>() / usual;
                assert!(
                    (together / expected - 1.0).abs() < 0.05,
                    "{id}: {name}: {together}"
                );
                // For a card of Modern Horizons 3, a published 0.6% can be 0.55% to 0.65%.
                let one = together * usual / versions.len() as f64;
                let equal = versions.values().all(|v| (v / one - 1.0).abs() < 0.07);
                assert!(equal, "{id}: {name}: {versions:?}");
            }
        }
        let found = versions.values().filter(|versions| versions.len() == 2);
        assert_eq!(found.count(), twice, "{id}");
    }
}

/// "English two thirds of the time and Japanese one third of the time":
/// <https://magic.wizards.com/en/news/feature/collecting-duskmourn>,
/// <https://magic.wizards.com/en/news/feature/collecting-foundations>,
/// <https://magic.wizards.com/en/news/feature/collecting-aetherdrift>,
/// <https://magic.wizards.com/en/news/feature/collecting-tarkir-dragonstorm> and
/// <https://magic.wizards.com/en/news/feature/collecting-edge-of-eternities>
#[test]
fn a_third_of_the_bilingual_cards_are_japanese() {
    // This is also true of halo foil ghostfire cards, but Scryfall has only the English ones.
    let bilingual = [
        ("dsk-collector", "Japan Showcase", Foil),
        ("dsk-collector", "Japan Showcase", Fracture),
        ("fdn-collector", "Japan Showcase", Foil),
        ("fdn-collector", "Japan Showcase", Fracture),
        ("dft-collector", "Japan Showcase", Foil),
        ("dft-collector", "Japan Showcase", Fracture),
        ("tdm-collector", "Ghostfire", Foil),
        ("eoe-collector", "Japan Showcase", Foil),
        ("eoe-collector", "Japan Showcase", Fracture),
    ];
    for (id, treatment, finish) in bilingual {
        let booster = product(id);
        let copies = |language: &str| -> f64 {
            let cards = booster.cards.iter().enumerate();
            let wanted = cards.filter(|(_, c)| c.treatment == treatment && c.language == language);
            wanted
                .map(|(i, _)| booster.copies_per_pack(i, finish))
                .sum()
        };
        let (english, japanese) = (copies(""), copies("Japanese"));
        let share = japanese / (english + japanese);
        assert!((share - 1.0 / 3.0).abs() < 1e-3, "{id} {finish:?}: {share}");
    }
}

/// "Available only in Japanese", and in "Collector Boosters of any language":
/// <https://magic.wizards.com/en/news/feature/collecting-secrets-of-strixhaven>
#[test]
fn three_strixhaven_packs_in_four_have_a_japanese_card() {
    let booster = product("sos-collector");
    let japanese = |card: &Card| card.language == "Japanese";
    for card in &booster.cards {
        let expected = card.treatment == "Japanese Mystical Archive";
        assert_eq!(japanese(card), expected, "{} {}", card.set, card.number);
    }
    // Two slots with 31.7% + 5%, one with 25.6% + 7.7%, and one with 7.7% + 2.3%.
    let expected = 1.0 - (1.0 - 0.367_f64).powi(2) * (1.0 - 0.333) * (1.0 - 0.1);
    let mut rng = StdRng::seed_from_u64(7);
    let packs = 50_000;
    let with_one = (0..packs).filter(|_| {
        let pack = booster.open(&mut rng);
        pack.iter().any(|pull| japanese(&booster.cards[pull.card]))
    });
    let share = with_one.count() as f64 / f64::from(packs);
    assert!((share - expected).abs() < 0.01, "{share} of the packs");
}

/// "In non-Japanese Collector Boosters, Japan Showcase cards will always be in English":
/// <https://magic.wizards.com/en/news/feature/collecting-lorwyn-eclipsed>,
/// <https://magic.wizards.com/en/news/feature/collecting-teenage-mutant-ninja-turtles> and
/// <https://magic.wizards.com/en/news/feature/collecting-reality-fracture>
#[test]
fn newer_japan_showcase_cards_are_in_english() {
    for id in ["ecl-collector", "tmt-collector", "fra-collector"] {
        let cards = product(id).cards;
        let showcase = cards.iter().filter(|c| c.treatment == "Japan Showcase");
        // Ten cards, each with one number for traditional foil and one for fracture foil.
        assert_eq!(showcase.count(), 20, "{id}");
        assert!(cards.iter().all(|card| card.language.is_empty()), "{id}");
    }
}

/// Lands and planeswalkers in Phyrexian, the one chocobo that is only in Japanese, the cards in
/// Dwarvish, and those in Klingon:
/// <https://magic.wizards.com/en/news/feature/collecting-phyrexia-all-will-be-one>,
/// <https://magic.wizards.com/en/news/feature/collecting-final-fantasy>,
/// <https://magic.wizards.com/en/news/feature/collecting-the-hobbit> and
/// <https://magic.wizards.com/en/news/feature/collecting-star-trek>
#[test]
fn some_cards_only_exist_in_another_language() {
    for (id, language, numbers) in [
        (
            "one-collector",
            "Phyrexian",
            [
                267..=271,
                325..=329,
                414..=414,
                418..=418,
                429..=429,
                443..=443,
            ]
            .into_iter()
            .chain([453..=453, 466..=466, 472..=472])
            .flatten()
            .collect(),
        ),
        ("fin-collector", "Japanese", vec![551]),
        ("hob-collector", "Dwarvish", (93..=97).collect()),
        ("trk-collector", "Klingon", (436..=445).collect()),
    ] {
        let mut foreign: Vec<u32> = Vec::new();
        for card in product(id).cards {
            if !card.language.is_empty() {
                assert_eq!(card.language, language, "{id} {}", card.number);
                foreign.push(card.number.parse().unwrap());
            }
        }
        foreign.sort_unstable();
        assert_eq!(foreign, numbers, "{id}");
    }
}

/// For most sets, Wizards says in an article which tokens are in which product. The ones from the
/// Commander decks are often in collector boosters as well, but not the helper cards of the decks:
/// <https://magic.wizards.com/en/news/card-preview/the-tokens-of-edge-of-eternities>
#[test]
fn collector_boosters_have_the_tokens_that_wizards_lists() {
    // How many are from Play Boosters, emblems included, and how many from Commander decks.
    let boosters = [
        ("one-collector", 12 + 1, 1),
        ("mom-collector", 18 + 3 + 3 + 1, 1),
        ("ltr-collector", 12, 0),
        ("woe-collector", 14, 0),
        ("ltr-special", 12, 0),
        // With two of Jurassic World.
        ("lci-collector", 18 + 2, 0),
        ("rvr-collector", 19 + 1, 0),
        ("mkm-collector", 20, 0),
        // With those of The Big Score and of Breaking News.
        ("otj-collector", 18 + 7 + 5, 0),
        ("mh3-collector", 34 + 1, 0),
        ("acr-collector", 8, 0),
        ("blb-collector", 29 + 1, 0),
        // With a helper card for manifested cards.
        ("dsk-collector", 16 + 1 + 1, 0),
        ("fdn-collector", 23 + 2, 0),
        ("inr-collector", 22 + 5, 0),
        // With a helper card for speed.
        ("dft-collector", 12 + 1 + 1, 16),
        ("tdm-collector", 16, 0),
        ("fin-collector", 23 + 1, 0),
        ("eoe-collector", 10 + 1, 16),
        ("spm-collector", 7, 0),
        ("ecl-collector", 11 + 1, 11),
        ("tmt-collector", 10, 3),
        ("sos-collector", 12 + 1, 28),
        ("msh-collector", 22, 15),
        ("hob-collector", 13, 0),
        ("fra-collector", 15 + 3, 16),
        ("trk-collector", 27, 7),
    ];
    for (id, from_boosters, from_decks) in boosters {
        let product = product(id);
        let (decks, rest): (Vec<_>, Vec<_>) = sheet(&product, "token")
            .into_iter()
            .partition(|card| card.set.ends_with('C'));
        assert_eq!(
            (rest.len(), decks.len()),
            (from_boosters, from_decks),
            "{id}"
        );
    }
}

/// How many packs there are is MTGPrice's estimate:
/// <https://blog.mtgprice.com/2026/10/09/the-six-million-pack-question-and-some-potential-answers/>.
/// For Ravnica Remastered it follows from the 1% that Wizards published:
/// <https://blog.mtgprice.com/2023/12/22/the-mana-math-for-ravnica-remastered/>
#[test]
fn all_packs_together_hold_the_known_number_of_copies() {
    // How many packs there are, how many cards have one kind of foil, and how many copies there
    // are of each. Not all are numbered.
    let packs = [
        ("rvr-collector", 3.2e6, DoubleRainbow, 64, 500, true),
        ("mkm-collector", 3.84e6, DoubleRainbow, 7, 250, true),
        ("mh3-collector", 4.164e6, DoubleRainbow, 3, 250, true),
        ("inr-collector", 4.7e6, DoubleRainbow, 1, 500, true),
        ("dft-collector", 4.8e6, DoubleRainbow, 1, 500, true),
        ("tdm-collector", 4.92e6, DoubleRainbow, 1, 500, true),
        ("fin-collector", 5e6, Gold, 1, 77, true),
        ("ecl-collector", 5.46e6, DoubleRainbow, 1, 500, true),
        ("sos-collector", 5.676e6, DoubleRainbow, 1, 500, true),
        ("fra-collector", 6.05e6, DoubleRainbow, 1, 500, true),
        // Wizards has "fewer than 150" for the second one. The first one is a guess.
        ("spm-collector", 5.24e6, Cosmic, 1, 150, false),
        ("msh-collector", 5.78e6, Cosmic, 1, 150, false),
        ("hob-collector", 5.9e6, GleamingGold, 1, 500, false),
        // "Fewer than 250".
        ("trk-collector", 6e6, Signed, 7, 250, false),
    ];
    for (id, packs, finish, cards, copies, is_numbered) in packs {
        let booster = product(id);
        let draws = booster.slots.iter().flat_map(|slot| &slot.draws);
        let numbered = draws.filter_map(|draw| Some((draw.finish, draw.numbered?)));
        let expected = Vec::from_iter(is_numbered.then_some((finish, copies)));
        assert_eq!(numbered.collect::<Vec<_>>(), expected, "{id}");
        let mut found = 0;
        for (card, printing) in booster.cards.iter().enumerate() {
            let printed = booster.copies_per_pack(card, finish) * packs;
            if printed > 0.0 {
                let difference = printed / f64::from(copies) - 1.0;
                assert!(
                    difference.abs() < 0.03,
                    "{id}: {printed:.0} {}",
                    printing.name
                );
                found += 1;
            }
        }
        assert_eq!(found, cards, "{id}");
    }
}

/// Wizards gives the number of copies of each facet foil, and of the numbered card:
/// <https://magic.wizards.com/en/news/feature/collecting-reality-fracture>
#[test]
fn facet_foils_are_as_scarce_as_published() {
    let booster = product("fra-collector");
    let chance = |finish, rarity| {
        percent(&booster, "Foil Booster Fun", |kind| {
            (kind.finish, kind.rarity) == (finish, rarity)
        })
    };
    for (rarity, cards, copies) in [(Rare, 5.0, 6_000.0), (Mythic, 8.0, 3_000.0)] {
        let ratio = chance(Facet, rarity) / cards / chance(DoubleRainbow, Mythic);
        let published = copies / 500.0;
        assert!(
            (ratio / published - 1.0).abs() < 0.02,
            "{rarity:?}: {ratio}"
        );
    }
}
