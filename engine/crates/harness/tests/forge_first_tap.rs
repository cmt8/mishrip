//! D-1473. First tap is public history for each permanent.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, Response, mana::ManaType::Green,
    player_view, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const SCOUT: &str = "Test Moor Scout";
const GUARD: &str = "Test Moor Guard";
const ELF: &str = "Name:Test Moor Scout\nManaCost:0\nTypes:Creature Elf\nPT:2/2\nA:AB$ Mana | Cost$ T | Produced$ G | SpellDescription$ Text.\nOracle:Text.";
const WATCH: &str = "Name:Test Moor Guard\nManaCost:0\nTypes:Enchantment\nT:Mode$ Taps | ValidCard$ Creature.YouCtrl | FirstTime$ True | PlayerTurn$ True | Execute$ Rise | TriggerZones$ Battlefield | TriggerDescription$ Text.\nSVar:Rise:DB$ Untap | Defined$ TriggeredCardLKICopy\nOracle:Text.";
const TALE: &str = "Name:Test Moor Story\nManaCost:0\nTypes:Enchantment\nS:Mode$ Continuous | Affected$ Creature.YouCtrl | AddTrigger$ Watch | Description$ Text.\nSVar:Watch:Mode$ Taps | ValidCard$ Card.Self | FirstTime$ True | PlayerTurn$ True | Execute$ Mark | TriggerDescription$ Text.\nSVar:Mark:DB$ PutCounter | Defined$ Self | CounterType$ P1P1 | CounterNum$ 1\nOracle:Text.";
const TOOL: &str = "Name:Test Moor Wheel\nManaCost:0\nTypes:Artifact\nA:AB$ Untap | Cost$ 0 | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
fn scene(active: PlayerId, step: Step, defs: &[&str]) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(defs, &[]),
        1473,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 12);
    }
    sc.turn(active, step);
    sc
}
#[test]
fn a_mana_tap_is_immediately_recorded_and_survives_a_save() {
    let mut sc = scene(A, Step::PrecombatMain, &[ELF, WATCH]);
    let id = sc.card(A, Battlefield, SCOUT);
    let host = sc.card(A, Battlefield, GUARD);
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(host)).join(" ");
    assert!(
        text.contains("first time") && text.contains("your turn"),
        "{text}"
    );
    s.tap(SCOUT, Green);
    assert!(s.st.object(id).tapped);
    assert_eq!(s.st.stack.len(), 1);
    assert!(
        player_view(&s.st, B)
            .battlefield
            .iter()
            .any(|o| o.id == id && o.tapped_this_turn)
    );
    let mut loaded = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut loaded] {
        g.pass_all();
        assert!(!g.st.object(id).tapped);
        g.tap(SCOUT, Green);
        assert!(g.st.object(id).tapped && g.st.stack.is_empty());
    }
    assert_eq!(s.st.state_hash(), loaded.st.state_hash());
}
#[test]
fn an_earlier_tap_counts_before_the_watcher_arrives() {
    let mut sc = scene(A, Step::PrecombatMain, &[ELF, WATCH, TOOL]);
    let id = sc.card(A, Battlefield, SCOUT);
    sc.card(A, Hand, GUARD);
    sc.card(A, Battlefield, "Test Moor Wheel");
    let mut s = Script::new(sc.build());
    s.tap(SCOUT, Green).cast(GUARD).pass_all();
    s.activate("Test Moor Wheel").target_object(id).pass_all();
    s.tap(SCOUT, Green);
    assert!(s.st.stack.is_empty() && s.st.object(id).tapped);
}
#[test]
fn a_granted_ability_observes_the_host_and_only_its_controllers_turn() {
    for active in [A, B] {
        let mut sc = scene(active, Step::PrecombatMain, &[ELF, TALE, TOOL]);
        let id = sc.card(A, Battlefield, SCOUT);
        sc.card(A, Battlefield, "Test Moor Story");
        sc.card(A, Battlefield, "Test Moor Wheel");
        let mut s = Script::new(sc.build());
        if active == B {
            s.pass();
        }
        s.tap(SCOUT, Green);
        assert_eq!(s.st.stack.len(), usize::from(active == A));
        if active == A {
            s.pass_all();
        }
        assert_eq!(
            s.st.object(id).counters_of(CounterKind::PlusOne),
            u32::from(active == A)
        );
        if s.who() != A {
            s.pass();
        }
        s.activate("Test Moor Wheel").target_object(id).pass_all();
        if s.who() != A {
            s.pass();
        }
        s.tap(SCOUT, Green);
        assert!(s.st.stack.is_empty());
    }
}
#[test]
fn an_attack_tap_is_the_first_even_though_the_creature_stays_in_combat() {
    let mut sc = scene(A, Step::BeginningOfCombat, &[ELF, WATCH]);
    let attacker = sc.card(A, Battlefield, SCOUT);
    sc.card(A, Battlefield, GUARD);
    let mut s = Script::new(sc.build());
    s.pass_all().pick("attack", |_, o| {
        *o == OptionDesc::Attack {
            attacker,
            defender: B,
        }
    });
    if s.kind() == ChoiceKind::DeclareAttackers {
        s.respond(Response::Pick(vec![]));
    }
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all();
    assert!(!s.st.object(attacker).tapped);
    assert_eq!(
        s.count(|e| matches!(e,Event::Tapped{object,..} if *object==attacker)),
        1
    );
    s.tap(SCOUT, Green);
    assert!(s.st.stack.is_empty());
}
#[test]
fn different_conditions_are_not_ignored() {
    for bad in [
        WATCH.replace("FirstTime$ True", "FirstTime$ False"),
        WATCH.replace("PlayerTurn$ True", "OpponentTurn$ True"),
        WATCH.replace("PlayerTurn$ True", "PlayerTurn$ True | Attacker$ False"),
        TALE.replace("FirstTime$ True", "FirstTime$ Unknown"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
