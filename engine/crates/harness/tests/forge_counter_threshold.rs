//! D-1130. See docs/rules-notes/d1130-counter-threshold.md.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{Event, GameConfig, PlayerId, testing::Scenario, turn::Step, zones::Zone::*};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const WIN: &str = "Name:Test Crown\nManaCost:3\nTypes:Artifact\n\
T:Mode$ Always | TriggerZones$ Battlefield | IsPresent$ Card.Self+counters_GEX_CHARGE+YouCtrl | Execute$ Crown | TriggerDescription$ Text.\n\
SVar:X:Number$3\nSVar:Crown:DB$ WinsGame | Defined$ You\nOracle:When Test Crown has three or more charge counters on it, you win the game.";
const LOSS: &str = "Name:Test Clock\nManaCost:2\nTypes:Artifact\n\
T:Mode$ Always | TriggerZones$ Battlefield | IsPresent$ Card.Self+counters_GE2_TIME | Execute$ Break | TriggerDescription$ Text.\n\
SVar:Break:DB$ Sacrifice | SubAbility$ Drain\nSVar:Drain:DB$ LoseLife | Defined$ Opponent | LifeAmount$ 7\nOracle:When Test Clock has two or more time counters on it, sacrifice it and each opponent loses 7 life.";
const ADD: &str = "Name:Test Rush\nManaCost:0\nTypes:Instant\nA:SP$ PutCounter | ValidTgts$ Permanent | CounterType$ CHARGE | CounterNum$ 2 | SpellDescription$ Text.\nOracle:Text.";
const TAKE: &str = "Name:Test Drain\nManaCost:0\nTypes:Instant\nA:SP$ RemoveCounter | ValidTgts$ Permanent | CounterType$ CHARGE | CounterNum$ All | SpellDescription$ Text.\nOracle:Text.";
const STOP: &str = "Name:Test Stop\nManaCost:0\nTypes:Instant\nA:SP$ Counter | TargetType$ Triggered | ValidTgts$ Card | SpellDescription$ Text.\nOracle:Counter target triggered ability.";
const BREAK: &str = "Name:Test Break\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Permanent | SpellDescription$ Text.\nOracle:Text.";

fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[WIN, LOSS, ADD, TAKE, STOP, BREAK], &[]),
        1130,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B, C] {
        sc.library(p, "Forest", 8);
    }
    sc.cards(
        A,
        Hand,
        &["Test Rush", "Test Drain", "Test Stop", "Test Break"],
    );
    sc
}
#[test]
fn overshoot_checks_only_that_kind_and_removing_counters_does_not_cancel_the_trigger() {
    let mut sc = scene();
    let id = sc.card(A, Battlefield, "Test Crown");
    sc.counters(id, CounterKind::CHARGE, 2);
    sc.counters(id, CounterKind::TIME, 7);
    let mut g = Script::new(sc.build());
    let text = rules_text(g.st.card_def(id)).join(" ");
    assert!(
        text.contains("3 or more charge counters") && text.contains("you win"),
        "{text}"
    );
    assert!(g.st.stack.is_empty());
    g.cast("Test Rush").target_object(id).pass_all();
    assert_eq!(g.st.object(id).counters_of(CounterKind::CHARGE), 4);
    assert_eq!(g.st.stack.len(), 1);
    let mut saved = Script::new(load_json(&save_json(&g.st)).unwrap());
    let n = g.events.len();
    for s in [&mut g, &mut saved] {
        s.cast("Test Drain").target_object(id).pass_all();
        assert_eq!(s.st.object(id).counters_of(CounterKind::CHARGE), 0);
        assert_eq!(s.st.stack.len(), 1);
        s.pass_all();
        assert_eq!(s.st.result.as_ref().unwrap().winner, Some(A));
    }
    assert_eq!(g.st.state_hash(), saved.st.state_hash());
    assert_eq!(&g.events[n..], saved.events);
}
#[test]
fn countering_the_ability_checks_the_state_again_and_triggers_once() {
    let mut sc = scene();
    let id = sc.card(B, Battlefield, "Test Crown");
    sc.counters(id, CounterKind::CHARGE, 3);
    let mut g = Script::new(sc.build());
    assert_eq!(g.st.stack.len(), 1);
    let first = g.st.stack[0].id;
    g.cast("Test Stop").target_object(first).pass_all();
    assert_eq!(g.st.stack.len(), 1);
    assert_ne!(g.st.stack[0].id, first);
    assert_eq!(
        g.count(|e| matches!(e,Event::Triggered{source,..} if *source==id)),
        2
    );
    g.pass_all();
    assert_eq!(g.st.result.as_ref().unwrap().winner, Some(B));
}
#[test]
fn unconditional_life_loss_reaches_each_opponent_even_if_the_source_is_gone() {
    for gone in [false, true] {
        let mut sc = scene();
        let id = sc.card(A, Battlefield, "Test Clock");
        sc.counters(id, CounterKind::TIME, 2);
        let mut g = Script::new(sc.build());
        assert_eq!(g.st.stack.len(), 1);
        if gone {
            g.cast("Test Break").target_object(id).pass_all();
        }
        g.pass_all();
        assert!(g.find(A, Graveyard, "Test Clock").is_some());
        assert_eq!(g.st.player(A).life, 40);
        for p in [B, C] {
            assert_eq!(g.st.player(p).life, 33);
        }
        assert!(g.st.stack.is_empty());
    }
}
#[test]
fn other_comparisons_dynamic_values_and_filtered_states_stay_blocked() {
    for bad in [
        WIN.replace("Number$3", "Number$0"),
        WIN.replace("Number$3", "Count$YourLifeTotal"),
        WIN.replace("GEX_CHARGE", "GTX_CHARGE"),
        WIN.replace("+YouCtrl", "+OppCtrl"),
        WIN.replace("Card.Self", "Card.Other"),
        LOSS.replace("Always |", "Always | PlayerTurn$ True |"),
        LOSS.replace("Battlefield", "Graveyard"),
        LOSS.replace("GE2", "GE-2"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

#[test]
fn an_exact_count_affects_power_and_the_state_trigger_can_remove_all() {
    let card = "Name:Test Springtail\nManaCost:2\nTypes:Creature Insect\nPT:2/2\n\
S:Mode$ Continuous | AffectedDefined$ Self | Affected$ Card.counters_EQ1_CHARGE | AddPower$ 1 | AddToughness$ 1 | Description$ Text.\n\
T:Mode$ Always | TriggerZones$ Battlefield | IsPresent$ Card.Self+counters_GE3_CHARGE | Execute$ Reset | TriggerDescription$ Text.\n\
SVar:Reset:DB$ RemoveCounter | CounterType$ CHARGE | CounterNum$ All\nOracle:Text.";
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[card, ADD], &[]),
        1130,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    let id = sc.card(A, Battlefield, "Test Springtail");
    sc.counters(id, CounterKind::CHARGE, 1);
    sc.card(A, Hand, "Test Rush");
    let mut g = Script::new(sc.build());
    let text = rules_text(g.st.card_def(id)).join(" ");
    assert!(text.contains("exactly one charge counter on it"), "{text}");
    assert_eq!(engine_core::layers::chars(&g.st, id).power, Some(3));
    g.cast("Test Rush").target_object(id).pass_all();
    assert_eq!(g.st.stack.len(), 1);
    assert_eq!(engine_core::layers::chars(&g.st, id).power, Some(2));
    g.pass_all();
    assert!(g.st.stack.is_empty());
    assert_eq!(g.st.object(id).counters_of(CounterKind::CHARGE), 0);
}

// D-2204. CR 603.8, 118.12 and 400.7. Hitting a counter threshold
// during payment triggers above the activation and is not rechecked.
#[test]
fn exile_for_life_and_the_paid_activation_are_independent() {
    let mechanism="Name:Test Brass Kettle
ManaCost:2
Types:Artifact
A:AB$ Draw | Cost$ T AddCounter<1/CHARGE> | NumCards$ 1
T:Mode$ Always | TriggerZones$ Battlefield | IsPresent$ Card.Self+counters_GE3_CHARGE | Execute$ Finish
SVar:Finish:DB$ ChangeZone | Origin$ Battlefield | Destination$ Exile | Defined$ Self | RememberChanged$ True | SubAbility$ Heal
SVar:Heal:DB$ GainLife | LifeAmount$ 3 | ConditionPresent$ Card.Self | ConditionDefined$ Remembered | ConditionCompare$ GE1
Oracle:Text.";
    for response in [None, Some("Test Break"), Some("Test Drain")] {
        let mut sc = Scenario::new(
            GameConfig::commander(2),
            forge_test_catalog(&[mechanism, BREAK, TAKE], &[]),
            2204,
        );
        for p in [A, B] {
            sc.library(p, "Forest", 9);
        }
        sc.turn(A, Step::PrecombatMain);
        let id = sc.card(A, Battlefield, "Test Brass Kettle");
        sc.counters(id, CounterKind::CHARGE, 2);
        if let Some(card) = response {
            sc.card(A, Hand, card);
        }
        let mut s = Script::new(sc.build());
        s.activate("Test Brass Kettle").pay();
        assert_eq!(s.st.stack.len(), 2);
        if let Some(card) = response {
            s.cast(card).target_object(id).pay().pass_all();
        }
        let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut replay] {
            let paid = response != Some("Test Break");
            g.pass_all();
            assert_eq!(g.st.player(A).life, if paid { 43 } else { 40 });
            assert_eq!(g.find(A, Exile, "Test Brass Kettle").is_some(), paid);
            assert_eq!(g.st.zones.list(Hand, A).len(), 0);
            g.pass_all();
            assert_eq!(g.st.zones.list(Hand, A).len(), 1);
        }
        assert_eq!(s.st.state_hash(), replay.st.state_hash());
    }
    for bad in [
        mechanism.replace("ConditionCompare$ GE1", "ConditionCompare$ EQ0"),
        mechanism.replace(
            "Card.Self | ConditionDefined",
            "Card.Other | ConditionDefined",
        ),
        mechanism.replace("Destination$ Exile", "Destination$ Hand"),
        mechanism.replace("LifeAmount$ 3", "LifeAmount$ 3 | Defined$ Opponent"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty());
    }
}
