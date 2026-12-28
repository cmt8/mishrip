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

/// <https://magic.wizards.com/en/news/feature/collecting-innistrad-remastered>
#[test]
fn innistrad_remastered_matches_the_published_list() {
    check_contents("inr-collector", |slot| match slot {
        ("Foil token", 1) => &[("Token", Extra, Foil, 22 + 5, "")],
        ("Foil commons", 4) => &[("", Common, Foil, 88, "")],
        ("Foil uncommons", 3) => &[("", Uncommon, Foil, 104, "")],
        ("Foil retro frame land", 1) => &[("Retro frame land", Land, Foil, 0, "")],
        // The page has the 44.3% and 48.1% for both of these cards.
        ("Booster Fun commons or uncommons", 2) => &[
            ("Retro frame", Common, Nonfoil, 35, "44.3"),
            ("Retro frame", Uncommon, Nonfoil, 76, "48.1"),
            ("Borderless", Common, Nonfoil, 4, "5.1"),
            ("Borderless", Uncommon, Nonfoil, 2, ""),
            ("Showcase equinox", Uncommon, Nonfoil, 1, ""),
            ("Showcase fang", Uncommon, Nonfoil, 1, ""),
        ],
        ("Foil Booster Fun common or uncommon", 1) => &[
            ("Retro frame", Common, Foil, 35, "44.3"),
            ("Retro frame", Uncommon, Foil, 76, "48.1"),
            ("Borderless", Common, Foil, 4, "5.1"),
            ("Borderless", Uncommon, Foil, 2, ""),
            ("Showcase equinox", Uncommon, Foil, 1, ""),
            ("Showcase fang", Uncommon, Foil, 1, ""),
        ],
        ("Foil rare or mythic", 1) => {
            &[("", Rare, Foil, 72, "86.2"), ("", Mythic, Foil, 23, "13.8")]
        }
        ("Booster Fun", 2) => &[
            ("Movie poster", Rare, Nonfoil, 3, ""),
            ("Movie poster", Mythic, Nonfoil, 7, ""),
            ("Retro frame", Rare, Nonfoil, 24, "41.7"),
            ("Retro frame", Mythic, Nonfoil, 12 + 5, "14.8"),
            ("Borderless", Rare, Nonfoil, 16, ""),
            ("Borderless", Mythic, Nonfoil, 3, ""),
            ("Showcase equinox", Rare, Nonfoil, 1, ""),
            ("Showcase equinox", Mythic, Nonfoil, 1, ""),
            ("Showcase fang", Mythic, Nonfoil, 2, ""),
        ],
        ("Foil Booster Fun", 1) => &[
            ("Movie poster", Rare, Foil, 3, ""),
            ("Movie poster", Mythic, Foil, 7, ""),
            ("Retro frame", Rare, Foil, 24, "41.1"),
            ("Retro frame", Mythic, Foil, 12 + 5, "14.6"),
            ("Borderless", Rare, Foil, 16, ""),
            ("Borderless", Mythic, Foil, 3, ""),
            ("Showcase equinox", Rare, Foil, 1, ""),
            ("Showcase equinox", Mythic, Foil, 1, ""),
            ("Showcase fang", Mythic, Foil, 2, ""),
            ("Serialized headliner", Mythic, DoubleRainbow, 1, "<1"),
        ],
        _ => &[],
    });

    // Everything that is neither a retro frame card nor a poster has one figure for each rarity.
    let booster = product("inr-collector");
    let others: [(&str, Rarity, &str); 6] = [
        ("Booster Fun commons or uncommons", Uncommon, "2.5"),
        ("Foil Booster Fun common or uncommon", Uncommon, "2.5"),
        ("Booster Fun", Rare, "29.6"),
        ("Booster Fun", Mythic, "5.2"),
        ("Foil Booster Fun", Rare, "29.2"),
        ("Foil Booster Fun", Mythic, "5.1"),
    ];
    for (slot, rarity, published) in others {
        let chance = percent(&booster, slot, |kind| {
            let other =
                kind.treatment.starts_with("Borderless") || kind.treatment.starts_with("Showcase");
            other && kind.rarity == rarity
        });
        assert!(
            agrees(chance, published),
            "{slot}, {rarity:?}: {chance:.3}%"
        );
    }
    for (slot, published) in [("Booster Fun", "8.7"), ("Foil Booster Fun", "10.0")] {
        let posters = percent(&booster, slot, |kind| kind.treatment == "Movie poster");
        assert!(agrees(posters, published), "{slot}, posters: {posters:.3}%");
    }

    // One of the two non-foil commons or uncommons is always a retro frame card.
    let label = "Booster Fun commons or uncommons";
    let slot = booster.slots.iter().position(|slot| slot.label == label);
    let mut rng = StdRng::seed_from_u64(5);
    for _ in 0..2_000 {
        let pack = booster.open(&mut rng);
        let mut pair = pack.iter().filter(|pull| Some(pull.slot) == slot);
        assert!(pair.any(|pull| booster.cards[pull.card].treatment == "Retro frame"));
    }
}

/// <https://magic.wizards.com/en/news/feature/collecting-aetherdrift>
#[test]
fn aetherdrift_matches_the_published_list() {
    check_contents("dft-collector", |slot| match slot {
        // "The Tokens of Aetherdrift" has 12 tokens and an emblem, a helper card for speed, and
        // the tokens of the Commander decks, without saying how many of those there are.
        ("Foil token", 1) => &[
            ("Token", Extra, Foil, 0, ""),
            ("Helper card", Extra, Foil, 1, ""),
        ],
        ("Foil commons", 4) => &[("", Common, Foil, 81 + 10, "")],
        ("Foil uncommons", 3) => &[("", Uncommon, Foil, 100, "")],
        ("Foil driver's seat land", 1) => &[("Driver's seat land", Land, Foil, 5, "")],
        ("Revved up", 1) => &[
            ("Borderless revved up", Common, Nonfoil, 9, "46.9"),
            ("Borderless revved up", Uncommon, Nonfoil, 17, "53.1"),
        ],
        ("Foil revved up", 1) => &[
            ("Borderless revved up", Common, Foil, 9, "46.9"),
            ("Borderless revved up", Uncommon, Foil, 17, "53.1"),
        ],
        ("Foil rare or mythic", 1) => {
            &[("", Rare, Foil, 60, "85.7"), ("", Mythic, Foil, 20, "14.3")]
        }
        ("Commander rare or mythic", 1) => &[
            ("Extended art", Rare, Nonfoil, 16, "84.25"),
            ("Borderless", Mythic, Nonfoil, 4, "10.5"),
            ("Borderless", Mythic, Foil, 4, "5.25"),
        ],
        ("Booster Fun", 2) => &[
            ("Borderless revved up", Rare, Nonfoil, 11, ""),
            ("Borderless revved up", Mythic, Nonfoil, 4, ""),
            ("Borderless rude rider", Rare, Nonfoil, 13, ""),
            ("Borderless rude rider", Mythic, Nonfoil, 1, ""),
            ("Borderless graffiti giant", Mythic, Nonfoil, 8, ""),
            ("Borderless legend", Rare, Nonfoil, 16, ""),
            ("Borderless dual land", Rare, Nonfoil, 5, ""),
            ("Extended art", Rare, Nonfoil, 0, ""),
            ("Extended art", Mythic, Nonfoil, 0, ""),
        ],
        ("Foil Booster Fun", 1) => &[
            ("Borderless revved up", Rare, Foil, 11, ""),
            ("Borderless revved up", Mythic, Foil, 4, ""),
            ("Borderless rude rider", Rare, Foil, 13, ""),
            ("Borderless rude rider", Mythic, Foil, 1, ""),
            ("Borderless graffiti giant", Mythic, Foil, 8, ""),
            ("Borderless legend", Rare, Foil, 16, ""),
            ("Borderless dual land", Rare, Foil, 5, ""),
            ("Extended art", Rare, Foil, 0, ""),
            ("Extended art", Mythic, Foil, 0, ""),
            ("Japan Showcase", Mythic, Foil, 10, "9.0"),
            ("Japan Showcase", Mythic, Fracture, 10, "1.0"),
            ("Special Guest", Mythic, Foil, 10, "4.2"),
            ("Serialized headliner", Mythic, DoubleRainbow, 1, "<1"),
        ],
        _ => &[],
    });

    // Extended-art and borderless cards have one figure for each rarity.
    let booster = product("dft-collector");
    let sums: [(&str, Rarity, &str); 4] = [
        ("Booster Fun", Rare, "87.0"),
        ("Booster Fun", Mythic, "13.0"),
        ("Foil Booster Fun", Rare, "74.6"),
        ("Foil Booster Fun", Mythic, "11.2"),
    ];
    for (slot, rarity, published) in sums {
        let chance = percent(&booster, slot, |kind| {
            let wanted =
                kind.treatment == "Extended art" || kind.treatment.starts_with("Borderless");
            wanted && kind.rarity == rarity
        });
        assert!(
            agrees(chance, published),
            "{slot}, {rarity:?}: {chance:.3}%"
        );
    }

    // The article names the number of extended-art cards for both rarities together.
    let extended = booster
        .cards
        .iter()
        .filter(|card| card.treatment == "Extended art");
    assert_eq!(
        extended
            .filter(|card| card.set.eq_ignore_ascii_case("dft"))
            .count(),
        20
    );
}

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

/// <https://magic.wizards.com/en/news/feature/collecting-final-fantasy>
#[test]
fn final_fantasy_matches_the_published_list() {
    // The article counts 13 uncommon Booster Fun cards, which leaves out the double-faced ones.
    // The numbers here are those of its sections on woodblock and character cards. It also
    // counts 26 borderless rares where only 20 characters and 5 adventure lands exist. Both sets
    // have extended-art cards, so those lines are added up: 18.2 + 11.6 + 23.6 for rares and
    // 2.9 + 1.6 for mythics. Lines for several kinds of cards are checked below.
    check_contents("fin-collector", |slot| match slot {
        ("Foil token", 1) => &[("Token", Extra, Foil, 0, "")],
        ("Foil commons", 3) => &[("", Common, Foil, 80 + 10, "")],
        ("Foil uncommons", 3) => &[
            ("", Uncommon, Foil, 109, ""),
            ("Alternate art", Uncommon, Foil, 15 - 1, ""),
        ],
        ("Booster Fun common or uncommon", 1) => &[
            ("Extended art", Uncommon, Nonfoil, 40, "66.7"),
            ("Borderless woodblock", Common, Nonfoil, 3, "5.0"),
            ("Borderless woodblock", Uncommon, Nonfoil, 12, ""),
            ("Borderless character", Uncommon, Nonfoil, 4, ""),
            ("Alternate art", Uncommon, Nonfoil, 3, "1.6"),
        ],
        ("Foil Booster Fun common or uncommon", 1) => &[
            ("Borderless woodblock", Common, Foil, 3, "13.75"),
            ("Borderless woodblock", Uncommon, Foil, 12, ""),
            ("Borderless character", Uncommon, Foil, 4, ""),
            ("Alternate art", Uncommon, Foil, 3, "4.5"),
            ("Borderless character", Uncommon, Surge, 4, "9.0"),
        ],
        ("Foil landmark land", 1) => &[("Landmark land", Land, Foil, 16, "")],
        ("Foil rare or mythic", 1) => &[
            ("", Rare, Foil, 74, "87.75"),
            ("", Mythic, Foil, 20, "12.25"),
        ],
        ("Booster Fun", 3) => &[
            ("Borderless woodblock", Rare, Nonfoil, 29 + 7, ""),
            ("Borderless woodblock", Mythic, Nonfoil, 6, ""),
            ("Borderless character", Rare, Nonfoil, 20, ""),
            ("Borderless character", Mythic, Nonfoil, 8 + 8, ""),
            ("Borderless adventure land", Rare, Nonfoil, 5, ""),
            ("Borderless artist card", Rare, Nonfoil, 3, ""),
            ("Borderless artist card", Mythic, Nonfoil, 7, ""),
            ("Borderless", Mythic, Nonfoil, 1, ""),
            ("Face commander", Mythic, Nonfoil, 0, ""),
            ("Extended art", Rare, Nonfoil, 44 + 28 + 57, "53.4"),
            ("Extended art", Mythic, Nonfoil, 14 + 8, "4.5"),
            ("Borderless woodblock", Rare, Foil, 7, "1.4"),
            ("Extended art", Rare, Foil, 28, "5.8"),
            ("Borderless character", Mythic, Foil, 8, "0.8"),
            ("Borderless character", Mythic, Surge, 8, "1.0"),
        ],
        ("Through the Ages", 1) => &[
            ("Through the Ages", Uncommon, Nonfoil, 17, ""),
            ("Through the Ages", Uncommon, Foil, 17, ""),
            ("Through the Ages", Rare, Nonfoil, 32, ""),
            ("Through the Ages", Rare, Foil, 32, ""),
            ("Through the Ages", Mythic, Nonfoil, 15, ""),
            ("Through the Ages", Mythic, Foil, 15, ""),
        ],
        ("Foil Booster Fun", 1) => &[
            ("Borderless artist card", Rare, Foil, 3, "1.9"),
            ("Borderless artist card", Mythic, Foil, 7, "2.2"),
            ("Borderless woodblock", Rare, Foil, 29, "36.5"),
            ("Borderless woodblock", Mythic, Foil, 6, "3.8"),
            ("Borderless character", Rare, Foil, 20, ""),
            ("Borderless character", Mythic, Foil, 8, ""),
            ("Borderless adventure land", Rare, Foil, 5, ""),
            ("Borderless", Mythic, Foil, 1, ""),
            ("Borderless character", Rare, Surge, 20, "15.1"),
            ("Borderless character", Mythic, Surge, 8, "3.0"),
            ("Colorful chocobo", Mythic, NeonInk, 4, "<1"),
            ("Colorful chocobo", Mythic, OilSlick, 1, "<1"),
            ("Serialized golden chocobo", Mythic, Gold, 1, "<1"),
        ],
        _ => &[],
    });

    // One figure for cards with several treatments.
    let booster = product("fin-collector");
    let main_set = [
        "Borderless",
        "Borderless adventure land",
        "Borderless character",
    ];
    let mixed = [
        ("Booster Fun common or uncommon", Uncommon, Nonfoil, "26.7"),
        (
            "Foil Booster Fun common or uncommon",
            Uncommon,
            Foil,
            "72.75",
        ),
        ("Foil Booster Fun", Rare, Foil, "31.6"),
        ("Foil Booster Fun", Mythic, Foil, "5.6"),
    ];
    for (slot, rarity, finish, published) in mixed {
        let chance = percent(&booster, slot, |kind| {
            let woodblock = kind.treatment == "Borderless woodblock" && rarity == Uncommon;
            let wanted = woodblock || main_set.contains(&kind.treatment);
            wanted && (kind.rarity, kind.finish) == (rarity, finish)
        });
        assert!(
            agrees(chance, published),
            "{slot}, {rarity:?}: {chance:.3}%"
        );
    }
    for (rarity, published) in [(Uncommon, "68.3"), (Rare, "25.7"), (Mythic, "6.0")] {
        let chance = percent(&booster, "Through the Ages", |kind| kind.rarity == rarity);
        assert!(agrees(chance, published), "{rarity:?}: {chance:.3}%");
    }
    let foil = percent(&booster, "Through the Ages", |kind| kind.finish == Foil);
    assert!(agrees(foil, "50.0"), "{foil:.3}%");

    // The non-foil cards among the three, with separate lines for the main set and for Commander.
    // No other slot has any of them. Set, whether they have extended art, rarity, collector
    // numbers, how many cards, percentage.
    let lines = [
        ("fin", false, Rare, 310..=577, 0, "23.1"),
        ("fin", false, Mythic, 310..=577, 0, "3.8"),
        ("fin", true, Rare, 421..=518, 44, "18.2"),
        ("fin", true, Mythic, 421..=518, 14, "2.9"),
        ("fic", false, Rare, 1..=208, 7, "2.9"),
        ("fic", false, Mythic, 1..=208, 16, "3.3"),
        ("fic", true, Rare, 101..=128, 28, "11.6"),
        ("fic", true, Rare, 129..=193, 57, "23.6"),
        ("fic", true, Mythic, 129..=193, 8, "1.6"),
    ];
    for (set, extended, rarity, numbers, cards, published) in lines {
        let all = booster.cards.iter().enumerate();
        let wanted = all.filter(|(_, card)| {
            let number = card.number.parse::<u32>();
            card.set.eq_ignore_ascii_case(set)
                && (card.treatment == "Extended art") == extended
                && card.rarity == rarity
                && number.is_ok_and(|number| numbers.contains(&number))
        });
        let copies = wanted.map(|(i, _)| booster.copies_per_pack(i, Nonfoil));
        let copies: Vec<f64> = copies.filter(|&copies| copies > 0.0).collect();
        let chance = copies.iter().sum::<f64>() / 3.0 * 100.0;
        assert!(
            agrees(chance, published) && (cards == 0 || cards == copies.len()),
            "{set} {numbers:?} {rarity:?}: {} cards, {chance:.3}%",
            copies.len()
        );
    }

    // "Each of the 15 Cid, Timeless Artificer alternate-art variants appear one fifteenth as
    // often as any one of the other uncommons."
    let is_cid = |card: &Card| card.name == "Cid, Timeless Artificer";
    let uncommons = sheet(&booster, "uncommon");
    let copies = |card: &Card| uncommons.iter().filter(|c| c.number == card.number).count();
    let cids: HashSet<&str> = uncommons
        .iter()
        .filter(|card| is_cid(card))
        .map(|card| card.number.as_str())
        .collect();
    assert_eq!(cids.len(), 15);
    for card in &uncommons {
        assert_eq!(
            copies(card),
            if is_cid(card) { 1 } else { 15 },
            "{}",
            card.name
        );
    }

    // "A Collector Booster will have a maximum of one traditional foil or surge foil card in these
    // slots." For shops, Wizards says 24% and 3% of packs:
    // <https://media.wizards.com/2025/wpn/marketing_materials/fin/fin_booster_breakdown_en.pdf>
    let mut rng = StdRng::seed_from_u64(15);
    let packs = 50_000;
    let (mut foils, mut surge_foils) = (0, 0);
    for _ in 0..packs {
        let pack = booster.open(&mut rng);
        let three = pack
            .iter()
            .filter(|pull| booster.slots[pull.slot].label == "Booster Fun");
        let finishes: Vec<Finish> = three.map(|pull| pull.finish).collect();
        // On video, the foil was always the first of the three.
        assert!(finishes.len() == 3 && finishes[1..] == [Nonfoil, Nonfoil]);
        foils += usize::from(finishes[0] == Foil);
        surge_foils += usize::from(finishes[0] == Surge);
    }
    let share = |count: usize| count as f64 / f64::from(packs);
    assert!((share(foils) - 0.24).abs() < 0.01, "{}", share(foils));
    assert!(
        (share(surge_foils) - 0.03).abs() < 0.005,
        "{}",
        share(surge_foils)
    );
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

/// <https://magic.wizards.com/en/news/feature/collecting-marvels-spider-man>
#[test]
fn marvels_spider_man_matches_the_published_list() {
    // Cards from the main set and from the Eternal-legal set have separate lines on the page.
    // Both are regular cards here, so their lines are added up: 85.8 + 7.1 + 7.1 for commons,
    // 87.3 + 7.9 for uncommons, 77.9 + 7.4 for rares, 11 + 3.7 for mythics.
    check_contents("spm-collector", |slot| match slot {
        ("Token or art card", 1) => TOKEN_OR_ART_CARD,
        ("Foil commons", 5) => &[("", Common, Foil, 60 + 5 + 5, "100.0")],
        ("Foil uncommons", 4) => &[
            ("", Uncommon, Foil, 55 + 5, "95.2"),
            ("Borderless scene", Uncommon, Foil, 3, "4.8"),
        ],
        ("Foil spiderweb land", 1) => &[("Spiderweb land", Land, Foil, 5, "")],
        ("Foil rare or mythic", 1) => &[
            ("", Rare, Foil, 53 + 5, "85.3"),
            ("", Mythic, Foil, 15 + 5, "14.7"),
        ],
        ("Booster Fun", 2) => &[
            ("Extended art", Rare, Nonfoil, 33, "50.8"),
            ("Extended art", Mythic, Nonfoil, 7, "5.4"),
            ("Web-slinger", Rare, Nonfoil, 7, "9.2"),
            ("Web-slinger", Mythic, Nonfoil, 3, "1.5"),
            ("Panel", Rare, Nonfoil, 10, "15.4"),
            ("Panel", Mythic, Nonfoil, 4, "3.1"),
            ("Borderless scene", Rare, Nonfoil, 4, "4.6"),
            ("Borderless scene", Mythic, Nonfoil, 2, "0.8"),
            ("Scene Box", Rare, Nonfoil, 6, "9.2"),
        ],
        ("Source material card", 1) => &[
            ("Source material", Mythic, Nonfoil, 40, ""),
            ("Source material", Mythic, Foil, 40, "25.0"),
        ],
        ("Foil Booster Fun", 1) => &[
            ("Extended art", Rare, Foil, 33, "54.0"),
            ("Extended art", Mythic, Foil, 7, "5.7"),
            ("Web-slinger", Rare, Foil, 7, "9.8"),
            ("Web-slinger", Mythic, Foil, 3, "1.6"),
            ("Panel", Rare, Foil, 10, "16.4"),
            ("Panel", Mythic, Foil, 4, "3.2"),
            ("Borderless scene", Rare, Foil, 4, "4.9"),
            ("Borderless scene", Mythic, Foil, 2, "<1"),
            ("Classic comic", Mythic, Foil, 3, "2.5"),
            ("Costume change", Rare, Textured, 7, "<1"),
            ("Gauntlet", Mythic, Foil, 1, "<1"),
            // No figure, the article only calls it extremely scarce.
            ("Textless headliner", Mythic, Cosmic, 1, ""),
        ],
        _ => &[],
    });
}

/// <https://magic.wizards.com/en/news/feature/collecting-avatar-the-last-airbender>
#[test]
fn avatar_the_last_airbender_matches_the_published_list() {
    // The article counts 5 mythics with an elemental frame. Only 3 exist, and only 3 fit its
    // 1.1%, so their number is left out here. "Of the art cards, 3% are gold stamped" is read
    // as 3% of packs. The 85% and 15% are for all tokens and all art cards.
    check_contents("tla-collector", |slot| match slot {
        ("Token or art card", 1) => &[
            ("Token", Extra, Foil, 0, "85.0"),
            ("Art card", Extra, Nonfoil, 0, "12.0"),
            ("Art card", Extra, GoldStamped, 0, "3.0"),
        ],
        ("Foil Booster Fun", 1) => &[
            ("Borderless scene", Rare, Foil, 0, "12.8"),
            ("Borderless scene", Mythic, Foil, 0, "1.8"),
            ("Field notes", Rare, Foil, 8, "11.4"),
            ("Field notes", Mythic, Foil, 7, "5.0"),
            ("Battle pose", Rare, Foil, 0, "2.1"),
            ("Battle pose", Mythic, Foil, 0, "1.4"),
            ("Textless battle pose", Rare, NeonInk, 4, "<1"),
            ("Elemental frame", Rare, Foil, 15, "19.2"),
            ("Elemental frame", Mythic, Foil, 0, "1.8"),
            ("Borderless Saga", Mythic, Foil, 5, "3.6"),
            ("Extended art", Rare, Foil, 28, "39.9"),
            ("Extended art", Mythic, Foil, 1, "<1"),
            ("Borderless headliner", Mythic, Raised, 1, "<1"),
        ],
        ("Source material card", 1) => &[
            ("Source material", Mythic, Nonfoil, 61, "75.0"),
            ("Source material", Mythic, Foil, 61, "25.0"),
        ],
        ("Booster Fun", 1) => &[
            ("Borderless scene", Rare, Nonfoil, 0, "7.8"),
            ("Borderless scene", Mythic, Nonfoil, 0, "1.1"),
            ("Field notes", Rare, Nonfoil, 8, "6.9"),
            ("Field notes", Mythic, Nonfoil, 7, "3.0"),
            ("Battle pose", Rare, Nonfoil, 0, "1.3"),
            ("Battle pose", Mythic, Nonfoil, 0, "<1"),
            ("Elemental frame", Rare, Nonfoil, 15, "11.7"),
            ("Elemental frame", Mythic, Nonfoil, 0, "1.1"),
            ("Borderless Saga", Mythic, Nonfoil, 5, "2.2"),
            ("Extended art", Rare, Nonfoil, 28, "24.2"),
            ("Extended art", Mythic, Nonfoil, 1, "<1"),
            ("Jumpstart extended art", Rare, Nonfoil, 28, "24.2"),
            ("Jumpstart extended art", Mythic, Nonfoil, 11, "4.8"),
            ("Scene Box", Rare, Nonfoil, 6 + 6, "10.4"),
        ],
        ("Foil Eternal rare or mythic", 1) => &[
            ("Jumpstart", Rare, Foil, 32, "37.0"),
            ("Jumpstart", Mythic, Foil, 11, "6.4"),
            ("Beginner Box", Rare, Foil, 10, "11.5…"),
            ("Jumpstart extended art", Rare, Foil, 28, "32.4"),
            ("Jumpstart extended art", Mythic, Foil, 11, "12.7"),
        ],
        ("Foil rare or mythic", 1) => {
            &[("", Rare, Foil, 60, "85.7"), ("", Mythic, Foil, 20, "14.3")]
        }
        ("Foil full-art land", 1) => &[
            ("Appa land", Land, Foil, 5, "50.0"),
            ("Avatar's journey land", Land, Foil, 5, "50.0"),
        ],
        ("Foil Eternal or scene uncommon", 1) => &[
            ("Borderless scene", Uncommon, Foil, 4, "8.0"),
            ("Jumpstart", Uncommon, Foil, 32, ""),
            ("Beginner Box", Uncommon, Foil, 14, ""),
        ],
        ("Foil Eternal commons", 2) => &[
            ("Jumpstart", Common, Foil, 22, ""),
            ("Beginner Box", Common, Foil, 31, ""),
        ],
        ("Foil uncommons", 3) => &[("", Uncommon, Foil, 110, "")],
        ("Foil commons", 3) => &[("", Common, Foil, 81 + 10, "")],
        _ => &[],
    });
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

/// <https://magic.wizards.com/en/news/feature/collecting-teenage-mutant-ninja-turtles>
#[test]
fn teenage_mutant_ninja_turtles_matches_the_published_list() {
    // The article has 88.4% for the commons and 8.7% for the common dual lands, which are one
    // line here. It gives no percentage for the headliners, only "at a low rate".
    check_contents("tmt-collector", |slot| match slot {
        ("Token or art card", 1) => &[
            ("Token", Extra, Foil, 0, "65.0"),
            ("Art card", Extra, Nonfoil, 0, "30.0"),
            ("Art card", Extra, GoldStamped, 0, "5.0"),
        ],
        ("Foil commons", 5) => &[
            ("", Common, Foil, 61 + 6, "97.1"),
            ("Borderless scene", Common, Foil, 2, "2.9"),
        ],
        ("Foil uncommons", 3) => &[
            ("", Uncommon, Foil, 55, "80.9"),
            ("Borderless scene", Uncommon, Foil, 7, "10.3"),
            ("Sewer frame", Uncommon, Foil, 6, "8.8"),
        ],
        ("Commander reprint", 1) => &[
            ("Commander reprint", Common, Nonfoil, 0, "51.9"),
            ("Commander reprint", Common, Surge, 0, "23.1"),
            ("Commander reprint", Uncommon, Nonfoil, 0, "17.3"),
            ("Commander reprint", Uncommon, Surge, 0, "7.7"),
        ],
        ("Foil full-art land", 1) => &[
            ("Pizza land", Land, Foil, 0, "66.7"),
            ("Pizza land", Land, Surge, 0, "11.1"),
            ("Rooftop land", Land, Surge, 0, "22.2"),
        ],
        ("Foil rare or mythic", 1) => {
            &[("", Rare, Foil, 53, "87.6"), ("", Mythic, Foil, 15, "12.4")]
        }
        ("Booster Fun or Commander", 2) => &[
            ("Silhouette", Mythic, Nonfoil, 8, "2.9"),
            ("Borderless scene", Rare, Nonfoil, 0, "5.8"),
            ("Sewer frame", Rare, Nonfoil, 20, "13.2"),
            ("Sewer frame", Mythic, Nonfoil, 4, "1.4"),
            ("Extended art", Rare, Nonfoil, 0, "16.1"),
            ("Extended art", Mythic, Nonfoil, 0, "<1"),
            ("Borderless", Mythic, Nonfoil, 0, "2.2"),
            ("Commander", Rare, Nonfoil, 0, "26.2"),
            ("Commander", Mythic, Nonfoil, 0, "<1"),
            ("Commander reprint", Rare, Nonfoil, 0, "19.0"),
            ("Commander", Rare, Surge, 0, "6.1"),
            ("Commander", Mythic, Surge, 0, "<1"),
            ("Commander reprint", Rare, Surge, 0, "4.4"),
            ("Pixel", Rare, Surge, 8, "1.3"),
            ("Pixel", Mythic, Surge, 7, "0.6"),
        ],
        ("Source material card", 1) => &[
            ("Source material", Mythic, Nonfoil, 20, "75.0"),
            ("Source material", Mythic, Foil, 20, "25.0"),
        ],
        ("Foil Booster Fun", 1) => &[
            ("Borderless scene", Rare, Foil, 0, "13.2"),
            ("Sewer frame", Rare, Foil, 20, "29.7"),
            ("Sewer frame", Mythic, Foil, 4, "3.3"),
            ("Extended art", Rare, Foil, 0, "36.3"),
            ("Extended art", Mythic, Foil, 0, "<1"),
            ("Silhouette", Mythic, Foil, 8, "6.6"),
            ("Japan Showcase", Mythic, Foil, 10, "9.0"),
            ("Japan Showcase", Mythic, Fracture, 10, "<1"),
            ("Kevin Eastman headliner", Mythic, StampedFoil, 4, ""),
        ],
        _ => &[],
    });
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

/// <https://magic.wizards.com/en/news/feature/collecting-marvel-super-heroes>, and for the last
/// slot <https://magic.wizards.com/en/news/card-preview/the-tokens-of-marvel-super-heroes> and
/// <https://magic.wizards.com/en/news/card-preview/marvel-super-heroes-art-cards>
#[test]
fn marvel_super_heroes_matches_the_published_list() {
    // New cards and reprints from Jumpstart Boosters have separate lines on the page. Both are
    // regular cards here, so their lines are added up: 50 + 50 for commons, 18.6 + 81.4 for
    // uncommons, 45 + 33.8 + 3 for rares, 9.4 + 4.1 + 1.9 for mythics.
    check_contents("msh-collector", |slot| match slot {
        ("Token or art card", 1) => &[
            ("Token", Extra, Foil, 22 + 15, "64.0"),
            ("Art card", Extra, Nonfoil, 54, "32.0"),
            // The nine pieces of the picture of Thanos have no stamped version.
            ("Art card", Extra, GoldStamped, 45, "4.0"),
        ],
        ("Foil commons", 3) => &[("", Common, Foil, 81 + 10, "100.0")],
        ("Foil uncommons", 2) => &[("", Uncommon, Foil, 100, "")],
        ("Foil Jumpstart commons", 2) => &[("", Common, Foil, 0, "100.0")],
        ("Foil Jumpstart uncommon", 1) => &[("", Uncommon, Foil, 0, "100.0")],
        ("Foil scene common or uncommon", 1) => &[
            ("Borderless scene", Common, Foil, 3, "20.0"),
            ("Borderless scene", Uncommon, Foil, 12, "80.0"),
        ],
        ("Foil city land", 1) => &[
            ("City calm land", Land, Foil, 5, "50.0"),
            ("City chaos land", Land, Foil, 5, "50.0"),
        ],
        ("Foil rare or mythic", 1) => &[
            ("", Rare, Foil, 0, "81.8"),
            ("", Mythic, Foil, 0, "15.4"),
            ("Borderless scene", Mythic, Foil, 0, "1.4"),
            ("Logo", Mythic, Foil, 0, "1.4"),
        ],
        ("Commander rare or mythic", 1) => &[
            ("Extended art", Rare, Nonfoil, 203, "93.6"),
            ("Extended art", Mythic, Nonfoil, 7, "3.2"),
            ("Borderless", Mythic, Nonfoil, 7, "3.2"),
        ],
        ("Booster Fun", 1) => &[
            ("Extended art", Rare, Nonfoil, 0, "27.8"),
            ("Extended art", Mythic, Nonfoil, 0, "2.3"),
            ("Borderless scene", Rare, Nonfoil, 8, "6.4"),
            ("Borderless scene", Mythic, Nonfoil, 15, "4.9"),
            ("Logo", Rare, Nonfoil, 15, "15.1"),
            ("Logo", Mythic, Nonfoil, 13, "4.6"),
            ("Panel", Rare, Nonfoil, 11, "12.1"),
            ("Panel", Mythic, Nonfoil, 6, "2.6"),
            ("Scene Box", Rare, Nonfoil, 12, "13.9"),
            ("Borderless land", Rare, Nonfoil, 5, "5.8"),
            ("Source material", Mythic, Nonfoil, 60, "4.5"),
        ],
        ("Source material card", 1) => &[
            ("Source material", Mythic, Nonfoil, 60, "75.0"),
            ("Source material", Mythic, Foil, 60, "25.0"),
        ],
        ("Foil Booster Fun", 1) => &[
            ("Extended art", Rare, Foil, 0, "31.8"),
            ("Extended art", Mythic, Foil, 0, "2.7"),
            ("Borderless scene", Rare, Foil, 8, "7.3"),
            ("Borderless scene", Mythic, Foil, 0, "4.0"),
            ("Logo", Rare, Foil, 15, "17.2"),
            ("Logo", Mythic, Foil, 0, "3.6"),
            ("Panel", Rare, Foil, 11, "13.9"),
            ("Panel", Mythic, Foil, 6, "3.0"),
            ("Borderless land", Rare, Foil, 5, "6.6"),
            // The page calls all 15 mythic and gives 9.9% for them together. Four of them have
            // the rarity letter of a rare, so there are two kinds without a figure of their own.
            ("Classic comic", Mythic, Foil, 15 - 4, ""),
            ("Classic comic", Rare, Foil, 4, ""),
            ("Gauntlet", Mythic, Foil, 1, "<1"),
            // No figure, the article only calls it extremely scarce.
            ("Textless headliner", Mythic, Cosmic, 1, ""),
        ],
        _ => &[],
    });
}

/// <https://magic.wizards.com/en/news/feature/collecting-the-hobbit>
#[test]
fn the_hobbit_matches_the_published_list() {
    check_contents("hob-collector", |slot| match slot {
        ("Token or art card", 1) => TOKEN_OR_ART_CARD,
        // The page has 89.6% for 60 commons and 7.5% for 5 dual lands.
        ("Foil commons", 5) => &[
            ("", Common, Foil, 60 + 5, ""),
            ("Borderless scene", Common, Foil, 2, "3.0"),
        ],
        // The page has 84.6%, 6.2% and 9.2% for the traditional foils, which leave no room for the
        // surge foils: `one_hobbit_pack_in_ten_has_a_surge_foil_uncommon` has them. "In 1 of 10
        // Collector Boosters" is one card in 40.
        ("Foil uncommons", 4) => &[
            ("", Uncommon, Foil, 55, ""),
            ("Borderless scene", Uncommon, Foil, 4, ""),
            ("Dragon hoard frame", Uncommon, Foil, 6, ""),
            ("Dragon hoard frame", Uncommon, Surge, 6, "2.5"),
        ],
        ("Foil Middle-earth journey land", 1) => {
            &[("Middle-earth journey land", Land, Foil, 5, "")]
        }
        ("Foil rares or mythics", 2) => {
            &[("", Rare, Foil, 53, "87.6"), ("", Mythic, Foil, 15, "12.4")]
        }
        ("Booster Fun", 2) => &[
            ("Borderless scene", Rare, Nonfoil, 9, "10.1"),
            ("Scene Box", Rare, Nonfoil, 2 * 6, "14.2"),
            ("Dragon hoard frame", Rare, Nonfoil, 11, "13.1"),
            ("Dragon hoard frame", Mythic, Nonfoil, 8, "4.5"),
            ("Book cover", Rare, Nonfoil, 4, "4.2"),
            ("Book cover", Mythic, Nonfoil, 6, "3.3"),
            ("Middle-earth classic artist", Mythic, Nonfoil, 40, "11.9"),
            ("Dwarvish language", Mythic, Nonfoil, 5, "1.5"),
            ("Extended art", Rare, Nonfoil, 26, "30.9"),
            // The page has 1.2% for the main set and 5.3% for the Eternal-legal cards.
            ("Extended art", Mythic, Nonfoil, 2 + 9, "6.5"),
        ],
        ("Foil Booster Fun", 1) => &[
            ("Borderless scene", Rare, Foil, 9, "11.0"),
            ("Dragon hoard frame", Rare, Foil, 11, "14.3"),
            ("Dragon hoard frame", Mythic, Foil, 8, "4.9"),
            ("Dragon hoard frame", Rare, Surge, 11, "6.5"),
            ("Dragon hoard frame", Mythic, Surge, 8, "2.4"),
            ("Book cover", Rare, Foil, 4, "4.6"),
            ("Book cover", Mythic, Foil, 6, "3.6"),
            ("Book cover", Rare, Surge, 4, "2.4"),
            ("Book cover", Mythic, Surge, 6, "1.8"),
            ("Middle-earth classic artist", Mythic, Surge, 40, "11.9"),
            ("Dwarvish language", Mythic, Foil, 5, "1.6"),
            ("Extended art", Rare, Foil, 26, "33.8"),
            ("Extended art", Mythic, Foil, 2, "1.3"),
            // "approximately 500 copies available"
            ("Headliner", Mythic, GleamingGold, 1, ""),
        ],
        _ => &[],
    });
}

/// "In 1 of 10 Collector Boosters, a surge foil Dragon hoard card appears in this slot." The
/// published percentages are those of the traditional foils.
#[test]
fn one_hobbit_pack_in_ten_has_a_surge_foil_uncommon() {
    let booster = product("hob-collector");
    let share = |wanted: fn(&SlotOdds<'_>) -> bool| percent(&booster, "Foil uncommons", wanted);
    let foil = share(|kind| kind.finish == Foil);
    let main = share(|kind| kind.finish == Foil && kind.treatment.is_empty());
    let scene = share(|kind| kind.finish == Foil && kind.treatment == "Borderless scene");
    let hoard = share(|kind| kind.finish == Foil && kind.treatment == "Dragon hoard frame");
    for (kind, published) in [(main, "84.6"), (scene, "6.2"), (hoard, "9.2")] {
        let actual = kind / foil * 100.0;
        assert!(
            agrees(actual, published),
            "{actual:.3}% is not {published}%"
        );
    }
    let packs = 4.0 * share(|kind| kind.finish == Surge);
    assert!(agrees(packs, "10.0"), "{packs:.3}% of the packs");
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

/// <https://magic.wizards.com/en/news/feature/collecting-star-trek>
///
/// "1" stands for a few lines that have "1%" where the shares can only be 0.7% to 0.9%: mythic rares
/// next to rares, which are on every sheet twice as often. The page does not say how many
/// extended-art cards of the main set there are.
#[test]
fn star_trek_matches_the_published_list() {
    check_contents("trk-collector", |slot| match slot {
        ("Token or art card", 1) => TOKEN_OR_ART_CARD,
        // The page has 89% for 81 commons and 11% for 10 dual lands.
        ("Foil commons", 5) => &[("", Common, Foil, 81 + 10, "")],
        ("Foil uncommons", 3) => &[("", Uncommon, Foil, 110, "")],
        ("Foil common or uncommon Booster Fun", 1) => &[
            ("Klingon frame", Common, Foil, 1, "2.7"),
            ("Klingon frame", Uncommon, Foil, 6, "16.1"),
            ("Klingon script", Common, Foil, 1, "1.4"),
            ("Klingon script", Uncommon, Foil, 6, "8.1"),
            ("Borderless scene", Uncommon, Foil, 10, "26.9"),
            ("LCARS frame", Uncommon, Foil, 7, "18.9"),
            ("Classic Enterprise", Uncommon, Foil, 5, "13.5"),
            ("LCARS frame", Uncommon, Surge, 7, "7.3"),
            ("Classic Enterprise", Uncommon, Surge, 5, "5.2"),
        ],
        ("Foil full-art land", 1) => &[
            ("Away team land", Land, Foil, 5, "33.3"),
            ("Away team land", Land, Surge, 5, "33.3"),
            ("Holodeck land", Land, Foil, 5, "33.3"),
        ],
        ("Foil rare or mythic", 1) => {
            &[("", Rare, Foil, 80, "86.5"), ("", Mythic, Foil, 25, "13.5")]
        }
        ("Commander rare or mythic", 1) => &[
            ("Extended art", Rare, Nonfoil, 197, "93.1"),
            ("Extended art", Mythic, Nonfoil, 9, "2.1"),
            ("Borderless commander", Mythic, Nonfoil, 4, "1"),
            ("Borderless", Rare, Nonfoil, 6, "2.8"),
            ("Borderless", Mythic, Nonfoil, 4, "1"),
        ],
        ("Booster Fun", 2) => &[
            ("Klingon frame", Rare, Nonfoil, 3, "1.9"),
            ("Borderless scene", Rare, Nonfoil, 8, "4.2"),
            ("Borderless scene", Mythic, Nonfoil, 7, "1.7"),
            ("Scene Box", Rare, Nonfoil, 2 * 6, "4.6"),
            ("LCARS frame", Rare, Nonfoil, 14, "10.4"),
            ("LCARS frame", Mythic, Nonfoil, 8, "2.3"),
            ("LCARS shock land", Rare, Nonfoil, 10, "7.7"),
            ("Borderless land", Rare, Nonfoil, 5, "3.5"),
            ("Borderless land", Mythic, Nonfoil, 1, "<1"),
            ("Classic Enterprise", Rare, Nonfoil, 13, "8.5"),
            ("Classic Enterprise", Mythic, Nonfoil, 6, "2.1"),
            ("Extended art", Rare, Nonfoil, 0, "21.5"),
            ("Extended art", Mythic, Nonfoil, 0, "3.1"),
            ("Stardates", Mythic, Nonfoil, 30, "23.1"),
            ("Stardates", Mythic, Foil, 30, "5.0"),
        ],
        ("Foil Booster Fun", 1) => &[
            ("Klingon frame", Rare, Foil, 3, "2.2"),
            ("Klingon script", Rare, Foil, 3, "2.7"),
            ("Borderless scene", Rare, Foil, 8, "4.9"),
            ("Borderless scene", Mythic, Foil, 7, "2.0"),
            ("LCARS frame", Rare, Foil, 14, "12.0"),
            ("LCARS frame", Mythic, Foil, 8, "2.7"),
            ("LCARS shock land", Rare, Foil, 10, "8.9"),
            ("LCARS frame", Rare, Surge, 14, "3.2"),
            ("LCARS frame", Mythic, Surge, 8, "1"),
            ("LCARS shock land", Rare, Surge, 10, "4.6"),
            ("Classic Enterprise", Rare, Foil, 13, "9.8"),
            ("Classic Enterprise", Mythic, Foil, 6, "2.4"),
            ("Classic Enterprise", Rare, Surge, 13, "3.0"),
            ("Classic Enterprise", Mythic, Surge, 6, "1"),
            ("Extended art", Rare, Foil, 0, "24.9"),
            ("Extended art", Mythic, Foil, 0, "3.6"),
            ("Borderless", Rare, Foil, 6, "5.3"),
            ("Borderless", Mythic, Foil, 4, "1.8"),
            // "There are 7 different signed headliner cards and fewer than 250 copies of each"
            ("Signed headliner", Mythic, Signed, 7, ""),
            // Not in the list for this slot, which adds up to 96%. The page says of these lands that
            // they "appear in non-foil and traditional foil in Play Boosters and Collector Boosters".
            ("Borderless land", Rare, Foil, 5, ""),
            ("Borderless land", Mythic, Foil, 1, ""),
        ],
        _ => &[],
    });
}

/// "English two thirds of the time and Japanese one third of the time":
/// <https://magic.wizards.com/en/news/feature/collecting-aetherdrift>,
/// Wizards says about cards with two special versions that "each of those versions typically
/// shows up half as often": <https://magic.wizards.com/en/news/feature/collecting-modern-horizons-3>.
/// The published percentages of these boosters only come out right that way.
#[test]
fn two_special_versions_are_as_frequent_together_as_one() {
    let boosters: [(&str, usize, &[&str]); 7] = [
        (
            "tdm-collector",
            6,
            &["Draconic frame", "Borderless clan", "Reversible"],
        ),
        ("spm-collector", 4, &["Borderless scene", "Web-slinger"]),
        (
            "tla-collector",
            7,
            &["Borderless scene", "Battle pose", "Elemental frame"],
        ),
        ("tmt-collector", 4, &["Borderless scene", "Sewer frame"]),
        ("msh-collector", 18, &["Borderless scene", "Logo", "Panel"]),
        (
            "hob-collector",
            2,
            &["Borderless scene", "Dragon hoard frame", "Book cover"],
        ),
        (
            "trk-collector",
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
    for (id, twice, special) in boosters {
        let booster = product(id);
        // Name and rarity of each card, and how often its versions lie in a pack.
        let mut versions: HashMap<(&str, Rarity), Vec<f64>> = HashMap::new();
        for (index, card) in booster.cards.iter().enumerate() {
            let copies = booster.copies_per_pack(index, Nonfoil);
            let wanted =
                matches!(card.rarity, Rare | Mythic) && special.contains(&card.treatment.as_str());
            if wanted && copies > 0.0 {
                let versions = versions.entry((&card.name, card.rarity)).or_default();
                versions.push(copies);
            }
        }
        for rarity in [Rare, Mythic] {
            let cards = || versions.iter().filter(|((_, r), _)| *r == rarity);
            let single = cards().filter(|(_, copies)| copies.len() == 1);
            let single: Vec<f64> = single.map(|(_, copies)| copies[0]).collect();
            let usual = single.iter().sum::<f64>() / single.len() as f64;
            for ((name, _), copies) in cards() {
                let together = copies.iter().sum::<f64>() / usual;
                assert!((together - 1.0).abs() < 0.05, "{id}: {name}: {together}");
                let equal = copies
                    .iter()
                    .all(|one| (one / copies[0] - 1.0).abs() < 0.05);
                assert!(equal, "{id}: {name}: {copies:?}");
            }
        }
        let found = versions.values().filter(|copies| copies.len() == 2);
        assert_eq!(found.count(), twice, "{id}");
    }
}

/// <https://magic.wizards.com/en/news/feature/collecting-tarkir-dragonstorm> and
/// <https://magic.wizards.com/en/news/feature/collecting-edge-of-eternities>
#[test]
fn a_third_of_the_bilingual_cards_are_japanese() {
    // This is also true of halo foil ghostfire cards, but Scryfall has only the English ones.
    let bilingual = [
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

/// The one chocobo that is only in Japanese, the cards in Dwarvish, and those in Klingon:
/// <https://magic.wizards.com/en/news/feature/collecting-final-fantasy>,
/// <https://magic.wizards.com/en/news/feature/collecting-the-hobbit> and
/// <https://magic.wizards.com/en/news/feature/collecting-star-trek>
#[test]
fn some_cards_only_exist_in_another_language() {
    for (id, language, numbers) in [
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
/// <https://blog.mtgprice.com/2026/10/09/the-six-million-pack-question-and-some-potential-answers/>
#[test]
fn all_packs_together_hold_the_known_number_of_copies() {
    // How many packs there are, and how many copies of one kind of foil. Not all are numbered.
    let packs = [
        ("inr-collector", 4.7e6, DoubleRainbow, 500, true),
        ("dft-collector", 4.8e6, DoubleRainbow, 500, true),
        ("tdm-collector", 4.92e6, DoubleRainbow, 500, true),
        ("fin-collector", 5e6, Gold, 77, true),
        ("ecl-collector", 5.46e6, DoubleRainbow, 500, true),
        ("sos-collector", 5.676e6, DoubleRainbow, 500, true),
        ("fra-collector", 6.05e6, DoubleRainbow, 500, true),
        // Wizards has "fewer than 150" for the second one. The first one is a guess.
        ("spm-collector", 5.24e6, Cosmic, 150, false),
        ("msh-collector", 5.78e6, Cosmic, 150, false),
        ("hob-collector", 5.9e6, GleamingGold, 500, false),
        // Seven cards, each with "fewer than 250".
        ("trk-collector", 6e6, Signed, 7 * 250, false),
    ];
    for (id, packs, finish, copies, is_numbered) in packs {
        let booster = product(id);
        let draws = booster.slots.iter().flat_map(|slot| &slot.draws);
        let numbered = draws.filter_map(|draw| Some((draw.finish, draw.numbered?)));
        let expected = Vec::from_iter(is_numbered.then_some((finish, copies)));
        assert_eq!(numbered.collect::<Vec<_>>(), expected, "{id}");
        let chance = percent(&booster, "Foil Booster Fun", |kind| kind.finish == finish);
        let found = chance / 100.0 * packs;
        let difference = found / f64::from(copies) - 1.0;
        assert!(difference.abs() < 0.03, "{id}: {found:.0}");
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
/// <https://www.lethe.xyz/mtg/collation/leb.html>,
/// <https://www.lethe.xyz/mtg/collation/2ed.html> and
/// <https://www.lethe.xyz/mtg/collation/3ed.html>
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
    // "The overall land distribution remains the same except for the removal of the rare Islands."
    let revised = [beta[0], beta[1], (121, [0; 5])];
    let sets = [
        ("lea", alpha),
        ("leb", beta),
        ("2ed", beta),
        ("3ed", revised),
    ];
    for (id, published) in sets {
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
        // Revised was the first set without the one and the first with the other.
        let famous = match id {
            "3ed" => "Underground Sea",
            _ => "Black Lotus",
        };
        let mut cards = booster.cards.iter();
        let famous = cards.position(|card| card.name == famous).unwrap();
        let copies = booster.copies_per_pack(famous, Nonfoil);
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

/// Per sheet, how many cards are on it how many times, whatever their artwork or treatment.
type Copies = &'static [(usize, usize)];

/// The Collation Project says it on the page of each set, such as
/// <https://www.lethe.xyz/mtg/collation/ulg.html>. For Antiquities, Legends, The Dark and Fallen
/// Empires it is also on the pages of the MTG Wiki, such as <https://mtg.wiki/page/Antiquities>.
#[test]
fn sheets_hold_each_card_as_often_as_published() {
    let published: &[(&str, &[(&str, Copies)])] = &[
        (
            "atq",
            &[
                ("common", &[(6, 2), (5, 1), (4, 25), (1, 4)]),
                ("uncommon", &[(3, 31), (2, 4), (1, 20)]),
            ],
        ),
        (
            "leg",
            &[
                ("common", &[(2, 46), (1, 29)]),
                // Hammerheim is once on each part, and so one of 7 cards that are there twice.
                ("uncommon A", &[(2, 1), (1, 53)]),
                ("uncommon B", &[(2, 5), (1, 56)]),
                ("rare", &[(1, 121)]),
            ],
        ),
        (
            "drk",
            &[
                ("common", &[(3, 40), (1, 1)]),
                ("uncommon", &[(2, 43), (1, 35)]),
            ],
        ),
        (
            "fem",
            &[
                ("common", &[(4, 15), (3, 20), (1, 1)]),
                ("uncommon", &[(3, 25), (2, 5), (1, 36)]),
            ],
        ),
        ("4ed", TWO_COMMON_SHEETS),
        ("ice", TWO_COMMON_SHEETS),
        ("mir", FOUR_RUNS),
        ("tmp", FOUR_RUNS),
        ("inv", FOUR_RUNS),
        (
            "ulg",
            &[
                ("common A", &[(2, 30)]),
                ("common B", &[(2, 25)]),
                ("uncommon", &[(1, 44)]),
                ("rare", &[(1, 44)]),
            ],
        ),
        (
            "6ed",
            &[
                ("common", &[(1, 110)]),
                ("uncommon", &[(1, 110)]),
                ("rare", &[(1, 110)]),
            ],
        ),
        (
            "uds",
            &[
                ("common", &[(2, 55)]),
                ("uncommon", &[(1, 44)]),
                ("rare", &[(1, 44)]),
            ],
        ),
        (
            "pls",
            &[
                ("common", &[(2, 55)]),
                ("uncommon", &[(3, 44)]),
                ("rare", &[(1, 44)]),
            ],
        ),
        (
            "apc",
            &[
                ("common A", &[(2, 30)]),
                ("common B", &[(2, 25)]),
                ("uncommon", &[(1, 44)]),
                ("rare", &[(1, 44)]),
            ],
        ),
        (
            "lrw",
            &[
                ("common A", &[(2, 33)]),
                ("common B", &[(2, 33)]),
                ("common C", &[(2, 27), (1, 1)]),
                ("common D", &[(2, 27), (1, 1)]),
                ("uncommon A", &[(1, 40)]),
                ("uncommon B", &[(1, 40)]),
                ("rare", &[(1, 80)]),
            ],
        ),
        ("zen", C1_C2),
        (
            "zen",
            &[
                ("uncommon A", &[(2, 33)]),
                ("uncommon B", &[(2, 27)]),
                ("rare or mythic", RARES),
                ("token", &[(12, 2), (10, 2), (8, 2), (5, 4), (1, 1)]),
            ],
        ),
        ("rtr", C1_C2),
        (
            "rtr",
            &[
                ("uncommon A", &[(3, 22)]),
                ("uncommon B", &[(3, 22)]),
                ("uncommon C", &[(3, 18)]),
                ("uncommon D", &[(3, 18)]),
                ("rare or mythic", RARES),
                (
                    "token",
                    &[(14, 1), (8, 1), (6, 3), (5, 1), (3, 1), (2, 2), (1, 3)],
                ),
            ],
        ),
        ("mma", C1_C2),
        (
            "mma",
            &[
                ("uncommon A", &[(2, 33)]),
                ("uncommon B", &[(2, 27)]),
                ("rare or mythic", RARES),
            ],
        ),
        ("ema", C1_C2),
        (
            "ema",
            &[
                ("uncommon A", &[(3, 40)]),
                ("uncommon B", &[(3, 40)]),
                ("rare or mythic", RARES),
            ],
        ),
        (
            "hou",
            &[
                ("common A", &[(3, 22)]),
                ("common B", &[(3, 18)]),
                ("common C1", &[(4, 16), (2, 1)]),
                ("common C2", &[(4, 13), (2, 1)]),
                ("uncommon A", &[(4, 30)]),
                ("uncommon B", &[(4, 30)]),
                ("rare or mythic", &[(2, 42), (1, 12)]),
                ("invocation", &[(1, 24)]),
            ],
        ),
        ("dom", C1_C2),
        (
            "dom",
            &[
                ("uncommon A", &[(4, 30)]),
                ("uncommon B", &[(4, 30)]),
                ("legendary uncommon", &[(2, 20)]),
                ("legendary rare or mythic", &[(2, 12), (1, 6)]),
                ("rare", &[(1, 40)]),
                ("mythic", &[(2, 1), (1, 9)]),
                ("foil rare or mythic", RARES),
            ],
        ),
        (
            "uma",
            &[
                ("common A", &[(4, 27)]),
                ("common B", &[(3, 37)]),
                ("common C", &[(3, 37)]),
                ("uncommon A", &[(4, 24)]),
                ("uncommon B", &[(2, 56)]),
                ("rare", &[(1, 53)]),
                ("mythic", &[(1, 20)]),
            ],
        ),
        (
            "eld-collector",
            &[
                ("foil common", &[(2, 14), (1, 87)]),
                ("foil uncommon", &[(2, 9), (1, 71)]),
                ("showcase common", &[(8, 14)]),
                ("extra card", &[(1, 31)]),
                ("extended-art rare", &[(1, 48)]),
                ("extended-art mythic", &[(1, 10)]),
                (
                    "token",
                    &[(16, 1), (15, 1), (12, 4), (8, 4), (4, 1), (2, 3)],
                ),
            ],
        ),
        ("mh2-draft", C1_C2),
        (
            "mh2-draft",
            &[
                ("uncommon A", &[(3, 40)]),
                ("uncommon B", &[(3, 40)]),
                ("reprint", &[(4, 20), (2, 18), (1, 4)]),
                ("rare", &[(1, 60)]),
                ("mythic", &[(1, 20)]),
                ("borderless mythic", &[(1, 15)]),
            ],
        ),
        (
            "cmr-draft",
            &[
                ("common A", &[(2, 60)]),
                ("common B", &[(2, 60)]),
                ("common C", &[(1, 21)]),
                ("uncommon A", &[(3, 40)]),
                ("uncommon B", &[(3, 40)]),
                ("rare or mythic", &[(2, 52), (1, 17)]),
                ("uncommon legend", &[(3, 40)]),
                ("rare legend", &[(1, 25)]),
                (
                    "token",
                    &[
                        (18, 1),
                        (17, 1),
                        (15, 2),
                        (12, 2),
                        (9, 1),
                        (5, 2),
                        (4, 1),
                        (3, 1),
                        (2, 3),
                    ],
                ),
            ],
        ),
        (
            "mkm-play",
            &[
                ("common A", &[(2, 7)]),
                ("common B", &[(3, 37)]),
                ("common C", &[(3, 37)]),
                ("uncommon A", &[(1, 7)]),
                ("uncommon B", &[(2, 56)]),
                ("uncommon C", &[(3, 37)]),
                ("rare or mythic", &[(2, 60), (1, 20)]),
                ("dual land", &[(1, 10)]),
                ("borderless dual land", &[(1, 10)]),
            ],
        ),
    ];
    for &(id, sheets) in published {
        let booster = product(id);
        for &(name, published) in sheets {
            let mut copies: HashMap<&str, usize> = HashMap::new();
            for card in sheet(&booster, name) {
                *copies.entry(&card.name).or_default() += 1;
            }
            let mut actual: Vec<(usize, usize)> = Vec::new();
            for times in copies.into_values() {
                match actual.iter_mut().find(|(other, _)| *other == times) {
                    Some((_, cards)) => *cards += 1,
                    None => actual.push((times, 1)),
                }
            }
            actual.sort_by(|a, b| b.cmp(a));
            assert_eq!(actual, published, "{id} {name}");
        }
    }
}

const TWO_COMMON_SHEETS: &[(&str, Copies)] = &[
    ("common 1", &[(1, 121)]),
    ("common 2", &[(1, 121)]),
    ("uncommon", &[(1, 121)]),
    ("rare", &[(1, 121)]),
];

const FOUR_RUNS: &[(&str, Copies)] = &[
    ("common A", &[(2, 30)]),
    ("common B", &[(2, 30)]),
    ("common C", &[(2, 25)]),
    ("common D", &[(2, 25)]),
    ("uncommon", &[(1, 110)]),
    ("rare", &[(1, 110)]),
];

/// How 101 commons were printed for many years:
/// <https://www.lethe.xyz/mtg/collation/c1-c2-common-collation.html>
const C1_C2: &[(&str, Copies)] = &[
    ("common A", &[(2, 33)]),
    ("common B", &[(3, 22)]),
    ("common C1", &[(2, 27), (1, 1)]),
    ("common C2", &[(3, 18), (1, 1)]),
];

const RARES: Copies = &[(2, 53), (1, 15)];

/// "Of these, only Hammerheim appears on both halves of the sheet", which only fits a cut after
/// five rows, as do the lists there: <https://www.lethe.xyz/mtg/collation/leg.html>
#[test]
fn legends_boxes_have_the_uncommons_of_one_half() {
    let booster = product("leg");
    let names = |name| -> HashSet<&str> {
        let cards = sheet(&booster, name).into_iter();
        cards.map(|card| card.name.as_str()).collect()
    };
    let halves = [names("uncommon A"), names("uncommon B")];
    assert!(halves[0].contains("Mana Drain") && halves[1].contains("Karakas"));
    let both: Vec<_> = halves[0].intersection(&halves[1]).collect();
    assert_eq!(both, [&"Hammerheim"]);
    let mut rng = StdRng::seed_from_u64(10);
    let mut boxes = [0, 0];
    for _ in 0..10_000 {
        let pack = booster.open(&mut rng);
        let cards = pack.iter().map(|pull| &booster.cards[pull.card]);
        let uncommons = cards.filter(|card| card.rarity == Uncommon);
        let uncommons: HashSet<&str> = uncommons.map(|card| card.name.as_str()).collect();
        let half = halves.iter().position(|half| uncommons.is_subset(half));
        boxes[half.expect("uncommons of both halves")] += 1;
    }
    let share = f64::from(boxes[0]) / 10_000.0;
    assert!((share - 5.0 / 11.0).abs() < 0.02, "{share} from A boxes");
}

// --- Rates of cards and foils ----------------------------------------------------

/// How many copies of each card there are per pack, whatever their artwork or treatment.
fn copies_by_name(product: &Product, rarity: Rarity, finish: Finish) -> HashMap<&str, f64> {
    let mut copies: HashMap<&str, f64> = HashMap::new();
    for (i, card) in product.cards.iter().enumerate() {
        if card.rarity == rarity {
            *copies.entry(&card.name).or_default() += product.copies_per_pack(i, finish);
        }
    }
    copies
}

/// Printers cut sheets into runs in such a way that no common gets scarcer than others. Only one
/// did in the sets with 101 of them, which is one too many for their sheets:
/// <https://www.lethe.xyz/mtg/collation/101-common-problem.html>
#[test]
fn commons_are_equally_frequent() {
    let published = [
        ("4ed", 121, ""),
        ("ice", 121, ""),
        ("mir", 110, ""),
        ("tmp", 110, ""),
        ("ulg", 55, ""),
        ("6ed", 110, ""),
        ("uds", 55, ""),
        ("inv", 110, ""),
        ("pls", 55, ""),
        ("apc", 55, ""),
        ("lrw", 121, ""),
        ("zen", 101, "Hedron Scrabbler"),
        ("rtr", 101, "Destroy the Evidence"),
        ("mma", 101, "Runed Stalactite"),
        ("ema", 101, "Tranquil Cove"),
        ("hou", 70, ""),
        ("dom", 101, "Pardic Wanderer"),
        ("uma", 101, ""),
        ("mh2-draft", 101, "Bottle Golems"),
    ];
    for (id, cards, scarce) in published {
        let booster = product(id);
        let copies = copies_by_name(&booster, Common, Nonfoil);
        assert_eq!(copies.len(), cards, "{id}");
        let average = copies.values().sum::<f64>() / cards as f64;
        for (name, copies) in copies {
            let expected = if name == scarce { 5.0 / 6.0 } else { 1.0 };
            let share = copies / average;
            assert!((share - expected).abs() < 0.012, "{id} {name}: {share}");
        }
    }
}

/// Uncommons are equally frequent as well, and a mythic rare is half as frequent as a rare. For
/// Dominaria's rares, see <https://www.lethe.xyz/mtg/collation/dom.html>, and for the 20 mythic
/// rares of Ultimate Masters <https://www.lethe.xyz/mtg/collation/uma.html>.
#[test]
fn scarcer_cards_are_as_frequent_as_published() {
    let published = [
        ("4ed", 3.0 / 121.0, 1.0 / 121.0, 0.0),
        ("ice", 3.0 / 121.0, 1.0 / 121.0, 0.0),
        ("mir", 3.0 / 110.0, 1.0 / 110.0, 0.0),
        ("tmp", 3.0 / 110.0, 1.0 / 110.0, 0.0),
        ("6ed", 3.0 / 110.0, 1.0 / 110.0, 0.0),
        ("lrw", 3.0 / 80.0, 1.0 / 80.0, 0.0),
        ("zen", 3.0 / 60.0, 2.0 / 121.0, 1.0 / 121.0),
        ("rtr", 3.0 / 80.0, 2.0 / 121.0, 1.0 / 121.0),
        ("mma", 3.0 / 60.0, 2.0 / 121.0, 1.0 / 121.0),
        ("ema", 3.0 / 80.0, 2.0 / 121.0, 1.0 / 121.0),
        ("hou", 3.0 / 60.0, 2.0 / 96.0, 1.0 / 96.0),
        // "1/60 and 1/120", and "79/4800" for most rares.
        ("dom", 3.0 / 80.0, 1.0 / 60.0, 1.0 / 120.0),
        ("uma", 3.0 / 80.0, 7.0 / 8.0 / 53.0, 1.0 / 160.0),
    ];
    for (id, uncommon, rare, mythic) in published {
        let booster = product(id);
        for (rarity, expected) in [(Uncommon, uncommon), (Rare, rare), (Mythic, mythic)] {
            let mut copies = copies_by_name(&booster, rarity, Nonfoil);
            // The rarest cards of the set before are only there as foils.
            copies.retain(|_, copies| *copies > 0.0);
            assert_eq!(copies.is_empty(), expected == 0.0, "{id}");
            for (name, copies) in copies {
                let off = copies / expected - 1.0;
                assert!(off.abs() < 0.015, "{id} {name}: {copies}");
            }
        }
    }
}

/// "One in 12 boosters" had a foil common, "one in 20" a foil uncommon and "one in 40" a foil rare:
/// <http://mtg.icequake.net/www.crystalkeep.com/magic/products/urzaslegacy.php>. That is one card
/// in 95. Wizards advertised one in 100.
#[test]
fn early_foils_are_as_frequent_as_players_knew_them() {
    let known = [
        (&[Common, Land][..], 12.0),
        (&[Uncommon][..], 20.0),
        (&[Rare][..], 40.0),
    ];
    for id in "ulg uds inv pls apc".split(' ') {
        let booster = product(id);
        for (rarities, packs) in known {
            let cards = booster.cards.iter().enumerate();
            let cards = cards.filter(|(_, card)| rarities.contains(&card.rarity));
            let copies: f64 = cards.map(|(i, _)| booster.copies_per_pack(i, Foil)).sum();
            assert!((copies * packs - 1.0).abs() < 0.001, "{id}: {copies}");
        }
    }
}

/// One card in 56 was advertised to be a foil in Lorwyn's days, and later one in 67, of the 15 in
/// a pack that are not a token. The numbers are on the pages of The Collation Project, and for
/// Modern Horizons 2 on
/// <https://magic.wizards.com/en/news/feature/collecting-modern-horizons-2-2021-05-21>.
#[test]
fn foils_are_as_frequent_as_advertised() {
    let published = [
        ("lrw", 15.0 / 56.0),
        ("zen", 15.0 / 67.0),
        ("rtr", 15.0 / 67.0),
        ("hou", 15.0 / 67.0),
        ("dom", 15.0 / 67.0),
        ("mma", 1.0),
        ("ema", 1.0),
        ("uma", 1.0),
        ("cmr-draft", 1.0),
        ("mh2-draft", 1.0 / 3.0),
        // "11 foil cards": <https://wpn.wizards.com/en/news/video-unpacking-project-booster-fun>
        ("eld-collector", 11.0),
    ];
    for (id, expected) in published {
        let booster = product(id);
        let copies = |finish| -> f64 {
            let cards = 0..booster.cards.len();
            cards
                .map(|card| booster.copies_per_pack(card, finish))
                .sum()
        };
        let foils = copies(Foil) + copies(Etched);
        let off = foils / expected - 1.0;
        assert!(off.abs() < 0.012, "{id}: {foils} foils per pack");
    }
    for id in "4ed ice mir tmp 6ed".split(' ') {
        let booster = product(id);
        let mut draws = booster.slots.iter().flat_map(|slot| &slot.draws);
        assert!(draws.all(|draw| draw.finish == Nonfoil), "{id}");
    }
}

/// "5/7 of the time", "3/14" and "1/14": <https://www.lethe.xyz/mtg/collation/mma.html> and
/// <https://www.lethe.xyz/mtg/collation/ema.html>. In 32 boxes of Ultimate Masters there were
/// "549 commons, 161 uncommons, 52 rares, and 6 mythic rares":
/// <https://www.lethe.xyz/mtg/collation/uma.html>
#[test]
fn foils_in_every_pack_have_the_published_rarities() {
    let masters = [5.0 / 7.0, 3.0 / 14.0, 1.0 / 14.0];
    let ultimate = [549.0 / 768.0, 161.0 / 768.0, 58.0 / 768.0];
    for (id, published) in [("mma", masters), ("ema", masters), ("uma", ultimate)] {
        let booster = product(id);
        let foil = |wanted: &dyn Fn(Rarity) -> bool| {
            percent(&booster, "Foil of any rarity", |kind| wanted(kind.rarity)) / 100.0
        };
        let actual = [
            foil(&|rarity| rarity == Common),
            foil(&|rarity| rarity == Uncommon),
            foil(&|rarity| matches!(rarity, Rare | Mythic)),
        ];
        for (actual, published) in actual.into_iter().zip(published) {
            assert!((actual - published).abs() < 1e-3, "{id}: {actual}");
        }
    }
}

/// "Masterpieces have advertised odds of 1 : 1935 cards":
/// <https://www.lethe.xyz/mtg/collation/hou.html>
#[test]
fn invocations_are_as_scarce_as_advertised() {
    let booster = product("hou");
    let cards = booster.cards.iter().enumerate();
    let invocations = cards.filter(|(_, card)| card.set == "MP2");
    let copies: f64 = invocations
        .map(|(i, _)| booster.copies_per_pack(i, Foil))
        .sum();
    assert!((15.0 / copies / 1935.0 - 1.0).abs() < 0.001, "{copies}");
}

/// "Rares (78%) … mythic rares (13%) … 8% … 1%", of which the last two are the "9%" on
/// <https://magic.wizards.com/en/news/feature/collecting-modern-horizons-2-2021-05-21>. The rest
/// is on <https://www.lethe.xyz/mtg/collation/mh2.html>.
#[test]
fn modern_horizons_2_has_the_published_rares() {
    let booster = product("mh2-draft");
    let rares = |treatments: &[&str], rarity: Option<Rarity>| {
        percent(&booster, "Rare or mythic", |kind| {
            treatments.contains(&kind.treatment)
                && rarity.is_none_or(|wanted| kind.rarity == wanted)
        })
    };
    let actual = [
        rares(&[""], Some(Rare)),
        rares(&[""], Some(Mythic)),
        rares(&["Sketch", "Retro frame"], None),
        rares(&["Borderless"], None),
    ];
    for (actual, published) in actual.into_iter().zip(["78", "13", "8", "1"]) {
        assert!(agrees(actual, published), "{actual} instead of {published}");
    }
}

/// "For every two regular copies" of a card there is one in a special frame, if it has one, which
/// 10 + 13 commons and 15 + 9 uncommons do:
/// <https://magic.wizards.com/en/news/feature/collecting-modern-horizons-2-2021-05-21>
#[test]
fn one_copy_in_three_is_a_special_version() {
    let booster = product("mh2-draft");
    let runs = [
        (
            "common",
            vec!["common A", "common B", "common C1", "common C2"],
            23,
        ),
        ("uncommon", vec!["uncommon A", "uncommon B"], 24),
    ];
    for (rarity, runs, published) in runs {
        let cards: Vec<&Card> = runs.iter().flat_map(|run| sheet(&booster, run)).collect();
        let mut special = HashSet::new();
        for version in cards.iter().filter(|card| !card.treatment.is_empty()) {
            special.insert(&version.name);
            let regular = |card: &&&Card| card.name == version.name && card.treatment.is_empty();
            let copies = cards.iter().filter(regular).count();
            assert_eq!(copies, 2, "{}", version.name);
        }
        assert_eq!(special.len(), published, "{rarity}");
    }
}

/// The Prismatic Piper is in one pack of six in place of a common:
/// <https://magic.wizards.com/en/news/feature/sneak-peek-commander-legends-2020-08-22>. For the
/// two legends in every pack, see <https://www.lethe.xyz/mtg/collation/cmr.html>: 1.5 of them
/// are uncommons, and there is at most one mythic rare.
#[test]
fn commander_legends_has_the_published_rates() {
    let booster = product("cmr-draft");
    let commons = copies_by_name(&booster, Common, Nonfoil);
    assert_eq!(commons.len(), 141 + 1);
    let piper = 1.0 / 6.0;
    for (name, copies) in commons {
        let published = match name {
            "The Prismatic Piper" => piper,
            _ => (13.0 - piper) / 141.0,
        };
        assert!((copies / published - 1.0).abs() < 0.01, "{name}: {copies}");
    }
    let mut rng = StdRng::seed_from_u64(15);
    let packs = 50_000;
    let mut uncommons = 0;
    for _ in 0..packs {
        let pack = booster.open(&mut rng);
        let legends = pack
            .iter()
            .filter(|pull| booster.slots[pull.slot].label == "Legends");
        let rarities: Vec<Rarity> = legends
            .map(|pull| booster.cards[pull.card].rarity)
            .collect();
        assert!(rarities.len() == 2 && rarities != [Mythic, Mythic]);
        uncommons += rarities
            .iter()
            .filter(|&&rarity| rarity == Uncommon)
            .count();
    }
    let average = uncommons as f64 / f64::from(packs);
    assert!((average - 1.5).abs() < 0.02, "{average}");
}

/// The three cards in special frames, in twentieths, and "1/8 of the time" a mythic rare in
/// extended art: <https://www.lethe.xyz/mtg/collation/eld.html>
#[test]
fn the_first_collector_booster_has_the_published_special_frames() {
    let booster = product("eld-collector");
    let mut rng = StdRng::seed_from_u64(12);
    let packs = 50_000;
    let mut seen: HashMap<String, f64> = HashMap::new();
    for _ in 0..packs {
        let pack = booster.open(&mut rng);
        let special = pack.iter().filter(|pull| {
            let label = &booster.slots[pull.slot].label;
            label == "Special frames"
        });
        let kinds = special.map(|pull| match booster.cards[pull.card].rarity {
            Rare | Mythic => 'R',
            Uncommon => 'U',
            _ => 'C',
        });
        *seen.entry(kinds.collect()).or_default() += 20.0 / f64::from(packs);
    }
    let published = [
        ("RRC", 1.0),
        ("RUC", 1.0),
        ("RCC", 3.0),
        ("UUC", 4.0),
        ("UCC", 4.0),
        ("CCC", 7.0),
    ];
    assert_eq!(seen.len(), published.len(), "{seen:?}");
    for (kinds, twentieths) in published {
        assert!((seen[kinds] - twentieths).abs() < 0.15, "{seen:?}");
    }
    let mythic = |kind: &SlotOdds<'_>| kind.rarity == Mythic;
    let mythic = percent(&booster, "Extended-art rare or mythic", mythic);
    assert!((mythic - 12.5).abs() < 1e-9, "{mythic}");
}

/// <https://magic.wizards.com/en/news/feature/collecting-murders-at-karlov-manor>, and for packs
/// with several rares
/// <https://markrosewater.tumblr.com/post/731366879624658944/what-will-be-the-average-number-of-raresmythic>
#[test]
fn the_first_play_booster_has_the_published_rates() {
    let booster = product("mkm-play");
    let per_pack = |treatment: &str, rarities: &[Rarity], finish: Finish| {
        let cards = booster.cards.iter().enumerate();
        let cards = cards
            .filter(|(_, card)| card.treatment == treatment && rarities.contains(&card.rarity));
        let copies = cards.map(|(i, _)| booster.copies_per_pack(i, finish));
        100.0 * copies.sum::<f64>()
    };
    let published = [
        (per_pack("Token", &[Extra], Nonfoil), "55"),
        (per_pack("Art card", &[Extra], Nonfoil), "35"),
        (per_pack("Punch-out card", &[Extra], Nonfoil), "10"),
        (per_pack("", &[Land], Nonfoil), "53.33"),
        (per_pack("", &[Land], Foil), "13.33"),
        // The page has 26.66%, and a slip: 6.33% would not make "20% of the time" a foil.
        (per_pack("Full-art land", &[Land], Nonfoil), "26.67"),
        (per_pack("Full-art land", &[Land], Foil), "6.67"),
        (per_pack("The List", &[Common, Uncommon], Nonfoil), "9.38"),
        (per_pack("The List", &[Rare, Mythic], Nonfoil), "1.56"),
        (per_pack("Special Guest", &[Mythic], Nonfoil), "1.56"),
    ];
    for (actual, published) in published {
        assert!(agrees(actual, published), "{actual} instead of {published}");
    }

    let on = |name: &str| -> HashSet<&str> {
        let cards = sheet(&booster, name).into_iter();
        cards.map(|card| card.number.as_str()).collect()
    };
    let (plain, borderless) = (on("dual land"), on("borderless dual land"));
    let mut rng = StdRng::seed_from_u64(14);
    let packs = 100_000;
    let mut lands = [0.0; 2];
    let mut rares = [0.0; 5];
    for _ in 0..packs {
        let pack = booster.open(&mut rng);
        let cards = pack
            .iter()
            .map(|pull| (&booster.cards[pull.card], pull.finish));
        let scarce = cards.filter(|(card, _)| matches!(card.rarity, Rare | Mythic));
        let mut count = 0;
        for (card, finish) in scarce {
            count += 1;
            for (sum, sheet) in lands.iter_mut().zip([&plain, &borderless]) {
                if finish == Nonfoil && card.set == "MKM" && sheet.contains(card.number.as_str()) {
                    *sum += 100.0 / f64::from(packs);
                }
            }
        }
        rares[count] += 100.0 / f64::from(packs);
    }
    assert!((lands[0] - 14.58).abs() < 0.4, "{lands:?}");
    assert!((lands[1] - 2.08).abs() < 0.2, "{lands:?}");
    assert_eq!(rares[0], 0.0);
    assert!(
        (rares[2] - 37.0).abs() < 1.0 && (rares[3] - 4.0).abs() < 1.0,
        "{rares:?}"
    );
    assert!(rares[4] < 1.0, "{rares:?}");
}

/// "There is a rare in the legendary slot exactly 1/4 of the time":
/// <https://www.lethe.xyz/mtg/collation/dom.html>
#[test]
fn every_dominaria_pack_has_a_legendary_creature() {
    let booster = product("dom");
    let on = |name: &str| -> HashSet<&str> {
        let cards = sheet(&booster, name).into_iter();
        cards.map(|card| card.name.as_str()).collect()
    };
    let (uncommon, rare) = (on("legendary uncommon"), on("legendary rare or mythic"));
    let mut rng = StdRng::seed_from_u64(13);
    let packs = 20_000;
    let mut rares = 0.0;
    for _ in 0..packs {
        let pack = booster.open(&mut rng);
        // Behind it, there are only a basic land and a token.
        let creature = &booster.cards[pack[pack.len() - 3].card];
        if rare.contains(creature.name.as_str()) {
            rares += 1.0 / f64::from(packs);
        } else {
            assert!(
                uncommon.contains(creature.name.as_str()),
                "{}",
                creature.name
            );
        }
        let rest = pack[..pack.len() - 3].iter();
        let scarce = rest.filter(|pull| {
            let rarity = booster.cards[pull.card].rarity;
            pull.finish == Nonfoil && matches!(rarity, Rare | Mythic)
        });
        let expected = usize::from(!rare.contains(creature.name.as_str()));
        assert_eq!(scarce.count(), expected);
    }
    assert!((rares - 0.25).abs() < 0.015, "{rares}");
}

// --- Opened packs ----------------------------------------------------------------

/// So that decades follow each other on the shelf.
#[test]
fn boosters_are_in_the_order_in_which_they_came_out() {
    const MONTHS: [&str; 12] = [
        "January",
        "February",
        "March",
        "April",
        "May",
        "June",
        "July",
        "August",
        "September",
        "October",
        "November",
        "December",
    ];
    let catalog = catalog();
    let dates: Vec<_> = catalog
        .iter()
        .map(|booster| {
            let month = booster.released.split(' ').next();
            let month = MONTHS.iter().position(|&name| Some(name) == month);
            (booster.year(), month.expect("no month"))
        })
        .collect();
    assert!(dates.is_sorted(), "{dates:?}");
}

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

/// The sizes are on the pages linked above. Where there are 16, one is a token or an art card.
#[test]
fn packs_have_the_right_number_of_cards() {
    check_every_booster(|booster| {
        let size = match booster.id.as_str() {
            "arn" | "atq" | "drk" | "fem" => 8,
            "lea" | "leb" | "2ed" | "3ed" | "leg" | "4ed" | "ice" | "mir" | "tmp" | "ulg"
            | "6ed" | "uds" | "inv" | "pls" | "apc" | "mkm-play" => 15,
            "cmr-draft" => 21,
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
/// Those of the packs until 2021 are on <https://www.lethe.xyz/mtg/collation/index.html>. The
/// videos in which the other packs were seen are among the sources of each. A foil that takes
/// the place of a common can lie further back than the others, and then its slot is there twice.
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
            // For these three, nobody knows how common each of the two is.
            "atq" | "fem" => &[
                (&["Uncommons", "Commons"], 0.5),
                (&["Commons", "Uncommons"], 0.5),
            ],
            "leg" => &[
                (&["Uncommons", "Rare", "Commons"], 0.5),
                (&["Rare", "Uncommons", "Commons"], 0.5),
            ],
            "drk" => &[(&["Uncommons", "Commons"], 1.0)],
            "3ed" | "4ed" | "ice" | "uds" | "pls" => &[(&["Uncommons", "Rare", "Commons"], 1.0)],
            "mir" | "6ed" => &[(&["Commons", "Rare", "Uncommons"], 1.0)],
            "tmp" | "ulg" => &[(&["Commons", "Uncommons", "Rare"], 1.0)],
            // 1 pack in 12 has a foil common, and 1 in 20 a foil uncommon.
            "inv" | "apc" => &[
                (&["Commons", "Uncommons", "Rare"], 11.0 / 12.0 * 0.95),
                (&["Commons", "Uncommons", "Rare", "Commons"], 0.95 / 12.0),
                (
                    &["Commons", "Uncommons", "Rare", "Uncommons"],
                    11.0 / 12.0 * 0.05,
                ),
                (
                    &["Commons", "Uncommons", "Rare", "Commons", "Uncommons"],
                    0.05 / 12.0,
                ),
            ],
            "lrw" => &[
                (
                    &["Commons, or a foil", "Uncommons", "Token", "Rare"],
                    41.0 / 56.0,
                ),
                (
                    &[
                        "Commons, or a foil",
                        "Uncommons",
                        "Token",
                        "Rare",
                        "Commons, or a foil",
                    ],
                    15.0 / 56.0,
                ),
            ],
            "zen" => &[
                (
                    &[
                        "Commons, or a foil",
                        "Uncommons",
                        "Rare or mythic",
                        "Token",
                        "Basic land",
                    ],
                    52.0 / 67.0,
                ),
                (
                    &[
                        "Commons, or a foil",
                        "Uncommons",
                        "Rare or mythic",
                        "Token",
                        "Basic land",
                        "Commons, or a foil",
                    ],
                    15.0 / 67.0,
                ),
            ],
            "rtr" | "hou" => &[
                (
                    &[
                        "Commons, or a foil",
                        "Uncommons",
                        "Rare or mythic",
                        "Basic land",
                        "Token",
                    ],
                    52.0 / 67.0,
                ),
                (
                    &[
                        "Commons, or a foil",
                        "Uncommons",
                        "Rare or mythic",
                        "Commons, or a foil",
                        "Basic land",
                        "Token",
                    ],
                    15.0 / 67.0,
                ),
            ],
            "dom" => &[
                (
                    &[
                        "Commons, or a foil",
                        "Uncommons, rare and a legendary creature",
                        "Basic land",
                        "Token",
                    ],
                    52.0 / 67.0,
                ),
                (
                    &[
                        "Commons, or a foil",
                        "Uncommons, rare and a legendary creature",
                        "Commons, or a foil",
                        "Uncommons, rare and a legendary creature",
                        "Basic land",
                        "Token",
                    ],
                    15.0 / 67.0,
                ),
            ],
            "mma" | "ema" => &[(
                &[
                    "Commons",
                    "Uncommons",
                    "Rare or mythic",
                    "Foil of any rarity",
                    "Token",
                ],
                1.0,
            )],
            // Printed in Japan.
            "uma" => &[(
                &[
                    "Token",
                    "Foil of any rarity",
                    "Rare or mythic",
                    "Uncommons",
                    "Commons",
                ],
                1.0,
            )],
            "eld-collector" => &[(
                &[
                    "Foil commons and uncommons",
                    "Special frames",
                    "Card from a deck or promotion",
                    "Extended-art rare or mythic",
                    "Foil rare or mythic",
                    "Foil token",
                ],
                1.0,
            )],
            // The Prismatic Piper takes the place of a common, but lies behind the foil.
            "cmr-draft" => &[
                (
                    &[
                        "Commons",
                        "Uncommons",
                        "Rare or mythic",
                        "Legends",
                        "Foil",
                        "Token",
                    ],
                    5.0 / 6.0,
                ),
                (
                    &[
                        "Commons",
                        "Uncommons",
                        "Rare or mythic",
                        "Legends",
                        "Foil",
                        "Commons",
                        "Token",
                    ],
                    1.0 / 6.0,
                ),
            ],
            "mh2-draft" => &[
                (
                    &[
                        "Commons, or a foil",
                        "Uncommons",
                        "New-to-Modern reprint",
                        "Rare or mythic",
                        "Token",
                    ],
                    2.0 / 3.0,
                ),
                (
                    &[
                        "Commons, or a foil",
                        "Uncommons",
                        "New-to-Modern reprint",
                        "Rare or mythic",
                        "Commons, or a foil",
                        "Token",
                    ],
                    1.0 / 3.0,
                ),
            ],
            // Printed in Japan. A card from The List comes behind the land. The wildcard is with
            // the cards of its rarity, which only shows where it is a common.
            "mkm-play" => &[
                (
                    &[
                        "Token or art card",
                        "Basic land",
                        "Foil",
                        "Rare or mythic",
                        "Uncommons and wildcard",
                        "Commons",
                    ],
                    0.875 * 0.848,
                ),
                (
                    &[
                        "Token or art card",
                        "Basic land",
                        "Commons",
                        "Foil",
                        "Rare or mythic",
                        "Uncommons and wildcard",
                        "Commons",
                    ],
                    0.125 * 0.848,
                ),
                (
                    &[
                        "Token or art card",
                        "Basic land",
                        "Foil",
                        "Rare or mythic",
                        "Uncommons and wildcard",
                        "Commons",
                        "Uncommons and wildcard",
                    ],
                    0.875 * 0.152,
                ),
                (
                    &[
                        "Token or art card",
                        "Basic land",
                        "Commons",
                        "Foil",
                        "Rare or mythic",
                        "Uncommons and wildcard",
                        "Commons",
                        "Uncommons and wildcard",
                    ],
                    0.125 * 0.152,
                ),
            ],
            "inr-collector" => &[(
                &[
                    "Foil token",
                    "Foil Booster Fun",
                    "Booster Fun",
                    "Foil rare or mythic",
                    "Foil Booster Fun common or uncommon",
                    "Booster Fun commons or uncommons",
                    "Foil retro frame land",
                    "Foil uncommons",
                    "Foil commons",
                ],
                1.0,
            )],
            "dft-collector" => &[(
                &[
                    "Foil token",
                    "Foil Booster Fun",
                    "Booster Fun",
                    "Commander rare or mythic",
                    "Foil rare or mythic",
                    "Foil revved up",
                    "Revved up",
                    "Foil driver's seat land",
                    "Foil uncommons",
                    "Foil commons",
                ],
                1.0,
            )],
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
            "fin-collector" => &[(
                &[
                    "Foil token",
                    "Foil Booster Fun",
                    "Through the Ages",
                    "Booster Fun",
                    "Foil rare or mythic",
                    "Foil landmark land",
                    "Foil Booster Fun common or uncommon",
                    "Booster Fun common or uncommon",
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
            "spm-collector" => &[(
                &[
                    "Foil commons",
                    "Foil uncommons",
                    "Foil spiderweb land",
                    "Foil rare or mythic",
                    "Booster Fun",
                    "Source material card",
                    "Foil Booster Fun",
                    "Token or art card",
                ],
                1.0,
            )],
            "tla-collector" => &[(
                &[
                    "Token or art card",
                    "Foil Booster Fun",
                    "Source material card",
                    "Booster Fun",
                    "Foil Eternal rare or mythic",
                    "Foil rare or mythic",
                    "Foil full-art land",
                    "Foil Eternal or scene uncommon",
                    "Foil Eternal commons",
                    "Foil uncommons",
                    "Foil commons",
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
            "tmt-collector" => &[(
                &[
                    "Foil commons",
                    "Foil uncommons",
                    "Commander reprint",
                    "Foil full-art land",
                    "Foil rare or mythic",
                    "Booster Fun or Commander",
                    "Source material card",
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
            "msh-collector" => &[(
                &[
                    "Foil commons",
                    "Foil uncommons",
                    "Foil Jumpstart commons",
                    "Foil Jumpstart uncommon",
                    "Foil scene common or uncommon",
                    "Foil city land",
                    "Foil rare or mythic",
                    "Commander rare or mythic",
                    "Booster Fun",
                    "Source material card",
                    "Foil Booster Fun",
                    "Token or art card",
                ],
                1.0,
            )],
            "hob-collector" => &[(
                &[
                    "Foil commons",
                    "Foil uncommons",
                    "Foil Middle-earth journey land",
                    "Foil rares or mythics",
                    "Booster Fun",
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
            "trk-collector" => &[(
                &[
                    "Foil commons",
                    "Foil uncommons",
                    "Foil common or uncommon Booster Fun",
                    "Foil full-art land",
                    "Foil rare or mythic",
                    "Commander rare or mythic",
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

#[test]
fn finding_a_scarce_card_stays_something_special() {
    check_every_booster(|booster| {
        let scarce = booster.scarce_cards();
        let copies = |&(card, finish): &(usize, Finish)| booster.copies_per_pack(card, finish);
        let in_a_pack: f64 = scarce.iter().map(copies).sum();
        assert!(in_a_pack < 1.5, "{in_a_pack}");
        // Numbered cards always count, and so does whatever else is as scarce as they are.
        let draws = booster.slots.iter().flat_map(|slot| &slot.draws);
        for draw in draws.filter(|draw| draw.numbered.is_some()) {
            for &card in &booster.sheets[draw.sheet].positions {
                assert!(scarce.contains(&(card, draw.finish)));
            }
        }
    });
    let share = |id: &str, wanted: fn(&Card) -> bool| {
        let booster = product(id);
        let scarce = booster.scarce_cards();
        let cards = booster.cards.iter().enumerate().filter(|(_, c)| wanted(c));
        let found = cards.map(|(i, _)| scarce.contains(&(i, Nonfoil)));
        let found: Vec<bool> = found.collect();
        found.iter().filter(|found| **found).count() as f64 / found.len() as f64
    };
    // An Alpha pack has a rare that is in 1 pack of 121. The hundreds of extended-art cards
    // from Commander decks are scarcer than that, but every pack has one.
    assert_eq!(share("lea", |card| card.rarity == Rare), 1.0);
    let extended = |card: &Card| card.set == "MSC" && card.treatment == "Extended art";
    assert_eq!(share("msh-collector", extended), 0.0);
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
