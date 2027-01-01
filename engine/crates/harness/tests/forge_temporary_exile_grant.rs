//! D-2188. See docs/rules-notes/d2188-temporary-exile-grant.md.
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, testing::Scenario, turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const GUIDE: &str = "Name:Test Mist Guide\nManaCost:0\nTypes:Creature Fox\nPT:1/3\n\
 S:Mode$ Continuous | Affected$ Creature.Fox+YouCtrl | AddTrigger$ Hide | Description$ Text.\n\
 SVar:Hide:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | OptionalDecider$ You | ValidCard$ Card.Self | Execute$ Hold | TriggerDescription$ Text.\n\
 SVar:Hold:DB$ ChangeZone | Origin$ Battlefield | Destination$ Exile | ValidTgts$ Creature.OppCtrl | ConditionPresent$ Card.Self | Duration$ UntilHostLeavesPlay\nOracle:Text.";
const FOX: &str = "Name:Test Mist Fox\nManaCost:0\nTypes:Creature Fox\nPT:2/2\nOracle:";
const LEAVE: &str = "Name:Test Mist Out\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Battlefield | Destination$ Hand | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
fn scene() -> (Script, ObjectId, ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::free_for_all(2),
        forge_test_catalog(&[GUIDE, FOX, LEAVE], &[]),
        2188,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 5);
    }
    sc.card(A, Battlefield, "Test Mist Guide");
    let victim = sc.card(B, Battlefield, "Test Mist Fox");
    sc.cards(
        A,
        Hand,
        &["Test Mist Fox", "Test Mist Out", "Test Mist Out"],
    );
    let mut s = Script::new(sc.build());
    s.cast("Test Mist Fox").pass_all().target_object(victim);
    let entrant = s.find(A, Battlefield, "Test Mist Fox").unwrap();
    (s, entrant, victim)
}
#[test]
fn cr_610_3_the_entrant_holds_the_card_after_the_grant_ends() {
    let (mut s, entrant, _) = scene();
    s.pass_all().pick("exile", |_, o| *o == OptionDesc::Accept);
    let hidden = s.find(B, Exile, "Test Mist Fox").unwrap();
    s.cast("Test Mist Out").target("Test Mist Guide").pass_all();
    assert!(s.st.still_there(hidden));
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    saved
        .cast("Test Mist Out")
        .target_object(entrant)
        .pass_all();
    assert!(saved.st.stack.is_empty() && saved.st.zones.exile.is_empty());
    assert!(saved.find(B, Battlefield, "Test Mist Fox").is_some());
}
#[test]
fn cr_610_3a_decline_or_early_departure_prevents_exile() {
    for leave in [false, true] {
        let (mut s, entrant, victim) = scene();
        if leave {
            s.cast("Test Mist Out").target_object(entrant).pass_all();
        }
        s.pass_all();
        if s.kind() == ChoiceKind::MayAbility {
            s.pick("decision", |_, o| {
                *o == if leave {
                    OptionDesc::Accept
                } else {
                    OptionDesc::Decline
                }
            });
        }
        assert!(s.st.still_there(victim) && s.st.zones.exile.is_empty());
    }
}
#[test]
fn decline_unknown_duration_and_conditions() {
    for card in [
        GUIDE.replace("UntilHostLeavesPlay", "EndOfTurn"),
        GUIDE.replace(
            "ConditionPresent$ Card.Self",
            "ConditionPresent$ Card.Self | ConditionCompare$ GE2",
        ),
    ] {
        assert!(!forge_test_blockers(&card).is_empty(), "{card}");
    }
}
