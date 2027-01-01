//! D-2436. CR 113.6m, 113.7a, 118.12, 400.7, 505.1 and 603.4.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, Response, player_view,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Coast Drake";
const DRAKE: &str = "Name:Test Coast Drake\nManaCost:2 U\nTypes:Creature Drake\nPT:2/2\n\
T:Mode$ Phase | Phase$ Main1 | ValidPlayer$ You | TriggerZones$ Graveyard | PresentZone$ Graveyard | IsPresent$ Card.StrictlySelf | PresentPlayer$ You | Execute$ Fetch | TriggerDescription$ Text.\n\
SVar:Fetch:AB$ ChangeZone | Cost$ Discard<2/Card> | Defined$ Self | Origin$ Graveyard | Destination$ Hand\n\
Oracle:At the beginning of your first main phase, you may discard two cards. If you do, return this card from your graveyard to your hand.";
const CUT: &str = "Name:Test Coast Cut\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | ValidTgts$ Card | Origin$ Graveyard | Destination$ Exile | SpellDescription$ Text.\nOracle:Text.";
fn scene() -> Scenario {
    assert_eq!(forge_test_blockers(DRAKE), Vec::<String>::new());
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[DRAKE, CUT], &[]),
        2436,
    );
    sc.turn(A, Step::Draw);
    for p in [A, B] {
        sc.library(p, "Island", 8);
    }
    sc.card(A, Battlefield, NAME);
    sc.card(B, Graveyard, NAME);
    sc
}
fn begin(cards: &[&str]) -> (Script, ObjectId) {
    let mut sc = scene();
    let id = sc.card(A, Graveyard, NAME);
    sc.cards(A, Hand, cards);
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(id)).join(" ");
    assert!(
        text.contains("main phase, you may discard two cards") && text.contains("return this card"),
        "{text}"
    );
    s.pass_all();
    assert_eq!(s.st.turn.step, Step::PrecombatMain);
    assert_eq!(s.st.stack.len(), 1);
    (s, id)
}
fn accept(s: &mut Script) {
    s.pass_all();
    assert_eq!((s.kind(), s.who()), (ChoiceKind::PayUnlessCost, A));
    s.pick("pay", |_, o| *o == OptionDesc::Accept);
}
#[test]
fn pay_by_discarding_a_pair_before_returning_the_source() {
    let (mut s, _) = begin(&["Island", "Forest", "Swamp"]);
    accept(&mut s);
    assert_eq!((s.kind(), s.who()), (ChoiceKind::Discard, A));
    assert_eq!(s.options().len(), 3);
    assert!(player_view(&s.st, B).decision.is_none());
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.respond(Response::Pick(vec![0, 1])).keep_graveyard_order();
        assert!(g.find(A, Hand, NAME).is_some());
        assert_eq!(g.st.zones.list(Hand, A).len(), 2);
        assert_eq!(g.st.zones.list(Graveyard, A).len(), 2);
        assert!(g.find(B, Graveyard, NAME).is_some());
        assert_eq!(g.kind(), ChoiceKind::Priority);
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
#[test]
fn source_departure_does_not_cancel_the_optional_discard() {
    let (mut s, id) = begin(&["Test Coast Cut", NAME, "Island"]);
    s.cast("Test Coast Cut").target_object(id).pass_all();
    accept(&mut s);
    if s.kind() == ChoiceKind::Discard {
        s.respond(Response::Pick(vec![0, 1]));
    }
    s.keep_graveyard_order();
    assert!(s.find(A, Exile, NAME).is_some());
    assert!(s.find(A, Graveyard, NAME).is_some());
    assert!(s.st.zones.list(Hand, A).is_empty());
    assert!(s.st.stack.is_empty());
}
#[test]
fn no_payment_when_unaffordable_or_declined() {
    for cards in [&["Island"][..], &["Island", "Swamp"][..]] {
        let (mut s, id) = begin(cards);
        s.pass_all();
        if cards.len() == 2 {
            s.pick("no", |_, o| *o == OptionDesc::Decline);
        }
        assert_eq!(s.kind(), ChoiceKind::Priority);
        assert_eq!(s.st.zones.list(Hand, A).len(), cards.len());
        assert_eq!(s.find(A, Graveyard, NAME), Some(id));
    }
}
#[test]
fn no_trigger_in_other_zones_or_main_phases() {
    for step in [Step::Draw, Step::EndOfCombat] {
        let mut sc = scene();
        sc.turn(A, step);
        if step == Step::EndOfCombat {
            sc.card(A, Graveyard, NAME);
        }
        let mut s = Script::new(sc.build());
        s.pass_all();
        assert!(s.st.stack.is_empty());
        assert!(matches!(
            s.st.turn.step,
            Step::PrecombatMain | Step::PostcombatMain
        ));
    }
}
#[test]
fn mismatched_price_step_or_intervening_condition_are_blocked() {
    for (old, new) in [
        ("Main1", "Main2"),
        ("Discard<2/Card>", "Discard<1/Card>"),
        (
            "first main phase, you may",
            "first main phase, if this card is in your graveyard, you may",
        ),
        ("Defined$ Self", "ValidTgts$ Creature.YouCtrl"),
    ] {
        assert!(
            !forge_test_blockers(&DRAKE.replace(old, new)).is_empty(),
            "{new}"
        );
    }
}
