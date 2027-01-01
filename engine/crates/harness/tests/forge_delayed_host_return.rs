//! D-1597. CR 400.7, 603.6c, 603.7c, 603.10a (2026-11-06).
//! See docs/rules-notes/d1597-delayed-host-return.md.
use card_model::describe::rules_text;
use engine_core::{
    GameConfig, ObjectId, PlayerId,
    layers::controller_of,
    testing::Scenario,
    turn::Step,
    zones::Zone::{Battlefield, Exile, Graveyard, Hand},
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const GEAR: &str = "Name:Test Charm Belt\nManaCost:0\nTypes:Artifact Equipment\nK:Equip:2\n\
 S:Mode$ Continuous | AffectedDefined$ Equipped | Affected$ Creature | AddKeyword$ Lifelink | Description$ Text.\n\
 T:Mode$ ChangesZone | ValidCard$ Card.AttachedBy | Origin$ Battlefield | Destination$ Graveyard | Execute$ Wait | TriggerDescription$ Text.\n\
 SVar:Wait:DB$ DelayedTrigger | Mode$ Phase | Phase$ End of Turn | RememberObjects$ TriggeredCard | Execute$ Back | TriggerDescription$ Text.\n\
 SVar:Back:DB$ ChangeZone | Origin$ Graveyard | Destination$ Battlefield | Defined$ DelayTriggerRememberedLKI\nOracle:Text.";
const BIRD: &str = "Name:Test Rook\nManaCost:1\nTypes:Creature Bird\nPT:2/2\nOracle:";
const CUT: &str = "Name:Test Cut\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Permanent | SpellDescription$ Text.\nOracle:Text.";
const AWAY: &str = "Name:Test Away\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Battlefield | Destination$ Exile | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const AGAIN: &str = "Name:Test Rook Recall\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Graveyard | Destination$ Battlefield | ValidTgts$ Creature.YouOwn | SpellDescription$ Text.\nOracle:Text.";
fn setup(player: PlayerId) -> (Script, ObjectId, ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[GEAR, BIRD, CUT, AWAY, AGAIN], &[]),
        1597,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 10);
    }
    sc.turn(A, Step::PostcombatMain);
    let bird = sc.card(player, Battlefield, "Test Rook");
    let gear = sc.card(A, Battlefield, "Test Charm Belt");
    sc.attach(gear, bird);
    sc.cards(
        A,
        Hand,
        &["Test Cut", "Test Cut", "Test Away", "Test Rook Recall"],
    );
    let s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(gear)).join(" ");
    assert!(
        text.contains("equipped creature") && text.contains("next end step"),
        "{text}"
    );
    (s, bird, gear)
}
fn destroy(s: &mut Script, id: ObjectId) {
    s.cast("Test Cut").target_object(id).pass_all();
}
#[test]
fn host_and_equipment_can_both_leave_before_the_return_is_scheduled() {
    let (mut s, bird, gear) = setup(B);
    destroy(&mut s, bird);
    assert_eq!(s.st.stack.len(), 1);
    destroy(&mut s, gear);
    s.pass_all();
    assert_eq!(s.st.delayed.len(), 1);
    let dead = s.find(B, Graveyard, "Test Rook").unwrap();
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.pass_all();
        assert_eq!(g.st.turn.step, Step::End);
        assert_eq!(g.st.stack.len(), 1);
        g.pass_all();
        let back = g.find(B, Battlefield, "Test Rook").unwrap();
        assert_ne!(dead, back);
        assert_eq!(controller_of(&g.st, back), B);
        assert!(g.find(A, Graveyard, "Test Charm Belt").is_some());
        assert!(g.st.delayed.is_empty());
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
#[test]
fn a_second_death_is_a_different_graveyard_object() {
    let (mut s, bird, _) = setup(A);
    destroy(&mut s, bird);
    s.pass_all();
    let dead = s.find(A, Graveyard, "Test Rook").unwrap();
    s.cast("Test Rook Recall").target_object(dead).pass_all();
    let new = s.find(A, Battlefield, "Test Rook").unwrap();
    destroy(&mut s, new);
    let again = s.find(A, Graveyard, "Test Rook").unwrap();
    assert_ne!(dead, again);
    s.pass_all();
    assert_eq!(s.st.turn.step, Step::End);
    if !s.st.stack.is_empty() {
        s.pass_all();
    }
    assert_eq!(s.find(A, Graveyard, "Test Rook"), Some(again));
}
#[test]
fn no_death_no_return() {
    let (mut s, bird, _) = setup(A);
    s.cast("Test Away")
        .target_object(bird)
        .pass_all()
        .pass_all();
    assert_eq!(s.st.turn.step, Step::End);
    assert!(s.st.stack.is_empty() && s.st.delayed.is_empty());
    assert!(s.find(A, Exile, "Test Rook").is_some());
}
#[test]
fn refuse_an_unrelated_death_different_object_or_different_return() {
    for bad in [
        GEAR.replace("Card.AttachedBy", "Creature"),
        GEAR.replace("Destination$ Graveyard", "Destination$ Exile"),
        GEAR.replace("DelayTriggerRememberedLKI", "TriggeredCard"),
        GEAR.replace("Destination$ Battlefield", "Destination$ Hand"),
        GEAR.replace(
            "Destination$ Battlefield",
            "Destination$ Battlefield | GainControl$ True",
        ),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "compiled {bad}");
    }
}
