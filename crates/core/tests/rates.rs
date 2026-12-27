//! Checks the packs against the numbers people actually published.

use std::collections::{HashMap, HashSet};
use std::thread;

use mishrip_core::{
    Card, Collation,
    Finish::{self, *},
    Product,
    Rarity::{self, *},
    SlotOdds, catalog,
};
use rand::{SeedableRng as _, rngs::StdRng};

fn product(id: &str) -> Product {
    let found = catalog().into_iter().find(|product| product.id == id);
    found.unwrap_or_else(|| panic!("no product {id}"))
}

/// The chance that a card in a slot is of a wanted kind, in percent.
fn percent(product: &Product, slot: &str, wanted: impl Fn(&SlotOdds<'_>) -> bool) -> f64 {
    let slot = product.slots.iter().position(|s| s.label == slot).unwrap();
    let odds = product.slot_odds(slot);
    let chances = odds.iter().filter(|kind| wanted(kind)).map(|o| o.chance);
    chances.sum::<f64>() * 100.0
}

/// Whether a percentage is the published one, which is text because its digits say how
/// precisely the two have to agree.
///
/// "<1" is "less than 1%". "15.…" was cut off there instead of rounded. "" is for a kind of
/// card that is listed without a percentage.
fn agrees(percent: f64, published: &str) -> bool {
    if let Some(digits) = published.strip_suffix('…') {
        return format!("{percent:?}").starts_with(digits);
    }
    match published {
        "" => percent > 0.0,
        "<1" => percent > 0.0 && percent < 1.0,
        _ => {
            let decimals = published.split_once('.').map_or(0, |(_, d)| d.len());
            format!("{percent:.decimals$}") == published
        }
    }
}

// --- Collector boosters ----------------------------------------------------------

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

/// Four of the lists end like this. Three of them give 35% for all art cards, stamped or not.
const TOKEN_OR_ART_CARD: &[Kind] = &[
    ("Token", Extra, Foil, 0, "65.0"),
    ("Art card", Extra, Nonfoil, 54, "30.0"),
    ("Art card", Extra, GoldStamped, 54, "5.0"),
];

/// <https://magic.wizards.com/en/news/feature/collecting-tarkir-dragonstorm>
#[test]
fn tarkir_dragonstorm_matches_the_published_list() {
    // The page has 54.6% and 45.4% for the draconic frames: 45.45 cut off, and what is left.
    check_contents("tdm-collector", |slot| match slot {
        ("Foil token", 1) => &[("Token", Extra, Foil, 0, "")],
        ("Foil commons", 4) => &[("", Common, Foil, 81 + 10, "")],
        ("Foil uncommons", 3) => &[("", Uncommon, Foil, 100, "")],
        ("Draconic frame", 1) => &[
            ("Draconic frame", Common, Nonfoil, 6, "54.5"),
            ("Draconic frame", Uncommon, Nonfoil, 15, "45.4…"),
        ],
        ("Foil draconic frame", 1) => &[
            ("Draconic frame", Common, Foil, 6, "54.5"),
            ("Draconic frame", Uncommon, Foil, 15, "45.4…"),
        ],
        ("Full-art land", 1) => &[
            ("Dragon's eye land", Land, Nonfoil, 5, "16.7"),
            ("Dragon's eye land", Land, Foil, 5, "8.3"),
            ("Dragon's presence land", Land, Foil, 5, "75.0"),
        ],
        ("Foil rare or mythic", 1) => {
            &[("", Rare, Foil, 60, "85.7"), ("", Mythic, Foil, 20, "14.3")]
        }
        ("Commander rare or mythic", 1) => &[
            ("Borderless", Mythic, Nonfoil, 10, "11.1"),
            ("Extended art", Rare, Nonfoil, 40, "88.9"),
        ],
        ("Booster Fun", 2) => &[
            ("Draconic frame", Rare, Nonfoil, 5, "6.4"),
            ("Draconic frame", Mythic, Nonfoil, 9, "4.6"),
            ("Borderless clan", Rare, Nonfoil, 36, "51.5"),
            ("Borderless clan", Mythic, Nonfoil, 14, "8.2"),
            ("Borderless", Rare, Nonfoil, 15, "21.5"),
            ("Borderless", Mythic, Nonfoil, 1, "0.7"),
            ("Reversible", Rare, Nonfoil, 5, "6.4"),
            ("Reversible", Mythic, Nonfoil, 1, "0.7"),
        ],
        ("Foil Booster Fun", 1) => &[
            ("Draconic frame", Rare, Foil, 5, "5.3"),
            ("Draconic frame", Mythic, Foil, 9, "3.9"),
            ("Borderless clan", Rare, Foil, 36, "42.7"),
            ("Borderless clan", Mythic, Foil, 14, "6.8"),
            ("Borderless", Rare, Foil, 15, "17.8"),
            ("Borderless", Mythic, Foil, 1, "0.6"),
            ("Reversible", Rare, Foil, 5, "5.3"),
            ("Reversible", Mythic, Foil, 1, "0.6"),
            ("Ghostfire", Mythic, Foil, 10, "9.0"),
            ("Ghostfire", Mythic, Halo, 10, "1.0"),
            ("Special Guest", Mythic, Foil, 10, "6.0"),
            ("Special Guest", Mythic, Dragonscale, 5, "1.0"),
            ("Serialized headliner", Mythic, DoubleRainbow, 1, "<1"),
        ],
        _ => &[],
    });
}

/// <https://magic.wizards.com/en/news/feature/collecting-edge-of-eternities>
#[test]
fn edge_of_eternities_matches_the_published_list() {
    // This page rounds to whole numbers, but cut four figures off. With 16%, 14% and 13% for
    // the three rares among them, their lists would add up to 101%.
    check_contents("eoe-collector", |slot| match slot {
        ("Token or art card", 1) => TOKEN_OR_ART_CARD,
        ("Foil commons", 5) => &[("", Common, Foil, 81, "")],
        ("Foil uncommons", 4) => &[("", Uncommon, Foil, 100, "")],
        ("Foil celestial land", 1) => &[
            ("Celestial land", Land, Foil, 5, "66.6…"),
            ("Celestial land", Land, Galaxy, 5, "33.3"),
        ],
        ("Foil rare or mythic", 1) => &[("", Rare, Foil, 60, "86"), ("", Mythic, Foil, 20, "14")],
        ("Commander rare or mythic", 1) => &[
            ("Borderless", Mythic, Nonfoil, 4, "9"),
            ("Extended art", Rare, Nonfoil, 20, "91"),
        ],
        ("Booster Fun", 1) => &[
            ("Extended art", Rare, Nonfoil, 33, "47"),
            ("Extended art", Mythic, Nonfoil, 7, "5"),
            ("Viewport", Rare, Nonfoil, 5, "7"),
            ("Viewport", Mythic, Nonfoil, 5, "4"),
            ("Triumphant", Rare, Nonfoil, 12, "17"),
            ("Triumphant", Mythic, Nonfoil, 4, "3"),
            ("Surreal space", Rare, Nonfoil, 11, "15.…"),
            ("Surreal space", Mythic, Nonfoil, 3, "2"),
        ],
        ("Stellar Sights land", 1) => &[
            ("Stellar Sights", Rare, Nonfoil, 30, "36"),
            ("Stellar Sights", Mythic, Nonfoil, 15, "9"),
            ("Stellar Sights poster", Rare, Nonfoil, 30, "18"),
            ("Stellar Sights poster", Mythic, Nonfoil, 15, "4"),
            ("Stellar Sights", Rare, Foil, 30, "12"),
            ("Stellar Sights", Mythic, Foil, 15, "3"),
            ("Stellar Sights poster", Rare, Foil, 30, "6"),
            ("Stellar Sights poster", Mythic, Foil, 15, "1.5"),
            ("Stellar Sights", Rare, Galaxy, 30, "6"),
            ("Stellar Sights", Mythic, Galaxy, 15, "1.5"),
            ("Stellar Sights poster", Rare, Galaxy, 30, "3"),
            ("Stellar Sights poster", Mythic, Galaxy, 15, "<1"),
        ],
        ("Foil Booster Fun", 1) => &[
            ("Extended art", Rare, Foil, 33, "38"),
            ("Extended art", Mythic, Foil, 7, "4"),
            ("Viewport", Rare, Foil, 5, "6"),
            ("Viewport", Mythic, Foil, 5, "3"),
            ("Triumphant", Rare, Foil, 12, "13.…"),
            ("Triumphant", Mythic, Foil, 4, "2"),
            ("Surreal space", Rare, Foil, 11, "12.…"),
            ("Surreal space", Mythic, Foil, 3, "2"),
            ("Special Guest", Mythic, Foil, 10, "6"),
            ("Japan Showcase", Mythic, Foil, 10, "9"),
            ("Japan Showcase", Mythic, Fracture, 10, "1"),
            ("Viewport", Rare, Galaxy, 5, "2"),
            ("Viewport", Mythic, Galaxy, 5, "1"),
            ("Textless headliner", Mythic, Singularity, 1, "<1"),
        ],
        _ => &[],
    });

    // The article has a figure for all posters together, too.
    let posters = percent(&product("eoe-collector"), "Stellar Sights land", |kind| {
        kind.treatment == "Stellar Sights poster"
    });
    assert!(agrees(posters, "33.3"), "{posters:.3}%");
}

/// <https://magic.wizards.com/en/news/feature/collecting-lorwyn-eclipsed>
#[test]
fn lorwyn_eclipsed_matches_the_published_list() {
    check_contents("ecl-collector", |slot| match slot {
        ("Token or art card", 1) => TOKEN_OR_ART_CARD,
        ("Foil commons", 5) => &[("", Common, Foil, 81, "")],
        ("Foil uncommons", 4) => &[
            ("", Uncommon, Foil, 100, ""),
            ("Fable frame", Uncommon, Foil, 10, ""),
        ],
        ("Foil full-art land", 1) => &[("Full-art land", Land, Foil, 10, "")],
        ("Foil rare or mythic", 1) => &[("", Rare, Foil, 0, "85.5"), ("", Mythic, Foil, 0, "14.5")],
        ("Commander rare or mythic", 1) => &[
            ("Borderless", Mythic, Nonfoil, 4, "9"),
            ("Extended art", Rare, Nonfoil, 20, "91"),
        ],
        ("Booster Fun", 2) => &[
            ("Extended art", Rare, Nonfoil, 29, "37.7"),
            ("Fable frame", Rare, Nonfoil, 26, "33.7"),
            ("Fable frame", Mythic, Nonfoil, 14, "9.1"),
            ("Borderless", Rare, Nonfoil, 5, "13.0"),
            ("Borderless", Mythic, Nonfoil, 8, "4.5"),
            ("Reversible", Rare, Nonfoil, 5, "2.0"),
        ],
        ("Foil Booster Fun", 1) => &[
            ("Extended art", Rare, Foil, 29, "30.4"),
            ("Fable frame", Rare, Foil, 26, "27.2"),
            ("Fable frame", Mythic, Foil, 14, "7.3"),
            ("Borderless", Rare, Foil, 5, "5.2"),
            ("Borderless", Mythic, Foil, 8, "4.2"),
            ("Reversible", Rare, Foil, 5, "5.2"),
            ("Special Guest", Mythic, Foil, 20, "10.5"),
            ("Japan Showcase", Mythic, Foil, 10, "9.0"),
            ("Japan Showcase", Mythic, Fracture, 10, "1.0"),
            ("Serialized headliner", Mythic, DoubleRainbow, 1, "<1"),
        ],
        _ => &[],
    });

    // The published 36.4% is how many there are on average among the slot's four cards.
    let fable = percent(&product("ecl-collector"), "Foil uncommons", |kind| {
        kind.treatment == "Fable frame"
    });
    assert!(agrees(4.0 * fable, "36.4"), "4 x {fable:.3}%");
}

/// <https://magic.wizards.com/en/news/feature/collecting-secrets-of-strixhaven>
#[test]
fn secrets_of_strixhaven_matches_the_published_list() {
    const ARCHIVE: &str = "Mystical Archive";
    const JAPANESE: &str = "Japanese Mystical Archive";
    check_contents("sos-collector", |slot| match slot {
        ("Token or art card", 1) => TOKEN_OR_ART_CARD,
        ("Foil commons", 4) => &[("", Common, Foil, 81 + 5, "")],
        ("Foil uncommons", 3) => &[("", Uncommon, Foil, 100, "")],
        ("Foil spellcraft land", 1) => &[("Spellcraft land", Land, Foil, 5, "")],
        ("Uncommon Mystical Archive", 2) => &[
            (ARCHIVE, Uncommon, Nonfoil, 25, "31.7"),
            (ARCHIVE, Uncommon, Foil, 25, "31.7"),
            (JAPANESE, Uncommon, Nonfoil, 25, "31.7"),
            (JAPANESE, Uncommon, SilverScroll, 25, "5.0"),
        ],
        ("Foil rare or mythic", 1) => &[("", Rare, Foil, 0, "85.7"), ("", Mythic, Foil, 0, "14.3")],
        ("Commander rare or mythic", 1) => &[
            ("Borderless", Mythic, Nonfoil, 10, "9"),
            ("Extended art", Rare, Nonfoil, 48, "91"),
        ],
        ("Booster Fun", 1) => &[
            ("Extended art", Rare, Nonfoil, 0, "70.0"),
            ("Extended art", Mythic, Nonfoil, 0, "5.0"),
            ("Borderless", Rare, Nonfoil, 5, "7.1"),
            ("Borderless", Mythic, Nonfoil, 7, "5.0"),
            ("Field notes", Rare, Nonfoil, 6, "8.6"),
            ("Field notes", Mythic, Nonfoil, 6, "4.3"),
        ],
        ("Rare Mystical Archive", 1) => &[
            (ARCHIVE, Rare, Nonfoil, 25, "25.6"),
            (ARCHIVE, Mythic, Nonfoil, 15, "7.7"),
            (JAPANESE, Rare, Nonfoil, 25, "25.6"),
            (JAPANESE, Mythic, Nonfoil, 15, "7.7"),
            (ARCHIVE, Rare, Foil, 25, "25.6"),
            (ARCHIVE, Mythic, Foil, 15, "7.7"),
        ],
        ("Foil Booster Fun", 1) => &[
            ("Extended art", Rare, Foil, 0, "59.9"),
            ("Extended art", Mythic, Foil, 0, "4.3"),
            ("Borderless", Rare, Foil, 5, "6.1"),
            ("Borderless", Mythic, Foil, 7, "4.3"),
            ("Field notes", Rare, Foil, 6, "7.3"),
            ("Field notes", Mythic, Foil, 6, "3.7"),
            (JAPANESE, Rare, SilverScroll, 25, "7.7"),
            (JAPANESE, Mythic, SilverScroll, 15, "2.3"),
            ("Special Guest", Mythic, Foil, 10, "4.5"),
            ("Serialized headliner", Mythic, DoubleRainbow, 1, "<1"),
        ],
        _ => &[],
    });
}

/// <https://magic.wizards.com/en/news/feature/collecting-reality-fracture>
#[test]
fn reality_fracture_matches_the_published_list() {
    check_contents("fra-collector", |slot| match slot {
        ("Token or art card", 1) => TOKEN_OR_ART_CARD,
        ("Foil commons", 4) => &[("", Common, Foil, 71 + 10, "")],
        ("Foil uncommons", 2) => &[
            ("", Uncommon, Foil, 43, ""),
            ("Braintwister", Uncommon, Foil, 5, "10.4"),
        ],
        ("Foil echoed uncommons", 3) => &[
            ("Echoed", Uncommon, Foil, 66, "86.8"),
            ("Borderless echoed", Uncommon, Foil, 10, "13.2"),
        ],
        ("Foil tower land", 1) => &[("Tower land", Land, Foil, 15, "")],
        ("Foil rare or mythic", 1) => {
            &[("", Rare, Foil, 64, "83.1"), ("", Mythic, Foil, 26, "16.9")]
        }
        ("Braintwister or Commander", 1) => &[
            ("Braintwister", Rare, Nonfoil, 15, "44.8"),
            ("Braintwister", Mythic, Nonfoil, 3, "4.5"),
            ("Borderless", Mythic, Nonfoil, 2, "3.0"),
            ("Extended art", Rare, Nonfoil, 16, "47.8"),
        ],
        ("Booster Fun", 2) => &[
            ("Borderless echoed", Rare, Nonfoil, 14, "23.1"),
            ("Borderless echoed", Mythic, Nonfoil, 6, "5.0"),
            ("Shattered mirror", Rare, Nonfoil, 5, "8.3"),
            ("Shattered mirror", Mythic, Nonfoil, 8, "6.6"),
            ("Sculptor's stronghold", Rare, Nonfoil, 18, "29.8"),
            ("Sculptor's stronghold", Mythic, Nonfoil, 7, "5.8"),
            ("Portal view", Rare, Nonfoil, 5, "8.3"),
            ("Extended art", Rare, Nonfoil, 0, "11.6"),
            ("Extended art", Mythic, Nonfoil, 0, "1.7"),
        ],
        ("Foil Booster Fun", 1) => &[
            ("Borderless echoed", Rare, Foil, 14, "17.1"),
            ("Borderless echoed", Mythic, Foil, 6, "3.7"),
            ("Sculptor's stronghold", Rare, Foil, 18, "22.0"),
            ("Sculptor's stronghold", Mythic, Foil, 7, "4.3"),
            ("Braintwister", Rare, Foil, 15, "18.3"),
            ("Braintwister", Mythic, Foil, 3, "1.8"),
            ("Portal view", Rare, Foil, 5, "6.1"),
            ("Extended art", Rare, Foil, 0, "8.5"),
            ("Extended art", Mythic, Foil, 0, "1.2"),
            ("Special Guest", Mythic, Foil, 10, "6.1"),
            ("Japan Showcase", Mythic, Foil, 10, "9.0"),
            ("Japan Showcase", Mythic, Fracture, 10, "1.0"),
            ("Shattered mirror", Rare, Facet, 5, "<1"),
            ("Shattered mirror", Mythic, Facet, 8, "<1"),
            ("Serialized headliner", Mythic, DoubleRainbow, 1, "<1"),
        ],
        _ => &[],
    });
}

/// "English two thirds of the time and Japanese one third of the time":
/// <https://magic.wizards.com/en/news/feature/collecting-tarkir-dragonstorm> and
/// <https://magic.wizards.com/en/news/feature/collecting-edge-of-eternities>
#[test]
fn a_third_of_the_bilingual_cards_are_japanese() {
    // This is also true of halo foil ghostfire cards, but Scryfall has only the English ones.
    let bilingual = [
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
/// <https://magic.wizards.com/en/news/feature/collecting-lorwyn-eclipsed> and
/// <https://magic.wizards.com/en/news/feature/collecting-reality-fracture>
#[test]
fn newer_japan_showcase_cards_are_in_english() {
    for id in ["ecl-collector", "fra-collector"] {
        let cards = product(id).cards;
        let showcase = cards.iter().filter(|c| c.treatment == "Japan Showcase");
        // Ten cards, each with one number for traditional foil and one for fracture foil.
        assert_eq!(showcase.count(), 20, "{id}");
        assert!(cards.iter().all(|card| card.language.is_empty()), "{id}");
    }
}

/// How many packs there are is MTGPrice's estimate:
/// <https://blog.mtgprice.com/2026/10/09/the-six-million-pack-question-and-some-potential-answers/>
#[test]
fn all_packs_together_hold_500_numbered_cards() {
    let packs = [
        ("tdm-collector", 4.92e6),
        ("ecl-collector", 5.46e6),
        ("sos-collector", 5.676e6),
        ("fra-collector", 6.05e6),
    ];
    for (id, packs) in packs {
        let booster = product(id);
        let draws = booster.slots.iter().flat_map(|slot| &slot.draws);
        let numbered = draws.filter_map(|draw| Some((draw.finish, draw.numbered?)));
        assert_eq!(numbered.collect::<Vec<_>>(), [(DoubleRainbow, 500)], "{id}");
        let chance = percent(&booster, "Foil Booster Fun", |kind| {
            kind.finish == DoubleRainbow
        });
        let copies = chance / 100.0 * packs;
        assert!((copies / 500.0 - 1.0).abs() < 0.03, "{id}: {copies:.0}");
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

// --- Print sheets ----------------------------------------------------------------

/// The cards on a sheet, position by position.
fn sheet<'a>(product: &'a Product, name: &str) -> Vec<&'a Card> {
    let sheet = product.sheets.iter().find(|sheet| sheet.name == name);
    let positions = &sheet.unwrap().positions;
    positions.iter().map(|&card| &product.cards[card]).collect()
}

/// Alpha and Beta share a page: <https://mtg.wiki/page/1E>
#[test]
fn lands_match_the_published_odds() {
    let alpha = ["38.84", "21.5", "4.13"];
    let beta = ["38.02", "21.5", "3.31"];
    for (id, published) in [("lea", alpha), ("leb", beta)] {
        let booster = product(id);
        for (slot, published) in ["Commons", "Uncommons", "Rare"].into_iter().zip(published) {
            let actual = percent(&booster, slot, |kind| kind.rarity == Land);
            assert!(agrees(actual, published), "{id} {slot}: {actual:.3}%");
        }
    }
}

/// <https://www.lethe.xyz/mtg/collation/lea.html>,
/// <https://www.lethe.xyz/mtg/collation/leb.html> and
/// <https://www.lethe.xyz/mtg/collation/2ed.html>
#[test]
fn core_sheets_hold_each_spell_once_and_the_published_lands() {
    let basics = ["Plains", "Island", "Swamp", "Mountain", "Forest"];
    let alpha = [
        (74, [9, 10, 9, 9, 10]),
        (95, [6, 2, 6, 6, 6]),
        (116, [0, 5, 0, 0, 0]),
    ];
    let beta = [
        (75, [8, 10, 9, 10, 9]),
        (95, [6, 2, 6, 6, 6]),
        (117, [0, 4, 0, 0, 0]),
    ];
    for (id, published) in [("lea", alpha), ("leb", beta), ("2ed", beta)] {
        let booster = product(id);
        let sheets = [("common", Common), ("uncommon", Uncommon), ("rare", Rare)];
        for ((name, rarity), (count, lands)) in sheets.into_iter().zip(published) {
            let cards = sheet(&booster, name);
            assert_eq!(cards.len(), 121, "{id} {name}");
            let copies = basics.map(|land| cards.iter().filter(|card| card.name == land).count());
            assert_eq!(copies, lands, "{id} {name}");
            let spells: Vec<_> = cards.iter().filter(|card| card.rarity != Land).collect();
            assert!(
                spells.iter().all(|card| card.rarity == rarity),
                "{id} {name}"
            );
            let names: HashSet<_> = spells.iter().map(|card| &card.name).collect();
            assert_eq!((spells.len(), names.len()), (count, count), "{id} {name}");
        }
        let mut cards = booster.cards.iter();
        let lotus = cards.position(|card| card.name == "Black Lotus").unwrap();
        let copies = booster.copies_per_pack(lotus, Nonfoil);
        assert!((copies - 1.0 / 121.0).abs() < 1e-12, "{id}");
    }
}

/// "The sheet layouts and collation method are the same":
/// <https://www.lethe.xyz/mtg/collation/2ed.html>
#[test]
fn unlimited_has_the_sheets_of_beta() {
    let (beta, unlimited) = (product("leb"), product("2ed"));
    for name in ["common", "uncommon", "rare"] {
        let pairs = sheet(&beta, name).into_iter().zip(sheet(&unlimited, name));
        for (position, (old, new)) in pairs.enumerate() {
            assert_eq!(old.name, new.name, "{name} {position}");
        }
    }
}

/// <https://www.lethe.xyz/mtg/collation/arn.html>, and <https://mtg.wiki/page/Arabian_Nights>
/// for which cards are called rare.
#[test]
fn arabian_nights_sheets_hold_each_card_as_often_as_published() {
    let published = [
        ("common", 11, "Desert"),
        (
            "common",
            5,
            "Camel, Erg Raiders, Flying Men, Hasran Ogress, Kird Ape, Moorish Cavalry, Nafs Asp, \
             Unstable Mutation, Wyluli Wolf",
        ),
        (
            "common",
            4,
            "Army of Allah, Bird Maiden, Cuombajj Witches, Dandân, Desert Nomads, Fishliver Oil, \
             Ghazbán Ogre, Giant Tortoise, Hurr Jackal, Metamorphosis, Oubliette, Piety, \
             Rukh Egg, Sandstorm, Stone-Throwing Devils, War Elephant",
        ),
        ("common", 1, "Mountain"),
        ("uncommon", 4, "Oasis"),
        (
            "uncommon",
            3,
            "Abu Ja'far, Ali Baba, Bazaar of Baghdad, Brass Man, City of Brass, Cyclone, \
             Desert Twister, Eye for an Eye, Flying Carpet, Jeweled Bird, Khabál Ghoul, \
             Library of Alexandria, Magnetic Mountain, Merchant Ship, Sandals of Abdallah, \
             Sindbad, Sorceress Queen",
        ),
        (
            "uncommon",
            2,
            "Aladdin, Aladdin's Lamp, Aladdin's Ring, Ali from Cairo, Bottle of Suleiman, \
             City in a Bottle, Dancing Scimitar, Diamond Valley, Drop of Honey, Ebony Horse, \
             El-Hajjâj, Elephant Graveyard, Erhnam Djinn, Guardian Beast, Ifh-Bíff Efreet, \
             Island Fish Jasconius, Island of Wak-Wak, Jandor's Ring, Jandor's Saddlebags, \
             Jihad, Junún Efreet, Juzám Djinn, King Suleiman, Mijae Djinn, Old Man of the Sea, \
             Pyramids, Repentant Blacksmith, Ring of Ma'rûf, Serendib Djinn, Serendib Efreet, \
             Shahrazad, Singing Tree, Ydwen Efreet",
        ),
    ];
    let booster = product("arn");
    let mut positions = 0;
    for (name, copies, cards) in published {
        let rare = (name, copies) == ("uncommon", 2);
        for card in cards.split(", ") {
            let mut found = sheet(&booster, name);
            found.retain(|found| found.name == card);
            assert_eq!(found.len(), copies, "{card}");
            assert!(found.iter().all(|c| (c.rarity == Rare) == rare), "{card}");
            positions += copies;
        }
    }
    // Which leaves no room for a card that is not listed.
    assert_eq!(positions, 2 * 121);
}

/// The lower right quadrant of the common sheet was made earlier, with lighter mana symbols:
/// <https://www.lethe.xyz/mtg/collation/arn.html>
#[test]
fn arabian_nights_has_the_published_dark_and_light_cards() {
    let published = [
        ("Army of Allah", 3, 1),
        ("Bird Maiden", 2, 2),
        ("Camel", 3, 2),
        ("Erg Raiders", 3, 2),
        ("Fishliver Oil", 3, 1),
        ("Giant Tortoise", 3, 1),
        ("Hasran Ogress", 3, 2),
        ("Moorish Cavalry", 3, 2),
        ("Nafs Asp", 3, 2),
        ("Oubliette", 2, 2),
        ("Piety", 3, 1),
        ("Rukh Egg", 3, 1),
        ("Stone-Throwing Devils", 3, 1),
        ("War Elephant", 3, 1),
        ("Wyluli Wolf", 4, 1),
    ];
    let booster = product("arn");
    let common = sheet(&booster, "common").into_iter();
    let (lights, darks): (Vec<_>, Vec<_>) = common.partition(|card| card.number.ends_with('†'));
    let mut listed = 0;
    for (name, dark, light) in published {
        let expected = match name {
            // Scryfall has no light Camel, so the dark one stands for both.
            "Camel" => (dark + light, 0),
            _ => (dark, light),
        };
        let copies = |cards: &[&Card]| cards.iter().filter(|card| card.name == name).count();
        assert_eq!((copies(&darks), copies(&lights)), expected, "{name}");
        listed += expected.1;
    }
    assert_eq!(lights.len(), listed);
}

// --- Opened packs ----------------------------------------------------------------

/// Runs a check on all boosters at the same time. A panic names its thread, and so the booster.
fn check_every_booster(check: fn(&Product)) {
    thread::scope(|scope| {
        for booster in catalog() {
            let thread = thread::Builder::new().name(booster.id.clone());
            let handle = thread.spawn_scoped(scope, move || check(&booster));
            handle.unwrap();
        }
    });
}

/// The sizes are on the pages linked above. A token or art card is the collector boosters' 16th.
#[test]
fn packs_have_the_right_number_of_cards() {
    check_every_booster(|booster| {
        let size = match booster.id.as_str() {
            "arn" => 8,
            "lea" | "leb" | "2ed" => 15,
            _ => 16,
        };
        let mut rng = StdRng::seed_from_u64(4);
        for _ in 0..2_000 {
            assert_eq!(booster.open(&mut rng).len(), size);
        }
    });
}

/// Which slots lie on top of which, read by the faces of the cards, and in how many packs.
///
/// Both orders of Unlimited and of Arabian Nights are on
/// <https://www.lethe.xyz/mtg/collation/index.html>, and so is the one of Alpha and Beta. The
/// videos in which the other packs were seen are among the sources of each.
#[test]
fn cards_lie_in_the_order_of_real_packs() {
    check_every_booster(|booster| {
        let known: &[(&[&str], f64)] = match booster.id.as_str() {
            "lea" | "leb" => &[(&["Commons", "Uncommons", "Rare"], 1.0)],
            // How common the second one is nobody knows.
            "2ed" => &[
                (&["Uncommons", "Rare", "Commons"], 11.0 / 12.0),
                (&["Rare", "Uncommons", "Commons"], 1.0 / 12.0),
            ],
            // 23 packs were seen.
            "arn" => &[
                (&["Uncommons", "Commons"], 20.0 / 23.0),
                (&["Commons", "Uncommons"], 3.0 / 23.0),
            ],
            "tdm-collector" => &[(
                &[
                    "Foil token",
                    "Foil Booster Fun",
                    "Booster Fun",
                    "Commander rare or mythic",
                    "Foil rare or mythic",
                    "Full-art land",
                    "Foil draconic frame",
                    "Draconic frame",
                    "Foil uncommons",
                    "Foil commons",
                ],
                1.0,
            )],
            "eoe-collector" => &[(
                &[
                    "Foil commons",
                    "Foil uncommons",
                    "Foil celestial land",
                    "Foil rare or mythic",
                    "Commander rare or mythic",
                    "Booster Fun",
                    "Stellar Sights land",
                    "Foil Booster Fun",
                    "Token or art card",
                ],
                1.0,
            )],
            "ecl-collector" => &[(
                &[
                    "Foil commons",
                    "Foil uncommons",
                    "Foil full-art land",
                    "Foil rare or mythic",
                    "Commander rare or mythic",
                    "Booster Fun",
                    "Foil Booster Fun",
                    "Token or art card",
                ],
                1.0,
            )],
            "sos-collector" => &[(
                &[
                    "Foil commons",
                    "Foil uncommons",
                    "Uncommon Mystical Archive",
                    "Foil spellcraft land",
                    "Foil rare or mythic",
                    "Commander rare or mythic",
                    "Booster Fun",
                    "Rare Mystical Archive",
                    "Foil Booster Fun",
                    "Token or art card",
                ],
                1.0,
            )],
            "fra-collector" => &[(
                &[
                    "Foil commons",
                    "Foil uncommons",
                    "Foil echoed uncommons",
                    "Foil tower land",
                    "Foil rare or mythic",
                    "Braintwister or Commander",
                    "Booster Fun",
                    "Foil Booster Fun",
                    "Token or art card",
                ],
                1.0,
            )],
            id => panic!("in which order do cards lie in {id}?"),
        };
        let mut rng = StdRng::seed_from_u64(8);
        let packs = 10_000;
        let mut seen: HashMap<Vec<&str>, f64> = HashMap::new();
        for _ in 0..packs {
            let pack = booster.open(&mut rng);
            let slots = pack.iter().map(|pull| &booster.slots[pull.slot]);
            let mut order: Vec<&str> = slots.map(|slot| slot.label.as_str()).collect();
            // All cards of a slot lie together.
            order.dedup();
            *seen.entry(order).or_default() += 1.0 / f64::from(packs);
        }
        assert_eq!(seen.len(), known.len(), "{seen:?}");
        for &(order, share) in known {
            let actual = seen.get(order).copied().unwrap_or_default();
            assert!((actual - share).abs() < 0.015, "{order:?}: {actual}");
        }
    });
}

/// Of the two archive cards, either can be the Japanese one.
#[test]
fn cards_of_a_slot_are_not_sorted_by_kind() {
    let booster = product("sos-collector");
    let mut rng = StdRng::seed_from_u64(9);
    let packs = 10_000;
    let mut japanese = [0.0; 2];
    for _ in 0..packs {
        let pack = booster.open(&mut rng);
        let archive = pack.iter().filter(|pull| {
            let label = &booster.slots[pull.slot].label;
            label == "Uncommon Mystical Archive"
        });
        for (count, pull) in japanese.iter_mut().zip(archive) {
            if booster.cards[pull.card].language == "Japanese" {
                *count += 1.0 / f64::from(packs);
            }
        }
    }
    assert!(
        japanese.iter().all(|share| (share - 0.367).abs() < 0.02),
        "{japanese:?}"
    );
}

/// "Includes 2 cards from the same set of echoed pairs":
/// <https://magic.wizards.com/en/news/feature/collecting-reality-fracture>
#[test]
fn echoed_uncommons_are_a_whole_pair_and_half_of_another() {
    let booster = product("fra-collector");
    let slots = &booster.slots;
    let slot = slots
        .iter()
        .position(|slot| slot.label == "Foil echoed uncommons")
        .unwrap();
    let sheet = &booster.sheets[slots[slot].draws[0].sheet];
    assert_eq!(sheet.collation, Collation::Paired);
    let mut rng = StdRng::seed_from_u64(6);
    for _ in 0..10_000 {
        let mut pack = booster.open(&mut rng);
        pack.retain(|pull| pull.slot == slot);
        let position = |card| sheet.positions.iter().position(|&c| c == card).unwrap();
        let echoed: Vec<_> = pack.iter().map(|pull| position(pull.card)).collect();
        // The other half of a pair is at the position that differs in the last bit.
        let paired = echoed
            .iter()
            .filter(|&&card| echoed.contains(&(card ^ 1)))
            .count();
        assert_eq!((echoed.len(), paired), (3, 2), "{echoed:?}");
    }
}

/// Opens a lot of packs and compares every single printing with its calculated odds.
#[test]
fn opened_packs_agree_with_the_calculated_odds() {
    check_every_booster(|booster| {
        let mut rng = StdRng::seed_from_u64(5);
        let packs = 150_000;
        let mut seen: HashMap<(usize, Finish), f64> = HashMap::new();
        for _ in 0..packs {
            for pull in booster.open(&mut rng) {
                *seen.entry((pull.card, pull.finish)).or_default() += 1.0;
            }
        }
        let mut total = 0.0;
        for slot in &booster.slots {
            for draw in &slot.draws {
                for &card in &booster.sheets[draw.sheet].positions {
                    let expected = booster.copies_per_pack(card, draw.finish) * f64::from(packs);
                    let count = seen.remove(&(card, draw.finish));
                    // A card can be on a sheet more than once; it was checked the first time.
                    let Some(count) = count else { continue };
                    total += count;
                    let off = (count - expected) / expected.sqrt();
                    let name = &booster.cards[card].name;
                    assert!(off.abs() < 5.0, "{name} {:?}: {off:.1} sigma", draw.finish);
                }
            }
        }
        assert!(
            seen.is_empty(),
            "pulled cards that are on no sheet: {seen:?}"
        );
        let per_pack: usize = booster.slots.iter().map(|slot| slot.count).sum();
        assert_eq!(total, (packs as usize * per_pack) as f64);
    });
}
