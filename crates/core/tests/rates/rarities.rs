//! How often cards and foils of each rarity turn up in regular boosters.

use std::collections::{HashMap, HashSet};

use mishrip_core::{
    Card,
    Finish::{self, *},
    Product,
    Rarity::{self, *},
    SlotOdds,
};
use rand::{SeedableRng as _, rngs::StdRng};

use crate::{agrees, copies_by_name, percent, product, sheet};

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
        ("usg", 110, ""),
        ("ulg", 55, ""),
        ("6ed", 110, ""),
        ("uds", 55, ""),
        ("mmq", 110, ""),
        ("inv", 110, ""),
        ("pls", 55, ""),
        ("apc", 55, ""),
        ("lrw", 121, ""),
        ("zen", 101, "Hedron Scrabbler"),
        ("wwk", 60, ""),
        ("som", 101, "Golem Foundry"),
        ("nph", 60, ""),
        ("dka", 60, ""),
        ("rtr", 101, "Destroy the Evidence"),
        ("mma", 101, "Runed Stalactite"),
        ("ktk", 101, "Lens of Clarity"),
        ("soi", 101, "Throttle"),
        ("ema", 101, "Tranquil Cove"),
        ("emn", 70, ""),
        ("aer", 70, ""),
        ("hou", 70, ""),
        ("xln", 101, "Ritual of Rejuvenation"),
        ("dom", 101, "Pardic Wanderer"),
        ("uma", 101, ""),
        ("war", 101, "Iron Bully"),
        ("2xm", 91, ""),
        ("tsr", 121, ""),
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
/// rares of Ultimate Masters <https://www.lethe.xyz/mtg/collation/uma.html>. The rare sheets of
/// Worldwake and New Phyrexia are not published, but "roughly one in eight packs" had a mythic
/// rare: <https://magic.wizards.com/en/news/making-magic/year-living-changerously-2008-06-02>.
#[test]
fn scarcer_cards_are_as_frequent_as_published() {
    let published = [
        ("4ed", 3.0 / 121.0, 1.0 / 121.0, 0.0),
        ("ice", 3.0 / 121.0, 1.0 / 121.0, 0.0),
        ("mir", 3.0 / 110.0, 1.0 / 110.0, 0.0),
        ("tmp", 3.0 / 110.0, 1.0 / 110.0, 0.0),
        ("usg", 3.0 / 110.0, 1.0 / 110.0, 0.0),
        ("6ed", 3.0 / 110.0, 1.0 / 110.0, 0.0),
        ("lrw", 3.0 / 80.0, 1.0 / 80.0, 0.0),
        ("zen", 3.0 / 60.0, 2.0 / 121.0, 1.0 / 121.0),
        ("wwk", 3.0 / 40.0, 2.0 / 80.0, 1.0 / 80.0),
        ("roe", 3.0 / 60.0, 2.0 / 121.0, 1.0 / 121.0),
        ("som", 3.0 / 60.0, 2.0 / 121.0, 1.0 / 121.0),
        ("nph", 3.0 / 60.0, 2.0 / 80.0, 1.0 / 80.0),
        ("dka", 3.0 / 40.0, 2.0 / 80.0, 1.0 / 80.0),
        ("rtr", 3.0 / 80.0, 2.0 / 121.0, 1.0 / 121.0),
        ("mma", 3.0 / 60.0, 2.0 / 121.0, 1.0 / 121.0),
        ("ktk", 3.0 / 80.0, 2.0 / 121.0, 1.0 / 121.0),
        ("soi", 3.0 / 80.0, 2.0 / 121.0, 1.0 / 121.0),
        ("ema", 3.0 / 80.0, 2.0 / 121.0, 1.0 / 121.0),
        ("emn", 3.0 / 60.0, 2.0 / 96.0, 1.0 / 96.0),
        ("aer", 3.0 / 60.0, 2.0 / 96.0, 1.0 / 96.0),
        ("hou", 3.0 / 60.0, 2.0 / 96.0, 1.0 / 96.0),
        // "Each rare is 2/141 and each mythic is 1/141", because of ten double-faced rares.
        ("xln", 3.0 / 80.0, 2.0 / 141.0, 1.0 / 141.0),
        // "1/60 and 1/120", and "79/4800" for most rares.
        ("dom", 3.0 / 80.0, 1.0 / 60.0, 1.0 / 120.0),
        ("uma", 3.0 / 80.0, 7.0 / 8.0 / 53.0, 1.0 / 160.0),
        ("iko", 3.0 / 80.0, 2.0 / 121.0, 1.0 / 121.0),
        // The first rare is one of 142 places and the second one of 140, 141 on average:
        // <https://www.lethe.xyz/mtg/collation/2xm.html>
        ("2xm", 3.0 / 80.0, 2.0 / 141.0, 1.0 / 141.0),
        ("tsr", 3.0 / 100.0, 2.0 / 121.0, 1.0 / 121.0),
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
    for id in "ulg uds mmq inv pls apc".split(' ') {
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
        ("wwk", 15.0 / 67.0),
        ("roe", 15.0 / 67.0),
        ("som", 15.0 / 67.0),
        ("nph", 15.0 / 67.0),
        ("dka", 15.0 / 67.0),
        ("rtr", 15.0 / 67.0),
        ("ktk", 15.0 / 67.0),
        ("soi", 15.0 / 67.0),
        ("emn", 15.0 / 67.0),
        ("aer", 15.0 / 67.0),
        ("hou", 15.0 / 67.0),
        ("xln", 15.0 / 67.0),
        ("dom", 15.0 / 67.0),
        ("war", 15.0 / 67.0),
        ("mma", 1.0),
        ("ema", 1.0),
        ("uma", 1.0),
        ("iko", 1.0 / 3.0),
        ("2xm", 2.0),
        ("cmr-draft", 1.0),
        ("tsr", 1.0 / 3.0),
        ("stx", 1.0 / 3.0),
        ("mh2-draft", 1.0 / 3.0),
        ("neo", 1.0 / 3.0),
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
    for id in "4ed ice mir tmp usg 6ed".split(' ') {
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

/// "Instead of a 101st card in the C1 and C2 runs, one card from each run is repeated an extra
/// time": <https://www.lethe.xyz/mtg/collation/roe.html>
#[test]
fn two_eldrazi_were_printed_more_often_than_other_commons() {
    let booster = product("roe");
    let mut copies = copies_by_name(&booster, Common, Nonfoil);
    assert_eq!(copies.len(), 100);
    let hand = copies.remove("Hand of Emrakul").unwrap();
    let crusher = copies.remove("Ulamog's Crusher").unwrap();
    let average = copies.values().sum::<f64>() / 98.0;
    for (name, copies) in copies {
        assert!((copies / average - 1.0).abs() < 0.012, "{name}: {copies}");
    }
    for (copies, expected) in [(hand, 3.0 / 2.0), (crusher, 4.0 / 3.0)] {
        assert!((copies / average - expected).abs() < 0.012, "{copies}");
    }
}

/// They were advertised as 1 card in 2160, and there are 24 of them in this set:
/// <https://www.lethe.xyz/mtg/collation/aer.html>
#[test]
fn inventions_are_as_scarce_as_advertised() {
    let booster = product("aer");
    let cards = booster.cards.iter().enumerate();
    let inventions: Vec<f64> = cards
        .filter(|(_, card)| card.set == "MPS")
        .map(|(i, _)| booster.copies_per_pack(i, Foil))
        .collect();
    assert_eq!(inventions.len(), 24);
    let copies: f64 = inventions.iter().sum();
    assert!((15.0 / copies / 2160.0 - 1.0).abs() < 0.002, "{copies}");
}

/// "Every pack contains exactly one non-foil planeswalker", which is an uncommon in "3/4 of
/// packs": <https://www.lethe.xyz/mtg/collation/war.html>. That one lies in front of the rare, and
/// in the other packs it is the rare itself.
#[test]
fn every_war_of_the_spark_pack_has_a_planeswalker() {
    let booster = product("war");
    let names = |name: &str| -> HashSet<&str> {
        let cards = sheet(&booster, name).into_iter();
        cards.map(|card| card.name.as_str()).collect()
    };
    let uncommon = names("uncommon planeswalker");
    let rare = names("rare or mythic planeswalker");
    let mut rng = StdRng::seed_from_u64(14);
    let packs = 20_000;
    let mut rares = 0.0;
    for _ in 0..packs {
        let mut pack = booster.open(&mut rng);
        pack.retain(|pull| pull.finish == Nonfoil);
        let cards: Vec<&Card> = pack.iter().map(|pull| &booster.cards[pull.card]).collect();
        let places = |names: &HashSet<&str>| -> Vec<usize> {
            let found = |&i: &usize| names.contains(cards[i].name.as_str());
            (0..cards.len()).filter(found).collect()
        };
        // Behind the rare, there are only a basic land and a token.
        let last = cards.len() - 3;
        assert!(matches!(cards[last].rarity, Rare | Mythic));
        if places(&rare).is_empty() {
            assert_eq!(places(&uncommon), [last - 1]);
        } else {
            assert_eq!((places(&uncommon), places(&rare)), (vec![], vec![last]));
            rares += 1.0 / f64::from(packs);
        }
    }
    assert!((rares - 0.25).abs() < 0.015, "{rares}");
}

/// "The rare card will be a planeswalker 1/4 of the time", and there are 13 rare and 3 mythic
/// ones, next to 40 and 12 others: <https://www.lethe.xyz/mtg/collation/war.html>. So a rare
/// planeswalker is in 1 pack in 58, and another rare in 1 in 61.3.
#[test]
fn rare_planeswalkers_are_slightly_more_common() {
    let booster = product("war");
    let walkers = sheet(&booster, "rare or mythic planeswalker");
    let walkers: HashSet<&str> = walkers.iter().map(|card| card.name.as_str()).collect();
    for (name, copies) in copies_by_name(&booster, Uncommon, Nonfoil) {
        let off = copies / (3.0 / 80.0) - 1.0;
        assert!(off.abs() < 0.015, "{name}: {copies}");
    }
    for (rarity, on_sheet) in [(Rare, 2.0), (Mythic, 1.0)] {
        for (name, copies) in copies_by_name(&booster, rarity, Nonfoil) {
            let expected = if walkers.contains(name) {
                on_sheet / (13.0 * 2.0 + 3.0) / 4.0
            } else {
                on_sheet / (40.0 * 2.0 + 12.0) * 3.0 / 4.0
            };
            let off = copies / expected - 1.0;
            assert!(off.abs() < 0.002, "{name}: {copies}");
        }
    }
}

/// "Basic lands appear 1/2 of the time", and ten dual lands, which are commons, in the other
/// packs. The 101 other commons are as frequent as each other, but for Springjaw Trap:
/// <https://www.lethe.xyz/mtg/collation/iko.html>
#[test]
fn half_of_the_ikoria_packs_have_a_dual_land() {
    let booster = product("iko");
    let mut commons = copies_by_name(&booster, Common, Nonfoil);
    let lands = sheet(&booster, "land").into_iter();
    let duals: HashSet<&str> = lands
        .filter(|card| card.rarity == Common)
        .map(|card| card.name.as_str())
        .collect();
    assert_eq!(duals.len(), 10);
    for name in duals {
        let copies = commons.remove(name).unwrap();
        assert!((copies - 0.5 / 10.0).abs() < 1e-6, "{name}: {copies}");
    }
    assert_eq!(commons.len(), 101);
    let average = commons.values().sum::<f64>() / 101.0;
    for (name, copies) in commons {
        let scarce = name == "Springjaw Trap";
        let expected = if scarce { 5.0 / 6.0 } else { 1.0 };
        let share = copies / average;
        assert!((share - expected).abs() < 0.012, "{name}: {share}");
    }
}

/// "Showcase mutate commons and uncommons show up in about 1 in 3 packs. Showcase rares or mythic
/// rares […] in approximately 1 in every 14–15 packs. The borderless planeswalkers show up every
/// 3–4 boxes" of 36 packs:
/// <https://magic.wizards.com/en/news/card-preview/collecting-ikoria-2020-04-02>
#[test]
fn ikoria_has_the_published_special_versions() {
    let booster = product("iko");
    let copies = |treatment: &str, rarities: &[Rarity]| -> f64 {
        let cards = booster.cards.iter().enumerate();
        cards
            .filter(|(_, card)| card.treatment == treatment && rarities.contains(&card.rarity))
            .map(|(i, _)| booster.copies_per_pack(i, Nonfoil))
            .sum()
    };
    let packs = 1.0 / copies("Showcase", &[Common, Uncommon]);
    assert!((2.5..3.5).contains(&packs), "{packs}");
    let packs = 1.0 / copies("Showcase", &[Rare, Mythic]);
    assert!((14.0..15.0).contains(&packs), "{packs}");
    let boxes = 1.0 / copies("Borderless", &[Mythic]) / 36.0;
    assert!((3.0..4.0).contains(&boxes), "{boxes}");
}

/// One of the three copies of a card is its special version, if it has one:
/// <https://www.lethe.xyz/mtg/collation/iko.html>. That goes for 5 commons, 15 uncommons, 10
/// rares and 8 mythic rares.
#[test]
fn one_ikoria_copy_in_three_is_a_special_version() {
    let booster = product("iko");
    for (rarity, published) in [(Common, 5), (Uncommon, 15), (Rare, 10), (Mythic, 8)] {
        let all = copies_by_name(&booster, rarity, Nonfoil);
        let mut special = 0;
        for (i, card) in booster.cards.iter().enumerate() {
            let copies = booster.copies_per_pack(i, Nonfoil);
            if card.rarity == rarity && !card.treatment.is_empty() && copies > 0.0 {
                let share = copies / all[card.name.as_str()];
                assert!((share - 1.0 / 3.0).abs() < 1e-3, "{}: {share}", card.name);
                special += 1;
            }
        }
        assert_eq!(special, published, "{rarity:?}");
    }
}

/// "The data is consistent with a common foil rate of 1/6 and an uncommon foil rate of 1/12":
/// <https://www.lethe.xyz/mtg/collation/iko.html>. For Throne of Eldraine, Wizards said 1/34 for
/// foil special versions:
/// <https://articles.starcitygames.com/articles/the-definitive-guide-to-throne-of-eldraine-draft-booster-packs/>
#[test]
fn ikoria_foils_have_the_published_rarities() {
    let booster = product("iko");
    let foils = |wanted: &dyn Fn(&SlotOdds<'_>) -> bool| {
        percent(&booster, "Commons, or a foil", |kind| {
            kind.finish == Foil && wanted(kind)
        }) / 10.0
    };
    let actual = [
        // Lands are on the sheets of foil commons.
        foils(&|kind| kind.treatment.is_empty() && matches!(kind.rarity, Common | Land)),
        foils(&|kind| kind.treatment.is_empty() && kind.rarity == Uncommon),
        foils(&|kind| !kind.treatment.is_empty()),
    ];
    for (actual, published) in actual.into_iter().zip([1.0 / 6.0, 1.0 / 12.0, 1.0 / 34.0]) {
        assert!((actual - published).abs() < 1e-4, "{actual}");
    }
}

/// "The uncommons appear nine times, and the commons appear eighteen times":
/// <https://www.lethe.xyz/mtg/collation/dka.html>. In the next two sets, a rare one is in 1 pack
/// of 8: <https://www.lethe.xyz/mtg/collation/soi.html> and
/// <https://www.lethe.xyz/mtg/collation/emn.html>. Nobody has published how these divide. That each
/// rare is twice as frequent as each mythic rare is the usual ratio, with which others reckoned too:
/// <https://www.mtggoldfish.com/articles/expected-numbers-of-specific-cards-in-shadows-over-innistrad-limited>.
/// In Ixalan they "have the exact same rarity as other rares":
/// <https://www.lethe.xyz/mtg/collation/xln.html>
#[test]
fn double_faced_cards_are_as_frequent_as_published() {
    // How many commons, uncommons, rares and mythic rares, and how often each is in a pack.
    let published = [
        (
            "dka",
            [
                (4, 18.0 / 121.0),
                (4, 9.0 / 121.0),
                (3, 3.0 / 121.0),
                (2, 2.0 / 121.0),
            ],
        ),
        (
            "soi",
            [
                (4, 10.0 / 120.0),
                (20, 4.0 / 120.0),
                (6, 2.0 / 15.0 / 8.0),
                (3, 1.0 / 15.0 / 8.0),
            ],
        ),
        (
            "emn",
            [
                (4, 15.0 / 120.0),
                (10, 6.0 / 120.0),
                (5, 2.0 / 12.0 / 8.0),
                (2, 1.0 / 12.0 / 8.0),
            ],
        ),
        ("xln", [(0, 0.0), (0, 0.0), (10, 2.0 / 141.0), (0, 0.0)]),
    ];
    for (id, published) in published {
        let booster = product(id);
        let rarities = [Common, Uncommon, Rare, Mythic].into_iter();
        for (rarity, (count, expected)) in rarities.zip(published) {
            let cards = booster.cards.iter().enumerate();
            let cards = cards.filter(|(_, card)| card.double_faced && card.rarity == rarity);
            let copies = cards.map(|(i, _)| booster.copies_per_pack(i, Nonfoil));
            let copies: Vec<f64> = copies.collect();
            assert_eq!(copies.len(), count, "{id} {rarity:?}");
            for copies in copies {
                let off = copies / expected - 1.0;
                assert!(off.abs() < 0.001, "{id} {rarity:?}: {copies}");
            }
        }
    }
}

/// "Basic lands appear in 1/4 of packs": <https://www.lethe.xyz/mtg/collation/dka.html>. In
/// Eldritch Moon it is "1/3 of the time": <https://www.lethe.xyz/mtg/collation/emn.html>
#[test]
fn most_basic_lands_gave_way_to_a_checklist() {
    for (id, slot, published) in [
        ("dka", "Checklist or basic land", "25.0"),
        ("emn", "Basic land or checklist", "33.3"),
    ] {
        let lands = percent(&product(id), slot, |kind| kind.rarity == Land);
        assert!(agrees(lands, published), "{id}: {lands}%");
    }
}

/// Of 1,534 foils in opened packs, 1,108 were commons, 350 uncommons, 69 rares and 7 mythic rares.
/// The two of a pack come from different sheets, and a mythic rare was only seen next to a rare
/// or an uncommon of the second sheet: <https://www.lethe.xyz/mtg/collation/2xm.html>
#[test]
fn double_masters_has_the_foils_that_were_counted() {
    let booster = product("2xm");
    let counted = [
        (Common, 1108.0),
        (Uncommon, 350.0),
        (Rare, 69.0),
        (Mythic, 7.0),
    ];
    for (rarity, counted) in counted {
        let share = percent(&booster, "Foils of any rarity", |kind| {
            kind.rarity == rarity
        });
        let actual = share / 100.0 * 1534.0;
        assert!((actual - counted).abs() < 0.1, "{rarity:?}: {actual}");
    }
    let second: HashSet<&str> = {
        let cards = sheet(&booster, "foil uncommon B").into_iter();
        cards.map(|card| card.number.as_str()).collect()
    };
    let mut rng = StdRng::seed_from_u64(16);
    let mut pairs = HashSet::new();
    for _ in 0..50_000 {
        let pack = booster.open(&mut rng);
        let foils = pack.iter().filter(|pull| pull.finish == Foil);
        let foils: Vec<&Card> = foils.map(|pull| &booster.cards[pull.card]).collect();
        let rarities: Vec<Rarity> = foils.iter().map(|card| card.rarity).collect();
        assert_eq!(rarities.len(), 2);
        assert!(rarities != [Rare, Rare], "two foil rares");
        if rarities[1] == Mythic {
            let next = second.contains(foils[0].number.as_str());
            assert!(rarities[0] == Rare || next, "{}", foils[0].name);
        }
        pairs.insert(rarities);
    }
    // Common with common, uncommon or rare, uncommon with any other than that, rare with mythic.
    assert_eq!(pairs.len(), 7, "{pairs:?}");
}

/// Wizards' word that 1 pack in 27 has a foil timeshifted card is on
/// <https://articles.starcitygames.com/2021/03/08/time-spiral-remastered-financial-review-part-2/>
#[test]
fn time_spiral_remastered_has_the_published_timeshifted_cards() {
    let booster = product("tsr");
    let timeshifted = |finish: Finish| -> Vec<f64> {
        let cards = booster.cards.iter().enumerate();
        let cards = cards.filter(|(_, card)| card.rarity == Special);
        let copies = cards.map(|(i, _)| booster.copies_per_pack(i, finish));
        copies.collect()
    };
    for copies in timeshifted(Nonfoil) {
        assert!((copies * 121.0 - 1.0).abs() < 1e-9, "{copies}");
    }
    let foils = timeshifted(Foil);
    assert_eq!(foils.len(), 121);
    let packs = 1.0 / foils.iter().sum::<f64>();
    assert!((packs - 27.0).abs() < 0.1, "1 in {packs}");
}

/// The three rarities of the archive card, and "less than 1 percent" for a foil mythic rare:
/// <https://magic.wizards.com/en/news/feature/collecting-strixhaven-school-mages-2021-03-25> and
/// <https://wpn.wizards.com/en/news/whats-inside-each-strixhaven-product>. The first page also says
/// that planeswalkers and Elder Dragons are borderless one time in three.
#[test]
fn strixhaven_has_the_published_archive_and_borderless_cards() {
    let booster = product("stx");
    for (rarity, published) in [(Uncommon, "67.0"), (Rare, "26.4"), (Mythic, "6.6")] {
        let actual = percent(&booster, "Mystical Archive", |kind| kind.rarity == rarity);
        assert!(agrees(actual, published), "{actual} instead of {published}");
    }
    let per_pack = |finish: Finish, wanted: &dyn Fn(&Card) -> bool| -> f64 {
        let cards = booster.cards.iter().enumerate();
        let cards = cards.filter(|(_, card)| wanted(card));
        cards.map(|(i, _)| booster.copies_per_pack(i, finish)).sum()
    };
    let archive = |card: &Card| card.treatment == "Mystical Archive" && card.rarity == Mythic;
    assert!(agrees(100.0 * per_pack(Foil, &archive), "<1"));

    let borderless = booster.cards.iter();
    let borderless = borderless.filter(|card| card.treatment == "Borderless");
    let names: Vec<&str> = borderless.map(|card| card.name.as_str()).collect();
    assert_eq!(names.len(), 4 + 5);
    for name in names {
        let special = |card: &Card| card.name == name && card.treatment == "Borderless";
        let all = per_pack(Nonfoil, &|card| card.name == name);
        let share = per_pack(Nonfoil, &special) / all;
        assert!((share - 1.0 / 3.0).abs() < 1e-9, "{name}: {share}");
    }
}

/// How many copies of each card there are per pack. `copies_by_name` leaves out double-faced cards,
/// but in Strixhaven and Neon Dynasty they lie on the same sheets as others.
fn copies_with_double_faced(booster: &Product, rarity: Rarity) -> HashMap<&str, f64> {
    let mut copies: HashMap<&str, f64> = HashMap::new();
    for (i, card) in booster.cards.iter().enumerate() {
        if card.rarity == rarity {
            *copies.entry(&card.name).or_default() += booster.copies_per_pack(i, Nonfoil);
        }
    }
    copies
}

/// All commons without the 9 lessons are equally frequent. The lesson of a pack is a rare or mythic
/// rare in 11 of 148 packs if those are as frequent as the others, a guess that fits the 37 in 468
/// that were counted: <https://www.lethe.xyz/mtg/collation/stx.html>
#[test]
fn strixhaven_lessons_have_a_slot_of_their_own() {
    let booster = product("stx");
    let lessons: HashSet<&str> = {
        let cards = sheet(&booster, "common lesson").into_iter();
        cards.map(|card| card.name.as_str()).collect()
    };
    let commons = copies_with_double_faced(&booster, Common);
    assert_eq!((commons.len(), lessons.len()), (96 + 9, 9));
    for (name, copies) in commons {
        let published = match lessons.contains(name) {
            true => 137.0 / 148.0 / 9.0,
            // Nine commons in a pack, and one less in every third pack.
            false => (9.0 - 1.0 / 3.0) / 96.0,
        };
        assert!((copies / published - 1.0).abs() < 0.012, "{name}: {copies}");
    }
    let cards = booster.cards.iter().filter(|card| card.set == "STX");
    let own: HashSet<&str> = cards.map(|card| card.name.as_str()).collect();
    for (rarity, cards, published) in [
        (Uncommon, 80, 3.0 / 80.0),
        (Rare, 69, 2.0 / 148.0),
        (Mythic, 21, 1.0 / 148.0),
    ] {
        let mut copies = copies_with_double_faced(&booster, rarity);
        copies.retain(|name, _| own.contains(name));
        assert_eq!(copies.len(), cards, "{rarity:?}");
        for (name, copies) in copies {
            assert!((copies / published - 1.0).abs() < 0.015, "{name}: {copies}");
        }
    }
    let rare = percent(&booster, "Lesson", |kind| kind.rarity != Common) / 100.0;
    let deviation = (468.0 * rare * (1.0 - rare)).sqrt();
    assert!((468.0 * rare - 37.0).abs() < 2.0 * deviation, "{rare}");
}

/// The sheets of the sagas and the lands are on <https://www.lethe.xyz/mtg/collation/neo.html>. One
/// pack in three has a Japanese full-art land:
/// <https://magic.wizards.com/en/news/feature/collecting-kamigawa-neon-dynasty-2022-01-27>
#[test]
fn neon_dynasty_has_a_saga_and_a_land() {
    let booster = product("neo");
    let on = |name: &str| -> HashSet<&str> {
        let cards = sheet(&booster, name).into_iter();
        cards.map(|card| card.name.as_str()).collect()
    };
    let (sagas, lands) = (on("saga"), on("land"));
    for (rarity, cards, usual, saga) in [
        // Nine commons in a pack, and one less in every third pack.
        (
            Common,
            101 + 6 + 10,
            (9.0 - 1.0 / 3.0) / 101.0,
            10.0 / 116.0,
        ),
        (Uncommon, 80 + 8, 3.0 / 80.0, 7.0 / 116.0),
    ] {
        let copies = copies_with_double_faced(&booster, rarity);
        assert_eq!(copies.len(), cards, "{rarity:?}");
        for (name, copies) in copies {
            let published = match name {
                _ if sagas.contains(name) => saga,
                _ if lands.contains(name) => 6.0 / 120.0,
                _ => usual,
            };
            assert!((copies / published - 1.0).abs() < 0.012, "{name}: {copies}");
        }
    }
    let japanese = percent(&booster, "Land", |kind| kind.treatment == "Ukiyo-e land");
    assert!(agrees(japanese, "33.3"), "{japanese}");
    let basic = percent(&booster, "Land", |kind| kind.rarity == Land);
    assert!(agrees(basic, "50.0"), "{basic}");
}

/// 1 pack in 10 has a rare or mythic rare in a special version, which all of them have. Where there
/// are two, they are as frequent together as one. The samurai and ninjas are 17 commons and 15
/// uncommons: <https://magic.wizards.com/en/news/feature/collecting-kamigawa-neon-dynasty-2022-01-27>.
/// One copy in four is the special one: <https://www.lethe.xyz/mtg/collation/neo.html>
#[test]
fn neon_dynasty_has_the_published_special_versions() {
    let booster = product("neo");
    let special = percent(&booster, "Rare or mythic", |kind| {
        !kind.treatment.is_empty()
    });
    assert!(agrees(special, "10"), "{special}");
    // Per card, all copies and those in a special version.
    let mut copies: HashMap<(Rarity, &str), [f64; 2]> = HashMap::new();
    for (i, card) in booster.cards.iter().enumerate() {
        if matches!(card.rarity, Common | Uncommon | Rare | Mythic) {
            let per_pack = booster.copies_per_pack(i, Nonfoil);
            let sums = copies.entry((card.rarity, &card.name)).or_default();
            sums[0] += per_pack;
            if !card.treatment.is_empty() {
                sums[1] += per_pack;
            }
        }
    }
    for (rarity, cards, share) in [
        (Common, 10 + 7, 0.25),
        (Uncommon, 7 + 8, 0.25),
        (Rare, 59, 0.1),
        (Mythic, 18, 0.1),
    ] {
        let of_rarity = copies.iter().filter(|((other, _), _)| *other == rarity);
        let special: Vec<_> = of_rarity.filter(|(_, sums)| sums[1] > 0.0).collect();
        assert_eq!(special.len(), cards, "{rarity:?}");
        for ((_, name), [all, special]) in special {
            assert!((special / all - share).abs() < 0.001, "{name}: {special}");
            // 59 rares twice and 18 mythic rares once make 136 places.
            let places = match rarity {
                Rare => 2.0,
                Mythic => 1.0,
                _ => continue,
            };
            assert!((all * 136.0 / places - 1.0).abs() < 1e-9, "{name}: {all}");
        }
    }
}
