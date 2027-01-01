//! D-1704. See docs/rules-notes/d1704-equipment-condition.md.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{GameConfig, ObjectId, PlayerId, testing::Scenario, turn::Step, zones::Zone::*};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const COIL: &str = "Name:Test Amber Coil\nManaCost:1\nTypes:Artifact Equipment\n\
A:AB$ Attach | Cost$ 0 | ValidTgts$ Creature.YouCtrl | SpellDescription$ Text.\n\
T:Mode$ Phase | Phase$ Upkeep | ValidPlayer$ You | TriggerZones$ Battlefield | Execute$ Add | TriggerDescription$ Text.\n\
SVar:Add:DB$ PutCounter | ConditionDefined$ Equipped | ConditionPresent$ Creature.Green | ConditionCompare$ EQ1 | Defined$ Equipped | CounterType$ P1P1 | CounterNum$ 1\nOracle:Text.";
const TOAD: &str =
    "Name:Test Marsh Toad\nManaCost:1 G R\nTypes:Creature Frog\nPT:2/3\nOracle:Text.";
const BIRD: &str = "Name:Test White Dove\nManaCost:W\nTypes:Creature Bird\nPT:1/2\nOracle:Text.";
const REMOVE: &str = "Name:Test Wet Ice\nManaCost:0\nTypes:Instant\n\
A:SP$ Destroy | ValidTgts$ Permanent | SpellDescription$ Text.\nOracle:Text.";

fn setup(start: Option<usize>) -> (Script, ObjectId, [ObjectId; 2]) {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[COIL, TOAD, BIRD, REMOVE], &[]),
        1704,
    );
    sc.turn(B, Step::End);
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    sc.card(A, Hand, "Test Wet Ice");
    let coil = sc.card(A, Battlefield, "Test Amber Coil");
    let creatures = [
        sc.card(A, Battlefield, "Test Marsh Toad"),
        sc.card(A, Battlefield, "Test White Dove"),
    ];
    if let Some(i) = start {
        sc.attach(coil, creatures[i]);
    }
    let mut s = Script::new(sc.build());
    s.pass_all();
    assert_eq!(s.st.turn.step, Step::Upkeep);
    assert_eq!(s.st.stack.len(), 1);
    assert!(s.st.stack[0].targets.iter().all(Vec::is_empty));
    (s, coil, creatures)
}

#[test]
fn triggers_even_when_unattached_and_checks_color_on_resolution() {
    for start in [None, Some(0), Some(1)] {
        let (mut s, coil, [green, white]) = setup(start);
        let text = rules_text(s.st.card_def(coil)).join(" ");
        assert!(
            text.contains("on equipped creature if it's a green creature"),
            "{text}"
        );
        s.pass_all();
        assert_eq!(
            s.st.object(green).counters_of(CounterKind::PlusOne),
            u32::from(start == Some(0))
        );
        assert_eq!(s.st.object(white).counters_of(CounterKind::PlusOne), 0);
    }
}

#[test]
fn reattachment_and_source_departure_use_the_latest_host() {
    for destination in [0, 1] {
        let (mut s, coil, creatures) = setup(Some(1 - destination));
        s.activate("Test Amber Coil")
            .target_object(creatures[destination])
            .pay()
            .pass_all();
        s.cast("Test Wet Ice").target_object(coil).pay().pass_all();
        assert!(s.find(A, Graveyard, "Test Amber Coil").is_some());
        s.st = load_json(&save_json(&s.st)).unwrap();
        s.pass_all();
        assert_eq!(
            s.st.object(creatures[0]).counters_of(CounterKind::PlusOne),
            u32::from(destination == 0)
        );
        assert_eq!(
            s.st.object(creatures[1]).counters_of(CounterKind::PlusOne),
            0
        );
    }
}

#[test]
fn a_missing_creature_does_not_receive_counters() {
    let (mut s, coil, [green, _]) = setup(Some(0));
    s.cast("Test Wet Ice").target_object(green).pay().pass_all();
    assert_eq!(s.st.object(coil).attached_to, None);
    s.pass_all();
    let gone = s.find(A, Graveyard, "Test Marsh Toad").unwrap();
    assert_eq!(s.st.object(gone).counters_of(CounterKind::PlusOne), 0);
}

#[test]
fn requires_the_same_equipped_creature_and_a_positive_color_test() {
    for color in ["White", "Blue", "Black", "Red", "Green"] {
        assert!(
            forge_test_blockers(&COIL.replace("Green", color)).is_empty(),
            "{color}"
        );
    }
    for (from, to) in [
        ("ConditionDefined$ Equipped", "ConditionDefined$ Enchanted"),
        ("Creature.Green", "Creature.YouCtrl"),
        ("EQ1", "EQ0"),
        ("EQ1", "GE2"),
        ("| Defined$ Equipped", "| Defined$ Self"),
    ] {
        assert!(
            !forge_test_blockers(&COIL.replace(from, to)).is_empty(),
            "{from}"
        );
    }
}
