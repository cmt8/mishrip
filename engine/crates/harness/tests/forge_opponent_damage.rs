//! D-362. Invented scripts. See docs/rules-notes/d362-damage-totals.md.
use card_model::CounterKind;
use engine_core::testing::Scenario;
use engine_core::turn::Step;
use engine_core::zones::Zone::{Battlefield, Hand, Library};
use engine_core::{ChoiceKind, GameConfig, OptionDesc, PlayerId, Response, player_view};
use harness::script::Script;
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const CACHE: &str = "Name:Test Locked Cache\nManaCost:0\nTypes:Artifact\nK:Hideaway:2\n\
A:AB$ Play | Cost$ T | Defined$ ExiledWith | Amount$ All | Controller$ You | WithoutManaCost$ True | Optional$ True | ConditionCheckSVar$ Count | ConditionSVarCompare$ GE5 | SpellDescription$ Text.\n\
SVar:Count:Count$MaxOppDamageThisTurn\nOracle:Text.";
const PRIZE: &str = "Name:Test Cache Prize\nManaCost:6 G\nTypes:Sorcery\nA:SP$ GainLife | LifeAmount$ 3 | SpellDescription$ Text.\nOracle:Text.";
const PULSE: &str = "Name:Test Cache Pulse\nManaCost:0\nTypes:Instant\nA:SP$ DealDamage | ValidTgts$ Any | NumDmg$ 3 | SpellDescription$ Text.\nOracle:Text.";
const VENOM: &str = "Name:Test Cache Sting\nManaCost:0\nTypes:Instant\nK:Infect\nA:SP$ DealDamage | ValidTgts$ Any | NumDmg$ 2 | SpellDescription$ Text.\nOracle:Text.";
const DRAIN: &str = "Name:Test Cache Cost\nManaCost:0\nTypes:Instant\nA:SP$ LoseLife | ValidTgts$ Player | LifeAmount$ 6 | SpellDescription$ Text.\nOracle:Text.";
const WARD: &str = "Name:Test Cache Ward\nManaCost:0\nTypes:Instant\nA:SP$ PreventDamage | ValidTgts$ Any | Amount$ 2 | SpellDescription$ Text.\nOracle:Text.";

fn game() -> Script {
    start(None)
}

fn start(combat_life: Option<i32>) -> Script {
    const BEAR: &str = "Name:Test Cache Bear\nManaCost:2\nTypes:Creature Bear\nPT:3/1\nOracle:";
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[CACHE, PRIZE, PULSE, VENOM, DRAIN, WARD, BEAR], &[]),
        362,
    );
    for p in [A, B, C] {
        sc.library(p, "Forest", 10);
    }
    sc.turn(A, Step::PrecombatMain);
    if let Some(life) = combat_life {
        sc.life(B, life);
        sc.cards(A, Battlefield, &["Test Cache Bear", "Test Cache Bear"]);
    }
    sc.cards(
        A,
        Hand,
        &[
            "Test Locked Cache",
            "Test Cache Pulse",
            "Test Cache Pulse",
            "Test Cache Pulse",
            "Test Cache Sting",
            "Test Cache Cost",
            "Test Cache Ward",
        ],
    );
    sc.card(B, Hand, "Test Cache Pulse");
    sc.card(A, Library, "Test Cache Prize");
    let mut s = Script::new(sc.build());
    s.cast("Test Locked Cache").pass_all().pass_all();
    s.pick(
        "hide",
        |s, o| matches!(o,OptionDesc::Card{card} if s.name(*card)=="Test Cache Prize"),
    );
    s
}

#[test]
fn cr_120_3b_infect_counts_and_the_condition_is_checked_on_resolution() {
    let mut s = game();
    s.cast("Test Cache Pulse").target_player(B).pass_all();
    s.activate("Test Locked Cache")
        .cast("Test Cache Sting")
        .target_player(B)
        .pass_all();
    let player = s.st.player(B);
    assert_eq!(player.life_lost_this_turn, 3);
    assert_eq!(player.damage_received_this_turn, 5);
    assert_eq!(player.counters_of(CounterKind::POISON), 2);
    assert_eq!(
        player_view(&s.st, C).players[B.index()].damage_received_this_turn,
        5
    );
    let mut again = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut again] {
        g.pass_all();
        assert!(matches!(g.kind(), ChoiceKind::PlayNow { free: true, .. }));
        g.respond(Response::Pick(vec![0])).pass_all();
        assert_eq!(g.st.player(A).life, 43);
    }
    assert_eq!(save_json(&s.st), save_json(&again.st));
}

#[test]
fn cr_102_2_one_opponent_must_take_all_the_damage() {
    let mut s = game();
    for p in [B, C] {
        s.cast("Test Cache Pulse").target_player(p).pass_all();
    }
    s.cast("Test Cache Cost").target_player(B).pass_all();
    assert_eq!(s.st.player(B).life_lost_this_turn, 9);
    assert_eq!(s.st.player(B).damage_received_this_turn, 3);
    s.activate("Test Locked Cache").pass_all();
    assert_eq!(s.kind(), ChoiceKind::Priority);
    assert_eq!(s.st.zones.exile.len(), 1);
}

#[test]
fn cr_102_2_only_the_recipient_matters_even_for_self_damage() {
    for p in [A, B] {
        let mut s = game();
        s.cast("Test Cache Pulse").target_player(p).pass_all();
        s.pass()
            .cast("Test Cache Pulse")
            .target_player(p)
            .pass_all();
        assert_eq!(s.st.player(p).damage_received_this_turn, 6);
        s.activate("Test Locked Cache").pass_all();
        assert_eq!(matches!(s.kind(), ChoiceKind::PlayNow { .. }), p == B);
    }
}

#[test]
fn cr_615_6_only_unprevented_damage_counts() {
    for (spell, total) in [("Test Cache Sting", 3), ("Test Cache Pulse", 4)] {
        let mut s = game();
        s.cast("Test Cache Pulse").target_player(C).pass_all();
        s.cast("Test Cache Ward").target_player(C).pass_all();
        s.cast(spell).target_player(C).pass_all();
        assert_eq!(s.st.player(C).damage_received_this_turn, total);
        s.activate("Test Locked Cache").pass_all();
        assert_eq!(s.kind(), ChoiceKind::Priority);
    }
}

#[test]
fn cr_608_2h_turn_totals_expire_as_the_next_turn_starts() {
    let mut s = game();
    for _ in 0..2 {
        s.cast("Test Cache Pulse").target_player(B).pass_all();
    }
    assert_eq!(s.st.player(B).damage_received_this_turn, 6);
    for _ in 0..100 {
        if s.st.turn.active == B && s.kind() == ChoiceKind::Priority {
            assert_eq!(s.st.player(B).damage_received_this_turn, 0);
            s.pass().pass().activate("Test Locked Cache").pass_all();
            assert_eq!(s.kind(), ChoiceKind::Priority);
            return;
        }
        match s.kind() {
            ChoiceKind::Priority => s.pass(),
            ChoiceKind::DeclareAttackers | ChoiceKind::DeclareBlockers => {
                s.respond(Response::Pick(vec![]))
            }
            kind => panic!("unexpected {kind:?}"),
        };
    }
    panic!("next turn did not begin");
}

#[test]
fn cr_800_4_combat_damage_is_summed_and_departed_opponents_are_ignored() {
    for life in [40, 5] {
        let mut s = start(Some(life));
        for _ in 0..100 {
            if s.st.turn.step == Step::PostcombatMain && s.kind() == ChoiceKind::Priority {
                break;
            }
            match s.kind() {
                ChoiceKind::Priority => s.pass(),
                ChoiceKind::DeclareAttackers => {
                    let attacks = s
                        .options()
                        .iter()
                        .enumerate()
                        .filter_map(|(i, o)| {
                            matches!(o, OptionDesc::Attack { defender: B, .. }).then_some(i)
                        })
                        .collect::<Vec<_>>();
                    assert_eq!(attacks.len(), 1);
                    s.respond(Response::Pick(attacks))
                }
                ChoiceKind::DeclareBlockers => s.respond(Response::Pick(vec![])),
                kind => panic!("unexpected {kind:?}"),
            };
        }
        assert_eq!(s.st.turn.step, Step::PostcombatMain);
        assert_eq!(s.st.player(B).damage_received_this_turn, 6);
        assert_eq!(s.st.in_game(B), life > 6);
        s.activate("Test Locked Cache").pass_all();
        assert_eq!(matches!(s.kind(), ChoiceKind::PlayNow { .. }), life > 6);
    }
}

#[test]
fn reject_unrecognized_damage_statistics() {
    for bad in [
        "TotalOppDamageThisTurn",
        "MaxOppDamageThisGame",
        "MaxOppDamageThisTurn.Self",
    ] {
        assert!(!forge_test_blockers(&CACHE.replace("MaxOppDamageThisTurn", bad)).is_empty());
    }
}
