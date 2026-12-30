//! Which cards are on the sheets that packs are filled from, and how often.

use std::collections::{HashMap, HashSet};

use mishrip_core::{Card, Finish::*, Flaw, Rarity::*};
use rand::{SeedableRng as _, rngs::StdRng};

use crate::{agrees, percent, product, sheet};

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

/// The light spot is a dot in the film of two places on the sheet, which has 11 Deserts:
/// <https://www.lethe.xyz/mtg/collation/arn.html>
#[test]
fn two_of_the_deserts_have_a_mirage() {
    let booster = product("arn");
    let common = sheet(&booster, "common").into_iter();
    let deserts: Vec<&Card> = common.filter(|card| card.name == "Desert").collect();
    let (mirages, plain): (Vec<_>, Vec<_>) = deserts
        .into_iter()
        .partition(|card| card.image.flaw == Some(Flaw::Mirage));
    assert_eq!((mirages.len(), plain.len()), (2, 9));
    assert!(mirages.iter().all(|card| card.treatment == "Mirage"));
    // It is a card like any other, apart from the spot.
    assert_eq!(mirages[0].image.url(), plain[0].image.url());

    let card = booster.cards.iter().position(|card| card == mirages[0]);
    let copies = booster.copies_per_pack(card.unwrap(), Nonfoil);
    assert!((copies - 6.0 * 2.0 / 121.0).abs() < 1e-9, "{copies}");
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
        ("usg", FOUR_RUNS),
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
            "mmq",
            &[
                ("common", &[(1, 110)]),
                ("uncommon", &[(1, 110)]),
                ("rare", &[(1, 110)]),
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
        (
            "wwk",
            &[
                ("common A", &[(2, 33)]),
                ("common B", &[(2, 27)]),
                ("uncommon A", &[(3, 22)]),
                ("uncommon B", &[(3, 18)]),
            ],
        ),
        (
            "roe",
            &[
                ("common A", &[(2, 33)]),
                ("common B", &[(3, 22)]),
                // Hand of Emrakul, and then Ulamog's Crusher, instead of a 101st common.
                ("common C1", &[(3, 1), (2, 26)]),
                ("common C2", &[(4, 1), (3, 17)]),
                ("uncommon A", &[(2, 33)]),
                ("uncommon B", &[(2, 27)]),
                ("rare or mythic A", &[(2, 29), (1, 8)]),
                ("rare or mythic B", &[(2, 24), (1, 7)]),
                // There are four different ones of each basic land, and one Plains is there twice.
                ("foil common or land", &[(5, 1), (4, 4), (1, 100)]),
                ("foil rare or mythic", RARES),
            ],
        ),
        ("som", C1_C2),
        (
            "som",
            &[
                ("uncommon A", &[(2, 33)]),
                ("uncommon B", &[(2, 27)]),
                ("rare or mythic A", &[(2, 29), (1, 8)]),
                ("rare or mythic B", &[(2, 24), (1, 7)]),
                ("foil rare or mythic", RARES),
                // Two different tokens are both called Wurm, and each is there once.
                (
                    "token or counter",
                    &[(25, 1), (15, 1), (10, 1), (8, 3), (5, 2), (2, 1)],
                ),
            ],
        ),
        (
            "nph",
            &[
                ("common A", &[(2, 33)]),
                ("common B", &[(2, 27)]),
                ("uncommon A", &[(2, 33)]),
                ("uncommon B", &[(2, 27)]),
            ],
        ),
        (
            "dka",
            &[
                ("common A", &[(2, 33)]),
                ("common B", &[(2, 27)]),
                ("uncommon A", &[(3, 22)]),
                ("uncommon B", &[(3, 18)]),
                ("double-faced card", &[(18, 4), (9, 4), (3, 3), (2, 2)]),
                // Without the tips. There are three artworks of the Zombie, 4 times each.
                (
                    "token",
                    &[(23, 1), (17, 1), (12, 1), (5, 1), (3, 1), (1, 1)],
                ),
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
        ("ktk", C1_C2),
        (
            "ktk",
            &[
                ("uncommon A", &[(3, 22)]),
                ("uncommon B", &[(3, 22)]),
                ("uncommon C", &[(3, 18)]),
                ("uncommon D", &[(3, 18)]),
                ("rare or mythic", RARES),
                (
                    "token",
                    // The Warriors of 10 and 4 copies have the same name.
                    &[(24, 1), (15, 1), (14, 1), (5, 1), (2, 4), (1, 4)],
                ),
            ],
        ),
        ("soi", C1_C2),
        (
            "soi",
            &[
                ("uncommon A", &[(3, 40)]),
                ("uncommon B", &[(3, 40)]),
                ("double-faced common or uncommon", &[(10, 4), (4, 20)]),
                // Six artworks of the Clue, 9 times each.
                (
                    "token",
                    &[(54, 1), (20, 1), (16, 1), (7, 1), (4, 4), (2, 3), (1, 2)],
                ),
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
            "emn",
            &[
                ("common A", &[(3, 22)]),
                ("common B", &[(3, 18)]),
                ("common C1", &[(4, 16), (2, 1)]),
                ("common C2", &[(4, 13), (2, 1)]),
                ("uncommon A", &[(2, 27)]),
                ("uncommon B", &[(2, 33)]),
                ("double-faced common or uncommon", &[(15, 4), (6, 10)]),
                // Without the ads. The Zombies are there 6, 6, 6 and 2 times.
                (
                    "token",
                    &[(27, 1), (20, 1), (14, 1), (10, 2), (6, 3), (4, 2), (2, 2)],
                ),
            ],
        ),
        (
            "aer",
            &[
                ("common A", &[(3, 22)]),
                ("common B", &[(3, 18)]),
                ("common C1", &[(4, 16), (2, 1)]),
                ("common C2", &[(4, 13), (2, 1)]),
                ("uncommon A", &[(4, 30)]),
                ("uncommon B", &[(4, 30)]),
                ("rare or mythic", &[(2, 42), (1, 12)]),
                ("invention", &[(1, 24)]),
                // "8 times except for (probably) Plains (251) which appears 9 times".
                ("land", &[(25, 1), (24, 4)]),
                // There are three Servos of 14 copies and three Thopters of 5.
                (
                    "token",
                    &[(42, 1), (28, 1), (15, 1), (11, 1), (6, 1), (4, 1), (3, 1)],
                ),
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
        ("xln", C1_C2),
        (
            "xln",
            &[
                ("uncommon A", &[(3, 40)]),
                ("uncommon B", &[(3, 40)]),
                // Every artwork of a basic land once.
                ("foil common", &[(4, 5), (1, 101)]),
                ("foil rare or mythic", RARES),
                // Four artworks of the Treasure, 15 times each.
                (
                    "token",
                    &[(60, 1), (24, 1), (12, 1), (9, 1), (8, 1), (4, 2)],
                ),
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
        ("war", C1_C2),
        (
            "war",
            &[
                ("uncommon A", &[(2, 27)]),
                ("uncommon B", &[(2, 33)]),
                ("uncommon planeswalker", &[(1, 20)]),
                ("rare or mythic", &[(2, 40), (1, 12)]),
                ("rare or mythic planeswalker", &[(2, 13), (1, 3)]),
                ("foil rare or mythic", RARES),
                // There are three Zombie Armies of 17 copies.
                (
                    "token",
                    &[
                        (51, 1),
                        (8, 1),
                        (7, 3),
                        (6, 2),
                        (5, 1),
                        (4, 2),
                        (3, 3),
                        (2, 3),
                        (1, 1),
                    ],
                ),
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
        ("iko", C1_C2),
        (
            "iko",
            &[
                ("uncommon A", &[(3, 40)]),
                ("uncommon B", &[(3, 40)]),
                ("rare or mythic", RARES),
                // Three pictures of each basic land with 4 copies, and ten dual lands with 6.
                ("land", &[(12, 5), (6, 10)]),
                // There are three Human Soldiers of 20 copies.
                (
                    "token",
                    &[
                        (60, 1),
                        (10, 1),
                        (7, 1),
                        (6, 1),
                        (5, 1),
                        (3, 2),
                        (2, 3),
                        (1, 1),
                    ],
                ),
            ],
        ),
        (
            "tsr",
            &[
                ("common A", &[(2, 33)]),
                ("common B", &[(2, 33)]),
                // Rift Elemental is on both, and so as frequent as the others.
                ("common C1", &[(2, 27), (1, 1)]),
                ("common C2", &[(2, 27), (1, 1)]),
                ("uncommon A", &[(2, 60)]),
                ("uncommon B", &[(3, 40)]),
                ("rare or mythic", RARES),
                ("timeshifted card", &[(1, 121)]),
                ("token", &[(17, 2), (9, 5), (8, 2), (6, 2), (5, 2), (2, 2)]),
            ],
        ),
        (
            "stx",
            &[
                ("common A", &[(3, 36)]),
                ("common B", &[(2, 60)]),
                ("common lesson", &[(13, 9)]),
                ("rare or mythic lesson", &[(2, 5), (1, 1)]),
                ("uncommon A", &[(3, 40)]),
                ("uncommon B", &[(3, 40)]),
                ("uncommon archive card", &[(5, 18)]),
                ("rare archive card", &[(1, 30)]),
                ("mythic archive card", &[(1, 15)]),
                ("token", &[(17, 3), (16, 1), (12, 2), (2, 3)]),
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
            "2xm",
            &[
                ("common A", &[(3, 40)]),
                ("common B", &[(3, 40)]),
                ("common C", &[(11, 11)]),
                ("uncommon A", &[(3, 40)]),
                ("uncommon B", &[(3, 40)]),
                ("first rare A", &[(2, 50), (1, 20)]),
                ("first rare B", &[(1, 11)]),
                ("second rare A", &[(1, 33)]),
                ("second rare B", &[(1, 27)]),
                ("second rare C", &[(1, 20)]),
                ("foil common A", &[(3, 40)]),
                ("foil common B", &[(3, 40)]),
                ("foil common C", &[(1, 11)]),
                ("foil uncommon A", &[(1, 40)]),
                ("foil uncommon B", &[(1, 40)]),
                ("foil rare", &[(1, 121)]),
                ("foil mythic", &[(1, 40)]),
                // By name: two different tokens each are a Myr, a Thopter and a Wurm.
                (
                    "token",
                    &[
                        (11, 1),
                        (9, 1),
                        (8, 1),
                        (7, 2),
                        (5, 3),
                        (4, 7),
                        (3, 10),
                        (2, 3),
                    ],
                ),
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
        (
            "neo",
            &[
                ("common A", &[(8, 15)]),
                ("common B", &[(2, 60)]),
                ("common C", &[(4, 26)]),
                ("saga", &[(10, 6), (7, 8)]),
                ("uncommon A", &[(4, 30)]),
                ("uncommon B", &[(4, 30)]),
                ("uncommon C", &[(6, 20)]),
                ("rare or mythic", &[(2, 59), (1, 18)]),
                // Twelve of each basic land and six of each dual land.
                ("land", &[(12, 5), (6, 10)]),
                // By name: three different tokens are a Spirit and two are a Construct.
                (
                    "token",
                    &[
                        (30, 1),
                        (29, 1),
                        (15, 1),
                        (12, 1),
                        (8, 1),
                        (6, 1),
                        (2, 2),
                        (1, 7),
                    ],
                ),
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

/// The kinds of packs without a foil, as the numbers of cards from runs A, B, C1 and C2. "Packs
/// are evenly split between C1 commons and C2 commons": <https://www.lethe.xyz/mtg/collation/roe.html>
/// and <https://www.lethe.xyz/mtg/collation/som.html>. In Worldwake, "packs contain 5-6 A cards
/// followed by 4-5 B cards": <https://www.lethe.xyz/mtg/collation/wwk.html>, and so do those of New
/// Phyrexia: <https://www.lethe.xyz/mtg/collation/nph.html>
#[test]
fn commons_come_from_the_published_mixtures_of_runs() {
    let large = [
        [3, 1, 6, 0],
        [3, 2, 5, 0],
        [3, 1, 0, 6],
        [3, 2, 0, 5],
        [3, 3, 0, 4],
        [3, 4, 0, 3],
        [4, 3, 0, 3],
        [4, 4, 0, 2],
    ];
    let small = [[5, 5, 0, 0], [6, 4, 0, 0]];
    for (id, published) in [
        ("wwk", &small[..]),
        ("roe", &large),
        ("som", &large),
        ("nph", &small),
    ] {
        let booster = product(id);
        let slot = &booster.slots[0];
        let runs = ["common A", "common B", "common C1", "common C2"];
        let (mut kinds, mut c1, mut total) = (HashSet::new(), 0.0, 0.0);
        for split in &slot.splits[0] {
            let from = |run: &str| -> usize {
                let of_run = |draw: usize| booster.sheets[slot.draws[draw].sheet].name == run;
                let parts = split.parts.iter().filter(|part| of_run(part.0));
                parts.map(|part| part.1).sum()
            };
            let kind = runs.map(from);
            if kind.iter().sum::<usize>() == slot.count {
                kinds.insert(kind);
            }
            c1 += if kind[2] > 0 { split.weight } else { 0.0 };
            total += split.weight;
        }
        assert_eq!(kinds, published.iter().copied().collect(), "{id}");
        let expected = if published.len() == 2 { 0.0 } else { 0.5 };
        assert!((c1 / total - expected).abs() < 0.001, "{id}: {c1}");
    }
}

/// "Half of packs are 6+4 and half are 5+5. Common foils displace A common [...]. Uncommon and
/// rare foils displace B commons": <https://www.lethe.xyz/mtg/collation/nph.html>
#[test]
fn half_of_the_new_phyrexia_packs_would_have_six_cards_from_the_first_run() {
    let booster = product("nph");
    let slot = &booster.slots[0];
    let (mut six, mut total) = (0.0, 0.0);
    for split in &slot.splits[0] {
        let from_a = ["common A", "foil common or land"];
        let in_place_of_a =
            |draw: usize| from_a.contains(&booster.sheets[slot.draws[draw].sheet].name.as_str());
        let parts = split.parts.iter().filter(|part| in_place_of_a(part.0));
        let cards: usize = parts.map(|part| part.1).sum();
        assert!(cards == 5 || cards == 6);
        six += if cards == 6 { split.weight } else { 0.0 };
        total += split.weight;
    }
    assert!((six / total - 0.5).abs() < 0.001, "{six} of {total}");
}

/// "Each pack contains 6 commons from A and B followed by 5 from C and D", in either order, and
/// "the split will be either 3-3 or 4-2". The rate of the latter is "around 1/10":
/// <https://www.lethe.xyz/mtg/collation/usg.html>
#[test]
fn one_urzas_saga_pack_in_ten_has_four_cards_from_one_run() {
    let booster = product("usg");
    let slot = &booster.slots[0];
    for (splits, cards, runs, four) in [
        (&slot.splits[0], 6, ["common A", "common B"], 0.1),
        (&slot.splits[1], 5, ["common C", "common D"], 0.0),
    ] {
        let (mut with_four, mut total) = (0.0, 0.0);
        for split in splits {
            let name = |draw: usize| booster.sheets[slot.draws[draw].sheet].name.as_str();
            assert!(split.parts.iter().all(|part| runs.contains(&name(part.0))));
            assert_eq!(split.parts.iter().map(|part| part.1).sum::<usize>(), cards);
            let most = split.parts.iter().map(|part| part.1).max();
            with_four += if most == Some(4) { split.weight } else { 0.0 };
            total += split.weight;
        }
        assert!((with_four / total - four).abs() < 0.001, "{with_four}");
    }
}

/// "Booster packs and fat packs feature Zendikar full-art land":
/// <https://web.archive.org/web/20140117005150/http://www.wizards.com/magic/tcg/productarticle.aspx?x=mtg/tcg/worldwake/productinfo>
#[test]
fn worldwake_has_the_full_art_lands_of_zendikar() {
    let lands = |id| -> HashSet<(String, String)> {
        let booster = product(id);
        let lands = sheet(&booster, "land").into_iter();
        lands.map(|c| (c.set.clone(), c.number.clone())).collect()
    };
    assert_eq!(lands("wwk").len(), 20);
    assert_eq!(lands("wwk"), lands("zen"));
}

/// 25 of the 86 cards on the sheet that have no tips: <https://www.lethe.xyz/mtg/collation/som.html>.
/// It is no game card, although Scryfall lists it like one.
#[test]
fn the_poison_counter_is_as_frequent_as_published() {
    let share = percent(&product("som"), "Token or poison counter", |kind| {
        (kind.treatment, kind.rarity) == ("Poison counter", Extra)
    });
    assert!(agrees(share, "29.1"), "{share:.3}%");
}
