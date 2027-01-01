//! D-1662. A permanent's previous controller sees the loss of control.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, PlayerId, Response, layers::controller_of,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Far Skipper";
const SKIPPER: &str = "Name:Test Far Skipper\nManaCost:2\nTypes:Creature Bird\nPT:2/2\n\
 T:Mode$ ChangesZone | ValidCard$ Card.Self | Origin$ Battlefield | Destination$ Any | Execute$ Bonus | TriggerDescription$ Text.\n\
 T:Mode$ ChangesController | ValidCard$ Card.Self | TriggerController$ TriggeredOriginalController | Execute$ Bonus | Secondary$ True | TriggerZones$ Battlefield | TriggerDescription$ Text.\n\
 SVar:Bonus:DB$ Draw | NumCards$ 2\nOracle:When you lose control of Test Far Skipper, draw two cards.";
const TAKE: &str = "Name:Test Borrow\nManaCost:0\nTypes:Instant\nA:SP$ GainControl | ValidTgts$ Permanent | LoseControl$ EOT | SpellDescription$ Text.\nOracle:Text.";
const ERASE: &str = "Name:Test Shatter\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Permanent | SpellDescription$ Text.\nOracle:Text.";
const SILENCE: &str = "Name:Test Quiet\nManaCost:0\nTypes:Instant\nA:SP$ Animate | ValidTgts$ Creature | RemoveAllAbilities$ True | SpellDescription$ Text.\nOracle:Text.";
fn scene() -> (Script, ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[SKIPPER, TAKE, ERASE, SILENCE], &[]),
        1662,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 10);
    }
    let id = sc.card(B, Battlefield, NAME);
    sc.cards(
        A,
        Hand,
        &["Test Borrow", "Test Borrow", "Test Shatter", "Test Quiet"],
    );
    let s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(id)).join(" ");
    assert!(
        text.contains("lose control") && text.contains("draw two cards"),
        "{text}"
    );
    (s, id)
}
fn triggered(s: &Script, id: ObjectId, p: PlayerId) -> usize {
    s.count(|e| matches!(e,Event::Triggered{source,controller,..}if *source==id && *controller==p))
}
fn upkeep(s: &mut Script) {
    for _ in 0..100 {
        if s.st.turn.active == B && s.st.turn.step == Step::Upkeep {
            return;
        }
        match s.kind() {
            ChoiceKind::Priority => s.pass(),
            ChoiceKind::DeclareAttackers | ChoiceKind::DeclareBlockers => {
                s.respond(Response::Pick(vec![]))
            }
            k => panic!("{k:?}"),
        };
    }
    panic!("no upkeep")
}
#[test]
fn a_transfer_then_a_departure_uses_each_previous_controller_once() {
    let (mut s, id) = scene();
    s.cast("Test Borrow").target_object(id).pass_all();
    assert_eq!(controller_of(&s.st, id), A);
    assert_eq!(s.st.stack.len(), 1);
    assert_eq!(triggered(&s, id, B), 1);
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        let before = triggered(g, id, B);
        g.pass_all();
        assert_eq!(g.st.zones.list(Hand, B).len(), 2);
        g.cast("Test Borrow").target_object(id).pass_all();
        assert!(g.st.stack.is_empty());
        g.cast("Test Shatter").target_object(id).pass_all();
        assert_eq!(triggered(g, id, A), 1);
        assert_eq!(triggered(g, id, B), before);
        g.pass_all();
        assert_eq!(g.st.zones.list(Hand, A).len(), 3);
        assert!(g.find(B, Graveyard, NAME).is_some());
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
#[test]
fn expiration_looks_back_before_abilities_return_in_the_same_cleanup() {
    for silent in [false, true] {
        let (mut s, id) = scene();
        s.cast("Test Borrow")
            .target_object(id)
            .pass_all()
            .pass_all();
        if silent {
            s.cast("Test Quiet").target_object(id).pass_all();
        }
        upkeep(&mut s);
        assert_eq!(controller_of(&s.st, id), B);
        assert_eq!(triggered(&s, id, B), 1);
        assert_eq!(triggered(&s, id, A), usize::from(!silent));
        assert_eq!(s.st.zones.list(Hand, A).len(), if silent { 2 } else { 5 });
    }
}
#[test]
fn an_ability_already_gone_sees_no_transfer_or_departure() {
    let (mut s, id) = scene();
    for name in ["Test Quiet", "Test Borrow", "Test Shatter"] {
        s.cast(name).target_object(id).pass_all();
        assert!(s.st.stack.is_empty());
    }
    assert_eq!(triggered(&s, id, A) + triggered(&s, id, B), 0);
}
#[test]
fn reject_mismatched_controller_zone_filter_and_follow_up() {
    for bad in [
        SKIPPER.replace("TriggeredOriginalController", "TriggeredCardController"),
        SKIPPER.replace("Secondary$ True", "Secondary$ False"),
        SKIPPER.replace("Destination$ Any", "Destination$ Graveyard"),
        SKIPPER.replace("Card.Self", "Card"),
        SKIPPER.replace("DB$ Draw | NumCards$ 2", "DB$ GainLife | LifeAmount$ 2"),
        SKIPPER.replace(
            "TriggerZones$ Battlefield",
            "TriggerZones$ Battlefield | OptionalDecider$ You",
        ),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
