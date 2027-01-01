//! D-180. Invented coin flips. Rules in docs/rules-notes/d180-flip-coin.md.
use engine_core::client::{EventView, Seat};
use engine_core::testing::Scenario;
use engine_core::turn::Step;
use engine_core::zones::Zone;
use engine_core::{ChoiceKind, Event, GameConfig, GameState, OptionDesc, PlayerId, Response, step};
use harness::script::Script;
use harness::{forge_test_blockers, forge_test_catalog};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const CALLED: &str = "Name:Test Trial\nManaCost:U\nTypes:Instant\n\
    A:SP$ FlipCoin | Defined$ You | WinSubAbility$ Win | LoseSubAbility$ Lose | SubAbility$ After | SpellDescription$ Text.\n\
    SVar:Win:DB$ GainLife | Defined$ You | LifeAmount$ 3\n\
    SVar:Lose:DB$ LoseLife | Defined$ You | LifeAmount$ 4\n\
    SVar:After:DB$ Draw | Defined$ You | NumCards$ 1\nOracle:Text.";
const OBSERVER: &str = "Name:Test Witness\nManaCost:1\nTypes:Artifact\n\
    T:Mode$ FlippedCoin | ValidPlayer$ Opponent | ValidResult$ Win | TriggerZones$ Battlefield | Execute$ Reward | TriggerDescription$ Text.\n\
    SVar:Reward:DB$ GainLife | Defined$ TriggeredPlayer | LifeAmount$ 2\nOracle:Text.";
fn scenario(cards: &[&str], seed: u64) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(cards, &[]),
        seed,
    );
    for player in [A, B] {
        sc.library(player, "Forest", 10);
    }
    sc.card(A, Zone::Battlefield, "Island");
    sc.turn(A, Step::PrecombatMain);
    sc
}
fn face(events: &[Event], call: Option<bool>) -> bool {
    let flips: Vec<_> = events
        .iter()
        .filter_map(|e| match e {
            Event::CoinFlipped {
                player: A,
                heads,
                called_heads,
            } if *called_heads == call => Some(*heads),
            _ => None,
        })
        .collect();
    assert_eq!(flips.len(), 1);
    flips[0]
}
// Answer the choice both ways on separate copies to test a prescribed
// run of wins and losses independently of the seed's actual draws.
fn call(s: &mut Script, win: bool) {
    assert_eq!(s.kind(), ChoiceKind::CallCoin);
    assert_eq!(s.who(), A);
    let mut copy = s.st.clone();
    let heads = face(
        &step(&mut copy, Response::Pick(vec![0])).unwrap().truth,
        Some(true),
    );
    let pick = usize::from(heads != win);
    let pos = s.events.len();
    s.respond(Response::Pick(vec![pick]));
    assert_eq!(face(&s.events[pos..], Some(pick == 0)), heads);
}

// CR 705.1–2, 608.2c–d (2026-11-06).
#[test]
fn calls_precede_the_draw_and_only_change_the_branch() {
    for pick in [0, 1] {
        let mut sc = scenario(&[CALLED], 180);
        sc.card(A, Zone::Hand, "Test Trial");
        let st = sc.build();
        let mut view = EventView::new(&st, Seat::Spectator);
        let mut s = Script::new(st);
        s.cast("Test Trial").pay().pass_all();
        assert_eq!(s.kind(), ChoiceKind::CallCoin);
        assert_eq!(s.options(), [OptionDesc::Heads, OptionDesc::Tails]);
        assert!(
            !s.events
                .iter()
                .any(|e| matches!(e, Event::CoinFlipped { .. }))
        );
        let initial = s.st.state_hash();
        assert!(step(&mut s.st, Response::Pick(vec![2])).is_err());
        assert_eq!(initial, s.st.state_hash());
        let mut loaded: GameState =
            serde_json::from_slice(&serde_json::to_vec(&s.st).unwrap()).unwrap();
        let response = Response::Pick(vec![pick]);
        let pos = s.events.len();
        s.respond(response.clone());
        let out = step(&mut loaded, response).unwrap();
        assert_eq!(&s.events[pos..], out.truth);
        assert_eq!(loaded.state_hash(), s.st.state_hash());
        let heads = face(&view.redact(&s.events), Some(pick == 0));
        assert_eq!(
            s.st.player(A).life,
            if heads == (pick == 0) { 43 } else { 36 }
        );
        assert_eq!(s.count(|e| matches!(e, Event::Drew { player: A, .. })), 1);
    }
}

#[test]
fn cr_603_2c_individual_wins_trigger_before_the_batch_finishes_resolving() {
    let spell = "Name:Test Race\nManaCost:U\nTypes:Instant\n\
        A:SP$ FlipCoin | FlipUntilYouLose$ True | WinSubAbility$ Win | SpellDescription$ Text.\n\
        SVar:Win:DB$ GainLife | Defined$ You | LifeAmount$ Wins\nOracle:Text.";
    let mut sc = scenario(&[spell, OBSERVER], 181);
    sc.card(A, Zone::Hand, "Test Race");
    sc.card(B, Zone::Battlefield, "Test Witness");
    let mut s = Script::new(sc.build());
    s.cast("Test Race").pay().pass_all();
    call(&mut s, true);
    s.st = serde_json::from_slice(&serde_json::to_vec(&s.st).unwrap()).unwrap();
    call(&mut s, true);
    assert_eq!(s.st.player(A).life, 40);
    call(&mut s, false);
    assert_eq!(s.st.player(A).life, 42);
    assert_eq!(s.count(|e| matches!(e, Event::CoinFlipped { .. })), 3);
    assert_eq!(s.kind(), ChoiceKind::OrderTriggers);
    assert_eq!(s.who(), B);
    s.respond(Response::Order(vec![1, 0])).pass_all().pass_all();
    assert_eq!(s.st.player(A).life, 46);
    assert_eq!(s.st.player(B).life, 40);
}

#[test]
fn cr_705_2_tallies_the_two_nonempty_branches_separately() {
    let spell = "Name:Test Tally\nManaCost:U\nTypes:Instant\n\
        A:SP$ FlipCoin | Amount$ 3 | WinSubAbility$ Win | LoseSubAbility$ Lose | SpellDescription$ Text.\n\
        SVar:Win:DB$ GainLife | Defined$ You | LifeAmount$ Wins\n\
        SVar:Lose:DB$ Draw | Defined$ You | NumCards$ Losses\nOracle:Text.";
    let mut sc = scenario(&[spell], 182);
    sc.card(A, Zone::Hand, "Test Tally");
    let mut s = Script::new(sc.build());
    s.cast("Test Tally").pay().pass_all();
    call(&mut s, false);
    call(&mut s, true);
    assert_eq!(s.st.player(A).life, 40);
    assert_eq!(s.count(|e| matches!(e, Event::Drew { .. })), 0);
    call(&mut s, false);
    assert_eq!(s.st.player(A).life, 41);
    assert_eq!(s.count(|e| matches!(e, Event::Drew { .. })), 2);
}

#[test]
fn cr_705_2_heads_tails_have_no_calls_winners_or_losers() {
    let spell = "Name:Test Twins\nManaCost:U\nTypes:Instant\n\
        A:SP$ FlipCoin | Amount$ 2 | NoCall$ True | HeadsSubAbility$ Heads | TailsSubAbility$ Tails | SpellDescription$ Text.\n\
        SVar:Heads:DB$ GainLife | Defined$ You | LifeAmount$ 3 | ConditionCheckSVar$ X | ConditionSVarCompare$ EQ2\n\
        SVar:Tails:DB$ LoseLife | Defined$ You | LifeAmount$ X\nOracle:Text.";
    let mut seen = [false; 3];
    for seed in 0..32 {
        let mut sc = scenario(&[spell, OBSERVER], seed);
        sc.card(A, Zone::Hand, "Test Twins");
        sc.card(B, Zone::Battlefield, "Test Witness");
        let mut s = Script::new(sc.build());
        s.cast("Test Twins").pay().pass_all();
        assert_eq!(s.kind(), ChoiceKind::Priority);
        assert_eq!(
            s.count(|e| matches!(
                e,
                Event::CoinFlipped {
                    player: A,
                    called_heads: None,
                    ..
                }
            )),
            2
        );
        let n = s.count(|e| matches!(e, Event::CoinFlipped { heads: true, .. }));
        seen[n] = true;
        assert_eq!(s.st.player(A).life, [38, 39, 43][n]);
        assert!(s.st.stack.is_empty());
        if seen.iter().all(|x| *x) {
            break;
        }
    }
    assert_eq!(seen, [true; 3]);
}

#[test]
fn cr_705_2_only_the_flipper_can_lose_an_opponents_flip() {
    let watcher = "Name:Test Round\nManaCost:1\nTypes:Artifact\n\
        T:Mode$ SpellCast | ValidCard$ Card | ValidActivatingPlayer$ Opponent | TriggerZones$ Battlefield | Execute$ Flip | TriggerDescription$ Text.\n\
        SVar:Flip:DB$ FlipCoin | Flipper$ TriggeredActivator\n\
        T:Mode$ FlippedCoin | ValidPlayer$ Opponent | ValidResult$ Lose | TriggerZones$ Battlefield | Execute$ Penalty | TriggerDescription$ Text.\n\
        SVar:Penalty:DB$ LoseLife | Defined$ TriggeredPlayer | LifeAmount$ 2\nOracle:Text.";
    let mut sc = scenario(&[CALLED, watcher], 183);
    sc.card(A, Zone::Hand, "Test Trial");
    sc.card(B, Zone::Battlefield, "Test Round");
    let mut s = Script::new(sc.build());
    s.cast("Test Trial").pay().pass_all();
    call(&mut s, false);
    assert_eq!(s.st.player(A).life, 40);
    s.pass_all();
    assert_eq!(s.st.player(A).life, 38);
    assert_eq!(s.st.player(B).life, 40);
}

#[test]
fn cr_608_2b_all_targets_illegal_means_no_flip() {
    let spell = "Name:Test Gamble\nManaCost:U\nTypes:Instant\n\
        A:SP$ FlipCoin | ValidTgts$ Any | WinSubAbility$ Hit | SpellDescription$ Text.\n\
        SVar:Hit:DB$ DealDamage | Defined$ Targeted | NumDmg$ 2\nOracle:Text.";
    let ward = "Name:Test Shield\nManaCost:U\nTypes:Enchantment\nK:Flash\n\
        S:Mode$ Continuous | Affected$ You | AddKeyword$ Hexproof | Description$ Text.\nOracle:Text.";
    for shield in [false, true] {
        let mut sc = scenario(&[spell, ward], 184);
        sc.card(A, Zone::Hand, "Test Gamble");
        sc.card(B, Zone::Hand, "Test Shield");
        sc.card(B, Zone::Battlefield, "Island");
        let mut s = Script::new(sc.build());
        s.cast("Test Gamble").target_player(B).pay();
        if shield {
            s.pass().cast("Test Shield").pay().pass_all().pass_all();
            assert_eq!(s.count(|e| matches!(e, Event::Fizzled { .. })), 1);
            assert_eq!(s.count(|e| matches!(e, Event::CoinFlipped { .. })), 0);
        } else {
            s.pass_all();
            call(&mut s, true);
            assert_eq!(s.st.player(B).life, 38);
        }
    }
}

#[test]
fn unsupported_mixed_and_unbound_flips_are_blocked() {
    for params in [
        "NoCall$ True | WinSubAbility$ Gain",
        "NoCall$ False",
        "FlipUntilYouLose$ True | Amount$ 2",
        "FlipUntilYouLose$ True | NoCall$ True",
        "Amount$ 0",
        "Amount$ Y",
        "RememberResult$ True",
        "Flipper$ Player",
        "Caller$ Opponent",
        "ForEachPlayer$ Opponent",
        "WinSubAbility$ Target",
        "WinSubAbility$ Missing",
        "NoCall$ True | TailsSubAbility$ Bad",
        "SubAbility$ Bad",
    ] {
        let b = forge_test_blockers(&format!(
            "Name:Test Broken\nManaCost:U\nTypes:Instant\n\
            A:SP$ FlipCoin | {params} | SpellDescription$ Text.\n\
            SVar:Gain:DB$ GainLife | Defined$ You | LifeAmount$ 1\n\
            SVar:Target:DB$ DealDamage | ValidTgts$ Any | NumDmg$ 1\n\
            SVar:Bad:DB$ GainLife | Defined$ You | LifeAmount$ Wins\nOracle:Text."
        ));
        assert!(!b.is_empty(), "{params}");
    }
    let b = forge_test_blockers(&OBSERVER.replace("ValidResult$ Win", "ValidResult$ Heads"));
    assert!(b.iter().any(|x| x.contains("FlippedCoin")), "{b:?}");
}
