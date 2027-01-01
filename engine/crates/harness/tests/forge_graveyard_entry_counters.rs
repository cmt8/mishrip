//! D-1247. See docs/rules-notes/d1247-graveyard-entry-counters.md.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, PlayerId, Response, testing::Scenario, turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Moss Scribe";
const BIRD: &str = "Test Swift Kite";
const PASS: &str = "Test Open Passage";
const SCRIBE: &str = r#"Name:Test Moss Scribe
ManaCost:0
Types:Creature Spirit
PT:2/2
T:Mode$ ChangesZone | ValidCard$ Card.Self | Origin$ Any | Destination$ Battlefield | Execute$ Toss | TriggerDescription$ Text.
SVar:Toss:DB$ Discard | AnyNumber$ True | Optional$ True | Mode$ TgtChoose | RememberDiscarded$ True | SubAbility$ Reward
SVar:Reward:DB$ Draw | Defined$ You | NumCards$ Remembered$Amount/Plus.1 | SubAbility$ Wipe
SVar:Wipe:DB$ Cleanup | ClearRemembered$ True
T:Mode$ ChangesZoneAll | ValidCards$ Creature.Other+YouCtrl+wasCastFromGraveyard,Creature.Other+YouCtrl+ThisTurnEnteredFrom_Graveyard | Destination$ Battlefield | TriggerZones$ Battlefield | Execute$ Grow | TriggerDescription$ Text.
SVar:Grow:DB$ PutCounterAll | ValidCards$ Creature.YouCtrl | CounterType$ P1P1 | CounterNum$ 1
Oracle:When this creature enters, discard any number of cards, then draw that many plus one.\nWhenever one or more other creatures you control enter from a graveyard or after being cast from one, put a +1/+1 counter on each creature you control."#;
const KITE: &str =
    "Name:Test Swift Kite\nManaCost:0\nTypes:Creature Bird\nPT:1/2\nK:Flash\nOracle:Flash";
const RISE: &str = "Name:Test Open Passage\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZoneAll | Origin$ Graveyard | Destination$ Battlefield | ChangeType$ Creature.YouOwn | SpellDescription$ Text.\nOracle:Text.";
const CUT: &str = "Name:Test Cut Down\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const ELK: &str = "Name:Test Soft Elk\nManaCost:0\nTypes:Creature Elk\nPT:2/2\nK:Escape:G ExileFromGrave<1/Card.Other/other>\nOracle:Text.";
fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(&[SCRIBE, KITE, RISE, CUT, ELK], &[]),
        1247,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    sc
}
fn marks(s: &Script, id: ObjectId) -> u32 {
    s.st.object(id).counters_of(CounterKind::PlusOne)
}
#[test]
fn own_return_draws_one_more_than_discarded_without_triggering_the_group() {
    for n in 0..=2 {
        let mut sc = scene();
        sc.card(A, Graveyard, NAME);
        sc.cards(A, Hand, &[PASS, "Forest", BIRD]);
        let mut s = Script::new(sc.build());
        s.cast(PASS).pay().pass_all();
        assert_eq!(s.st.stack.len(), 1);
        s.pass_all();
        assert_eq!(s.kind(), ChoiceKind::Discard);
        s.respond(Response::Pick((0..n).collect()))
            .keep_graveyard_order();
        assert_eq!(
            s.count(|e| matches!(e, Event::Drew { player: A, .. })),
            n + 1
        );
        assert!(s.st.stack.is_empty());
        assert_eq!(marks(&s, s.find(A, Battlefield, NAME).unwrap()), 0);
    }
}
#[test]
fn two_arrivals_share_one_trigger_and_separate_events_repeat() {
    let mut sc = scene();
    let source = sc.card(A, Battlefield, NAME);
    let foe = sc.card(B, Battlefield, BIRD);
    sc.cards(A, Graveyard, &[BIRD, BIRD]);
    sc.cards(A, Hand, &[PASS, PASS, "Test Cut Down"]);
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(source)).join(" ");
    assert!(
        text.contains("one or more of them entered or were cast from a graveyard")
            && !text.contains("once each turn")
            && text.contains("each creature you control"),
        "{text}"
    );
    s.cast(PASS).pay().pass_all();
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all();
    let one = s.find(A, Battlefield, BIRD).unwrap();
    assert_eq!(
        (marks(&s, source), marks(&s, one), marks(&s, foe)),
        (1, 1, 0)
    );
    s.cast("Test Cut Down")
        .target_object(one)
        .pay()
        .pass_all()
        .cast(PASS)
        .pay()
        .pass_all();
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all();
    assert_eq!((marks(&s, source), marks(&s, foe)), (2, 0));
}
#[test]
fn the_event_stays_true_after_a_response_and_the_new_recipient_gets_the_counter() {
    let mut sc = scene();
    let source = sc.card(A, Battlefield, NAME);
    sc.cards(A, Hand, &[PASS, BIRD, "Test Cut Down"]);
    sc.card(A, Graveyard, BIRD);
    let mut s = Script::new(sc.build());
    s.cast(PASS).pay().pass_all();
    let first = s.find(A, Battlefield, BIRD).unwrap();
    s.cast("Test Cut Down")
        .target_object(first)
        .pay()
        .pass_all();
    assert_eq!(s.st.stack.len(), 1);
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.cast(BIRD).pay().pass_all();
        assert_eq!(g.st.stack.len(), 1);
        let late = g.find(A, Battlefield, BIRD).unwrap();
        assert_ne!(late, first);
        g.pass_all();
        assert_eq!((marks(g, source), marks(g, late)), (1, 1));
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
#[test]
fn casting_from_a_graveyard_qualifies_but_an_opponents_arrival_does_not() {
    let mut sc = scene();
    let source = sc.card(A, Battlefield, NAME);
    sc.card(A, Battlefield, "Forest");
    sc.cards(A, Graveyard, &["Test Soft Elk", "Island"]);
    sc.card(B, Graveyard, BIRD);
    sc.card(B, Hand, PASS);
    let mut s = Script::new(sc.build());
    s.pass().cast(PASS).pay().pass_all();
    assert!(s.st.stack.is_empty());
    s.cast_with("Test Soft Elk").pay();
    assert_eq!(s.kind(), ChoiceKind::ExileFromGraveyard);
    s.respond(Response::Pick(vec![0])).pass_all();
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all();
    assert_eq!(marks(&s, source), 1);
    assert_eq!(
        marks(&s, s.find(A, Battlefield, "Test Soft Elk").unwrap()),
        1
    );
}
#[test]
fn mismatched_origins_limits_and_recipients_are_blocked() {
    for bad in [
        SCRIBE.replace("Other+YouCtrl+wasCast", "Other+OppCtrl+wasCast"),
        SCRIBE.replace("EnteredFrom_Graveyard", "EnteredFrom_Exile"),
        SCRIBE.replace("Execute$ Grow", "ActivationLimit$ 2 | Execute$ Grow"),
        SCRIBE.replace("CounterNum$ 1", "CounterNum$ 1 | ValidTgts$ Player"),
        SCRIBE.replace("CounterNum$ 1", "CounterNum$ 1 | ConditionFoo$ True"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
