//! D-392. See docs/rules-notes/d392-affected-counts.md.
use card_model::{CounterKind, CounterName, describe::rules_text};
use engine_core::{
    GameConfig, GameState, ObjectId, PlayerId, layers::chars, testing::Scenario, turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const FOX: &str = "Name:Test Trackrunner\nManaCost:0\nTypes:Creature Fox Scout\nPT:2/2\nOracle:";
const OWL: &str = "Name:Test Owl\nManaCost:W W WU\nTypes:Creature Bird\nPT:2/2\nOracle:";
const MIMIC: &str = "Name:Test Facet\nManaCost:0\nTypes:Creature Shapeshifter\nPT:2/2\nK:Changeling\nOracle:Changeling";
const FOOD: &str = "Name:Test Toast\nManaCost:0\nTypes:Artifact Creature Food\nPT:2/2\nOracle:";
const SEND: &str = "Name:Test Relieve\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Battlefield | Destination$ Hand | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const PAIR: &str = "Valid Creature.sharesCreatureTypeWith+Other";
const NAME: &str = "Test Gathering";
fn bonus(expr: &str) -> String {
    format!(
        "Name:{NAME}\nManaCost:0\nTypes:Artifact\nS:Mode$ Continuous | Affected$ Creature | AddPower$ AffectedX | AddToughness$ AffectedX | Description$ Text.\nSVar:AffectedX:Count${expr}\nOracle:Text."
    )
}
fn scene(cards: &[&str]) -> Scenario {
    let mut catalog = vec![FOX, OWL, MIMIC, FOOD, SEND];
    catalog.extend_from_slice(cards);
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&catalog, &[]),
        392,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    sc.turn(A, Step::PrecombatMain);
    sc.card(A, Hand, "Test Relieve");
    sc
}
fn stats(st: &GameState, id: ObjectId) -> (i32, i32) {
    let c = chars(st, id);
    (c.power.unwrap(), c.toughness.unwrap())
}

#[test]
fn cr_205_3m_each_other_creature_counts_once_even_for_multiple_shared_types() {
    let mut sc = scene(&[&bonus(PAIR)]);
    let source = sc.card(A, Battlefield, NAME);
    let a = sc.card(A, Battlefield, "Test Trackrunner");
    let b = sc.card(B, Battlefield, "Test Trackrunner");
    let c = sc.card(B, Battlefield, "Test Owl");
    let d = sc.card(A, Battlefield, "Test Facet");
    let e = sc.card(A, Battlefield, "Test Toast");
    let f = sc.card(B, Battlefield, "Test Toast");
    let mut s = Script::new(sc.build());
    assert_eq!(
        rules_text(s.st.card_def(source))[0],
        "Each creature gets +1/+1 for each other creature that shares a creature type with it."
    );
    for (id, n) in [(a, 4), (b, 4), (c, 3), (d, 5), (e, 2), (f, 2)] {
        assert_eq!(stats(&s.st, id), (n, n));
    }
    s.cast("Test Relieve").target_object(d).pay();
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for game in [&mut s, &mut saved] {
        game.pass_all();
        assert_eq!(stats(&game.st, a), (3, 3));
        assert_eq!(stats(&game.st, c), (2, 2));
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}

#[test]
fn cr_109_5_count_peers_controlled_by_the_equipment_controller() {
    let banner = bonus(&format!("{PAIR}+YouCtrl/Times.2"))
        .replace("Types:Artifact", "Types:Artifact Equipment\nK:Equip:1")
        .replace(
            "Affected$ Creature",
            "AffectedDefined$ Equipped | Affected$ Creature",
        );
    let mut sc = scene(&[&banner]);
    let source = sc.card(A, Battlefield, NAME);
    let bearer = sc.card(B, Battlefield, "Test Trackrunner");
    sc.card(B, Battlefield, "Test Trackrunner");
    let peer = sc.card(A, Battlefield, "Test Trackrunner");
    sc.card(A, Battlefield, "Test Facet");
    sc.attach(source, bearer);
    let mut s = Script::new(sc.build());
    assert_eq!(stats(&s.st, bearer), (6, 6));
    assert_eq!(stats(&s.st, peer), (2, 2));
    s.cast("Test Relieve").target_object(peer).pay().pass_all();
    assert_eq!(stats(&s.st, bearer), (4, 4));
}

#[test]
fn cr_122_1a_a_modifier_for_counters_is_additional_to_their_own_bonus() {
    let mut sc = scene(&[&bonus("CardCounters.P1P1")]);
    let source = sc.card(A, Battlefield, NAME);
    let a = sc.card(A, Battlefield, "Test Trackrunner");
    let b = sc.card(A, Battlefield, "Test Owl");
    sc.counters(a, CounterKind::PlusOne, 2);
    sc.counters(source, CounterKind::PlusOne, 4);
    let st = sc.build();
    assert_eq!(stats(&st, a), (6, 6));
    assert_eq!(stats(&st, b), (2, 2));
}

#[test]
fn cr_613_4c_a_negative_modifier_updates_after_each_counter_and_can_kill() {
    let shrink = bonus("CardCounters.SLIME")
        .replace("Affected$ Creature", "Affected$ Creature.YouDontCtrl")
        .replace("$ AffectedX", "$ -AffectedX");
    let put = "Name:Test Mud\nManaCost:0\nTypes:Instant\nA:SP$ PutCounter | ValidTgts$ Creature | CounterType$ SLIME | CounterNum$ 1 | SpellDescription$ Text.\nOracle:Text.";
    let mut sc = scene(&[&shrink, put]);
    sc.card(A, Battlefield, NAME);
    let a = sc.card(A, Battlefield, "Test Trackrunner");
    let b = sc.card(B, Battlefield, "Test Owl");
    let mud = CounterKind::Named(CounterName::new("slime").unwrap());
    sc.counters(a, mud, 1);
    sc.counters(b, mud, 1);
    sc.card(A, Hand, "Test Mud");
    let mut s = Script::new(sc.build());
    assert_eq!(stats(&s.st, a), (2, 2));
    assert_eq!(stats(&s.st, b), (1, 1));
    s.cast("Test Mud").target_object(b).pay().pass_all();
    assert!(s.find(B, Graveyard, "Test Owl").is_some());
}

#[test]
fn cr_105_2_distinguish_colors_from_symbols_in_a_mana_cost() {
    for (expr, n) in [("CardNumColors", 4), ("ChromaSource.White", 5)] {
        let mut sc = scene(&[&bonus(expr).replace(" | AddToughness$ AffectedX", "")]);
        sc.card(A, Battlefield, NAME);
        let a = sc.card(A, Battlefield, "Test Trackrunner");
        let b = sc.card(B, Battlefield, "Test Owl");
        let st = sc.build();
        assert_eq!(stats(&st, a), (2, 2));
        assert_eq!(stats(&st, b), (n, 2));
    }
}

#[test]
fn equipment_on_one_creature_never_counts_for_another() {
    let gear = "Name:Test Shoe\nManaCost:0\nTypes:Artifact Equipment\nK:Equip:1\nOracle:Equip {1}";
    let mut sc = scene(&[&bonus("Valid Equipment.Attached/Times.2"), gear]);
    sc.card(A, Battlefield, NAME);
    let a = sc.card(A, Battlefield, "Test Trackrunner");
    let b = sc.card(A, Battlefield, "Test Owl");
    for owner in [A, B] {
        let id = sc.card(owner, Battlefield, "Test Shoe");
        sc.attach(id, a);
    }
    let st = sc.build();
    assert_eq!(stats(&st, a), (6, 6));
    assert_eq!(stats(&st, b), (2, 2));
}
#[test]
fn other_creatures_with_the_same_name_or_legendary_supertype() {
    let first = "Name:Test Ranger\nManaCost:0\nTypes:Legendary Creature Fox Scout\nPT:2/2\nOracle:";
    let second = first.replace("Ranger", "Speaker");
    for (expr, n, m) in [
        ("Valid Creature.Other+sharesNameWith+YouCtrl", 3, 2),
        ("Valid Creature.Legendary+Other+YouCtrl", 4, 3),
    ] {
        let mut sc = scene(&[&bonus(expr), first, &second]);
        sc.card(A, Battlefield, NAME);
        let a = sc.card(A, Battlefield, "Test Trackrunner");
        sc.card(A, Battlefield, "Test Trackrunner");
        sc.card(B, Battlefield, "Test Trackrunner");
        let b = sc.card(A, Battlefield, "Test Ranger");
        sc.card(A, Battlefield, "Test Speaker");
        sc.card(B, Battlefield, "Test Ranger");
        let st = sc.build();
        assert_eq!(stats(&st, a), (n, n));
        assert_eq!(stats(&st, b), (m, m));
    }
}
#[test]
fn unrelated_expressions_and_power_dependent_counts_stay_blocked() {
    for bad in [
        bonus("CardPower"),
        bonus("Valid Creature.powerGE2"),
        bonus("CardCounters.ANY"),
        bonus("CardNumColors/Times.N"),
        bonus(PAIR).replace("AddPower$ AffectedX", "AddPower$ 2"),
        bonus(PAIR).replace(
            "Affected$ Creature",
            "Affected$ Creature | AffectedZone$ Graveyard",
        ),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
