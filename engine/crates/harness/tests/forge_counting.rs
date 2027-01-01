//! D-135. Counts over filtered permanents. See docs/rules-notes/d135-counting.md.
use card_model::CounterKind;
use engine_core::layers::chars;
use engine_core::testing::Scenario;
use engine_core::turn::Step;
use engine_core::zones::Zone;
use engine_core::{GameConfig, PlayerId};
use harness::script::Script;
use harness::{forge_test_blockers, forge_test_catalog};

const P: PlayerId = PlayerId(0);
const Q: PlayerId = PlayerId(1);
const R: PlayerId = PlayerId(2);
const GUIDE: &str = "Name:Test Guide\nManaCost:U\nTypes:Creature Elf Scout\nPT:1/2\nOracle:";
const RANGER: &str =
    "Name:Test Ranger\nManaCost:U G\nTypes:Artifact Creature Elf Ranger\nPT:3/4\nOracle:";
const BIRD: &str = "Name:Test Bird\nManaCost:2\nTypes:Creature Bird\nPT:0/2\nOracle:";

fn prayer(expr: &str) -> String {
    format!(
        "Name:Test Prayer\nManaCost:U\nTypes:Instant\n\
       A:SP$ GainLife | LifeAmount$ X | SpellDescription$ Text.\n\
       SVar:X:{expr}\nOracle:Text."
    )
}

fn scenario(cards: &[&str]) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(cards, &[]),
        135,
    );
    for p in [P, Q, R] {
        sc.library(p, "Forest", 12);
    }
    sc.turn(P, Step::PrecombatMain);
    sc.card(P, Zone::Battlefield, "Island");
    sc
}

fn check(expr: &str, expected: i32) {
    let spell = prayer(expr);
    let mut sc = scenario(&[&spell, GUIDE, RANGER, BIRD]);
    sc.card(P, Zone::Hand, "Test Prayer");
    sc.cards(
        P,
        Zone::Battlefield,
        &["Test Guide", "Test Guide", "Test Ranger", "Test Bird"],
    );
    sc.cards(Q, Zone::Battlefield, &["Test Guide", "Test Bird"]);
    sc.cards(
        R,
        Zone::Battlefield,
        &["Test Bird", "Test Ranger", "Test Bird"],
    );
    sc.cards(
        Q,
        Zone::Graveyard,
        &["Test Guide", "Test Guide", "Test Ranger"],
    );
    sc.cards(R, Zone::Graveyard, &["Test Bird"]);
    let mut s = Script::new(sc.build());
    s.cast("Test Prayer").pay().pass_all();
    assert_eq!(s.st.player(P).life, 40 + expected, "{expr}");
}

// CR 105.2, 201.2, 202.3, 205.2, 205.3m, 608.2h (2026-11-06).
#[test]
fn cr_608_2h_count_distinct_properties_and_totals() {
    for (property, n) in [
        ("DifferentCardPower", 3),
        ("DifferentCardToughness", 2),
        ("DifferentCardNames", 3),
        ("DifferentCardManaCost", 2),
        ("Colors", 2),
        ("CardTypes", 2),
        ("CreatureType", 4),
        ("CardManaCost", 6),
        ("CardToughness", 10),
    ] {
        check(&format!("Count$Valid Creature.YouCtrl${property}"), n);
    }
    check("Count$MostCardName Creature.YouCtrl", 2);
    check("Count$MostCardName Artifact.nonCreature+YouCtrl", 0);
    check("Count$Valid Creature.powerGE5+YouCtrl$Colors", 0);
}

// CR 102.2-3. Opponents have two and three creatures. Take the
// greatest count of one player. Including the caster changes the answer.
#[test]
fn cr_102_3_highest_for_one_opponent() {
    check("PlayerCountOpponents$HighestValid Creature.YouCtrl", 3);
    check("PlayerCountPlayers$HighestValid Creature.YouCtrl", 4);
    check("PlayerCountPlayers$HighestValidGraveyard Card.YouOwn", 3);
}

// CR 122.1. Sum the selected counters over the matching objects only.
#[test]
fn cr_122_1_counter_totals() {
    for (kind, expected) in [("P1P1", 3), ("P1P0", 2), ("ALL", 7)] {
        let spell = prayer(&format!("Count$Valid Creature.YouCtrl$CardCounters.{kind}"));
        let mut sc = scenario(&[&spell, GUIDE, RANGER, BIRD]);
        sc.card(P, Zone::Hand, "Test Prayer");
        let a = sc.card(P, Zone::Battlefield, "Test Guide");
        let b = sc.card(P, Zone::Battlefield, "Test Ranger");
        let c = sc.card(Q, Zone::Battlefield, "Test Bird");
        sc.counters(a, CounterKind::PlusOne, 2);
        sc.counters(a, CounterKind::stat(false, 1, 0).unwrap(), 2);
        sc.counters(b, CounterKind::PlusOne, 1);
        sc.counters(b, CounterKind::SHIELD, 2);
        sc.counters(c, CounterKind::PlusOne, 4);
        let mut s = Script::new(sc.build());
        s.cast("Test Prayer").pay().pass_all();
        assert_eq!(s.st.player(P).life, 40 + expected);
    }
}

fn count_static(expr: &str) -> String {
    format!(
        "Name:Test Pillar\nManaCost:U\nTypes:Creature Construct\nPT:1/1\n\
        S:Mode$ Continuous | AffectedDefined$ Self | AddPower$ X | Description$ Text.\n\
        SVar:X:{expr}\nOracle:Text."
    )
}

// CR 109.2, 611.3a. Recount the Elf cards in the graveyard as well as
// Elves on the battlefield, once each, excluding an opponent's cards.
#[test]
fn cr_611_3a_two_zones() {
    let pillar = count_static("Count$ValidBattlefield,Graveyard Elf.YouCtrl");
    let mut sc = scenario(&[&pillar, GUIDE, RANGER]);
    let id = sc.card(P, Zone::Battlefield, "Test Pillar");
    sc.card(P, Zone::Battlefield, "Test Guide");
    sc.card(P, Zone::Graveyard, "Test Ranger");
    sc.card(Q, Zone::Graveyard, "Test Guide");
    sc.card(Q, Zone::Battlefield, "Test Ranger");
    sc.card(P, Zone::Hand, "Test Guide");
    let mut s = Script::new(sc.build());
    assert_eq!(chars(&s.st, id).power, Some(3));
    s.cast("Test Guide").pay().pass_all();
    assert_eq!(chars(&s.st, id).power, Some(4));
    check("Count$ValidBattlefield,Graveyard Elf", 8);
}

#[test]
fn unsupported_counts_remain_blocked() {
    for expr in [
        "Count$Valid Creature.YouCtrl$DifferentMystery",
        "Count$MostCardName Land.Unknown",
        "Count$MostCardName Land.YouCtrl/Plus.1",
        "Count$Valid Creature.YouCtrl$CardCounters.P1P0P2",
        "Count$Valid Card.YouCtrl$DifferentCardPower",
        "PlayerCountOpponents$HighestValid Creature.OppCtrl",
        "Count$ValidBattlefield,Graveyard Creature.tapped+YouCtrl",
        "Count$ValidBattlefield,Library Elf.YouCtrl",
        "Count$ValidBattlefield,Graveyard Elf.YouCtrl$DifferentCardPower",
        "PlayerCountOpponents$HighestValid Creature.Unknown",
    ] {
        assert!(!forge_test_blockers(&prayer(expr)).is_empty(), "{expr}");
    }
    for expr in [
        "Count$Valid Creature.YouCtrl$DifferentCardPower",
        "Count$Valid Creature.YouCtrl$CardToughness",
        "Count$Valid Creature.powerGE3+YouCtrl$Colors",
    ] {
        assert!(
            !forge_test_blockers(&count_static(expr)).is_empty(),
            "{expr}"
        );
    }
}

// CR 107.1b. Power −1 and zero must not be merged before counting
// different powers or summing the power of multiple creatures.
#[test]
fn cr_107_1b_signed_powers() {
    let weak = "Name:Test Small\nManaCost:U\nTypes:Creature Fish\nPT:1/1\n\
        S:Mode$ Continuous | AffectedDefined$ Self | AddPower$ -2 | Description$ Text.\nOracle:Text.";
    for (property, expected) in [("DifferentCardPower", 3), ("CardPower", 2)] {
        let spell = prayer(&format!("Count$Valid Creature.YouCtrl${property}"));
        let mut sc = scenario(&[&spell, weak, RANGER, BIRD]);
        sc.card(P, Zone::Hand, "Test Prayer");
        sc.cards(
            P,
            Zone::Battlefield,
            &["Test Small", "Test Ranger", "Test Bird"],
        );
        let mut s = Script::new(sc.build());
        s.cast("Test Prayer").pay().pass_all();
        assert_eq!(s.st.player(P).life, 40 + expected, "{property}");
    }
}

// CR 604.3, 613.1d. A characteristic-defining ability counts an Elf
// card in a graveyard, including itself, and works in a hand too.
#[test]
fn cr_604_3_characteristic_in_each_zone() {
    let chorus = "Name:Test Chorus\nManaCost:U\nTypes:Creature Elf\nPT:*/*\n\
        S:Mode$ Continuous | CharacteristicDefining$ True | SetPower$ X | SetToughness$ X | Description$ Text.\n\
        SVar:X:Count$ValidBattlefield,Graveyard Elf\nOracle:Text.";
    let mut sc = scenario(&[chorus, GUIDE]);
    let g = sc.card(Q, Zone::Graveyard, "Test Chorus");
    let h = sc.card(P, Zone::Hand, "Test Chorus");
    sc.card(P, Zone::Battlefield, "Test Guide");
    let mut s = Script::new(sc.build());
    assert_eq!(chars(&s.st, g).power, Some(2));
    assert_eq!(chars(&s.st, h).power, Some(2));
    s.cast("Test Chorus").pay().pass_all();
    let id = s.find(P, Zone::Battlefield, "Test Chorus").unwrap();
    assert_eq!(chars(&s.st, id).toughness, Some(3));
    assert_eq!(chars(&s.st, g).power, Some(3));
}

// CR 201.2, 602.5. An activated ability checking lands with the same
// name ignores the opponent's lands. A third land unlocks the ability.
#[test]
fn cr_602_5_same_named_lands_activation() {
    use engine_core::OptionDesc;
    let map = "Name:Test Map\nManaCost:U\nTypes:Artifact\n\
        A:AB$ GainLife | Cost$ T | CheckSVar$ X | SVarCompare$ GE3 | LifeAmount$ 2 | SpellDescription$ Text.\n\
        SVar:X:Count$MostCardName Land.YouCtrl\nOracle:Text.";
    let mut sc = scenario(&[map]);
    let id = sc.card(P, Zone::Battlefield, "Test Map");
    sc.cards(P, Zone::Battlefield, &["Island", "Forest"]);
    sc.card(P, Zone::Hand, "Island");
    sc.card(Q, Zone::Battlefield, "Island");
    let mut s = Script::new(sc.build());
    assert!(!s.has(|_, o| matches!(o,OptionDesc::ActivateAbility {source,..} if *source==id)));
    s.pick("play land", |_, o| matches!(o, OptionDesc::PlayLand { .. }));
    s.activate("Test Map").pay().pass_all();
    assert_eq!(s.st.player(P).life, 42);
}

// CR 205.3m, 702.73a. A Changeling has every creature type.
#[test]
fn cr_702_73a_changeling_all_types() {
    let mimic = "Name:Test Mimic\nManaCost:U\nTypes:Creature Shapeshifter\nPT:1/1\nK:Changeling\nOracle:Changeling";
    let spell = prayer("Count$Valid Creature.YouCtrl$CreatureType");
    let mut sc = scenario(&[&spell, mimic, GUIDE]);
    sc.card(P, Zone::Hand, "Test Prayer");
    sc.cards(P, Zone::Battlefield, &["Test Mimic", "Test Guide"]);
    let mut s = Script::new(sc.build());
    s.cast("Test Prayer").pay().pass_all();
    assert_eq!(
        s.st.player(P).life,
        40 + card_model::CREATURE_TYPES.len() as i32
    );
}

fn watcher(left: &str, right: &str) -> String {
    format!(
        "Name:Test Sentry Tower\nManaCost:U\nTypes:Artifact\n\
        T:Mode$ ChangesZone | ValidCard$ Card.Self | Origin$ Any | Destination$ Battlefield | CheckSVar$ X | SVarCompare$ GTY | Execute$ Mark | TriggerDescription$ Text.\n\
        SVar:Mark:DB$ GainLife | LifeAmount$ 2\nSVar:X:{left}\nSVar:Y:{right}\nOracle:Text."
    )
}

// CR 603.4. Recheck after the trigger has gone on the stack. The
// opponents' combined creatures still exceed yours when each has one.
#[test]
fn cr_603_4_more_than_you() {
    let post = watcher(
        "PlayerCountOpponents$HighestValid Creature.YouCtrl",
        "Count$Valid Creature.YouCtrl",
    );
    let bounce = "Name:Test Bounce\nManaCost:U\nTypes:Instant\n\
        A:SP$ ChangeZone | ValidTgts$ Creature | Origin$ Battlefield | Destination$ Hand | SpellDescription$ Text.\nOracle:Text.";
    let mut sc = scenario(&[&post, bounce, GUIDE]);
    sc.cards(P, Zone::Battlefield, &["Island", "Test Guide"]);
    sc.cards(P, Zone::Hand, &["Test Sentry Tower", "Test Bounce"]);
    let foe = sc.card(Q, Zone::Battlefield, "Test Guide");
    sc.card(Q, Zone::Battlefield, "Test Guide");
    sc.card(R, Zone::Battlefield, "Test Guide");
    let mut s = Script::new(sc.build());
    s.cast("Test Sentry Tower").pay().pass_all();
    assert_eq!(s.st.stack.len(), 1);
    s.cast("Test Bounce")
        .target_object(foe)
        .pay()
        .pass_all()
        .pass_all();
    assert_eq!(s.st.player(P).life, 40);
    assert!(s.st.stack.is_empty());
    for right in [
        "Count$Valid Land.YouCtrl",
        "Count$Valid Creature.OppCtrl",
        "Count$YourLifeTotal",
    ] {
        let blocked = watcher("PlayerCountOpponents$HighestValid Creature.YouCtrl", right);
        assert!(
            forge_test_blockers(&blocked)
                .iter()
                .any(|b| b == "condition:compare")
        );
    }
}

#[test]
fn cr_102_3_more_life() {
    let post = watcher(
        "PlayerCountOpponents$HighestLifeTotal",
        "Count$YourLifeTotal",
    );
    for higher in [true, false] {
        let mut sc = scenario(&[&post]);
        sc.life(R, if higher { 41 } else { 39 });
        sc.card(P, Zone::Hand, "Test Sentry Tower");
        let mut s = Script::new(sc.build());
        s.cast("Test Sentry Tower").pay().pass_all();
        assert_eq!(s.st.stack.len(), usize::from(higher));
        if higher {
            s.pass_all();
            assert_eq!(s.st.player(P).life, 42);
        }
    }
}

// CR 613.1, 613.4c. Count the colors of the permanents on the
// battlefield, even when other zones enter the layered view.
#[test]
fn cr_613_4c_count_colors_while_setting_power() {
    let pillar = count_static("Count$Valid Permanent.YouCtrl$Colors");
    let walk = "Name:Test Record\nManaCost:U\nTypes:Enchantment\n\
        S:Mode$ Continuous | Affected$ Creature.YouOwn | AffectedZone$ Graveyard | AddType$ Artifact | Description$ Text.\nOracle:Text.";
    let ember = "Name:Test Ember\nManaCost:R\nTypes:Creature Elemental\nPT:1/1\nOracle:";
    let mut sc = scenario(&[&pillar, walk, ember, RANGER]);
    let p = sc.card(P, Zone::Battlefield, "Test Pillar");
    sc.cards(P, Zone::Battlefield, &["Test Record", "Forest"]);
    sc.card(P, Zone::Graveyard, "Test Ember");
    sc.card(Q, Zone::Battlefield, "Test Ember");
    sc.card(P, Zone::Hand, "Test Ranger");
    let mut s = Script::new(sc.build());
    assert_eq!(chars(&s.st, p).power, Some(2));
    s.cast("Test Ranger").pay().pass_all();
    assert_eq!(chars(&s.st, p).power, Some(3));
}

// D-632. Independent filters are added. Their intersection counts twice.
#[test]
fn add_two_counts_with_overlapping_filters_or_different_zones() {
    check(
        "Count$Valid Creature.YouCtrl/Plus.Y\nSVar:Y:Count$Valid Artifact.YouCtrl",
        5,
    );
    check(
        "Count$Valid Creature/Plus.Y\nSVar:Y:Count$Valid Artifact",
        11,
    );
    check(
        "Count$ValidGraveyard Elf/Plus.Metal\nSVar:Metal:Count$ValidGraveyard Artifact",
        4,
    );
    check(
        "Count$Valid Bird.YouCtrl/Plus.Y\nSVar:Y:Count$ValidGraveyard Elf.YouOwn",
        1,
    );
}
#[test]
fn land_bonus_counts_your_lands_and_land_cards_in_your_graveyard() {
    let pillar = count_static(
        "Count$Valid Land.YouCtrl/Plus.Other\nSVar:Other:Count$ValidGraveyard Land.YouOwn",
    );
    let mut sc = scenario(&[&pillar]);
    let id = sc.card(P, Zone::Battlefield, "Test Pillar");
    sc.cards(P, Zone::Graveyard, &["Island", "Swamp"]);
    sc.card(P, Zone::Hand, "Forest");
    sc.card(Q, Zone::Battlefield, "Forest");
    sc.card(Q, Zone::Graveyard, "Forest");
    let mut s = Script::new(sc.build());
    assert_eq!(chars(&s.st, id).power, Some(4));
    s.pick("play a land", |_, o| {
        matches!(o, engine_core::OptionDesc::PlayLand { .. })
    });
    assert_eq!(chars(&s.st, id).power, Some(5));
}
#[test]
fn reject_cyclic_counts_more_terms_and_a_recursive_power_check() {
    for b in [
        "Count$Valid Elf/Plus.X",
        "Count$Valid Elf/Plus.2",
        "Count$Valid Elf.Unknown",
        "Count$Valid Creature.powerGE2",
        "Count$ValidHand Card.YouOwn",
        "Count$YourLifeTotal",
    ] {
        let script = count_static(&format!("Count$Valid Land.YouCtrl/Plus.B\nSVar:B:{b}"));
        assert!(!forge_test_blockers(&script).is_empty(), "compiled {b}");
    }
}

// D-250 and D-632. CR 709.4. A union of card types counts a split
// card once, unlike the sum of two independent counts.
#[test]
fn a_graveyard_union_counts_both_halves_as_one_card() {
    let split = "Name:Test Amber\nManaCost:2\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 2 | SpellDescription$ Text.\nAlternateMode:Split\nOracle:Text.\n\nALTERNATE\n\nName:Test Ochre\nManaCost:3\nTypes:Sorcery\nA:SP$ GainLife | LifeAmount$ 4 | SpellDescription$ Text.\nOracle:Text.";
    for (expr, power) in [
        ("Count$ValidGraveyard Instant.YouOwn,Sorcery.YouOwn", 2),
        (
            "Count$ValidGraveyard Instant.YouOwn/Plus.Y\nSVar:Y:Count$ValidGraveyard Sorcery.YouOwn",
            3,
        ),
    ] {
        let pillar = count_static(expr);
        let mut sc = scenario(&[&pillar, split]);
        let id = sc.card(P, Zone::Battlefield, "Test Pillar");
        for owner in [P, Q] {
            sc.card(owner, Zone::Graveyard, "Test Amber // Test Ochre");
        }
        assert_eq!(chars(&sc.build(), id).power, Some(power));
    }
}
