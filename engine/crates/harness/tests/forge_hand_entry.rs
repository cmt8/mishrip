//! CR 602.2a, 701.20a, 400.7. Public activation, hidden hand identity.
mod knowledge;
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId,
    client::{EventView, HIDDEN, Seat},
    seat_view,
    testing::Scenario,
    turn::Step,
    zones::Zone,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const LAND: &str = "Name:Test Chalk Gate\nManaCost:no cost\nTypes:Land\n\
    A:AB$ ChangeZone | Cost$ 1 | ActivationZone$ Hand | Origin$ Hand | Defined$ Self | Destination$ Battlefield | SpellDescription$ Text.\nOracle:Put this card from your hand onto the battlefield.";
const STOP: &str = "Name:Test Quiet Seal\nManaCost:0\nTypes:Instant\n\
    A:SP$ Counter | TargetType$ Activated | ValidTgts$ Card | SpellDescription$ Text.\nOracle:Text.";
const COPY: &str = "Name:Test Quiet Glass\nManaCost:0\nTypes:Artifact\n\
    A:AB$ CopySpellAbility | Cost$ T | TargetType$ Activated | ValidTgts$ Card,Emblem | SpellDescription$ Text.\nOracle:Copy target activated ability.";
const BOUNCE: &str = "Name:Test Pale Wind\nManaCost:0\nTypes:Instant\n\
    A:SP$ ChangeZone | Origin$ Battlefield | Destination$ Hand | ValidTgts$ Land | SpellDescription$ Text.\nOracle:Text.";
const RAT: &str = "Name:Test Chalk Rat\nManaCost:0\nTypes:Creature Rat\nPT:1/1\n\
    A:AB$ Mana | Cost$ T | Produced$ U | SpellDescription$ Text.\nOracle:Text.";
fn setup(land: &str, active: PlayerId) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(&[land, STOP, COPY, BOUNCE, RAT], &[]),
        461,
    );
    sc.turn(active, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 10);
    }
    sc.cards(A, Zone::Battlefield, &["Island"; 2]);
    sc.card(A, Zone::Hand, "Test Chalk Gate");
    sc
}
fn offered(s: &Script, id: ObjectId) -> bool {
    s.has(|_, o| matches!(o,OptionDesc::ActivateAbility{source,..} if *source==id))
}
fn showing(s: &Script, id: ObjectId) -> bool {
    seat_view(&s.st, Seat::Spectator)
        .revealed
        .iter()
        .any(|o| o.id == id)
}
#[test]
fn entry_is_not_playing_a_land_and_does_not_need_main_phase_timing() {
    let mut sc = setup(LAND, B);
    sc.card(A, Zone::Hand, "Test Chalk Gate");
    let mut s = Script::new(sc.build());
    let source = s.find(A, Zone::Hand, "Test Chalk Gate").unwrap();
    let words = card_model::describe::rules_text(s.st.card_def(source)).join(" ");
    assert!(
        words.contains("from your hand onto the battlefield"),
        "{words}"
    );
    s.pass();
    assert!(offered(&s, source));
    s.pick(
        "activate a specific copy",
        |_, o| matches!(o,OptionDesc::ActivateAbility {source:id,..} if *id==source),
    )
    .pay();
    assert!(showing(&s, source));
    assert_eq!(seat_view(&s.st, Seat::Player(B)).revealed.len(), 1);
    s.st = load_json(&save_json(&s.st)).unwrap();
    s.pass_all();
    assert!(s.find(A, Zone::Battlefield, "Test Chalk Gate").is_some());
    assert!(!s.st.objects.contains_key(&source));
    assert!(s.find(A, Zone::Hand, "Test Chalk Gate").is_some());
    assert_eq!(s.count(|e| matches!(e, Event::SpellCast { .. })), 0);
}
#[test]
fn a_second_activation_holds_the_reveal_until_both_have_left() {
    let mut sc = setup(LAND, A);
    sc.cards(A, Zone::Hand, &["Test Quiet Seal"; 2]);
    let mut s = Script::new(sc.build());
    let id = s.find(A, Zone::Hand, "Test Chalk Gate").unwrap();
    s.activate("Test Chalk Gate")
        .pay()
        .activate("Test Chalk Gate")
        .pay();
    for remaining in [1, 0] {
        let object = s.st.stack.last().unwrap().id;
        s.cast("Test Quiet Seal").target_object(object).pass_all();
        assert_eq!(s.st.stack.len(), remaining);
        assert_eq!(showing(&s, id), remaining != 0);
    }
    assert_eq!(
        s.count(|e| matches!(e,Event::NoLongerRevealed{cards} if cards==&[id])),
        1
    );
    assert_eq!(s.find(A, Zone::Hand, "Test Chalk Gate"), Some(id));
}
#[test]
fn a_copy_outlives_the_reveal_and_can_resolve_without_leaking_a_hand_id() {
    let mut sc = setup(LAND, A);
    sc.card(A, Zone::Hand, "Test Quiet Seal");
    sc.card(A, Zone::Battlefield, "Test Quiet Glass");
    let state = sc.build();
    let seat = Seat::Spectator;
    let mut events = EventView::new(&state, seat);
    let mut model = knowledge::Model::new(&state, seat);
    let mut s = Script::new(state);
    let card = s.find(A, Zone::Hand, "Test Chalk Gate").unwrap();
    s.activate("Test Chalk Gate").pay();
    let id = s.st.stack[0].id;
    s.activate("Test Quiet Glass").target_object(id).pass_all();
    assert!(showing(&s, card));
    s.cast("Test Quiet Seal").target_object(id).pass_all();
    let view = seat_view(&s.st, seat);
    assert!(view.revealed.is_empty());
    assert_eq!(view.stack[0].ability_of, Some(HIDDEN));
    for event in &s.events {
        model.check(event, &events.redact(std::slice::from_ref(event)));
    }
    model.check_view(&s.st, &view);
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    saved.pass_all();
    assert!(
        saved
            .find(A, Zone::Battlefield, "Test Chalk Gate")
            .is_some()
    );
}
#[test]
fn the_earlier_activation_cannot_follow_a_returned_land() {
    let mut sc = setup(LAND, A);
    sc.card(A, Zone::Hand, "Test Pale Wind");
    let mut s = Script::new(sc.build());
    let id = s.find(A, Zone::Hand, "Test Chalk Gate").unwrap();
    s.activate("Test Chalk Gate")
        .pay()
        .activate("Test Chalk Gate")
        .pay()
        .pass_all();
    let permanent = s.find(A, Zone::Battlefield, "Test Chalk Gate").unwrap();
    s.cast("Test Pale Wind").target_object(permanent).pass_all();
    let new = s.find(A, Zone::Hand, "Test Chalk Gate").unwrap();
    assert_ne!(id, new);
    assert!(!showing(&s, new));
    s.pass_all();
    assert_eq!(s.find(A, Zone::Hand, "Test Chalk Gate"), Some(new));
    assert!(s.find(A, Zone::Battlefield, "Test Chalk Gate").is_none());
}
#[test]
fn sorcery_speed_and_return_payment_are_still_required() {
    let text = LAND.replace(
        "Cost$ 1",
        "Cost$ 1 Return<1/Creature.tapped/tapped creature> | SorcerySpeed$ True",
    );
    let sc = setup(&text, A);
    let without = Script::new(sc.build());
    let no_rat = without.find(A, Zone::Hand, "Test Chalk Gate").unwrap();
    assert!(!offered(&without, no_rat));
    for active in [A, B] {
        let mut sc = setup(&text, active);
        let rat = sc.card(A, Zone::Battlefield, "Test Chalk Rat");
        let mut s = Script::new(sc.build());
        let land = s.find(A, Zone::Hand, "Test Chalk Gate").unwrap();
        if active == B {
            s.pass();
        }
        s.tap("Test Chalk Rat", engine_core::mana::ManaType::Blue);
        assert_eq!(offered(&s, land), active == A);
        if active == A {
            s.activate("Test Chalk Gate").pay();
            assert_eq!(s.kind(), ChoiceKind::ReturnToHand);
            s.pick(
                "the tapped rat",
                |_, o| matches!(o,OptionDesc::Card{card} if *card==rat),
            )
            .pass_all();
            assert!(s.find(A, Zone::Hand, "Test Chalk Rat").is_some());
            assert!(s.find(A, Zone::Battlefield, "Test Chalk Gate").is_some());
        }
    }
}
#[test]
fn wrong_zone_foreign_cards_and_invalid_permanent_types_stay_blocked() {
    for text in [
        LAND.replace("Defined$ Self", "Defined$ Targeted"),
        LAND.replace("Origin$ Hand", "Origin$ Library"),
        LAND.replace("ActivationZone$ Hand", "ActivationZone$ Graveyard"),
        LAND.replace("Types:Land", "Types:Instant"),
        LAND.replace("Types:Land", "Types:Enchantment Aura"),
    ] {
        assert!(!forge_test_blockers(&text).is_empty(), "{text}");
    }
}
