//! D-2566. Use the provoking player's public hand count at both checks.
use card_model::describe::rules_text;
use engine_core::{
    GameConfig, PlayerId,
    actions::{GameAction, execute},
    events::LossReason,
    player_view,
    testing::Scenario,
    turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const WATCH:&str="Name:Test Empty Desk
ManaCost:2
Types:Creature Human
PT:2/2
T:Mode$ Phase | Phase$ Upkeep | ValidPlayer$ Player | TriggerZones$ Battlefield | CheckSVar$ Size | SVarCompare$ EQ0 | Execute$ Read | TriggerDescription$ Text.
SVar:Read:DB$ Draw | Defined$ You | SubAbility$ Loss
SVar:Loss:DB$ LoseLife | Defined$ You | LifeAmount$ 1
SVar:Size:TriggeredPlayer$CardsInHand
K:Madness:1 B
Oracle:Text.";
const FILL: &str = "Name:Test Extra File\nManaCost:0\nTypes:Instant\nA:SP$ Draw | ValidTgts$ Player | NumCards$ 1 | SpellDescription$ Text.\nOracle:Text.";
const FREE: &str = "Name:Test Filing\nManaCost:0\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";
fn scene(watch: &str, previous: PlayerId) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[watch, FILL, FREE], &[]),
        2566,
    );
    sc.turn(previous, Step::End);
    for p in [A, B, C] {
        sc.library(p, "Island", 8);
    }
    sc.card(A, Battlefield, "Test Empty Desk");
    sc
}

#[test]
fn either_upkeep_uses_the_active_hand_but_rewards_the_ability_controller() {
    for (previous, active, other) in [(C, A, B), (A, B, A)] {
        let mut sc = scene(WATCH, previous);
        sc.card(other, Hand, "Swamp");
        let mut s = Script::new(sc.build());
        let text =
            rules_text(s.st.card_def(s.find(A, Battlefield, "Test Empty Desk").unwrap())).join(" ");
        assert!(
            text.contains("if that player has no cards in hand"),
            "{text}"
        );
        let before = s.st.zones.hands[A.index()].len();
        s.pass_all();
        assert_eq!(
            (s.st.turn.active, s.st.turn.step, s.st.stack.len()),
            (active, Step::Upkeep, 1)
        );
        s.pass_all();
        assert_eq!(s.st.player(A).life, 39);
        assert_eq!(s.st.zones.hands[A.index()].len(), before + 1);
        assert_eq!(s.st.player(B).life, 40);
        assert!(player_view(&s.st, C).players[A.index()].hand.is_none());
    }
}

#[test]
fn an_empty_hand_after_the_upkeep_begins_is_too_late() {
    let mut sc = scene(WATCH, A);
    sc.card(B, Hand, "Test Filing");
    let mut s = Script::new(sc.build());
    s.pass_all();
    assert!(s.st.stack.is_empty());
    s.cast("Test Filing").pass_all();
    assert!(s.st.stack.is_empty());
    assert!(s.st.zones.hands[B.index()].is_empty());
    assert_eq!(s.st.player(A).life, 40);
}

#[test]
fn the_count_is_rechecked_live_or_just_before_departure() {
    for (draw, depart) in [(false, true), (true, true), (true, false)] {
        let mut sc = scene(WATCH, A);
        sc.card(C, Hand, "Test Extra File");
        let mut s = Script::new(sc.build());
        s.pass_all().pass();
        if draw {
            s.cast("Test Extra File").target_player(B).pass_all().pass();
            assert_eq!(s.st.zones.hands[B.index()].len(), 1);
        }
        assert_eq!(s.st.stack.len(), 1);
        if depart {
            execute(
                &mut s.st,
                GameAction::LoseGame {
                    player: B,
                    reason: LossReason::Effect,
                },
            );
            execute(&mut s.st, GameAction::LeaveGame { player: B });
        }
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut saved] {
            g.pass_all();
            assert!(g.st.stack.is_empty());
            assert_eq!(g.st.zones.hands[A.index()].len(), usize::from(!draw));
            assert_eq!(g.st.player(A).life, if draw { 40 } else { 39 });
        }
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
    }
}

#[test]
fn the_next_step_without_an_active_player_cannot_identify_a_new_hand() {
    let watch = WATCH.replace("Phase$ Upkeep", "Phase$ End of Turn");
    let mut sc = scene(&watch, A);
    sc.turn(B, Step::PostcombatMain);
    let mut s = Script::new(sc.build());
    s.pass();
    execute(
        &mut s.st,
        GameAction::LoseGame {
            player: B,
            reason: LossReason::Effect,
        },
    );
    execute(&mut s.st, GameAction::LeaveGame { player: B });
    s.pass_all();
    assert_eq!(s.st.turn.step, Step::End);
    assert!(s.st.stack.is_empty());
}

#[test]
fn reject_a_different_trigger_fact_or_an_unknown_hand_threshold() {
    for script in [
        WATCH.replace("TriggeredPlayer$CardsInHand", "TriggeredTarget$CardsInHand"),
        WATCH.replace("EQ0", "EQX"),
        WATCH.replace("ValidPlayer$ Player", "ValidPlayer$ Player.EnchantedBy"),
    ] {
        assert!(!forge_test_blockers(&script).is_empty(), "{script}");
    }
}
