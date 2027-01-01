//! D-1773. Track targeting events even before a permanent gains a trigger.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, PlayerId,
    actions::{GameAction, execute},
    player_view,
    testing::Scenario,
    turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const FOX: &str = "Name:Test River Kitsune\nManaCost:0\nTypes:Creature Fox\nPT:2/5\nOracle:";
const SHIELD: &str = "Name:Test River Shield\nManaCost:0\nTypes:Enchantment\n\
S:Mode$ Continuous | Affected$ Creature.YouCtrl | AddTrigger$ Guard | AddSVar$ Deny & Targeting | Description$ Text.\n\
SVar:Guard:Mode$ BecomesTarget | ValidTarget$ Card.Self | TriggerZones$ Battlefield | FirstTime$ True | Execute$ Deny | TriggerDescription$ Text.\n\
SVar:Deny:DB$ Counter | Defined$ TriggeredSourceSA\nSVar:Targeting:Counter\nOracle:Text.";
const MOUSE: &str = "Name:Test River Mouse\nManaCost:0\nTypes:Creature Mouse\nPT:2/5\n\
T:Mode$ BecomesTarget | ValidTarget$ Card.Self | ValidSource$ SpellAbility.YouCtrl | TriggerZones$ Battlefield | Valiant$ True | Execute$ Grow | TriggerDescription$ Text.\n\
SVar:Grow:DB$ PutCounter | Defined$ Self | CounterType$ P1P1 | CounterNum$ 1\nOracle:Whenever this creature becomes the target of a spell or ability you control for the first time each turn, put a +1/+1 counter on it.";
const HIT: &str = "Name:Test Ice Needle\nManaCost:0\nTypes:Instant\nA:SP$ DealDamage | ValidTgts$ Any | NumDmg$ 1 | SpellDescription$ Text.\nOracle:Text.";
const DOUBLE: &str = "Name:Test Ice Fork\nManaCost:0\nTypes:Instant\nA:SP$ DealDamage | ValidTgts$ Creature | NumDmg$ 1 | SubAbility$ More | SpellDescription$ Text.\nSVar:More:DB$ DealDamage | ValidTgts$ Creature | NumDmg$ 1\nOracle:Text.";
const WAND: &str = "Name:Test Ice Wand\nManaCost:0\nTypes:Artifact\nA:AB$ DealDamage | Cost$ T | ValidTgts$ Any | NumDmg$ 1 | SpellDescription$ Text.\nOracle:Text.";
const COPY: &str = "Name:Test River Echo\nManaCost:0\nTypes:Instant\nA:SP$ CopySpellAbility | ValidTgts$ Instant,Sorcery | TargetType$ Spell | MayChooseTarget$ True | SpellDescription$ Text.\nOracle:Copy target spell. You may choose new targets for the copy.";
const CHANGE: &str = "Name:Test River Bend\nManaCost:0\nTypes:Instant\nA:SP$ ChangeTargets | TargetType$ Spell | Optional$ True | ValidTgts$ Card | SpellDescription$ Text.\nOracle:You may choose new targets for target spell.";
const TAKE: &str = "Name:Test River Pull\nManaCost:0\nTypes:Instant\nA:SP$ GainControl | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(
            &[FOX, SHIELD, MOUSE, HIT, DOUBLE, WAND, COPY, CHANGE, TAKE],
            &[],
        ),
        1773,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 9);
        sc.cards(p, Hand, &["Test Ice Needle"; 4]);
        sc.card(p, Battlefield, "Test Ice Wand");
    }
    sc.turn(A, Step::PostcombatMain);
    sc
}
fn history(s: &Script, id: ObjectId, viewer: PlayerId) -> Vec<PlayerId> {
    player_view(&s.st, viewer)
        .battlefield
        .into_iter()
        .find(|o| o.id == id)
        .unwrap()
        .targeted_by_this_turn
}
#[test]
fn choose_all_targets_before_recording_and_count_a_repeated_one_once() {
    let mut sc = scene();
    let id = sc.card(A, Battlefield, "Test River Kitsune");
    let shield = sc.card(A, Battlefield, "Test River Shield");
    sc.card(A, Hand, "Test Ice Fork");
    let mut s = Script::new(sc.build());
    let words = rules_text(s.st.card_def(shield)).join(" ");
    assert!(
        words.contains("first time each turn") && words.contains("counter that spell or ability"),
        "{words}"
    );
    s.cast("Test Ice Fork").target_object(id);
    assert!(history(&s, id, B).is_empty());
    assert!(s.st.pending_triggers.is_empty());
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.target_object(id).pay();
        assert_eq!(history(g, id, B), [A]);
        assert_eq!(g.st.stack.len(), 2);
        g.pass_all();
        assert!(g.st.stack.is_empty());
        assert_eq!(g.count(|e| matches!(e, Event::Countered { .. })), 1);
        g.pass()
            .activate("Test Ice Wand")
            .target_object(id)
            .pay()
            .pass_all();
        assert_eq!(g.st.object(id).damage_marked, 1);
        assert_eq!(history(g, id, A), [A, B]);
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
#[test]
fn the_first_event_predates_a_grant_and_survives_phasing() {
    let mut sc = scene();
    let old = sc.card(A, Battlefield, "Test River Kitsune");
    let fresh = sc.card(A, Battlefield, "Test River Kitsune");
    sc.card(A, Hand, "Test River Shield");
    let mut s = Script::new(sc.build());
    s.cast("Test Ice Needle").target_object(old).pass_all();
    execute(&mut s.st, GameAction::PhaseOut { objects: vec![old] });
    execute(&mut s.st, GameAction::PhaseIn { objects: vec![old] });
    s.cast("Test River Shield").pass_all();
    s.cast("Test Ice Needle").target_object(old).pass_all();
    assert_eq!(s.st.object(old).damage_marked, 2);
    s.pass()
        .activate("Test Ice Wand")
        .target_object(fresh)
        .pay();
    assert_eq!(s.st.stack.len(), 2);
    s.pass_all();
    assert!(s.st.stack.is_empty());
    assert_eq!(s.st.object(fresh).damage_marked, 0);
}
#[test]
fn turn_change_clears_history_even_on_a_phased_out_permanent() {
    let mut sc = scene();
    let id = sc.card(A, Battlefield, "Test River Kitsune");
    sc.card(A, Battlefield, "Test River Shield");
    let mut s = Script::new(sc.build());
    s.cast("Test Ice Needle").target_object(id).pass_all();
    execute(&mut s.st, GameAction::PhaseOut { objects: vec![id] });
    for _ in 0..16 {
        if s.st.turn.active == B {
            break;
        }
        s.pass();
    }
    assert_eq!(s.st.turn.active, B);
    assert!(s.st.object(id).targeted_by_this_turn.is_empty());
    execute(&mut s.st, GameAction::PhaseIn { objects: vec![id] });
    s.cast("Test Ice Needle").target_object(id).pass_all();
    assert_eq!(s.st.object(id).damage_marked, 0);
    assert_eq!(s.count(|e| matches!(e, Event::Countered { .. })), 2);
}
#[test]
fn valiant_ignores_an_opponents_spell_but_observes_an_ability_and_a_later_spell() {
    let mut sc = scene();
    let id = sc.card(A, Battlefield, "Test River Mouse");
    let mut s = Script::new(sc.build());
    let words = rules_text(s.st.card_def(id)).join(" ");
    assert!(
        words.contains("you control for the first time each turn"),
        "{words}"
    );
    s.pass()
        .cast("Test Ice Needle")
        .target_object(id)
        .pass_all();
    assert!(s.st.stack.is_empty());
    s.activate("Test Ice Wand")
        .target_object(id)
        .pay()
        .pass_all()
        .pass_all();
    s.cast("Test Ice Needle").target_object(id).pass_all();
    assert_eq!(s.st.object(id).counters_of(CounterKind::PlusOne), 1);
    assert_eq!(s.st.object(id).damage_marked, 3);
}
#[test]
fn valiant_checks_the_current_controller_against_prior_targeting_players() {
    let mut sc = scene();
    let id = sc.card(B, Battlefield, "Test River Mouse");
    sc.card(A, Hand, "Test River Pull");
    let mut s = Script::new(sc.build());
    s.cast("Test River Pull").target_object(id).pass_all();
    s.cast("Test Ice Needle").target_object(id).pass_all();
    assert_eq!(s.st.object(id).counters_of(CounterKind::PlusOne), 0);
    assert_eq!(s.st.object(id).damage_marked, 1);
    assert_eq!(s.kind(), ChoiceKind::Priority);
}
#[test]
fn cr_115_7_and_707_10_redirected_and_copied_spells_can_be_the_first_target_event() {
    for name in ["Test River Bend", "Test River Echo"] {
        let mut sc = scene();
        let id = sc.card(A, Battlefield, "Test River Mouse");
        sc.card(A, Hand, name);
        let mut s = Script::new(sc.build());
        s.cast("Test Ice Needle").target_player(B);
        let spell = s.st.stack.last().unwrap().id;
        s.cast(name)
            .target_object(spell)
            .pass_all()
            .target_object(id);
        assert_eq!(history(&s, id, B), [A]);
        s.pass_all().pass_all();
        assert_eq!(s.st.object(id).counters_of(CounterKind::PlusOne), 1);
        assert_eq!(s.st.object(id).damage_marked, 1);
    }
}
#[test]
fn do_not_confuse_other_first_events_with_these_self_triggers() {
    for bad in [
        SHIELD.replace("FirstTime$ True", "FirstTime$ False"),
        SHIELD.replace("Card.Self", "Creature.YouCtrl+inZoneBattlefield"),
        SHIELD.replace("FirstTime$ True", "FirstTime$ True | ValidSource$ Spell"),
        MOUSE.replace("SpellAbility.YouCtrl", "SpellAbility.OppCtrl"),
        MOUSE.replace("Valiant$ True", "FirstTime$ True | Valiant$ True"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
