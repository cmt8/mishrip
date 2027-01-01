//! D-1021. Select the parent target once, test its types on resolution.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    GameConfig, OptionDesc, PlayerId, stack::Target, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test First Bell";
const BELL:&str="Name:Test First Bell
ManaCost:1
Types:Artifact
A:AB$ Pump | Cost$ T | ValidTgts$ Card.IsCommander+ThisTurnEntered | SubAbility$ Boost | SpellDescription$ Text.
SVar:Boost:DB$ PutCounter | Defined$ ParentTarget | CounterType$ P1P1 | CounterNum$ 2 | ConditionDefined$ ParentTarget | ConditionPresent$ Creature | ConditionCompare$ GE1 | SubAbility$ Trust
SVar:Trust:DB$ PutCounter | Defined$ ParentTarget | CounterType$ LOYALTY | CounterNum$ 3 | ConditionDefined$ ParentTarget | ConditionPresent$ Planeswalker | ConditionCompare$ GE1
Oracle:Text.";
const OX: &str = "Name:Test Ox\nManaCost:0\nTypes:Legendary Creature Ox\nPT:1/1\nOracle:";
const STONE: &str = "Name:Test Stone\nManaCost:0\nTypes:Legendary Artifact\nOracle:";
const WALKER: &str =
    "Name:Test Wanderer\nManaCost:0\nTypes:Legendary Planeswalker Ajani\nLoyalty:4\nOracle:";
const BOTH: &str = "Name:Test Cat King\nManaCost:0\nTypes:Legendary Planeswalker Creature Ajani Cat\nPT:3/3\nLoyalty:4\nOracle:";
const WAKE: &str = "Name:Test Dawn\nManaCost:0\nTypes:Instant\nA:SP$ Animate | ValidTgts$ Artifact | Types$ Creature | Power$ 2 | Toughness$ 2 | SpellDescription$ Text.\nOracle:Text.";
fn scene(active: PlayerId) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[BELL, OX, STONE, WALKER, BOTH, WAKE], &[]),
        1021,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    sc.turn(active, Step::PrecombatMain);
    sc.card(A, Battlefield, NAME);
    sc
}
#[test]
fn the_two_type_tests_are_independent() {
    for (name, plus, loyalty) in [
        ("Test Ox", 2, 0),
        ("Test Wanderer", 0, 7),
        ("Test Cat King", 2, 7),
        ("Test Stone", 0, 0),
    ] {
        let mut sc = scene(A);
        sc.commander(A, Command, name);
        let mut s = Script::new(sc.build());
        s.cast(name).pass_all();
        let id = s.find(A, Battlefield, name).unwrap();
        s.activate(NAME).target_object(id).pass_all();
        assert_eq!(s.st.object(id).counters_of(CounterKind::PlusOne), plus);
        assert_eq!(s.st.object(id).counters_of(CounterKind::LOYALTY), loyalty);
    }
}
#[test]
fn a_new_noncreature_can_be_animated_in_response() {
    let mut sc = scene(A);
    sc.commander(A, Hand, "Test Stone");
    sc.card(A, Hand, "Test Dawn");
    let mut s = Script::new(sc.build());
    s.cast("Test Stone").pass_all();
    let id = s.find(A, Battlefield, "Test Stone").unwrap();
    s.activate(NAME)
        .target_object(id)
        .cast("Test Dawn")
        .target_object(id)
        .pass_all()
        .pass_all();
    assert_eq!(s.st.object(id).counters_of(CounterKind::PlusOne), 2);
}
#[test]
fn a_new_opposing_commander_qualifies_but_an_older_one_and_an_ordinary_entrant_do_not() {
    let mut sc = scene(B);
    sc.commander(A, Battlefield, "Test Ox");
    sc.commander(B, Hand, "Test Ox");
    sc.card(B, Hand, "Test Stone");
    let mut s = Script::new(sc.build());
    let words = rules_text(s.st.card_def(s.find(A, Battlefield, NAME).unwrap())).join(" ");
    assert!(
        words.contains("commander") && words.contains("entered this turn"),
        "{words}"
    );
    s.cast("Test Stone").pass_all().cast("Test Ox").pass();
    assert!(!s.has(|_, o| matches!(o, OptionDesc::ActivateAbility { .. })));
    s.pass().pass();
    let id = s.find(B, Battlefield, "Test Ox").unwrap();
    s.activate(NAME);
    assert_eq!(
        s.options(),
        [OptionDesc::Target {
            target: Target::Object(id)
        }]
    );
    s.target_object(id).pass_all();
    assert_eq!(s.st.object(id).counters_of(CounterKind::PlusOne), 2);
}
#[test]
fn a_bare_target_must_be_used_and_cannot_stand_for_a_group() {
    for bad in [
        BELL.replace("Defined$ ParentTarget", "Defined$ Self"),
        BELL.replace("ValidTgts$ Card", "TargetMax$ 2 | ValidTgts$ Card"),
        BELL.replace(
            "ConditionDefined$ ParentTarget",
            "ConditionDefined$ Unknown",
        ),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
