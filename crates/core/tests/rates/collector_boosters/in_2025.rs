use std::collections::HashSet;

use mishrip_core::{
    Card,
    Finish::{self, *},
    Rarity::{self, *},
};
use rand::{SeedableRng as _, rngs::StdRng};

use super::{TOKEN_OR_ART_CARD, check_contents};
use crate::{agrees, percent, product, sheet};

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
