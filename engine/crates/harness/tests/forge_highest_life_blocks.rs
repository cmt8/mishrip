//! D-772. See docs/rules-notes/d772-highest-life-blocks.md.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, Response, player_view, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const VEIL: &str = "Name:Test Dew Veil\nManaCost:1\nTypes:Artifact\n\
A:AB$ ChoosePlayer | Cost$ 1 T | Defined$ You | Choices$ Player.withMostLife | ChoiceTitle$ Pick a player. | SubAbility$ Rule | SpellDescription$ Text.\n\
SVar:Rule:DB$ Effect | ValidTgts$ Creature | RememberObjects$ ChosenPlayer & Targeted | ExileOnMoved$ Battlefield | StaticAbilities$ Restrict\n\
SVar:Restrict:Mode$ CantBlockBy | ValidAttacker$ Creature.IsRemembered | ValidBlocker$ Creature.RememberedPlayerCtrl\nOracle:Text.";
const FOX: &str = "Name:Test Dew Fox\nManaCost:1\nTypes:Creature Fox\nPT:2/3\nOracle:";
const HEAL: &str = "Name:Test Dew Rain\nManaCost:0\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Gain 1 life.";
const DUST: &str = "Name:Test Dry Dust\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Permanent | SpellDescription$ Text.\nOracle:Destroy target permanent.";
fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[VEIL, FOX, HEAL, DUST], &[]),
        772,
    );
    for p in [A, B, C] {
        sc.library(p, "Forest", 8);
    }
    sc.turn(A, Step::BeginningOfCombat);
    sc.cards(A, Battlefield, &["Forest", "Test Dew Veil"]);
    sc.cards(A, Hand, &["Test Dew Rain", "Test Dry Dust"]);
    sc.life(C, 38);
    sc
}
#[test]
fn choose_among_ties_and_only_restrict_that_players_blockers_against_that_attacker() {
    for selected in [A, B] {
        let mut sc = scene();
        let fox = sc.card(A, Battlefield, "Test Dew Fox");
        let other = sc.card(A, Battlefield, "Test Dew Fox");
        let blocker = sc.card(B, Battlefield, "Test Dew Fox");
        let mut s = Script::new(sc.build());
        s.activate("Test Dew Veil")
            .target_object(fox)
            .pay()
            .pass_all();
        assert_eq!(s.kind(), ChoiceKind::ChoosePlayer);
        assert_eq!(
            s.options(),
            &[
                OptionDesc::Player { player: A },
                OptionDesc::Player { player: B }
            ]
        );
        assert!(player_view(&s.st, B).decision.is_none());
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        let mark = s.events.len();
        for g in [&mut s, &mut saved] {
            g.pick("choose", |_, o| {
                *o == OptionDesc::Player { player: selected }
            });
            let grant = g.find(A, Battlefield, "Test Dew Veil").unwrap();
            assert!(
                rules_text(g.st.card_def(grant))
                    .join(" ")
                    .contains("creatures that player controls")
            );
            // Neither changing life totals nor losing the source undoes this choice.
            g.cast("Test Dew Rain")
                .pass_all()
                .cast("Test Dry Dust")
                .target_object(grant)
                .pass_all();
            assert_eq!(
                player_view(&g.st, C).lasting[0].affected_player,
                Some(selected)
            );
            g.pass_all();
            for attacker in [fox, other] {
                g.pick("attack", |_, o| {
                    *o == OptionDesc::Attack {
                        attacker,
                        defender: B,
                    }
                });
            }
            g.pass_all();
            assert_eq!(g.kind(), ChoiceKind::DeclareBlockers);
            assert_eq!(
                g.has(|_, o| *o
                    == OptionDesc::Block {
                        attacker: fox,
                        blocker
                    }),
                selected != B
            );
            assert!(g.has(|_, o| *o
                == OptionDesc::Block {
                    attacker: other,
                    blocker
                }));
            g.respond(Response::Pick(vec![]));
            for _ in 0..80 {
                if g.st.turn.active != A {
                    break;
                }
                g.pass();
            }
            assert_eq!(g.st.turn.active, B);
            assert!(player_view(&g.st, C).lasting.is_empty());
        }
        assert_eq!(&s.events[mark..], saved.events);
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
    }
}
#[test]
fn the_life_comparison_waits_for_resolution_but_an_illegal_target_stops_it() {
    for kill in [true, false] {
        let mut sc = scene();
        let fox = sc.card(B, Battlefield, "Test Dew Fox");
        let mut s = Script::new(sc.build());
        s.activate("Test Dew Veil").target_object(fox).pay();
        if kill {
            s.cast("Test Dry Dust").target_object(fox);
        } else {
            s.cast("Test Dew Rain");
        }
        s.pass_all().pass_all();
        assert_eq!(s.kind(), ChoiceKind::Priority);
        if kill {
            assert!(s.st.lasting.is_empty());
        } else {
            assert_eq!(s.st.lasting[0].affected_player, Some(A));
        }
    }
}
#[test]
fn require_both_remembered_objects_and_the_correct_restriction() {
    for text in [
        VEIL.replace("withMostLife", "withLeastLife"),
        VEIL.replace("ChosenPlayer & Targeted", "Targeted"),
        VEIL.replace("Creature.RememberedPlayerCtrl", "Creature.YouCtrl"),
        VEIL.replace("Creature.IsRemembered", "Creature"),
    ] {
        assert!(!forge_test_blockers(&text).is_empty(), "{text}");
    }
}
