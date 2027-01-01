//! D-1639. See docs/rules-notes/d1639-replaced-coin-flips.md.
use ai::HeuristicAgent;
use card_model::describe::rules_text;
use engine_core::{
    Agent, ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, Response,
    actions::{ActionResult, GameAction, execute},
    client::{EventView, Seat},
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
const CHARM: &str = "Name:Test Bright Penny\nManaCost:1\nTypes:Artifact\nS:Mode$ FlipCoinDoubler | ValidPlayer$ You | Description$ Text.\nOracle:Text.";
const WATCH: &str = "Name:Test Bright Mirror\nManaCost:2\nTypes:Artifact\nT:Mode$ FlippedCoin | ValidPlayer$ Opponent | ValidResult$ Win | TriggerZones$ Battlefield | Execute$ Reward | TriggerDescription$ Text.\nSVar:Reward:DB$ GainLife | LifeAmount$ 1\nOracle:Text.";
const CALL: &str = "Name:Test Lucky Shot\nManaCost:0\nTypes:Instant\nA:SP$ FlipCoin | WinSubAbility$ Win | LoseSubAbility$ Loss | SpellDescription$ Text.\nSVar:Win:DB$ GainLife | LifeAmount$ 3\nSVar:Loss:DB$ LoseLife | LifeAmount$ 2\nOracle:Text.";
const BATCH: &str = "Name:Test Lucky Shot\nManaCost:0\nTypes:Instant\nA:SP$ FlipCoin | NoCall$ True | Amount$ 3 | HeadsSubAbility$ H | TailsSubAbility$ T | SpellDescription$ Text.\nSVar:H:DB$ GainLife | LifeAmount$ X\nSVar:T:DB$ LoseLife | LifeAmount$ X\nOracle:Text.";
fn game(seed: u64, spell: &str, copies: usize, p: PlayerId) -> Script {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[CHARM, WATCH, spell], &[]),
        seed,
    );
    sc.turn(A, Step::PrecombatMain);
    for who in [A, B] {
        sc.library(who, "Forest", 8);
    }
    sc.card(A, Hand, "Test Lucky Shot");
    sc.card(B, Battlefield, "Test Bright Mirror");
    for _ in 0..copies {
        sc.card(p, Battlefield, "Test Bright Penny");
    }
    Script::new(sc.build())
}
fn sample(s: &Script, n: usize) -> Vec<bool> {
    let mut st = s.st.clone();
    (0..n)
        .map(|_| {
            matches!(
                execute(&mut st, GameAction::Random { below: 2 }),
                ActionResult::Random(0)
            )
        })
        .collect()
}
fn results(es: &[Event]) -> Vec<(Option<bool>, bool)> {
    es.iter()
        .filter_map(|e| {
            if let Event::CoinFlipped {
                player: A,
                heads,
                called_heads,
            } = e
            {
                Some((*called_heads, *heads))
            } else {
                None
            }
        })
        .collect()
}
#[test]
fn a_mixed_pair_offers_both_faces_after_the_call_and_only_the_kept_coin_triggers() {
    let mut seen = [false; 2];
    for seed in 0..24 {
        let mut s = game(seed, CALL, 1, A);
        let charm = s.find(A, Battlefield, "Test Bright Penny").unwrap();
        let words = rules_text(s.st.card_def(charm)).join(" ");
        assert!(
            words.contains("instead flip two coins and ignore one"),
            "{words}"
        );
        let mut view = EventView::new(&s.st, Seat::Spectator);
        s.cast("Test Lucky Shot").pass_all();
        assert_eq!(s.kind(), ChoiceKind::CallCoin);
        let raw = sample(&s, 2);
        s.respond(Response::Pick(vec![1]));
        if raw[0] == raw[1] {
            assert_eq!(results(&s.events), [(Some(false), raw[0])]);
            assert_eq!(s.kind(), ChoiceKind::Priority);
            seen[0] = true;
        } else {
            assert_eq!(
                s.kind(),
                ChoiceKind::KeepCoin {
                    called_heads: Some(false),
                    won_or_heads: 0,
                    lost_or_tails: 0,
                    remaining: 1
                }
            );
            assert!(results(&s.events).is_empty());
            assert_eq!(s.options(), [OptionDesc::Heads, OptionDesc::Tails]);
            let v = player_view(&s.st, A);
            assert!(decision_prompt(&v, s.decision()).contains("called tails"));
            let mut bot = HeuristicAgent::new(1639, s.st.catalog.clone());
            assert_eq!(bot.decide(&v, s.decision()), Response::Pick(vec![1]));
            let before = s.st.state_hash();
            assert!(engine_core::step(&mut s.st, Response::Pick(vec![2])).is_err());
            assert_eq!(before, s.st.state_hash());
            let mut lose = Script::new(s.st.clone());
            lose.respond(Response::Pick(vec![0]));
            assert_eq!(lose.st.player(A).life, 38);
            assert!(lose.st.stack.is_empty());
            let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
            let mark = s.events.len();
            for g in [&mut s, &mut replay] {
                g.respond(Response::Pick(vec![1]));
                assert_eq!(g.st.player(A).life, 43);
                assert_eq!(g.st.stack.len(), 1);
                g.pass_all();
                assert_eq!(g.st.player(B).life, 41);
            }
            assert_eq!(results(&view.redact(&s.events)), [(Some(false), false)]);
            assert_eq!(&s.events[mark..], replay.events);
            assert_eq!(s.st.state_hash(), replay.st.state_hash());
            seen[1] = true;
        }
        if seen == [true, true] {
            break;
        }
    }
    assert_eq!(seen, [true, true]);
}
#[test]
fn a_batch_keeps_one_face_from_each_original_pair_and_never_triggers_a_win() {
    for seed in 0..12 {
        let mut s = game(seed, BATCH, 1, A);
        let raw = sample(&s, 6);
        let expected = raw
            .as_chunks::<2>()
            .0
            .iter()
            .map(|pair| (None, pair[0] || pair[1]))
            .collect::<Vec<_>>();
        let mut open = raw
            .as_chunks::<2>()
            .0
            .iter()
            .filter(|p| p[0] != p[1])
            .count() as u32;
        s.cast("Test Lucky Shot").pass_all();
        while open > 0 {
            let ChoiceKind::KeepCoin {
                called_heads: None,
                remaining,
                won_or_heads,
                lost_or_tails,
            } = s.kind()
            else {
                panic!("expected both faces")
            };
            assert_eq!(remaining, open);
            assert_eq!(remaining + won_or_heads + lost_or_tails, 3);
            assert_eq!(s.who(), A);
            assert!(results(&s.events).is_empty());
            s.st = load_json(&save_json(&s.st)).unwrap();
            s.respond(Response::Pick(vec![0]));
            open -= 1;
        }
        assert_eq!(results(&s.events), expected);
        assert!(s.st.stack.is_empty());
        let heads = expected.iter().filter(|(_, heads)| *heads).count() as i32;
        assert_eq!(s.st.player(A).life, 40 + heads - (3 - heads));
    }
}
#[test]
fn two_doublers_allow_four_alternatives_while_an_opponents_doubler_has_no_effect() {
    for seed in 0..12 {
        let mut s = game(seed, CALL, 2, A);
        s.cast("Test Lucky Shot").pass_all();
        assert_eq!(s.kind(), ChoiceKind::ChooseReplacement);
        s.respond(Response::Pick(vec![1]));
        assert_eq!(s.kind(), ChoiceKind::CallCoin);
        let raw = sample(&s, 4);
        s.respond(Response::Pick(vec![0]));
        if raw.iter().any(|&r| r != raw[0]) {
            assert!(matches!(s.kind(), ChoiceKind::KeepCoin { .. }));
            s.respond(Response::Pick(vec![0]));
        }
        assert_eq!(results(&s.events), [(Some(true), raw.contains(&true))]);
        let mut other = game(seed, CALL, 1, B);
        other.cast("Test Lucky Shot").pass_all();
        let first = sample(&other, 1)[0];
        other.respond(Response::Pick(vec![0]));
        assert_eq!(results(&other.events), [(Some(true), first)]);
        assert_eq!(other.kind(), ChoiceKind::Priority);
    }
}
#[test]
fn reject_other_players_conditions_and_nonpermanents() {
    for bad in [
        CHARM.replace("ValidPlayer$ You", "ValidPlayer$ Opponent"),
        CHARM.replace("ValidPlayer$ You", "ValidPlayer$ You | CheckSVar$ N"),
        CHARM.replace("Types:Artifact", "Types:Instant"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
#[test]
fn a_repeated_called_flip_stops_at_the_first_retained_loss() {
    let race = CALL
        .replace("FlipCoin |", "FlipCoin | FlipUntilYouLose$ True |")
        .replace("LifeAmount$ 3", "LifeAmount$ Wins");
    let mut s = game(1639, &race, 1, A);
    s.cast("Test Lucky Shot").pass_all();
    for win in [true, false] {
        assert_eq!(s.kind(), ChoiceKind::CallCoin);
        let raw = sample(&s, 2);
        let call = raw[0] == win;
        s.respond(Response::Pick(vec![usize::from(!call)]));
        if raw[0] != raw[1] {
            assert!(matches!(s.kind(), ChoiceKind::KeepCoin { .. }));
            s.respond(Response::Pick(vec![usize::from(!raw[0])]));
        }
    }
    assert_eq!(results(&s.events).len(), 2);
    assert_eq!(s.st.stack.len(), 1);
    assert_eq!(s.st.player(A).life, 39);
}

#[test]
fn each_called_coin_of_a_fixed_batch_keeps_its_own_call() {
    let batch = CALL.replace("FlipCoin |", "FlipCoin | Amount$ 2 |");
    for seed in 0..6 {
        let mut s = game(seed, &batch, 1, A);
        s.cast("Test Lucky Shot").pass_all();
        let raw = sample(&s, 4);
        for index in [0, 1] {
            assert_eq!(s.kind(), ChoiceKind::CallCoin);
            s.respond(Response::Pick(vec![index]));
        }
        let mut expected = Vec::new();
        for (pair, call) in raw.as_chunks::<2>().0.iter().zip([true, false]) {
            if pair[0] != pair[1] {
                assert!(
                    matches!(s.kind(),ChoiceKind::KeepCoin{called_heads:Some(h),..} if h==call)
                );
                s.respond(Response::Pick(vec![usize::from(!call)]));
            }
            expected.push((Some(call), if pair.contains(&call) { call } else { !call }));
        }
        assert_eq!(results(&s.events), expected);
    }
}
