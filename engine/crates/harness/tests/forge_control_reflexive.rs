//! D-1562. See docs/rules-notes/d1562-control-reflexive.md.
use card_model::{CounterKind, CounterName, describe::rules_text};
use engine_core::{
    GameConfig, ObjectId, PlayerId, layers::chars, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const NAME: &str = "Test Wandering Courier";
const SPELL: &str = "Name:Test Wandering Courier\nManaCost:1\nTypes:Creature Bird\nPT:1/1\n\
    A:AB$ GainControl | Cost$ T | Defined$ Self | ValidTgts$ Opponent | SubAbility$ Watch | PlayerTurn$ True | SpellDescription$ Text.\n\
    SVar:Watch:DB$ ImmediateTrigger | ConditionDefined$ Self | ConditionPresent$ Card.ControlledBy ParentTarget | Execute$ Study | TriggerDescription$ Text.\n\
    SVar:Study:DB$ Draw | NumCards$ 2 | SubAbility$ Mark\n\
    SVar:Mark:DB$ PutCounter | Defined$ Self | CounterType$ QUEST | CounterNum$ 1\n\
    T:Mode$ ChangesZone | Origin$ Battlefield | Destination$ Any | ValidCard$ Card.Self | Execute$ Award | TriggerDescription$ Text.\n\
    SVar:Award:DB$ Token | TokenAmount$ Count | TokenScript$ test_bird | TokenOwner$ TriggeredCardOwner | TokenTapped$ True\n\
    SVar:Count:TriggeredCard$CardCounters.QUEST\nOracle:Text.";
const FALL: &str = "Name:Test Courier Fall\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature\nOracle:Text.";
const STEAL: &str = "Name:Test Courier Theft\nManaCost:0\nTypes:Instant\nA:SP$ GainControl | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Gain control of target creature.";
const STOP: &str = "Name:Test Courier Halt\nManaCost:0\nTypes:Instant\nA:SP$ Counter | TargetType$ Triggered | ValidTgts$ Card,Emblem | SpellDescription$ Text.\nOracle:Text.";
const TOKEN: &str =
    "Name:Test Courier Flock\nManaCost:no cost\nTypes:Creature Bird\nPT:1/1\nOracle:";
fn quest() -> CounterKind {
    CounterKind::Named(CounterName::new("quest").unwrap())
}
fn setup() -> (Script, ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[SPELL, FALL, STEAL, STOP], &[("test_bird", TOKEN)]),
        1562,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B, C] {
        sc.library(p, "Forest", 8);
    }
    let id = sc.card(A, Battlefield, NAME);
    sc.st.objects.get_mut(&id).unwrap().owner = C;
    sc.counters(id, quest(), 1);
    sc.cards(A, Hand, &["Test Courier Fall", "Test Courier Halt"]);
    sc.card(B, Hand, "Test Courier Theft");
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(id)).join(" ");
    assert!(
        text.contains("When they do") && text.contains("its owner") && text.contains("quest"),
        "{text}"
    );
    s.activate(NAME).target_player(B).pay();
    (s, id)
}
#[test]
fn three_players_are_the_original_activator_recipient_and_owner() {
    let (mut s, id) = setup();
    s.pass_all();
    assert_eq!(chars(&s.st, id).controller, B);
    assert_eq!(s.st.stack.len(), 1);
    assert_eq!(s.st.stack[0].controller, A);
    assert_eq!(s.st.zones.hands[A.index()].len(), 2);
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.pass_all();
        assert_eq!(g.st.zones.hands[A.index()].len(), 4);
        assert_eq!(g.st.object(id).counters_of(quest()), 2);
        g.cast("Test Courier Fall")
            .target_object(id)
            .pay()
            .pass_all();
        assert_eq!(g.st.stack[0].controller, B);
        g.pass_all();
        let tokens =
            g.st.objects
                .values()
                .filter(|o| o.is_token && o.zone == Battlefield)
                .collect::<Vec<_>>();
        assert_eq!(tokens.len(), 2);
        assert!(
            tokens
                .iter()
                .all(|o| o.owner == C && o.controller == C && o.tapped)
        );
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
#[test]
fn a_departed_source_can_only_stop_a_control_transfer_that_has_not_resolved() {
    for early in [true, false] {
        let (mut s, id) = setup();
        if !early {
            s.pass_all();
        }
        s.cast("Test Courier Fall")
            .target_object(id)
            .pay()
            .pass_all()
            .pass_all()
            .pass_all();
        assert_eq!(s.st.zones.hands[A.index()].len(), if early { 1 } else { 3 });
        assert!(s.st.stack.is_empty());
        assert_eq!(
            s.st.objects
                .values()
                .filter(|o| o.zone == Battlefield && o.is_token && o.owner == C)
                .count(),
            1
        );
    }
}
#[test]
fn the_reward_can_be_countered_separately_and_requires_an_actual_change() {
    let (mut s, id) = setup();
    s.pass_all();
    let trigger = s.st.stack[0].id;
    s.cast("Test Courier Halt")
        .target_object(trigger)
        .pay()
        .pass_all();
    assert_eq!(chars(&s.st, id).controller, B);
    assert_eq!(s.st.object(id).counters_of(quest()), 1);
    assert_eq!(s.st.zones.hands[A.index()].len(), 1);
    let (mut s, id) = setup();
    s.pass()
        .cast("Test Courier Theft")
        .target_object(id)
        .pay()
        .pass_all()
        .pass_all();
    assert_eq!(chars(&s.st, id).controller, B);
    assert!(s.st.stack.is_empty());
    assert_eq!(s.st.zones.hands[A.index()].len(), 2);
}
#[test]
fn reject_modified_reflexive_conditions_and_other_counter_recipients() {
    let activation = SPELL.split_once("T:Mode$").unwrap().0.to_string() + "Oracle:Text.";
    assert!(forge_test_blockers(&activation).is_empty());
    for bad in [
        activation.replace("ParentTarget", "Opponent"),
        activation.replace("ConditionDefined$ Self", "ConditionDefined$ Targeted"),
        activation.replace(
            "PutCounter | Defined$ Self",
            "PutCounter | Defined$ Targeted",
        ),
        activation.replace("NumCards$ 2", "NumCards$ 2 | Defined$ Targeted"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
