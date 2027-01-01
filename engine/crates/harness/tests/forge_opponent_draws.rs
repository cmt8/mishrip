//! D-455. See docs/rules-notes/d455-opponent-draws.md.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId,
    actions::{GameAction, execute},
    player_view,
    testing::Scenario,
    turn::Step,
    zones::Zone::{Battlefield, Hand},
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const WATCH: &str = "Name:Test Paper Owl\nManaCost:0\nTypes:Creature Bird\nPT:1/2\n\
 T:Mode$ ChangesZone | ValidCard$ Card.Self | Destination$ Battlefield | Execute$ First | TriggerDescription$ Text.\n\
 SVar:First:DB$ Draw | SubAbility$ Second\n\
 SVar:Second:DB$ Draw | ValidTgts$ Opponent | OptionalDecider$ Opponent\n\
 T:Mode$ Drawn | ValidCard$ Card.OwnedBy Opponent.!Active | TriggerZones$ Battlefield | Execute$ Reward | ActivationLimit$ 1 | TriggerDescription$ Text.\n\
 SVar:Reward:DB$ GainLife | LifeAmount$ 2\n\
 Oracle:When this creature enters, you draw a card and target opponent may draw a card.\\nWhenever an opponent draws a card, if it isn't that player's turn, you gain 2 life. This ability triggers only once each turn.";
const DRAW: &str = "Name:Test Paper News\nManaCost:0\nTypes:Instant\nA:SP$ Draw | NumCards$ 1 | ValidTgts$ Player | SpellDescription$ Text.\nOracle:Text.";

fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[WATCH, DRAW], &[]),
        455,
    );
    for p in [A, B, C] {
        sc.library(p, "Forest", 12);
    }
    sc
}

fn queued(target: PlayerId) -> Script {
    let mut sc = scene();
    sc.card(A, Hand, "Test Paper Owl");
    let mut s = Script::new(sc.build());
    s.cast("Test Paper Owl").pay().pass_all();
    assert_eq!(s.who(), A);
    assert_eq!(s.options().len(), 2);
    s.target_player(target);
    assert_eq!(s.st.stack.len(), 1);
    s
}

#[test]
fn the_target_decides_after_the_controller_draws_and_only_acceptance_triggers() {
    for accept in [true, false] {
        let mut s = queued(C);
        let owl = s.find(A, Battlefield, "Test Paper Owl").unwrap();
        let text = rules_text(s.st.card_def(owl)).join(" ");
        assert!(text.contains("target opponent may draw a card"), "{text}");
        assert!(text.contains("if it isn't that player's turn"), "{text}");
        s.pass_all();
        assert_eq!(s.st.player(A).drawn_this_turn, 1);
        assert_eq!(s.st.player(C).drawn_this_turn, 0);
        assert_eq!((s.kind(), s.who()), (ChoiceKind::MayAbility, C));
        assert!(player_view(&s.st, A).decision.is_none());
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut saved] {
            let option = if accept {
                OptionDesc::Accept
            } else {
                OptionDesc::Decline
            };
            g.pick("draw", |_, o| *o == option);
            assert_eq!(g.st.player(C).drawn_this_turn, u32::from(accept));
            assert_eq!(g.st.stack.len(), usize::from(accept));
            if accept {
                g.pass_all();
            }
            assert_eq!(g.st.player(A).life, if accept { 42 } else { 40 });
        }
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
    }
}

#[test]
fn losing_the_only_target_stops_even_the_initial_untargeted_draw() {
    let mut s = queued(B);
    execute(
        &mut s.st,
        GameAction::LoseGame {
            player: B,
            reason: engine_core::events::LossReason::Effect,
        },
    );
    execute(&mut s.st, GameAction::LeaveGame { player: B });
    s.pass_all();
    assert!(s.st.stack.is_empty());
    assert_eq!(s.st.player(A).drawn_this_turn, 0);
    assert_eq!(s.kind(), ChoiceKind::Priority);
}

#[test]
fn compare_the_drawers_turn_before_consuming_the_shared_once_per_turn_limit() {
    let mut sc = scene();
    sc.turn(B, Step::PostcombatMain);
    sc.card(A, Battlefield, "Test Paper Owl");
    sc.cards(B, Hand, &["Test Paper News"; 4]);
    sc.card(C, Hand, "Test Paper News");
    let mut s = Script::new(sc.build());
    for (who, triggers) in [(B, false), (A, false), (C, true), (C, false)] {
        s.cast("Test Paper News")
            .target_player(who)
            .pay()
            .pass_all();
        assert_eq!(s.st.stack.len(), usize::from(triggers));
        if triggers {
            s.pass_all();
        }
    }
    s.pass_all().pass_all();
    assert_eq!((s.st.turn.active, s.st.turn.step), (C, Step::Upkeep));
    s.cast("Test Paper News").target_player(B).pay().pass_all();
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all();
    assert_eq!(s.st.player(A).life, 44);
}

#[test]
fn decline_different_subjects_unbound_conditions_and_multi_target_groups() {
    for bad in [
        WATCH.replace("ValidTgts$ Opponent", "ValidTgts$ Player"),
        WATCH.replace("OptionalDecider$ Opponent", "OptionalDecider$ You"),
        WATCH.replace(
            "OptionalDecider$ Opponent",
            "TargetMax$ 2 | OptionalDecider$ Opponent",
        ),
        WATCH.replace("Opponent.!Active", "Opponent.Active"),
        WATCH.replace("Opponent.!Active", "Opponent.!Active | Number$ 2"),
        WATCH.replace("isn't that player's", "isn't your"),
        WATCH.replace("target opponent may draw", "target opponent draws"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
