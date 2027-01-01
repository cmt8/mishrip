//! D-346. See docs/rules-notes/d346-once-per-turn-action.md.
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, player_view, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const FOX: &str = "Name:Test Gate Fox\nManaCost:0\nTypes:Creature Fox\nPT:2/2\nOracle:";
const PUSH: &str = "Name:Test Supply\nManaCost:0\nTypes:Instant\nA:SP$ PutCounter | ValidTgts$ Creature | CounterType$ P1P1 | CounterNum$ 2 | SpellDescription$ Text.\nOracle:Text.";
const WATCH: &str = "Name:Test Watch Post\nManaCost:1\nTypes:Enchantment\n\
 T:Mode$ CounterAddedOnce | CounterType$ P1P1 | ValidSource$ You | ValidCard$ Creature | TriggerZones$ Battlefield | Execute$ Reward | ResolvedLimit$ 1 | OptionalDecider$ You | TriggerDescription$ Text.\n\
 SVar:Reward:DB$ GainLife | Defined$ You | LifeAmount$ X\nSVar:X:TriggerCount$Amount\nOracle:You may gain that much life. Do this only once each turn.";
const STOP: &str = "Name:Test Quiet Zone\nManaCost:0\nTypes:Instant\nA:SP$ Counter | TargetType$ Triggered | ValidTgts$ Card,Emblem | SpellDescription$ Text.\nOracle:Text.";
const TAKE: &str = "Name:Test Borrow Post\nManaCost:0\nTypes:Instant\nA:SP$ GainControl | ValidTgts$ Permanent | SpellDescription$ Text.\nOracle:Text.";
const GAIN: &str = "Name:Test Snack\nManaCost:0\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";
const RECUR: &str = "Name:Test Watch Post\nManaCost:1\nTypes:Enchantment\n\
 T:Mode$ LifeGained | ValidPlayer$ You | TriggerZones$ Battlefield | Execute$ Reward | ResolvedLimit$ 1 | OptionalDecider$ You | TriggerDescription$ Text.\n\
 SVar:Reward:DB$ GainLife | LifeAmount$ 3\nOracle:You may gain 3 life. Do this only once each turn.";

fn setup(watch: &str) -> (Script, ObjectId, ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[FOX, PUSH, watch, STOP, TAKE, GAIN], &[]),
        346,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 9);
    }
    sc.turn(A, Step::End);
    let post = sc.card(A, Battlefield, "Test Watch Post");
    let fox = sc.card(A, Battlefield, "Test Gate Fox");
    sc.cards(A, Hand, &["Test Supply"; 4]);
    sc.cards(A, Hand, &["Test Snack", "Test Quiet Zone"]);
    sc.cards(B, Hand, &["Test Supply", "Test Borrow Post"]);
    (Script::new(sc.build()), post, fox)
}
fn add(s: &mut Script, fox: ObjectId) {
    s.cast("Test Supply").target_object(fox).pay().pass_all();
}
fn answer(s: &mut Script, accept: bool) {
    assert_eq!(s.kind(), ChoiceKind::MayAbility);
    s.pick("once", |_, o| {
        if accept {
            *o == OptionDesc::Accept
        } else {
            *o == OptionDesc::Decline
        }
    });
}

#[test]
fn declining_or_countering_never_spends_the_allowance() {
    for counter in [false, true] {
        let (mut s, _, fox) = setup(WATCH);
        add(&mut s, fox);
        assert_eq!(s.st.stack.len(), 1);
        if counter {
            let id = s.st.stack.last().unwrap().id;
            s.cast("Test Quiet Zone").target_object(id).pay().pass_all();
        } else {
            s.pass_all();
            answer(&mut s, false);
        }
        assert!(s.st.actions_taken_this_turn.is_empty());
        add(&mut s, fox);
        s.pass_all();
        answer(&mut s, true);
        assert_eq!(s.st.player(A).life, 42);
        add(&mut s, fox);
        assert!(s.st.stack.is_empty());
        assert_eq!(s.st.actions_taken_this_turn.len(), 1);
        s.pass_all();
        assert_eq!(s.st.turn.active, B);
        assert!(s.st.actions_taken_this_turn.is_empty());
        s.pass();
        add(&mut s, fox);
        s.pass_all();
        answer(&mut s, true);
        assert_eq!(s.st.player(A).life, 44);
    }
}

#[test]
fn earlier_instances_resolve_without_a_second_offer_after_acceptance() {
    let (mut s, post, fox) = setup(WATCH);
    add(&mut s, fox);
    add(&mut s, fox);
    assert_eq!(s.st.stack.len(), 2);
    s.pass_all();
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    let first = s.events.len();
    for script in [&mut s, &mut saved] {
        answer(script, true);
        assert_eq!(script.st.stack.len(), 1);
        let view = player_view(&script.st, B);
        let [(source, _, who)] = view.actions_taken_this_turn[..] else {
            panic!("one choice")
        };
        assert_eq!((source, who), (post, A));
        script.st = load_json(&save_json(&script.st)).unwrap();
        script.pass_all();
        assert_eq!(script.kind(), ChoiceKind::Priority);
        assert!(script.st.stack.is_empty());
        assert_eq!(script.st.player(A).life, 42);
    }
    assert_eq!(s.events[first..], saved.events);
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}

#[test]
fn the_acceptance_is_recorded_before_it_can_trigger_itself() {
    let (mut s, _, _) = setup(RECUR);
    s.cast("Test Snack").pay().pass_all().pass_all();
    answer(&mut s, true);
    assert_eq!(s.st.player(A).life, 44);
    assert!(s.st.stack.is_empty());
}

#[test]
fn changing_control_allows_a_different_player_to_choose() {
    let (mut s, post, fox) = setup(WATCH);
    add(&mut s, fox);
    s.pass_all();
    answer(&mut s, true);
    s.pass()
        .cast("Test Borrow Post")
        .target_object(post)
        .pay()
        .pass_all()
        .pass();
    add(&mut s, fox);
    s.pass_all();
    assert_eq!(s.who(), B);
    answer(&mut s, true);
    assert_eq!(s.st.player(B).life, 42);
    assert_eq!(s.st.actions_taken_this_turn.len(), 2);
}

#[test]
fn different_or_unconfirmed_limit_shapes_fail_closed() {
    for bad in [
        WATCH.replace("ResolvedLimit$ 1", "ResolvedLimit$ 2"),
        WATCH.replace("ResolvedLimit$ 1", "ResolvedLimit$ 1 | ActivationLimit$ 1"),
        WATCH.replace("OptionalDecider$ You | ", ""),
        WATCH.replace("OptionalDecider$ You", "OptionalDecider$ Opponent"),
        WATCH.replace(
            "Do this only once each turn.",
            "This ability triggers only once each turn.",
        ),
        WATCH.replace("Defined$ You", "ValidTgts$ Player"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
