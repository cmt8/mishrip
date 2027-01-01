//! D-2603. See docs/rules-notes/d2603-equipment-power.md.
use card_model::{Keyword, describe::rules_text};
use engine_core::{
    GameConfig, ObjectId, PlayerId, layers::chars, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test River Staff";
const STAFF:&str="Name:Test River Staff
ManaCost:1
Types:Artifact Equipment
K:Equip:0
S:Mode$ CantAttach | ValidCard$ Card.Self | Target$ Creature.powerLT3 | Description$ Text.
S:Mode$ Continuous | AffectedDefined$ Equipped | Affected$ Creature | AddPower$ 3 | AddKeyword$ Trample | Description$ Text.
Oracle:This Equipment can be attached only to a creature with power 3 or greater.";
const BEAR: &str = "Name:Test River Bear\nManaCost:0\nTypes:Creature Bear\nPT:3/3\nOracle:";
const FOX: &str = "Name:Test River Fox\nManaCost:0\nTypes:Creature Fox\nPT:2/2\nOracle:";
const GROW: &str = "Name:Test River Strength\nManaCost:0\nTypes:Instant\nA:SP$ Pump | ValidTgts$ Creature | NumAtt$ +1 | NumDef$ +0\nOracle:Text.";
const LESS: &str = "Name:Test River Chill\nManaCost:0\nTypes:Instant\nA:SP$ Pump | ValidTgts$ Creature | NumAtt$ -1 | NumDef$ +0\nOracle:Text.";
const FADE: &str = "Name:Test River Fade\nManaCost:0\nTypes:Instant\nA:SP$ Pump | ValidTgts$ Creature | NumAtt$ -3 | NumDef$ +0\nOracle:Text.";

fn scene(staff: &str) -> (Script, ObjectId, ObjectId, ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(&[staff, BEAR, FOX, GROW, LESS, FADE], &[]),
        2603,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Island", 5);
    }
    let tool = sc.card(A, Battlefield, NAME);
    let bear = sc.card(A, Battlefield, "Test River Bear");
    let fox = sc.card(A, Battlefield, "Test River Fox");
    sc.cards(
        A,
        Hand,
        &["Test River Strength", "Test River Chill", "Test River Fade"],
    );
    (Script::new(sc.build()), tool, bear, fox)
}

#[test]
fn an_underpowered_target_is_legal_but_a_failed_move_leaves_the_old_host_equipped() {
    let (mut s, tool, bear, fox) = scene(STAFF);
    let text = rules_text(s.st.card_def(tool)).join(" ");
    assert!(
        text.contains("only to a creature with power 3 or greater"),
        "{text}"
    );
    s.activate(NAME).target_object(bear).pay().pass_all();
    assert_eq!(s.st.object(tool).attached_to, Some(bear));
    s.activate(NAME).target_object(fox).pay().pass_all();
    assert_eq!(s.st.object(tool).attached_to, Some(bear));
    assert!(chars(&s.st, bear).has(Keyword::Trample));
    assert!(!chars(&s.st, fox).has(Keyword::Trample));
}

#[test]
fn changes_in_response_count_before_the_bonus_and_survive_a_reload() {
    for increase in [true, false] {
        let (mut s, tool, bear, fox) = scene(STAFF);
        let (host, pump) = if increase {
            (fox, "Test River Strength")
        } else {
            (bear, "Test River Chill")
        };
        s.activate(NAME)
            .target_object(host)
            .pay()
            .cast(pump)
            .target_object(host)
            .pass_all();
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut saved] {
            assert_eq!(g.st.object(tool).attached_to, None);
            g.pass_all();
            assert_eq!(g.st.object(tool).attached_to, increase.then_some(host));
            assert_eq!(chars(&g.st, host).power, Some(if increase { 6 } else { 2 }));
        }
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
    }
}

#[test]
fn a_state_based_action_counts_the_bonus_until_the_final_power_is_too_low() {
    let (mut s, tool, bear, _) = scene(STAFF);
    s.activate(NAME).target_object(bear).pay().pass_all();
    s.cast("Test River Fade").target_object(bear).pass_all();
    assert_eq!(chars(&s.st, bear).power, Some(3));
    assert_eq!(s.st.object(tool).attached_to, Some(bear));
    s.cast("Test River Chill").target_object(bear).pass_all();
    assert_eq!(s.st.object(tool).attached_to, None);
    assert_eq!(s.st.object(tool).zone, Battlefield);
    assert_eq!(chars(&s.st, bear).power, Some(-1));
    assert!(!chars(&s.st, bear).has(Keyword::Trample));
}

#[test]
fn a_separate_attach_ability_observes_the_same_minimum_power() {
    let tool = STAFF.replace(
        "K:Equip:0",
        "A:AB$ Attach | Cost$ 0 | ValidTgts$ Creature | SpellDescription$ Text.",
    );
    let (mut s, tool, bear, fox) = scene(&tool);
    s.activate(NAME).target_object(fox).pay().pass_all();
    assert_eq!(s.st.object(tool).attached_to, None);
    s.activate(NAME).target_object(bear).pay().pass_all();
    assert_eq!(s.st.object(tool).attached_to, Some(bear));
}

#[test]
fn reject_unknown_conditions_non_equipment_and_mismatched_thresholds() {
    for (from, to) in [
        ("powerLT3", "powerLT2"),
        ("powerLT3", "powerLE3"),
        ("powerLT3", "powerLTX"),
        ("Artifact Equipment", "Artifact"),
        ("Card.Self", "Equipment.YouCtrl"),
        ("powerLT3", "powerLT3 | ActiveZones$ Graveyard"),
        ("powerLT3", "powerLT3 | Condition$ Threshold"),
        ("power 3 or greater", "power 3 or less"),
    ] {
        assert!(
            !forge_test_blockers(&STAFF.replace(from, to)).is_empty(),
            "{to}"
        );
    }
}
