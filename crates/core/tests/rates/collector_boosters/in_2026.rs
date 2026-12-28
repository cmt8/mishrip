use mishrip_core::{Finish::*, Rarity::*, SlotOdds};

use super::{TOKEN_OR_ART_CARD, check_contents};
use crate::{agrees, percent, product};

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
