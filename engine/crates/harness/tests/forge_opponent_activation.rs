//! D-1719. The activator, permanent controller and owner can be different.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    Event, GameConfig, ObjectId, OptionDesc, PlayerId, layers::chars, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const NAME: &str = "Test Cave Guide";
const GUIDE:&str="Name:Test Cave Guide
ManaCost:3
Types:Creature Fox
PT:1/5
A:AB$ Draw | Cost$ 2 | Activator$ Player.Opponent | NumCards$ 1 | SorcerySpeed$ True | SubAbility$ Take | SpellDescription$ Text.
SVar:Take:DB$ GainControl | Defined$ Self | SubAbility$ Shrink
SVar:Shrink:DB$ PutCounter | CounterType$ M1M1 | CounterNum$ 1
T:Mode$ ChangesZone | Origin$ Battlefield | Destination$ Graveyard | ValidCard$ Card.Self+counters_GE1_M1M1 | TriggerZones$ Battlefield | Execute$ Benefit | TriggerDescription$ Text.
SVar:Benefit:DB$ Draw | Defined$ TriggeredCardOwner | NumCards$ Amount | SubAbility$ Loss
SVar:Loss:DB$ LoseLife | Defined$ NonTriggeredCardOwner | LifeAmount$ Amount
SVar:Amount:TriggeredCard$CardCounters.M1M1
Oracle:Text.";
const CROSSWIND: &str = "Name:Test Crosswind
ManaCost:0
Types:Instant
A:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.
Oracle:Text.";
const VAULT:&str="Name:Test Cracked Vault
ManaCost:5
Types:Artifact
A:AB$ Destroy | Cost$ 1 | Defined$ Self | Activator$ Player.Opponent | SorcerySpeed$ True | SpellDescription$ Text.
Oracle:Text.";

fn scene(active: PlayerId, step: Step, lands: u8, counters: u32) -> (Script, ObjectId) {
    for raw in [GUIDE, VAULT] {
        assert!(
            forge_test_blockers(raw).is_empty(),
            "{:?}",
            forge_test_blockers(raw)
        );
    }
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[GUIDE, CROSSWIND, VAULT], &[]),
        1719,
    );
    sc.turn(active, step);
    for p in [A, B, C] {
        sc.library(p, "Island", 9);
        for _ in 0..lands {
            sc.card(p, Battlefield, "Forest");
        }
        sc.card(p, Hand, "Test Crosswind");
    }
    let id = sc.card(A, Battlefield, NAME);
    if counters > 0 {
        sc.counters(id, CounterKind::MinusOne, counters);
    }
    sc.card(A, Battlefield, "Test Cracked Vault");
    (Script::new(sc.build()), id)
}
fn offered(s: &Script, id: ObjectId) -> bool {
    s.has(|_, o| matches!(o,OptionDesc::ActivateAbility{source,..} if *source==id))
}
#[test]
fn the_activator_takes_control_but_the_owner_receives_the_die_trigger_draw() {
    let (mut s, id) = scene(B, Step::PrecombatMain, 4, 1);
    let text = rules_text(s.st.card_def(id)).join(" ");
    assert!(
        text.contains("Only your opponents")
            && text.contains("only as a sorcery")
            && text.contains("owner")
            && text.contains("each other player"),
        "{text}"
    );
    assert!(offered(&s, id));
    s.activate(NAME).pay();
    assert_eq!(s.st.stack.last().unwrap().controller, B);
    assert_eq!(chars(&s.st, id).controller, A);
    s.pass_all();
    assert_eq!(s.count(|e| matches!(e, Event::Drew { player: B, .. })), 1);
    assert_eq!(chars(&s.st, id).controller, B);
    assert_eq!(s.st.object(id).counters_of(CounterKind::MinusOne), 2);
    assert!(!offered(&s, id));
    s.cast("Test Crosswind").target_object(id).pass_all();
    assert!(s.find(A, Graveyard, NAME).is_some());
    assert_eq!(s.st.stack.last().unwrap().controller, B);
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.pass_all();
        assert_eq!(g.count(|e| matches!(e, Event::Drew { player: A, .. })), 2);
        for p in [A, B, C] {
            assert_eq!(
                g.count(|e| matches!(e,Event::LifeChanged{player,delta:-2,..} if *player==p)),
                usize::from(p != A)
            );
        }
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
#[test]
fn current_controller_payment_turn_stack_and_phase_all_matter() {
    for (active, step, lands) in [
        (A, Step::PrecombatMain, 3),
        (C, Step::PrecombatMain, 1),
        (B, Step::Upkeep, 3),
    ] {
        let (s, id) = scene(active, step, lands, 0);
        assert!(!offered(&s, id));
    }
    let (mut s, id) = scene(C, Step::PrecombatMain, 3, 0);
    s.activate("Test Cracked Vault").pay();
    assert!(!offered(&s, id));
    s.pass_all();
    assert!(s.find(A, Graveyard, "Test Cracked Vault").is_some());
    assert!(offered(&s, id));
    s.pass().pass();
    assert_eq!(s.who(), B);
    assert!(!offered(&s, id));
}
#[test]
fn zero_counter_departure_leaves_the_activators_draw_on_the_stack() {
    let (mut s, id) = scene(C, Step::PrecombatMain, 2, 0);
    s.activate(NAME)
        .pay()
        .cast("Test Crosswind")
        .target_object(id)
        .pass_all();
    assert!(s.find(A, Graveyard, NAME).is_some());
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all();
    assert_eq!(s.count(|e| matches!(e, Event::Drew { player: C, .. })), 1);
    assert_eq!(s.count(|e| matches!(e, Event::LifeChanged { .. })), 0);
}
#[test]
fn broader_restrictions_and_mismatched_death_references_remain_blocked() {
    for bad in [
        GUIDE.replace("SorcerySpeed$ True | ", ""),
        GUIDE.replace("Cost$ 2", "Cost$ X"),
        GUIDE.replace("Cost$ 2", "Cost$ 2 T"),
        GUIDE.replace("LifeAmount$ Amount", "LifeAmount$ 2"),
        GUIDE.replace("CardCounters.M1M1", "CardCounters.P1P1"),
        GUIDE.replace("NonTriggeredCardOwner", "Opponent"),
        GUIDE.replace("NonTriggeredCardOwner", "TriggeredCardController"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
