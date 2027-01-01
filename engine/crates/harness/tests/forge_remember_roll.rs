//! D-843. CR 603.12. A reflexive trigger remembers a roll.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, Response, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Dice Fox";
const FOX: &str = "Name:Test Dice Fox\nManaCost:1 G\nTypes:Creature Fox\nPT:1/2\n\
T:Mode$ DamageDone | ValidSource$ Card.Self | ValidTarget$ Player | CombatDamage$ True | Execute$ Throw | TriggerDescription$ Text.\n\
SVar:Throw:DB$ RollDice | Sides$ 6 | Modifier$ 1 | ResultSVar$ Roll | SubAbility$ Later\n\
SVar:Later:DB$ ImmediateTrigger | Execute$ Boost | RememberSVarAmount$ Roll | TriggerDescription$ Text.\n\
SVar:Boost:DB$ PutCounter | TargetMin$ 0 | TargetMax$ 2 | ValidTgts$ Creature | CounterType$ P1P1 | CounterNum$ K\n\
SVar:K:Count$TriggerRememberAmount\nOracle:Text.";
const OWL: &str = "Name:Test Dice Owl\nManaCost:1 U\nTypes:Creature Bird\nPT:1/2\nOracle:Text.";
const KILL: &str = "Name:Test Dice Fall\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const ECHO: &str = "Name:Test Dice Echo\nManaCost:1\nTypes:Artifact\nA:AB$ CopySpellAbility | Cost$ T | TargetType$ Triggered | ValidTgts$ Card,Emblem | SpellDescription$ Text.\nOracle:Text.";
fn before_roll(seed: u64) -> (Script, ObjectId, ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(&[FOX, OWL, KILL, ECHO], &[]),
        seed,
    );
    sc.turn(A, Step::BeginningOfCombat);
    for player in [A, B] {
        sc.library(player, "Forest", 7);
    }
    let fox = sc.card(A, Battlefield, NAME);
    let owl = sc.card(B, Battlefield, "Test Dice Owl");
    sc.card(A, Battlefield, "Test Dice Echo");
    sc.card(B, Hand, "Test Dice Fall");
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(fox)).join(" ");
    for phrase in [
        "roll a d6",
        "When you do",
        "up to two target creatures",
        "result",
    ] {
        assert!(text.contains(phrase), "{text}");
    }
    s.pass_all()
        .pick("attack", |_, o| matches!(o, OptionDesc::Attack { .. }));
    if s.kind() == ChoiceKind::DeclareAttackers {
        s.respond(Response::Pick(vec![]));
    }
    s.pass_all();
    if s.kind() == ChoiceKind::DeclareBlockers {
        s.respond(Response::Pick(vec![]));
    }
    s.pass_all();
    assert_eq!(s.st.stack.len(), 1);
    assert_eq!(s.kind(), ChoiceKind::Priority);
    assert_eq!(s.count(|e| matches!(e, Event::DiceRolled { .. })), 0);
    (s, fox, owl)
}
fn roll(s: &mut Script) -> u32 {
    s.pass_all();
    assert_eq!(s.kind(), ChoiceKind::ChooseTargets { slot: 0 });
    s.events
        .iter()
        .find_map(|e| match e {
            Event::DiceRolled {
                player: A,
                natural,
                sides: 6,
                modifier: 1,
            } => Some(natural[0] + 1),
            _ => None,
        })
        .unwrap()
}
#[test]
fn targets_are_announced_after_the_roll_and_checked_again_on_resolution() {
    for kill in [false, true] {
        let (mut s, fox, owl) = before_roll(843);
        let n = roll(&mut s);
        assert!(n > 1, "the damage amount is only one");
        let mut restored = Script::new(load_json(&save_json(&s.st)).unwrap());
        let mark = s.events.len();
        for g in [&mut s, &mut restored] {
            g.target_object(owl).target_object(fox);
            assert_eq!(g.st.stack.len(), 1);
            assert_eq!(g.st.stack.last().unwrap().facts.amount, n);
            if kill {
                g.pass()
                    .cast("Test Dice Fall")
                    .target_object(fox)
                    .pass_all();
            }
            g.pass_all();
            assert_eq!(g.st.object(owl).counters_of(CounterKind::PlusOne), n);
            if kill {
                assert!(!g.st.still_there(fox));
            } else {
                assert_eq!(g.st.object(fox).counters_of(CounterKind::PlusOne), n);
            }
        }
        assert_eq!(&s.events[mark..], &restored.events);
        assert_eq!(s.st.state_hash(), restored.st.state_hash());
    }
}
#[test]
fn the_trigger_can_be_copied_without_a_second_roll() {
    let (mut s, fox, owl) = before_roll(1);
    let n = roll(&mut s);
    s.target_object(owl).respond(Response::Pick(vec![]));
    let trigger = s.st.stack.last().unwrap().id;
    s.activate("Test Dice Echo")
        .target_object(trigger)
        .pass_all()
        .pass_all()
        .pass_all();
    assert_eq!(s.count(|e| matches!(e, Event::DiceRolled { .. })), 1);
    assert_eq!(s.st.object(owl).counters_of(CounterKind::PlusOne), n * 2);
    assert_eq!(s.st.object(fox).counters_of(CounterKind::PlusOne), 0);
}
#[test]
fn the_controller_can_choose_no_targets() {
    let (mut s, fox, owl) = before_roll(2);
    roll(&mut s);
    s.respond(Response::Pick(vec![]));
    s.pass_all();
    for id in [fox, owl] {
        assert_eq!(s.st.object(id).counters_of(CounterKind::PlusOne), 0);
    }
}
#[test]
fn reject_unrelated_bindings_or_an_expired_result() {
    for bad in [
        FOX.replace("RememberSVarAmount$ Roll", "RememberSVarAmount$ K"),
        FOX.replace(
            "RememberSVarAmount$ Roll",
            "RememberSVarAmount$ Roll | TriggerAmount$ 2",
        ),
        FOX.replace("CounterNum$ K", "CounterNum$ Roll"),
        FOX.replace("ResultSVar$ Roll", "ResultSVar$ Other"),
        FOX.replace("Count$TriggerRememberAmount", "Count$Unknown"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
