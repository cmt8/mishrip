//! D-253. Invented scripts. See docs/rules-notes/d253-cards-drawn.md.
use engine_core::client::Seat;
use engine_core::layers::chars;
use engine_core::testing::Scenario;
use engine_core::turn::Step;
use engine_core::view::seat_view;
use engine_core::zones::Zone::{Battlefield, Graveyard, Hand};
use engine_core::{GameConfig, PlayerId};
use harness::script::Script;
use harness::{forge_test_blockers, forge_test_catalog};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const BASE: &str = "Name:Test Passage\nManaCost:0\nTypes:Instant\nA:SP$ Draw | NumCards$ 2 | ValidTgts$ Player | SpellDescription$ Text.\nOracle:Text.";
const GROW: &str = "Name:Test Reader\nManaCost:2\nTypes:Creature Wizard\nPT:1/2\nS:Mode$ Continuous | AffectedDefined$ Self | AddPower$ X | Description$ Text.\nSVar:X:Count$YouDrewThisTurn\nOracle:Text.";
const POWER: &str = "Name:Test Ink\nManaCost:1\nTypes:Artifact\nA:AB$ Mana | Cost$ T | Produced$ C | Amount$ X | SpellDescription$ Text.\nSVar:X:Count$YouDrewThisTurn\nOracle:Text.";
fn game(extra: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[BASE, GROW, POWER, extra], &[]),
        253,
    );
    for p in [A, B, C] {
        sc.library(p, "Forest", 16);
    }
    sc.turn(A, Step::PrecombatMain);
    sc
}
#[test]
fn cr_608_2c_counts_prior_draws_and_draws_during_resolution() {
    let card = "Name:Test Rush\nManaCost:0\nTypes:Instant\nA:SP$ Draw | NumCards$ 1 | SubAbility$ Gain | SpellDescription$ Text.\nSVar:Gain:DB$ GainLife | LifeAmount$ X\nSVar:X:Count$YouDrewThisTurn\nOracle:Text.";
    let mut sc = game(card);
    sc.cards(A, Hand, &["Test Passage", "Test Rush"]);
    let mut s = Script::new(sc.build());
    s.cast("Test Passage").target_player(A).pass_all();
    s.cast("Test Rush").pass_all();
    assert_eq!(s.st.player(A).life, 43);
}
#[test]
fn cr_121_2_drawn_differs_from_hand_size_and_uses_the_target_player() {
    let card = "Name:Test Ransom\nManaCost:0\nTypes:Instant\nA:SP$ Draw | NumCards$ 2 | ValidTgts$ Player | SubAbility$ Hit | SpellDescription$ Text.\nSVar:Hit:DB$ DealDamage | Defined$ Targeted | NumDmg$ X\nSVar:X:TargetedPlayer$CardsDrawn\nOracle:Text.";
    let mut sc = game(card);
    sc.cards(A, Hand, &["Test Passage", "Test Ransom"]);
    sc.cards(B, Hand, &["Forest"; 4]);
    let mut s = Script::new(sc.build());
    s.cast("Test Passage").target_player(B).pass_all();
    s.cast("Test Ransom").target_player(B).pass_all();
    assert_eq!(s.st.player(B).life, 36);
    assert_eq!(s.st.player(A).drawn_this_turn, 0);
}
#[test]
fn cr_121_public_counts_only_and_per_turn_reset() {
    let extra = "Name:Test Leaf\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | ValidTgts$ Creature.YouOwn | Origin$ Graveyard | Destination$ Hand | SpellDescription$ Text.\nOracle:Text.";
    let mut sc = game(extra);
    sc.turn(A, Step::End);
    let reader = sc.card(A, Battlefield, "Test Reader");
    let other = sc.card(B, Battlefield, "Test Reader");
    let grave = sc.card(A, Graveyard, "Test Reader");
    sc.cards(A, Hand, &["Test Passage", "Test Leaf"]);
    let mut s = Script::new(sc.build());
    s.cast("Test Leaf").target_object(grave).pass_all();
    assert_eq!(chars(&s.st, reader).power, Some(1));
    s.cast("Test Passage").target_player(A).pass_all();
    assert_eq!(chars(&s.st, reader).power, Some(3));
    assert_eq!(chars(&s.st, other).power, Some(1));
    for seat in [Seat::Player(A), Seat::Player(B), Seat::Spectator] {
        let v = seat_view(&s.st, seat);
        assert_eq!(v.players[0].drawn_this_turn, 2);
        assert_eq!(v.players[1].drawn_this_turn, 0);
    }
    s.pass_all();
    assert_eq!(s.st.turn.active, B);
    assert_eq!(s.st.player(A).drawn_this_turn, 0);
    assert_eq!(chars(&s.st, reader).power, Some(1));
    s.pass_all();
    assert_eq!(s.st.player(B).drawn_this_turn, 1);
    assert_eq!(chars(&s.st, other).power, Some(2));
}
#[test]
fn cr_605_count_is_available_for_mana_planning_and_activation() {
    let mut sc = game("Name:Test Bottle\nManaCost:2\nTypes:Artifact\nOracle:");
    let ink = sc.card(A, Battlefield, "Test Ink");
    sc.cards(A, Hand, &["Test Passage", "Test Bottle"]);
    let mut s = Script::new(sc.build());
    assert!(!s.can_cast("Test Bottle"));
    s.cast("Test Passage").target_player(A).pass_all();
    assert!(s.can_cast("Test Bottle"));
    s.cast("Test Bottle").pay().pass_all();
    assert!(s.st.object(ink).tapped);
}
#[test]
fn cr_601_2f_inline_draw_count_and_conditional_discount() {
    for (cost, check) in [
        ("Count$YouDrewThisTurn", ""),
        ("2", " | CheckSVar$ X | SVarCompare$ GE2"),
    ] {
        let text = format!(
            "Name:Test Cut\nManaCost:2\nTypes:Instant\nS:Mode$ ReduceCost | ValidCard$ Card.Self | Type$ Spell | Amount$ {cost} | EffectZone$ All{check} | Description$ Text.\nA:SP$ GainLife | LifeAmount$ 1 | SpellDescription$ Text.\nSVar:X:Count$YouDrewThisTurn\nOracle:Text."
        );
        let mut sc = game(&text);
        sc.cards(A, Hand, &["Test Passage", "Test Passage", "Test Cut"]);
        let mut s = Script::new(sc.build());
        s.cast("Test Passage").target_player(B).pass_all();
        assert!(!s.can_cast("Test Cut"));
        s.cast("Test Passage").target_player(A).pass_all();
        assert!(s.can_cast("Test Cut"));
        s.cast("Test Cut").pass_all();
        assert_eq!(s.st.player(A).life, 41);
    }
}
#[test]
fn cr_608_2h_highest_opponent_total_excludes_the_controller() {
    let card = "Name:Test Library\nManaCost:0\nTypes:Creature Wizard\nPT:1/1\nK:etbCounter:P1P1:X:no Condition:Text.\nSVar:X:PlayerCountOpponents$HighestCardsDrawn\nOracle:Text.";
    let mut sc = game(card);
    sc.cards(
        A,
        Hand,
        &[
            "Test Passage",
            "Test Passage",
            "Test Passage",
            "Test Passage",
            "Test Library",
        ],
    );
    let mut s = Script::new(sc.build());
    for p in [A, B, C, A] {
        s.cast("Test Passage").target_player(p).pass_all();
    }
    s.cast("Test Library").pass_all();
    let id = s.find(A, Battlefield, "Test Library").unwrap();
    assert_eq!(chars(&s.st, id).power, Some(3));
}
#[test]
fn d888_sum_draws_by_all_opponents_in_a_continuous_modifier() {
    let card = GROW
        .replace("Test Reader", "Test Chronicle")
        .replace("Count$YouDrewThisTurn", "PlayerCountOpponents$CardsDrawn");
    let mut sc = game(&card);
    let id = sc.card(A, Battlefield, "Test Chronicle");
    sc.cards(A, Hand, &["Test Passage"; 3]);
    let mut s = Script::new(sc.build());
    for (player, power) in [(A, 1), (C, 3), (B, 5)] {
        s.cast("Test Passage").target_player(player).pass_all();
        assert_eq!(chars(&s.st, id).power, Some(power));
    }
}

#[test]
fn reject_unknown_draw_counts() {
    for expr in [
        "Count$YouDrewLastTurn",
        "Count$YouDrewThisTurnBad",
        "TargetedPlayer$CardsDrawn",
        "PlayerCountOpponents$CardsDrawnLastTurn",
    ] {
        assert!(
            !forge_test_blockers(&GROW.replace("Count$YouDrewThisTurn", expr)).is_empty(),
            "{expr}"
        );
    }
}
