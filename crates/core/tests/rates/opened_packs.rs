//! Opens many packs and looks at what comes out, and in which order.

use std::collections::{HashMap, HashSet};

use mishrip_core::{
    Card, Collation,
    Finish::{self, *},
    Rarity::*,
    catalog,
};
use rand::{SeedableRng as _, rngs::StdRng};

use crate::{check_every_booster, product};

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

/// Nobody ever paid less than a dollar for a new pack, or more than fifty.
#[test]
fn the_cost_of_every_pack_can_be_read() {
    check_every_booster(|booster| {
        let cost = booster.cost();
        assert!((100..=5_000).contains(&cost), "{cost} cents");
    });
}

/// The sizes are on the pages linked above. Where there are 16, one is a token or an art card.
#[test]
fn packs_have_the_right_number_of_cards() {
    check_every_booster(|booster| {
        let size = match booster.id.as_str() {
            "arn" | "atq" | "drk" | "fem" => 8,
            "acr-collector" => 10 + 1,
            "lea" | "leb" | "2ed" | "3ed" | "leg" | "4ed" | "ice" | "mir" | "tmp" | "usg"
            | "ulg" | "6ed" | "uds" | "mmq" | "inv" | "pls" | "apc" | "mkm-play" => 15,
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
            "3ed" | "4ed" | "ice" | "uds" | "mmq" | "pls" => {
                &[(&["Uncommons", "Rare", "Commons"], 1.0)]
            }
            "mir" | "usg" | "6ed" => &[(&["Commons", "Rare", "Uncommons"], 1.0)],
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
            "zen" | "wwk" | "roe" => &[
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
            "som" | "nph" => &[
                (
                    &[
                        "Commons, or a foil",
                        "Uncommons",
                        "Rare or mythic",
                        "Token or poison counter",
                        "Basic land",
                    ],
                    52.0 / 67.0,
                ),
                (
                    &[
                        "Commons, or a foil",
                        "Uncommons",
                        "Rare or mythic",
                        "Token or poison counter",
                        "Basic land",
                        "Commons, or a foil",
                    ],
                    15.0 / 67.0,
                ),
            ],
            // "A checklist will be before the double-faced card and a basic land will be after
            // it", and there is a land in 1 pack of 4.
            "dka" => &[
                (
                    &[
                        "Commons, or a foil",
                        "Uncommons",
                        "Rare or mythic",
                        "Token",
                        "Checklist or basic land",
                        "Double-faced card",
                    ],
                    0.75 * 52.0 / 67.0,
                ),
                (
                    &[
                        "Commons, or a foil",
                        "Uncommons",
                        "Rare or mythic",
                        "Token",
                        "Double-faced card",
                        "Checklist or basic land",
                    ],
                    0.25 * 52.0 / 67.0,
                ),
                (
                    &[
                        "Commons, or a foil",
                        "Uncommons",
                        "Rare or mythic",
                        "Token",
                        "Checklist or basic land",
                        "Double-faced card",
                        "Commons, or a foil",
                    ],
                    0.75 * 15.0 / 67.0,
                ),
                (
                    &[
                        "Commons, or a foil",
                        "Uncommons",
                        "Rare or mythic",
                        "Token",
                        "Double-faced card",
                        "Checklist or basic land",
                        "Commons, or a foil",
                    ],
                    0.25 * 15.0 / 67.0,
                ),
            ],
            // 1 pack in 8 has a rare double-faced card, and others have a foil.
            "soi" | "emn" => &[
                (
                    &[
                        "Commons, or a foil or rare double-faced card",
                        "Uncommons",
                        "Rare or mythic",
                        "Double-faced common or uncommon",
                        "Basic land or checklist",
                        "Token",
                    ],
                    52.0 / 67.0 - 1.0 / 8.0,
                ),
                (
                    &[
                        "Commons, or a foil or rare double-faced card",
                        "Uncommons",
                        "Rare or mythic",
                        "Double-faced common or uncommon",
                        "Commons, or a foil or rare double-faced card",
                        "Basic land or checklist",
                        "Token",
                    ],
                    15.0 / 67.0 + 1.0 / 8.0,
                ),
            ],
            "rtr" | "ktk" | "aer" | "hou" => &[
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
            // A foil lies behind the rare, but in front of a double-faced card. 20 packs in 141 have
            // one of those: "Each rare is 2/141 and each mythic is 1/141".
            "xln" => &[
                (
                    &[
                        "Commons, or a foil",
                        "Uncommons",
                        "Rare, mythic or double-faced card",
                        "Basic land or checklist",
                        "Token",
                    ],
                    52.0 / 67.0,
                ),
                (
                    &[
                        "Commons, or a foil",
                        "Uncommons",
                        "Rare, mythic or double-faced card",
                        "Commons, or a foil",
                        "Basic land or checklist",
                        "Token",
                    ],
                    15.0 / 67.0 * 121.0 / 141.0,
                ),
                (
                    &[
                        "Commons, or a foil",
                        "Uncommons",
                        "Commons, or a foil",
                        "Rare, mythic or double-faced card",
                        "Basic land or checklist",
                        "Token",
                    ],
                    15.0 / 67.0 * 20.0 / 141.0,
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
            "war" => &[
                (
                    &[
                        "Commons, or a foil",
                        "Uncommons and rare, one a planeswalker",
                        "Basic land",
                        "Token",
                    ],
                    52.0 / 67.0,
                ),
                (
                    &[
                        "Commons, or a foil",
                        "Uncommons and rare, one a planeswalker",
                        "Commons, or a foil",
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
            "iko" => &[
                (
                    &[
                        "Commons, or a foil",
                        "Uncommons",
                        "Rare or mythic",
                        "Basic or dual land",
                        "Token",
                    ],
                    2.0 / 3.0,
                ),
                (
                    &[
                        "Commons, or a foil",
                        "Uncommons",
                        "Rare or mythic",
                        "Commons, or a foil",
                        "Basic or dual land",
                        "Token",
                    ],
                    1.0 / 3.0,
                ),
            ],
            "2xm" => &[(
                &[
                    "Commons",
                    "Uncommons",
                    "Rares or mythics",
                    "Foils of any rarity",
                    "Token",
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
            "tsr" => &[
                (
                    &[
                        "Commons, or a foil",
                        "Uncommons",
                        "Rare or mythic",
                        "Timeshifted card",
                        "Token",
                    ],
                    2.0 / 3.0,
                ),
                (
                    &[
                        "Commons, or a foil",
                        "Uncommons",
                        "Rare or mythic",
                        "Timeshifted card",
                        "Commons, or a foil",
                        "Token",
                    ],
                    1.0 / 3.0,
                ),
            ],
            "stx" => &[
                (
                    &[
                        "Commons, or a foil",
                        "Lesson",
                        "Uncommons",
                        "Rare or mythic",
                        "Mystical Archive",
                        "Token",
                    ],
                    2.0 / 3.0,
                ),
                (
                    &[
                        "Commons, or a foil",
                        "Lesson",
                        "Uncommons",
                        "Rare or mythic",
                        "Mystical Archive",
                        "Commons, or a foil",
                        "Token",
                    ],
                    1.0 / 3.0,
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
            "neo" => &[
                (
                    &[
                        "Commons, or a foil",
                        "Saga",
                        "Uncommons",
                        "Rare or mythic",
                        "Land",
                        "Token",
                    ],
                    2.0 / 3.0,
                ),
                (
                    &[
                        "Commons, or a foil",
                        "Saga",
                        "Uncommons",
                        "Rare or mythic",
                        "Commons, or a foil",
                        "Land",
                        "Token",
                    ],
                    1.0 / 3.0,
                ),
            ],
            "one-collector" => &[(
                &[
                    "Foil token",
                    "Foil Booster Fun",
                    "Booster Fun",
                    "Step-and-compleat foil",
                    "Foil ichor",
                    "Ichor",
                    "Commander or Jumpstart rare or mythic",
                    "Extended-art rare",
                    "Foil rare or mythic",
                    "Foil full-art land",
                    "Foil uncommons",
                    "Foil commons",
                ],
                1.0,
            )],
            "mom-collector" => &[(
                &[
                    "Foil commons",
                    "Foil uncommons",
                    "Foil full-art land",
                    "Foil rare or mythic",
                    "Booster Fun",
                    "Commander or Jumpstart rare or mythic",
                    "Foil Multiverse Legends uncommon",
                    "Etched or halo Multiverse Legends uncommon",
                    "Foil Booster Fun",
                    "Multiverse Legends rare or mythic",
                    "Foil token",
                ],
                1.0,
            )],
            "ltr-collector" => &[(
                &[
                    "Foil commons",
                    "Foil common or ring",
                    "Foil uncommons",
                    "Foil map land",
                    "Foil rare or mythic",
                    "Extended-art rare or mythic",
                    "Commander rare or mythic",
                    "Showcase uncommon or Nazgûl",
                    "Booster Fun",
                    "Borderless scene",
                    "Foil Booster Fun common or uncommon",
                    "Foil Booster Fun",
                    "Foil token",
                ],
                1.0,
            )],
            "woe-collector" => &[(
                &[
                    "Foil token",
                    "Foil Booster Fun",
                    "Enchanting Tales rare or mythic",
                    "Showcase or borderless",
                    "Extended art",
                    "Foil rare or mythic",
                    "Foil Enchanting Tales uncommon",
                    "Enchanting Tales uncommon",
                    "Foil storybook land",
                    "Foil uncommons",
                    "Foil commons",
                ],
                1.0,
            )],
            "ltr-special" => &[(
                &[
                    "Commons",
                    "Uncommons",
                    "Silver foil commons",
                    "Silver foil uncommons",
                    "Surge foil map land",
                    "Rare or mythic",
                    "Silver foil rare or mythic",
                    "Scene or Jumpstart rare or mythic",
                    "Surge foil extended-art rare or mythic",
                    "Surge foil Booster Fun",
                    "Brothers Hildebrandt or poster",
                    "Surge foil token",
                ],
                1.0,
            )],
            "lci-collector" => &[(
                &[
                    "Foil commons",
                    "Foil uncommons",
                    "Foil full-art land",
                    "Foil Booster Fun uncommon",
                    "Foil rare or mythic",
                    "Extended-art rare or mythic",
                    "Commander rare or mythic",
                    "Booster Fun",
                    "Jurassic World Collection",
                    "Foil Booster Fun",
                    "Foil token",
                ],
                1.0,
            )],
            "rvr-collector" => &[(
                &[
                    "Foil token",
                    "Foil Booster Fun",
                    "Borderless rare or mythic",
                    "Retro frame rare or mythic",
                    "Foil rare or mythic",
                    "Foil retro frame common or uncommon",
                    "Retro frame commons or uncommons",
                    "Foil land or artifact",
                    "Foil uncommons",
                    "Foil commons",
                ],
                1.0,
            )],
            "mkm-collector" => &[(
                &[
                    "Foil token",
                    "Foil Booster Fun",
                    "Booster Fun",
                    "Commander rare or mythic",
                    "Extended-art rare or mythic",
                    "Foil rare or mythic",
                    "Foil Booster Fun common or uncommon",
                    "Booster Fun common or uncommon",
                    "Foil full-art land",
                    "Foil uncommons",
                    "Foil commons",
                ],
                1.0,
            )],
            "otj-collector" => &[(
                &[
                    "Foil token",
                    "Foil Booster Fun",
                    "Breaking News rare or mythic",
                    "Commander rare or mythic",
                    "Booster Fun",
                    "Foil rare or mythic",
                    "Foil Breaking News uncommon",
                    "Breaking News uncommon",
                    "Foil Western landscape land",
                    "Foil uncommons",
                    "Foil commons",
                ],
                1.0,
            )],
            "mh3-collector" => &[(
                &[
                    "Foil commons",
                    "Foil uncommons",
                    "Foil Eldrazi land",
                    "Retro frame common or uncommon",
                    "Foil retro frame common or uncommon",
                    "Foil rare or mythic",
                    "Commander rare or mythic",
                    "Booster Fun",
                    "Foil Booster Fun",
                    "Foil token",
                ],
                1.0,
            )],
            "acr-collector" => &[(
                &[
                    "Foil uncommons",
                    "Foil memory corridor uncommon",
                    "Etched uncommon",
                    "Foil land or scene card",
                    "Foil rare or mythic",
                    "Extended-art rare or mythic",
                    "Foil Booster Fun",
                    "Etched rare or mythic",
                    "Foil token",
                ],
                1.0,
            )],
            "blb-collector" => &[(
                &[
                    "Foil token",
                    "Foil Booster Fun",
                    "Booster Fun",
                    "Commander rare or mythic",
                    "Foil rare or mythic",
                    "Foil seasonal land",
                    "Foil uncommons",
                    "Foil commons",
                ],
                1.0,
            )],
            "dsk-collector" => &[(
                &[
                    "Foil commons",
                    "Foil uncommons",
                    "Foil manor land",
                    "Foil rare or mythic",
                    "Commander rare or mythic",
                    "Booster Fun",
                    "Foil Booster Fun",
                    "Foil token",
                ],
                1.0,
            )],
            "fdn-collector" => &[(
                &[
                    "Foil token",
                    "Foil Booster Fun",
                    "Booster Fun",
                    "Foil rares or mythics",
                    "Foil character land",
                    "Foil uncommons",
                    "Foil commons",
                ],
                1.0,
            )],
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

/// The tables on <https://www.lethe.xyz/mtg/collation/dka.html>,
/// <https://www.lethe.xyz/mtg/collation/soi.html>,
/// <https://www.lethe.xyz/mtg/collation/emn.html> and
/// <https://www.lethe.xyz/mtg/collation/xln.html> list what lies behind what in a pack. "It is
/// not possible to get a rare or mythic rare double-faced card and a foil in the same pack."
#[test]
fn packs_with_double_faced_cards_hold_what_was_seen_in_them() {
    let published: [(&str, &[&str]); 4] = [
        (
            "dka",
            &[
                "9 commons, 3 uncommons, 1 rare, 1 token, 1 checklist, 1 double-faced",
                "9 commons, 3 uncommons, 1 rare, 1 token, 1 double-faced, 1 land",
                "8 commons, 3 uncommons, 1 rare, 1 token, 1 checklist, 1 double-faced, 1 foil",
                "8 commons, 3 uncommons, 1 rare, 1 token, 1 double-faced, 1 land, 1 foil",
            ],
        ),
        (
            "soi",
            &[
                "9 commons, 3 uncommons, 1 rare, 1 double-faced, 1 land, 1 token",
                "9 commons, 3 uncommons, 1 rare, 1 double-faced, 1 checklist, 1 token",
                "8 commons, 3 uncommons, 1 rare, 1 double-faced, 1 foil, 1 land, 1 token",
                "8 commons, 3 uncommons, 1 rare, 1 double-faced, 1 foil, 1 checklist, 1 token",
                "8 commons, 3 uncommons, 1 rare, 1 double-faced, 1 double-faced rare, 1 checklist, 1 token",
            ],
        ),
        (
            "emn",
            &[
                "9 commons, 3 uncommons, 1 rare, 1 double-faced, 1 land, 1 token",
                "9 commons, 3 uncommons, 1 rare, 1 double-faced, 1 checklist, 1 token",
                "8 commons, 3 uncommons, 1 rare, 1 double-faced, 1 foil, 1 land, 1 token",
                "8 commons, 3 uncommons, 1 rare, 1 double-faced, 1 foil, 1 checklist, 1 token",
                "8 commons, 3 uncommons, 1 rare, 1 double-faced, 1 double-faced rare, 1 land, 1 token",
                "8 commons, 3 uncommons, 1 rare, 1 double-faced, 1 double-faced rare, 1 checklist, 1 token",
            ],
        ),
        (
            "xln",
            &[
                "10 commons, 3 uncommons, 1 rare, 1 land, 1 token",
                "10 commons, 3 uncommons, 1 rare, 1 checklist, 1 token",
                "10 commons, 3 uncommons, 1 double-faced rare, 1 checklist, 1 token",
                "9 commons, 3 uncommons, 1 rare, 1 foil, 1 land, 1 token",
                "9 commons, 3 uncommons, 1 rare, 1 foil, 1 checklist, 1 token",
                "9 commons, 3 uncommons, 1 foil, 1 double-faced rare, 1 checklist, 1 token",
            ],
        ),
    ];
    let mut rng = StdRng::seed_from_u64(15);
    for (id, published) in published {
        let booster = product(id);
        let mut seen = HashSet::new();
        for _ in 0..50_000 {
            let pack = booster.open(&mut rng);
            let kinds = pack.iter().map(|pull| {
                let card = &booster.cards[pull.card];
                match card.rarity {
                    _ if pull.finish == Foil => "foil",
                    _ if card.treatment == "Checklist" => "checklist",
                    // In Dark Ascension, they all come from the same sheet.
                    Rare | Mythic if card.double_faced && id != "dka" => "double-faced rare",
                    _ if card.double_faced => "double-faced",
                    Common => "commons",
                    Uncommon => "uncommons",
                    Rare | Mythic => "rare",
                    Land => "land",
                    Extra => "token",
                    Special => unreachable!("not in these sets"),
                }
            });
            let kinds: Vec<&str> = kinds.collect();
            let alike = kinds.chunk_by(|a, b| a == b);
            let parts: Vec<String> = alike.map(|k| format!("{} {}", k.len(), k[0])).collect();
            seen.insert(parts.join(", "));
        }
        let published = published.iter().map(|kinds| (*kinds).to_owned());
        assert_eq!(seen, published.collect(), "{id}");
    }
}

/// "If there is a non-foil rare or mythic rare double-faced card, there will always be a rare
/// checklist in the same pack": <https://www.lethe.xyz/mtg/collation/soi.html>. Ixalan has only
/// one checklist, which comes with foils as well:
/// <https://www.lethe.xyz/mtg/collation/xln.html>
#[test]
fn rare_double_faced_cards_come_with_their_checklist() {
    let mut rng = StdRng::seed_from_u64(16);
    for (id, finishes, checklist) in [
        ("soi", &[Nonfoil][..], "CH2"),
        ("xln", &[Nonfoil, Foil][..], "CH1"),
    ] {
        let booster = product(id);
        let mut seen: HashSet<Finish> = HashSet::new();
        for _ in 0..50_000 {
            let pack = booster.open(&mut rng);
            let cards = pack.iter().map(|pull| (&booster.cards[pull.card], pull));
            let scarce = cards.filter(|(card, pull)| {
                let rare = matches!(card.rarity, Rare | Mythic);
                rare && card.double_faced && finishes.contains(&pull.finish)
            });
            let scarce: Vec<Finish> = scarce.map(|(_, pull)| pull.finish).collect();
            let mut numbers = pack.iter().map(|pull| &booster.cards[pull.card].number);
            assert!(scarce.is_empty() || numbers.any(|number| number == checklist));
            seen.extend(scarce);
        }
        assert_eq!(seen.len(), finishes.len(), "{id}");
    }
}
