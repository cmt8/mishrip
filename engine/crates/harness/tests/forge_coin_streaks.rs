//! D-2328. See docs/rules-notes/d2328-optional-coin-streaks.md.
use engine_core::{
    ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, Response,
    actions::{ActionResult, GameAction, execute},
    player_view,
    testing::Scenario,
    turn::Step,
    zones::Zone::*,
};
use harness::{
    forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script,
    text::decision_prompt,
};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);

const WAGER:&str="Name:Test Windfall
ManaCost:0
Types:Sorcery
A:SP$ Pump | ValidTgts$ Creature | SubAbility$ Run | SpellDescription$ Text.
SVar:Run:DB$ Repeat | RepeatSubAbility$ Flip | RepeatCheckSVar$ Misses | RepeatSVarCompare$ EQ0 | RepeatOptional$ True | SubAbility$ First
SVar:Flip:DB$ FlipCoin | WinSubAbility$ Hit | LoseSubAbility$ Miss
SVar:Hit:DB$ StoreSVar | SVar$ Hits | Type$ CountSVar | Expression$ Hits/Plus.1
SVar:Miss:DB$ StoreSVar | SVar$ Misses | Type$ CountSVar | Expression$ Misses/Plus.1 | SubAbility$ Zero
SVar:Zero:DB$ StoreSVar | SVar$ Hits | Type$ Number | Expression$ 0
SVar:First:DB$ DealDamage | Defined$ Targeted | NumDmg$ 2 | ConditionCheckSVar$ Hits | SubAbility$ Second
SVar:Second:DB$ DealDamage | Defined$ Player.Opponent | NumDmg$ 4 | ConditionCheckSVar$ Hits | ConditionSVarCompare$ GE2 | SubAbility$ Third
SVar:Third:DB$ Draw | Defined$ You | NumCards$ 3 | ConditionCheckSVar$ Hits | ConditionSVarCompare$ GE3 | SubAbility$ Fourth
SVar:Fourth:DB$ UntapAll | ValidCards$ Land.YouCtrl | ConditionCheckSVar$ Hits | ConditionSVarCompare$ GE3
SVar:Hits:Number$0
SVar:Misses:Number$0
Oracle:Text.";
const PENNY: &str = "Name:Test Penny\nManaCost:1\nTypes:Artifact\nS:Mode$ FlipCoinDoubler | ValidPlayer$ You | Description$ Text.\nOracle:Text.";
const WATCH: &str = "Name:Test Mirror\nManaCost:2\nTypes:Artifact\nT:Mode$ FlippedCoin | ValidPlayer$ Opponent | ValidResult$ Win | TriggerZones$ Battlefield | Execute$ Reward | TriggerDescription$ Text.\nSVar:Reward:DB$ GainLife | LifeAmount$ 1\nOracle:Text.";
const WALL: &str = "Name:Test Wall\nManaCost:1\nTypes:Creature Wall\nPT:0/6\nOracle:Text.";
const ERASE: &str = "Name:Test Erase\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";

fn game(seed: u64, thumb: bool, watch: bool) -> Script {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[WAGER, WALL, PENNY, WATCH, ERASE], &[]),
        seed,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B, C] {
        sc.library(p, "Forest", 10);
        let land = sc.card(p, Battlefield, "Island");
        sc.tapped(land);
    }
    sc.card(A, Hand, "Test Windfall");
    sc.card(B, Hand, "Test Erase");
    sc.card(C, Battlefield, "Test Wall");
    if thumb {
        sc.card(A, Battlefield, "Test Penny");
    }
    if watch {
        sc.card(B, Battlefield, "Test Mirror");
    }
    let mut s = Script::new(sc.build());
    s.cast("Test Windfall").target("Test Wall");
    s
}

fn flip(s: &mut Script, win: bool) {
    assert_eq!(s.kind(), ChoiceKind::CallCoin);
    let mut st = s.st.clone();
    let heads = matches!(
        execute(&mut st, GameAction::Random { below: 2 }),
        ActionResult::Random(0)
    );
    s.respond(Response::Pick(vec![usize::from(heads != win)]));
}
fn continue_or_stop(s: &mut Script, wins: u32, again: bool) {
    assert_eq!(s.kind(), ChoiceKind::ContinueFlipping { wins, rewards: 3 });
    assert_eq!(s.options(), [OptionDesc::Accept, OptionDesc::Decline]);
    assert!(decision_prompt(&player_view(&s.st, A), s.decision()).contains(&format!("{wins} win")));
    s.respond(Response::Pick(vec![usize::from(!again)]));
}

fn check(s: &Script, earned: u32) {
    let wall = s.find(C, Battlefield, "Test Wall").unwrap();
    assert_eq!(
        s.st.object(wall).damage_marked,
        if earned > 0 { 2 } else { 0 }
    );
    assert_eq!(s.st.player(A).life, 40);
    for p in [B, C] {
        assert_eq!(s.st.player(p).life, if earned >= 2 { 36 } else { 40 });
        assert!(
            s.st.object(s.find(p, Battlefield, "Island").unwrap())
                .tapped
        );
    }
    assert_eq!(
        s.st.zones.list(Hand, A).len(),
        if earned >= 3 { 3 } else { 0 }
    );
    assert_eq!(
        s.st.object(s.find(A, Battlefield, "Island").unwrap())
            .tapped,
        earned < 3
    );
}

#[test]
fn stopping_earns_every_threshold_once_and_can_happen_after_the_last_one() {
    for n in 1..=4 {
        let mut s = game(2, false, false);
        s.pass_all();
        for wins in 1..=n {
            flip(&mut s, true);
            check(&s, 0);
            continue_or_stop(&mut s, wins, wins < n);
        }
        assert!(s.st.stack.is_empty());
        assert_eq!(
            s.count(|e| matches!(e, Event::CoinFlipped { .. })),
            n as usize
        );
        check(&s, n);
    }
}

#[test]
fn any_loss_cancels_all_rewards_but_preserves_triggers_from_individual_wins() {
    for n in 0..=3 {
        let mut s = game(7, false, n == 1);
        s.pass_all();
        for wins in 1..=n {
            flip(&mut s, true);
            continue_or_stop(&mut s, wins, true);
        }
        flip(&mut s, false);
        assert_eq!(s.kind(), ChoiceKind::Priority);
        assert_eq!(
            s.count(|e| matches!(e, Event::CoinFlipped { .. })),
            n as usize + 1
        );
        check(&s, 0);
        if n == 1 {
            assert_eq!(s.st.stack.len(), 1);
            s.pass_all();
            assert_eq!(s.st.player(B).life, 41);
        }
        assert!(s.st.stack.is_empty());
    }
}

#[test]
fn doubled_flip_and_stop_decision_resume_without_sampling_future_coins() {
    for seed in 0..24 {
        let mut s = game(seed, true, false);
        s.pass_all();
        s.respond(Response::Pick(vec![0]));
        if !matches!(s.kind(), ChoiceKind::KeepCoin { .. }) {
            continue;
        }
        let mut losing = Script::new(s.st.clone());
        losing.respond(Response::Pick(vec![1]));
        assert!(losing.st.stack.is_empty());
        check(&losing, 0);
        let mark = s.events.len();
        let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut replay] {
            g.respond(Response::Pick(vec![0]));
            assert_eq!(
                g.kind(),
                ChoiceKind::ContinueFlipping {
                    wins: 1,
                    rewards: 3
                }
            );
        }
        assert_eq!(s.st.state_hash(), replay.st.state_hash());
        assert_eq!(&s.events[mark..], replay.events);
        let mut stop = Script::new(load_json(&save_json(&s.st)).unwrap());
        let mark = s.events.len();
        for g in [&mut s, &mut stop] {
            continue_or_stop(g, 1, false);
            check(g, 1);
        }
        assert_eq!(&s.events[mark..], stop.events);
        assert_eq!(s.st.state_hash(), stop.st.state_hash());
        return;
    }
    panic!("expected a mixed pair");
}

#[test]
fn illegal_sole_target_stops_before_the_first_call() {
    let mut s = game(4, false, false);
    s.pass()
        .cast("Test Erase")
        .target("Test Wall")
        .pass_all()
        .pass_all();
    assert_eq!(s.count(|e| matches!(e, Event::Fizzled { .. })), 1);
    assert_eq!(s.count(|e| matches!(e, Event::CoinFlipped { .. })), 0);
    assert!(!s.answered.iter().any(|d| d.kind == ChoiceKind::CallCoin));
}

#[test]
fn altered_stopping_rules_or_unbound_rewards_stay_blocked() {
    assert!(forge_test_blockers(WAGER).is_empty());
    for bad in [
        WAGER.replace("RepeatOptional$ True", "RepeatOptional$ False"),
        WAGER.replace("RepeatCheckSVar$ Misses", "RepeatCheckSVar$ Hits"),
        WAGER.replace("Hits/Plus.1", "Hits/Plus.2"),
        WAGER.replace("Hits:Number$0", "Hits:Number$1"),
        WAGER.replace("Expression$ 0", "Expression$ 2"),
        WAGER.replace("ConditionSVarCompare$ GE2", "ConditionSVarCompare$ GE1"),
        WAGER.replace("ConditionCheckSVar$ Hits", "ConditionCheckSVar$ Misses"),
        WAGER.replace("ValidCards$ Land.YouCtrl", "ValidCards$ Land"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

// D-2552. The winner can ask for another flip even before
// state-based actions would eliminate a player at zero life.
const STAKES:&str="Name:Test Coin Exchange
ManaCost:0
Types:Sorcery
A:SP$ Repeat | ValidTgts$ Opponent | RepeatOptional$ True | RepeatSubAbility$ Clear | RepeatOptionalDecider$ Remembered | SubAbility$ Reset | SpellDescription$ Text.
SVar:Clear:DB$ Cleanup | ClearRemembered$ True | SubAbility$ Toss
SVar:Toss:DB$ FlipCoin | WinSubAbility$ Ours | LoseSubAbility$ Theirs | SubAbility$ Double
SVar:Ours:DB$ GainLife | Defined$ You | LifeAmount$ Stake | SubAbility$ TheirLoss
SVar:TheirLoss:DB$ LoseLife | Defined$ Targeted | LifeAmount$ Stake | SubAbility$ AskUs
SVar:AskUs:DB$ Pump | RememberObjects$ You
SVar:Theirs:DB$ GainLife | Defined$ Targeted | LifeAmount$ Stake | SubAbility$ OurLoss
SVar:OurLoss:DB$ LoseLife | Defined$ You | LifeAmount$ Stake | SubAbility$ AskThem
SVar:AskThem:DB$ Pump | RememberObjects$ Targeted
SVar:Double:DB$ StoreSVar | SVar$ Stake | Type$ CountSVar | Expression$ Stake/Times.2
SVar:Reset:DB$ StoreSVar | SVar$ Stake | Type$ Number | Expression$ 1
SVar:Stake:Number$1
Oracle:Flip a coin. You and target opponent each change life.";
const GUARD: &str = "Name:Test Coin Guard\nManaCost:0\nTypes:Enchantment\nK:Flash\nS:Mode$ Continuous | Affected$ You | AddKeyword$ Hexproof | Description$ Text.\nOracle:Text.";
const FIXED: &str = "Name:Test Glass Shield\nManaCost:1\nTypes:Artifact\nS:Mode$ CantChangeLife | ValidPlayer$ You | Description$ Text.\nOracle:Text.";

fn stake_game(seed: u64) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[STAKES, PENNY, WATCH, FIXED, GUARD], &[]),
        seed,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B, C] {
        sc.library(p, "Forest", 10);
    }
    sc.cards(A, Hand, &["Test Coin Exchange", "Test Coin Exchange"]);
    sc
}
fn stake_choice(s: &mut Script, who: PlayerId, next: u32, again: bool) {
    assert_eq!(s.kind(), ChoiceKind::DoubleStakes { next });
    assert_eq!(s.who(), who);
    assert_eq!(s.options(), [OptionDesc::Accept, OptionDesc::Decline]);
    assert!(
        decision_prompt(&player_view(&s.st, who), s.decision()).contains(&format!("{next} life"))
    );
    s.respond(Response::Pick(vec![usize::from(!again)]));
}

#[test]
fn the_winner_changes_but_the_same_player_calls_and_changes_life_first() {
    let mut s = Script::new(stake_game(14).build());
    s.cast("Test Coin Exchange").target_player(C).pass_all();
    for (n, win) in [false, true, true, false].into_iter().enumerate() {
        assert_eq!(s.who(), A);
        let start = s.events.len();
        flip(&mut s, win);
        let changes = s.events[start..]
            .iter()
            .filter_map(|e| match e {
                Event::LifeChanged { player, delta, .. } => Some((*player, *delta)),
                _ => None,
            })
            .collect::<Vec<_>>();
        let delta = if win { 1 << n } else { -(1 << n) };
        assert_eq!(changes, [(A, delta), (C, -delta)]);
        stake_choice(&mut s, if win { A } else { C }, 2 << n, n < 3);
    }
    assert_eq!(
        s.count(|e| matches!(e,Event::CoinFlipped{player,..} if *player==A)),
        4
    );
    assert_eq!(s.st.player(B).life, 40);
    assert_eq!(s.st.player(A).life, 37);
    assert_eq!(s.st.player(C).life, 43);
    assert!(s.st.stack.is_empty());
    s.cast("Test Coin Exchange").target_player(B).pass_all();
    flip(&mut s, true);
    stake_choice(&mut s, A, 2, false);
    assert_eq!(s.st.player(B).life, 39);
}

#[test]
fn zero_is_not_elimination_mid_flip_and_win_triggers_wait() {
    let mut sc = stake_game(11);
    sc.life(B, 1);
    sc.card(C, Battlefield, "Test Mirror");
    let mut s = Script::new(sc.build());
    s.cast("Test Coin Exchange").target_player(B).pass_all();
    flip(&mut s, true);
    assert!(s.st.in_game(B));
    assert_eq!(s.st.player(B).life, 0);
    assert_eq!(s.st.stack.len(), 1);
    stake_choice(&mut s, A, 2, true);
    flip(&mut s, false);
    stake_choice(&mut s, B, 4, false);
    assert!(s.st.in_game(B));
    assert_eq!(s.st.player(B).life, 2);
    assert_eq!(s.st.player(C).life, 40);
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all();
    assert_eq!(s.st.player(C).life, 41);
}

#[test]
fn an_unchanged_total_does_not_change_who_chooses() {
    let mut sc = stake_game(39);
    sc.card(C, Battlefield, "Test Glass Shield");
    let mut s = Script::new(sc.build());
    s.cast("Test Coin Exchange").target_player(C).pass_all();
    flip(&mut s, false);
    stake_choice(&mut s, C, 2, true);
    flip(&mut s, true);
    stake_choice(&mut s, A, 4, false);
    assert_eq!(s.st.player(A).life, 41);
    assert_eq!(s.st.player(C).life, 40);
}

#[test]
fn choose_a_retained_flip_each_round_and_reload_the_opponents_offer() {
    for seed in 0..64 {
        let mut sc = stake_game(seed);
        sc.card(A, Battlefield, "Test Penny");
        let mut s = Script::new(sc.build());
        s.cast("Test Coin Exchange")
            .target_player(C)
            .pass_all()
            .respond(Response::Pick(vec![0]));
        if !matches!(s.kind(), ChoiceKind::KeepCoin { .. }) {
            continue;
        }
        let start = s.events.len();
        let mut restored = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut restored] {
            g.respond(Response::Pick(vec![1]));
            assert_eq!(g.st.player(C).life, 41);
            assert_eq!(g.who(), C);
        }
        assert_eq!(s.st.state_hash(), restored.st.state_hash());
        assert_eq!(&s.events[start..], restored.events);
        let mut offer = Script::new(load_json(&save_json(&s.st)).unwrap());
        let start = s.events.len();
        for g in [&mut s, &mut offer] {
            stake_choice(g, C, 2, true);
            assert_eq!(g.kind(), ChoiceKind::CallCoin);
            assert_eq!(g.who(), A);
            g.respond(Response::Pick(vec![0]));
        }
        assert_eq!(s.st.state_hash(), offer.st.state_hash());
        assert_eq!(&s.events[start..], offer.events);
        if matches!(s.kind(), ChoiceKind::KeepCoin { .. }) {
            s.respond(Response::Pick(vec![0]));
            stake_choice(&mut s, A, 4, false);
            assert_eq!(s.st.player(A).life, 41);
            assert_eq!(s.count(|e| matches!(e, Event::CoinFlipped { .. })), 2);
            return;
        }
    }
    panic!("expected two mixed pairs")
}

#[test]
fn changed_prices_and_deciders_fail_closed() {
    assert!(forge_test_blockers(STAKES).is_empty());
    for (a, b) in [
        ("RepeatOptional$ True", "RepeatOptional$ False"),
        ("ValidTgts$ Opponent", "ValidTgts$ Player"),
        ("Stake/Times.2", "Stake/Times.3"),
        ("Stake:Number$1", "Stake:Number$2"),
        ("RememberObjects$ Targeted", "RememberObjects$ You"),
        ("LifeAmount$ Stake", "LifeAmount$ 2"),
        ("Defined$ You", "Defined$ Targeted"),
        ("DB$ FlipCoin", "DB$ FlipCoin | NoCall$ True"),
    ] {
        assert!(
            !forge_test_blockers(&STAKES.replace(a, b)).is_empty(),
            "{b}"
        );
    }
}

#[test]
fn an_illegal_opponent_stops_the_first_flip() {
    let mut sc = stake_game(33);
    sc.card(B, Hand, "Test Coin Guard");
    let mut s = Script::new(sc.build());
    s.cast("Test Coin Exchange")
        .target_player(B)
        .pass()
        .cast("Test Coin Guard")
        .pass_all()
        .pass_all();
    assert_eq!(s.kind(), ChoiceKind::Priority);
    assert!(s.st.stack.is_empty());
    assert_eq!(s.count(|e| matches!(e, Event::CoinFlipped { .. })), 0);
    assert_eq!(s.st.player(B).life, 40);
}
