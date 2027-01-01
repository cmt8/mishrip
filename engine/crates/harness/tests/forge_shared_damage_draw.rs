//! D-1426. See docs/rules-notes/d1426-shared-damage-draw.md.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, Response, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const D: PlayerId = PlayerId(3);
const WATCH: &str = "Name:Test Ember Quill\nManaCost:2\nTypes:Artifact\n\
 T:Mode$ DamageAll | CombatDamage$ True | ValidSource$ Creature.OppCtrl | ValidTarget$ Opponent | TriggerZones$ Battlefield | Execute$ Share | TriggerDescription$ Text.\n\
 SVar:Share:DB$ Draw | Defined$ TriggeredSourcesController & You\nOracle:Text.";
const BIRD: &str = "Name:Test Ember Bird\nManaCost:1\nTypes:Creature Bird\nPT:1/2\nOracle:";
const DOUBLE: &str = "Name:Test Ember Owl\nManaCost:1\nTypes:Creature Bird\nPT:1/2\nK:Double Strike\nOracle:Double strike";
const TAKE: &str = "Name:Test Ember Borrow\nManaCost:0\nTypes:Instant\nA:SP$ GainControl | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const KILL: &str = "Name:Test Ember Doom\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Permanent | SpellDescription$ Text.\nOracle:Text.";
const FADE: &str = "Name:Test Ember Fog\nManaCost:0\nTypes:Instant\nA:SP$ Phases | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const STOP: &str = "Name:Test Ember Shield\nManaCost:0\nTypes:Instant\nA:SP$ PreventDamage | ValidTgts$ Any | Amount$ 4 | SpellDescription$ Text.\nOracle:Text.";
fn scene(owner: PlayerId) -> (Scenario, ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::commander(4),
        forge_test_catalog(&[WATCH, BIRD, DOUBLE, TAKE, KILL, FADE, STOP], &[]),
        1426,
    );
    sc.turn(A, Step::BeginningOfCombat);
    for p in [A, B, C, D] {
        sc.library(p, "Forest", 10);
    }
    let id = sc.card(owner, Battlefield, "Test Ember Quill");
    (sc, id)
}
fn attack(s: &mut Script, attacks: &[(ObjectId, PlayerId)]) {
    for _ in 0..28 {
        match s.kind() {
            ChoiceKind::Priority
                if !s.st.stack.is_empty() || s.st.turn.step == Step::PostcombatMain =>
            {
                return;
            }
            ChoiceKind::Priority => s.pass_all(),
            ChoiceKind::DeclareAttackers => {
                let picks = attacks
                    .iter()
                    .filter_map(|&(attacker, defender)| {
                        s.options()
                            .iter()
                            .position(|o| *o == OptionDesc::Attack { attacker, defender })
                    })
                    .collect();
                s.respond(Response::Pick(picks))
            }
            ChoiceKind::DeclareBlockers => s.respond(Response::Pick(vec![])),
            k => panic!("unexpected {k:?}"),
        };
    }
    panic!("no damage step")
}
fn draws(s: &Script) -> Vec<PlayerId> {
    s.events
        .iter()
        .filter_map(|e| {
            if let Event::Drew { player, .. } = e {
                Some(*player)
            } else {
                None
            }
        })
        .collect()
}
#[test]
fn cr_603_2c_one_group_for_a_controller_hitting_multiple_opponents() {
    let (mut sc, bell) = scene(B);
    let birds = sc.cards(A, Battlefield, &["Test Ember Bird"; 4]);
    sc.card(A, Hand, "Test Ember Doom");
    let mut s = Script::new(sc.build());
    let words = rules_text(s.st.card_def(bell)).join(" ");
    assert!(
        words.contains("creatures an opponent controls")
            && words.contains("you and the controller of those creatures each draw a card"),
        "{words}"
    );
    attack(
        &mut s,
        &[(birds[0], C), (birds[1], C), (birds[2], D), (birds[3], B)],
    );
    assert_eq!(s.st.stack.len(), 1);
    let trigger = &s.st.stack[0];
    assert_eq!(trigger.facts.amount, 2);
    assert_eq!(trigger.remembered, birds[..3]);
    s.cast("Test Ember Doom")
        .target_object(bell)
        .pass_all()
        .pass_all();
    assert_eq!(draws(&s), [A, B]);
}

#[test]
fn cr_608_2h_controllers_are_current_or_last_known_and_the_ability_controller_only_draws_once() {
    for remove in ["", "Test Ember Doom", "Test Ember Fog"] {
        let (mut sc, _) = scene(B);
        let birds = sc.cards(A, Battlefield, &["Test Ember Bird"; 3]);
        sc.card(B, Hand, "Test Ember Borrow");
        sc.card(C, Hand, "Test Ember Borrow");
        if !remove.is_empty() {
            sc.card(A, Hand, remove);
        }
        let mut s = Script::new(sc.build());
        attack(&mut s, &[(birds[0], C), (birds[1], D), (birds[2], B)]);
        assert_eq!(s.st.stack.len(), 1);
        s.pass()
            .pass()
            .cast("Test Ember Borrow")
            .target_object(birds[0])
            .pass_all();
        if !remove.is_empty() {
            s.cast(remove).target_object(birds[0]).pass_all();
        }
        s.pass()
            .cast("Test Ember Borrow")
            .target_object(birds[1])
            .pass_all();
        // The remaining creature still controlled by A hit B, so isn't in the group.
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut saved] {
            g.pass_all();
            assert_eq!(draws(g), [B, C], "{remove}");
        }
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
    }
}
#[test]
fn cr_121_2c_split_control_can_add_another_recipient_before_apnap_draws() {
    let (mut sc, _) = scene(D);
    let birds = sc.cards(A, Battlefield, &["Test Ember Bird"; 2]);
    sc.card(C, Hand, "Test Ember Borrow");
    sc.card(A, Hand, "Test Ember Doom");
    let mut s = Script::new(sc.build());
    attack(&mut s, &[(birds[0], B), (birds[1], B)]);
    s.pass()
        .pass()
        .cast("Test Ember Borrow")
        .target_object(birds[0])
        .pass_all();
    s.cast("Test Ember Doom")
        .target_object(birds[1])
        .pass_all()
        .pass_all();
    assert_eq!(draws(&s), [A, C, D]);
}
#[test]
fn each_combat_damage_step_is_fresh() {
    let (mut sc, _) = scene(B);
    let id = sc.card(A, Battlefield, "Test Ember Owl");
    let mut s = Script::new(sc.build());
    attack(&mut s, &[(id, D)]);
    s.pass_all();
    assert_eq!(draws(&s), [A, B]);
    attack(&mut s, &[]);
    s.pass_all();
    assert_eq!(draws(&s), [A, B, A, B]);
}
#[test]
fn your_own_creatures_damage_to_you_or_prevented_damage_do_not_qualify() {
    for (owner, target, shield) in [(A, B, false), (B, B, false), (B, C, true)] {
        let (mut sc, _) = scene(owner);
        let id = sc.card(A, Battlefield, "Test Ember Bird");
        sc.card(A, Hand, "Test Ember Shield");
        let mut s = Script::new(sc.build());
        if shield {
            s.cast("Test Ember Shield").target_player(target).pass_all();
        }
        attack(&mut s, &[(id, target)]);
        assert!(s.st.stack.is_empty());
        assert!(draws(&s).is_empty());
    }
}
#[test]
fn the_recipient_can_leave_before_the_trigger_is_placed_but_its_controller_cannot() {
    for seat in [B, C] {
        let (mut sc, _) = scene(B);
        sc.life(seat, 1);
        let birds = sc.cards(A, Battlefield, &["Test Ember Bird"; 2]);
        let mut s = Script::new(sc.build());
        attack(&mut s, &[(birds[0], C), (birds[1], B)]);
        assert!(!s.st.in_game(seat));
        if seat == B {
            assert!(s.st.stack.is_empty());
            assert!(draws(&s).is_empty());
        } else {
            s.pass_all();
            assert_eq!(draws(&s), [A, B]);
        }
    }
}

#[test]
fn a_source_group_cannot_be_reused_with_other_damage_filters() {
    for bad in [
        WATCH.replace("Creature.OppCtrl", "Creature.YouCtrl"),
        WATCH.replace("CombatDamage$ True", "CombatDamage$ False"),
        WATCH.replace("Opponent", "Player"),
        WATCH.replace("TriggeredSourcesController & You", "TriggeredTarget"),
        WATCH.replace("Draw |", "Draw | NumCards$ X |"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
