//! D-132. CR 400.7e, 603.6c, 603.10a and 118.12. See
//! docs/rules-notes/d132-death-payments.md. Invented scripts only.

use card_model::CounterKind;
use engine_core::testing::Scenario;
use engine_core::turn::Step;
use engine_core::zones::Zone::{Battlefield, Exile, Graveyard, Hand};
use engine_core::{ChoiceKind, GameConfig, OptionDesc, PlayerId, Response};
use harness::script::Script;
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json};

const P: PlayerId = PlayerId(0);
const Q: PlayerId = PlayerId(1);
const NAME: &str = "Test Fading Witness";
const PRICE: &str = "ExileAnyGrave<1/Card.TriggeredNewCard>";
const BEAR: &str = "Name:Test Witness Bear\nManaCost:G\nTypes:Creature Bear\nPT:2/2\nOracle:Text.";

fn witness(action: &str) -> String {
    format!(
        "Name:{NAME}\nManaCost:G\nTypes:Creature Spirit\nPT:0/0\n\
        T:Mode$ ChangesZone | Origin$ Battlefield | Destination$ Graveyard | ValidCard$ Card.Self | Execute$ Trig | TriggerDescription$ Text.\n\
        SVar:Trig:{action}\nOracle:Text."
    )
}

fn draw() -> String {
    witness(&format!("AB$ Draw | Cost$ {PRICE} | NumCards$ 1"))
}

fn scenario(cards: &[&str]) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::free_for_all(2),
        forge_test_catalog(cards, &[]),
        132,
    );
    for p in [P, Q] {
        sc.library(p, "Forest", 10);
    }
    sc.turn(P, Step::PrecombatMain);
    sc
}

#[test]
fn only_the_card_that_died_can_pay_even_in_an_opponents_graveyard() {
    let mut sc = scenario(&[&draw()]);
    let other = sc.card(P, Graveyard, NAME);
    let stolen = sc.card(Q, Battlefield, NAME);
    let mut st = sc.build();
    // A fixture with P controlling a creature that belongs to Q.
    let o = st.objects.get_mut(&stolen).unwrap();
    o.controller = P;
    o.last_controller = P;
    st.generation += 1;
    let mut s = Script::new(st);
    assert!(s.find(Q, Graveyard, NAME).is_some());
    s.pass_all();
    assert_eq!(s.kind(), ChoiceKind::PayUnlessCost);
    assert_eq!(s.who(), P);
    assert_eq!(s.options(), [OptionDesc::Accept, OptionDesc::Decline]);
    let mut saved = load_json(&save_json(&s.st)).unwrap();
    let step = engine_core::step(&mut saved, Response::Pick(vec![0])).unwrap();
    let start = s.events.len();
    s.pick("exile", |_, o| *o == OptionDesc::Accept);
    assert_eq!(step.truth, s.events[start..]);
    assert_eq!(saved.state_hash(), s.st.state_hash());
    assert_eq!(s.find(P, Graveyard, NAME), Some(other));
    assert!(s.find(Q, Exile, NAME).is_some());
    assert_eq!(s.st.zones.hands[P.index()].len(), 1);
    assert!(s.st.zones.hands[Q.index()].is_empty());
}

#[test]
fn declining_leaves_the_card_in_place() {
    let mut sc = scenario(&[&draw()]);
    sc.card(P, Battlefield, NAME);
    let mut s = Script::new(sc.build());
    s.pass_all().pick("no", |_, o| *o == OptionDesc::Decline);
    assert!(s.find(P, Graveyard, NAME).is_some());
    assert!(s.st.zones.hands[P.index()].is_empty());
    assert_eq!(s.kind(), ChoiceKind::Priority);
}

#[test]
fn a_replaced_death_never_offers_payment() {
    let mut sc = scenario(&[&draw()]);
    let id = sc.card(P, Battlefield, NAME);
    sc.counters(id, CounterKind::FINALITY, 1);
    let s = Script::new(sc.build());
    assert!(s.find(P, Exile, NAME).is_some());
    assert_eq!(s.kind(), ChoiceKind::Priority);
    assert!(s.st.stack.is_empty());
}

// CR 603.6c. The same physical card, returned to exactly the same zone,
// is no longer the object to which the trigger referred.
#[test]
fn returning_to_the_graveyard_does_not_restore_the_link() {
    let back = "Name:Test Retrieve Witness\nManaCost:0\nTypes:Instant\n\
        A:SP$ ChangeZone | Origin$ Graveyard | Destination$ Hand | ValidTgts$ Creature.YouOwn | SpellDescription$ Text.\nOracle:Text.";
    let discard = "Name:Test Forget Witness\nManaCost:0\nTypes:Instant\n\
        A:SP$ GainLife | Cost$ 0 Discard<1/Card> | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";
    let mut sc = scenario(&[&draw(), back, discard]);
    sc.card(P, Battlefield, NAME);
    sc.cards(P, Hand, &["Test Retrieve Witness", "Test Forget Witness"]);
    let mut s = Script::new(sc.build());
    let first = s.find(P, Graveyard, NAME).unwrap();
    s.cast("Test Retrieve Witness")
        .target_object(first)
        .pay()
        .pass_all();
    assert!(s.find(P, Hand, NAME).is_some());
    s.cast("Test Forget Witness").pay();
    assert_eq!(s.kind(), ChoiceKind::Discard);
    s.respond(Response::Pick(vec![0])).pass_all();
    let second = s.find(P, Graveyard, NAME).unwrap();
    assert_ne!(first, second);
    s.pass_all();
    assert!(s.st.stack.is_empty());
    assert_eq!(s.kind(), ChoiceKind::Priority);
    assert!(s.st.zones.hands[P.index()].is_empty());
    assert_eq!(s.find(P, Graveyard, NAME), Some(second));
}

#[test]
fn reflexive_trigger_takes_targets_after_exile() {
    let card = witness(&format!(
        "AB$ ImmediateTrigger | Cost$ {PRICE} | Execute$ TrigReturn | TriggerDescription$ Text.\n\
         SVar:TrigReturn:DB$ ChangeZone | Origin$ Graveyard | Destination$ Hand | ValidTgts$ Creature.YouOwn"
    ));
    let mut sc = scenario(&[&card, BEAR]);
    sc.card(P, Battlefield, NAME);
    let bear = sc.card(P, Graveyard, "Test Witness Bear");
    let mut s = Script::new(sc.build());
    assert_eq!(s.kind(), ChoiceKind::Priority);
    s.pass_all().pick("yes", |_, o| *o == OptionDesc::Accept);
    assert!(s.find(P, Exile, NAME).is_some());
    assert_eq!(s.options().len(), 1);
    s.target_object(bear);
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all();
    assert!(s.find(P, Hand, "Test Witness Bear").is_some());
}

#[test]
fn ordinary_trigger_takes_targets_before_exile() {
    let card = witness(&format!(
        "AB$ ChangeZone | Cost$ {PRICE} | Origin$ Graveyard | Destination$ Hand | ValidTgts$ Card.YouOwn+Other"
    ));
    let mut sc = scenario(&[&card, BEAR]);
    sc.card(P, Battlefield, NAME);
    let bear = sc.card(P, Graveyard, "Test Witness Bear");
    let mut s = Script::new(sc.build());
    assert_eq!(s.options().len(), 1);
    s.target_object(bear).pass_all();
    assert_eq!(s.kind(), ChoiceKind::PayUnlessCost);
    s.pick("yes", |_, o| *o == OptionDesc::Accept);
    assert!(s.find(P, Exile, NAME).is_some());
    assert!(s.find(P, Hand, "Test Witness Bear").is_some());
}

#[test]
fn unrelated_or_incomplete_exile_payments_remain_blocked() {
    let plain = draw();
    for bad in [
        plain.replace("Card.Self", "Creature.Other"),
        plain.replace("Destination$ Graveyard", "Destination$ Hand"),
        plain.replace("1/Card.", "2/Card."),
        plain.replace(PRICE, &format!("1 {PRICE}")),
        plain.replace("TriggeredNewCard", "Card"),
        format!(
            "Name:Test Error\nManaCost:1\nTypes:Artifact\nA:AB$ Draw | Cost$ {PRICE} | NumCards$ 1 | SpellDescription$ Text.\nOracle:Text."
        ),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

// The control flow in Forge can spell the optional payment as a switched
// UnlessCost on a later instruction. Resolve the earlier instructions once.
#[test]
fn a_later_payment_can_use_the_same_death_record() {
    let card = witness(&format!(
        "DB$ Mill | Defined$ Player | NumCards$ 1 | SubAbility$ DBThen\n\
         SVar:DBThen:DB$ ImmediateTrigger | Execute$ TrigDraw | UnlessCost$ {PRICE} | UnlessPayer$ You | UnlessSwitched$ True | TriggerDescription$ Text.\n\
         SVar:TrigDraw:DB$ Draw | NumCards$ 1"
    ));
    let mut sc = scenario(&[&card]);
    sc.card(P, Battlefield, NAME);
    let mut s = Script::new(sc.build());
    s.pass_all();
    assert_eq!(s.kind(), ChoiceKind::PayUnlessCost);
    assert_eq!(s.st.zones.graveyards[P.index()].len(), 2);
    assert_eq!(s.st.zones.graveyards[Q.index()].len(), 1);
    s.pick("yes", |_, o| *o == OptionDesc::Accept);
    assert!(s.find(P, Exile, NAME).is_some());
    assert_eq!(s.st.stack.len(), 1);
    assert!(s.st.zones.hands[P.index()].is_empty());
    s.pass_all();
    assert_eq!(s.st.zones.hands[P.index()].len(), 1);
    assert_eq!(s.st.zones.graveyards[P.index()].len(), 1);
}

// CR 608.2b. The target was legal as resolution began. Exiling that card
// for the cost cannot return it from its former zone afterwards.
#[test]
fn exiling_the_very_target_as_payment_keeps_it_in_exile() {
    let card = witness(&format!(
        "AB$ ChangeZone | Cost$ {PRICE} | Origin$ Graveyard | Destination$ Hand | ValidTgts$ Card.YouOwn"
    ));
    let mut sc = scenario(&[&card]);
    sc.card(P, Battlefield, NAME);
    let mut s = Script::new(sc.build());
    let died = s.find(P, Graveyard, NAME).unwrap();
    s.target_object(died).pass_all();
    s.pick("yes", |_, o| *o == OptionDesc::Accept);
    assert!(s.find(P, Exile, NAME).is_some());
    assert!(s.st.zones.hands[P.index()].is_empty());
    assert!(s.st.stack.is_empty());
}
