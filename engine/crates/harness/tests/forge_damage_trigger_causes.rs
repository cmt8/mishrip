//! D-1628. See docs/rules-notes/d1628-damage-trigger-causes.md.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, Response, player_view,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const DEALER: &str = "Name:Test Raid Echo\nManaCost:3\nTypes:Artifact\n\
S:Mode$ Panharmonicon | ValidMode$ DamageDone,DamageDoneOnce,DamageDealtOnce,DamageAll | ValidSource$ Creature.YouCtrl | CombatDamage$ True | ValidTarget$ Player | ValidCard$ Permanent.YouCtrl | Description$ Text.\nOracle:Text.";
const VICTIM: &str = "Name:Test Pain Echo\nManaCost:3\nTypes:Artifact\n\
S:Mode$ Panharmonicon | ValidMode$ DamageDoneOnce,DamageDone | ValidTarget$ Creature.YouCtrl | ValidCard$ Permanent.YouCtrl | Description$ Text.\nOracle:Text.";
const WATCH: &str = "Name:Test Echo Shrine\nManaCost:2\nTypes:Enchantment\n\
T:Mode$ DamageDoneOnce | ValidTarget$ Player | TriggerZones$ Battlefield | Execute$ Heal | TriggerDescription$ Text.\n\
SVar:Heal:DB$ GainLife | LifeAmount$ 1\nOracle:Text.";
const FOX: &str = "Name:Test Echo Fox\nManaCost:1\nTypes:Creature Fox\nPT:2/3\n\
A:AB$ DealDamage | Cost$ T | ValidTgts$ Any | NumDmg$ 1 | SpellDescription$ Text.\nOracle:Text.";
fn scene(watch: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[DEALER, VICTIM, watch, FOX], &[]),
        1628,
    );
    sc.turn(A, Step::BeginningOfCombat);
    for p in [A, B, C] {
        sc.library(p, "Forest", 8);
    }
    sc.card(A, Battlefield, "Test Echo Shrine");
    sc
}
fn through_damage(s: &mut Script, attacks: &[(ObjectId, PlayerId)]) {
    for _ in 0..25 {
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
            ChoiceKind::OrderTriggers => {
                s.respond(Response::Order((0..s.options().len()).collect()))
            }
            other => panic!("{other:?}"),
        };
    }
    panic!("combat did not finish");
}
#[test]
fn one_additional_occurrence_per_effect_per_group_with_the_original_recipients() {
    for (mode, expected) in [
        ("DamageDoneOnce", 6),
        ("DamageDone", 9),
        ("DamageDealtOnce", 9),
    ] {
        let mut sc = scene(&WATCH.replace("DamageDoneOnce", mode));
        let echo = sc.card(A, Battlefield, "Test Raid Echo");
        sc.card(A, Battlefield, "Test Raid Echo");
        sc.card(A, Battlefield, "Test Pain Echo");
        let attacks = [B, B, C].map(|p| (sc.card(A, Battlefield, "Test Echo Fox"), p));
        let mut s = Script::new(sc.build());
        let words = rules_text(s.st.card_def(echo)).join(" ");
        assert!(
            words.contains("a creature you control dealing combat damage to a player"),
            "{words}"
        );
        let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
        let mark = s.events.len();
        for g in [&mut s, &mut replay] {
            through_damage(g, &attacks);
            assert_eq!(g.st.stack.len(), expected);
            assert_eq!(
                g.st.stack
                    .iter()
                    .filter(|so| so.facts.player == Some(C))
                    .count(),
                3
            );
            if mode == "DamageDoneOnce" {
                assert_eq!(
                    g.st.stack.iter().filter(|so| so.facts.amount == 4).count(),
                    3
                );
            }
            while !g.st.stack.is_empty() {
                g.pass_all();
            }
            assert_eq!(g.st.player(A).life, 40 + expected as i32);
        }
        assert_eq!(s.events[mark..], replay.events);
        assert_eq!(s.st.state_hash(), replay.st.state_hash());
        assert_eq!(player_view(&s.st, B), player_view(&replay.st, B));
    }
}
#[test]
fn controller_of_dealer_and_controller_of_trigger_are_both_checked() {
    let mut sc = scene(WATCH);
    sc.card(B, Battlefield, "Test Echo Shrine");
    sc.card(A, Battlefield, "Test Raid Echo");
    sc.card(B, Battlefield, "Test Raid Echo");
    let fox = sc.card(A, Battlefield, "Test Echo Fox");
    let mut s = Script::new(sc.build());
    through_damage(&mut s, &[(fox, B)]);
    assert_eq!(s.st.stack.len(), 3);
    assert_eq!(s.st.stack.iter().filter(|so| so.controller == A).count(), 2);
}
#[test]
fn a_player_group_carries_all_dealers_and_respects_once_per_turn() {
    let watch = WATCH.replace(
        "DamageDoneOnce | ValidTarget$ Player",
        "DamageAll | ValidSource$ Creature.YouCtrl | ValidTarget$ Player | CombatDamage$ True",
    );
    for once in [false, true] {
        let mut sc = scene(&if once {
            watch.replace("Execute$ Heal", "Execute$ Heal | ActivationLimit$ 1")
        } else {
            watch.clone()
        });
        sc.card(A, Battlefield, "Test Raid Echo");
        let attacks = [B, C].map(|p| (sc.card(A, Battlefield, "Test Echo Fox"), p));
        let mut s = Script::new(sc.build());
        through_damage(&mut s, &attacks);
        assert_eq!(s.st.stack.len(), if once { 1 } else { 2 });
        for so in &s.st.stack {
            assert!(so.facts.was_dealt_damage(B) && so.facts.was_dealt_damage(C));
        }
    }
}
#[test]
fn noncombat_damage_only_matches_the_damaged_creature_restriction() {
    for player in [None, Some(A), Some(B)] {
        let mut sc = scene(&WATCH.replace("ValidTarget$ Player", "ValidTarget$ Player,Creature"));
        sc.card(A, Battlefield, "Test Raid Echo");
        let echo = sc.card(A, Battlefield, "Test Pain Echo");
        let dealer = sc.card(A, Battlefield, "Test Echo Fox");
        let target = sc.card(player.unwrap_or(B), Battlefield, "Test Echo Fox");
        let mut s = Script::new(sc.build());
        let words = rules_text(s.st.card_def(echo)).join(" ");
        assert!(
            words.contains("a creature you control being dealt damage"),
            "{words}"
        );
        s.pick(
            "activate dealer",
            |_, o| matches!(o,OptionDesc::ActivateAbility{source,..} if *source==dealer),
        );
        if player.is_some() {
            s.target_object(target);
        } else {
            s.target_player(B);
        }
        s.pay().pass_all();
        if s.kind() == ChoiceKind::OrderTriggers {
            s.respond(Response::Order((0..s.options().len()).collect()));
        }
        assert_eq!(s.st.stack.len(), if player == Some(A) { 2 } else { 1 });
    }
}
#[test]
fn reject_crossed_filters_and_partial_modes() {
    for text in [
        DEALER.replace("CombatDamage$ True", "CombatDamage$ False"),
        DEALER.replace("DamageAll", "DamageDone"),
        DEALER.replace("ValidTarget$ Player", "ValidTarget$ Opponent"),
        VICTIM.replace("ValidCard$", "CombatDamage$ True | ValidCard$"),
        VICTIM.replace("ValidCard$", "ValidSource$ Creature | ValidCard$"),
    ] {
        assert!(!forge_test_blockers(&text).is_empty(), "{text}");
    }
}
