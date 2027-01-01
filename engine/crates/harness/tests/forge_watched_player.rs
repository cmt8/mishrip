//! D-487. A delayed ability watches only the opponent chosen by this spell.
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, Primitive, Response,
    testing::Scenario,
    turn::Step,
    zones::Zone::{Battlefield, Hand},
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const BOUNTY: &str = "Name:Test Moon Chase\nManaCost:0\nTypes:Instant\n\
 A:SP$ Effect | ValidTgts$ Opponent | RememberObjects$ TargetedPlayer | Triggers$ Bounty | SpellDescription$ Text.\n\
 SVar:Bounty:Mode$ DamageDone | CombatDamage$ True | ValidSource$ Creature.YouCtrl | ValidTarget$ Player.IsRemembered | Execute$ Gift | TriggerDescription$ Text.\n\
 SVar:Gift:DB$ GainLife | LifeAmount$ 2\nOracle:Text.";
const SCOUT: &str = "Name:Test Moon Scout\nManaCost:0\nTypes:Creature Scout\nPT:1/1\nOracle:Text.";
const DOUBLE: &str = "Name:Test Moon Duo\nManaCost:0\nTypes:Creature Scout\nPT:1/1\nK:Double Strike\nOracle:Double strike";
const PING: &str = "Name:Test Moon Needle\nManaCost:1\nTypes:Creature Scout\nPT:1/1\n\
 A:AB$ DealDamage | Cost$ 0 | ValidTgts$ Player | NumDmg$ 1 | SpellDescription$ Text.\nOracle:Text.";
fn setup(spec: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::free_for_all(3),
        forge_test_catalog(&[spec, SCOUT, DOUBLE, PING], &[]),
        487,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B, C] {
        sc.library(p, "Forest", 10);
    }
    sc.card(A, Hand, "Test Moon Chase");
    sc
}

fn combat(s: &mut Script, dest: &[PlayerId]) {
    let mut i = 0;
    for _ in 0..160 {
        if s.st.turn.step == Step::EndOfCombat {
            assert_eq!(i, dest.len());
            return;
        }
        match s.kind() {
            ChoiceKind::DeclareAttackers if i < dest.len() => {
                s.pick(
                    "attack",
                    |_, o| matches!(o,OptionDesc::Attack{defender,..} if *defender==dest[i]),
                );
                i += 1;
            }
            ChoiceKind::DeclareBlockers | ChoiceKind::DeclareAttackers => {
                s.respond(Response::Pick(vec![]));
            }
            ChoiceKind::Priority => {
                s.pass();
            }
            ChoiceKind::OrderTriggers => {
                s.respond(Response::Order((0..s.options().len()).collect()));
            }
            k => panic!("{k:?}"),
        }
    }
    panic!("combat did not finish");
}
#[test]
fn cr_603_7b_each_combat_hit_to_the_chosen_opponent() {
    for (dest, life) in [([B, B], 24), ([B, C], 22), ([C, C], 20)] {
        let mut sc = setup(BOUNTY);
        sc.cards(A, Battlefield, &["Test Moon Scout"; 2]);
        let mut s = Script::new(sc.build());
        let id = s.find(A, Hand, "Test Moon Chase").unwrap();
        let text = card_model::describe::rules_text(s.st.card_def(id)).join(" ");
        assert!(
            text.contains("target opponent") && text.contains("combat damage to that player"),
            "{text}"
        );
        s.cast("Test Moon Chase").target_player(B).pass_all();
        let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut replay] {
            combat(g, &dest);
            assert_eq!(g.st.player(A).life, life);
            assert_eq!(
                g.st.player(B).life,
                20 - dest.iter().filter(|p| **p == B).count() as i32
            );
        }
        assert_eq!(save_json(&s.st), save_json(&replay.st));
    }
}
#[test]
fn cr_510_4_first_strike_and_regular_damage_count_separately() {
    let mut sc = setup(BOUNTY);
    sc.card(A, Battlefield, "Test Moon Duo");
    let mut s = Script::new(sc.build());
    s.cast("Test Moon Chase").target_player(C).pass_all();
    combat(&mut s, &[C]);
    assert_eq!(s.st.player(A).life, 24);
    assert_eq!(s.st.player(C).life, 18);
    for _ in 0..120 {
        if s.st.turn.active == B {
            break;
        }
        if s.kind() == ChoiceKind::Priority {
            s.pass();
        } else if let Primitive::PickN { min, .. } = s.decision().prim {
            s.respond(Response::Pick((0..min).collect()));
        } else {
            panic!("{:?}", s.kind());
        }
    }
    assert_eq!(s.st.turn.active, B);
    assert!(s.st.delayed.is_empty());
}
#[test]
fn cr_603_7c_two_listeners_choose_independent_opponents() {
    let mut sc = setup(BOUNTY);
    sc.card(A, Battlefield, "Test Moon Scout");
    sc.card(A, Hand, "Test Moon Chase");
    let mut s = Script::new(sc.build());
    for p in [B, C] {
        s.cast("Test Moon Chase").target_player(p).pass_all();
    }
    combat(&mut s, &[B]);
    assert_eq!(s.st.player(A).life, 22);
}
#[test]
fn reject_a_missing_or_inconsistent_link() {
    for bad in [
        BOUNTY.replace("RememberObjects$ TargetedPlayer | ", ""),
        BOUNTY.replace("Player.IsRemembered", "Player"),
        BOUNTY.replace("ValidTgts$ Opponent", "ValidTgts$ Creature"),
        BOUNTY.replace("CombatDamage$ True", "CombatDamage$ False"),
        BOUNTY.replace("Triggers$ Bounty", "Triggers$ Bounty | Duration$ Permanent"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

#[test]
fn cr_510_2_noncombat_damage_never_starts_the_listener() {
    let mut sc = setup(BOUNTY);
    sc.card(A, Battlefield, "Test Moon Needle");
    let mut s = Script::new(sc.build());
    s.cast("Test Moon Chase").target_player(B).pass_all();
    s.activate("Test Moon Needle").target_player(B).pass_all();
    assert_eq!(s.st.player(B).life, 19);
    assert_eq!(s.st.player(A).life, 20);
    assert!(s.st.stack.is_empty());
}

#[test]
fn cr_700_2c_a_priced_mode_remembers_its_own_target() {
    let spec = BOUNTY.replace(
        "A:SP$ Effect",
        "K:Spree\nA:SP$ Charm | Choices$ Small,Big | CharmNum$ 2 | MinCharmNum$ 1\n\
        SVar:Small:DB$ GainLife | LifeAmount$ 3 | ModeCost$ 1 | SpellDescription$ Text.\n\
        SVar:Big:DB$ Effect | ModeCost$ 1",
    );
    let mut sc = setup(&spec);
    sc.card(A, Battlefield, "Test Moon Scout");
    sc.cards(A, Battlefield, &["Forest"; 2]);
    let mut s = Script::new(sc.build());
    s.cast("Test Moon Chase");
    s.pick(
        "both",
        |_, o| matches!(o,OptionDesc::Spree{modes,..} if modes==&[0,1]),
    );
    s.target_player(C).pay().pass_all();
    assert_eq!(s.st.player(A).life, 23);
    combat(&mut s, &[C]);
    assert_eq!(s.st.player(A).life, 25);
}
