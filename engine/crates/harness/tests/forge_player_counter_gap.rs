//! D-729. See docs/rules-notes/d729-player-counter-gap.md.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{Event, GameConfig, PlayerId, testing::Scenario, turn::Step, zones::Zone::*};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Stinging Sage";
const GAP: &str = "Name:Test Stinging Sage\nManaCost:4\nTypes:Legendary Planeswalker Ajani\nLoyalty:3\n\
A:AB$ Poison | Cost$ SubCounter<3/LOYALTY> | Planeswalker$ True | Ultimate$ True | ValidTgts$ Player | ConditionCheckSVar$ Now | ConditionSVarCompare$ LT9 | Num$ Gap | SpellDescription$ Text.\n\
SVar:Now:TargetedPlayer$Counters.Poison\nSVar:Gap:Number$9/Minus.Now\nOracle:[-3]: If target player has fewer than nine poison counters, they get a number of poison counters equal to the difference.";
const STING: &str = "Name:Test Stinging Drop\nManaCost:0\nTypes:Instant\nA:SP$ Poison | ValidTgts$ Player | Num$ 2 | SpellDescription$ Text.\nOracle:Target player gets two poison counters.";
const DOUBLE: &str = "Name:Test Stinging Season\nManaCost:3\nTypes:Enchantment\nR:Event$ AddCounter | ActiveZones$ Battlefield | ValidPlayer$ Opponent | ValidCounterType$ POISON | ReplaceWith$ Twice | Description$ Text.\nSVar:Twice:DB$ ReplaceCounter | ValidCounterType$ POISON | Amount$ ReplaceCount$CounterNum/Twice\nOracle:Text.";
fn setup(total: u32, double: bool) -> Script {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[GAP, STING, DOUBLE], &[]),
        729,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 7);
    }
    let pw = sc.card(A, Battlefield, NAME);
    sc.counters(pw, CounterKind::LOYALTY, 3);
    sc.card(A, Hand, "Test Stinging Drop");
    if double {
        sc.card(A, Battlefield, "Test Stinging Season");
    }
    let mut st = sc.build();
    st.players[A.index()]
        .counters
        .insert(CounterKind::POISON, 1);
    st.players[B.index()]
        .counters
        .insert(CounterKind::POISON, total);
    let words = rules_text(st.card_def(pw)).join(" ");
    assert!(
        words.contains("fewer than nine") && words.contains("difference"),
        "{words}"
    );
    let mut s = Script::new(st);
    s.activate(NAME).target_player(B);
    assert!(s.find(A, Graveyard, NAME).is_some());
    s
}
#[test]
fn reassess_the_target_at_resolution_after_the_source_leaves() {
    for start in [4, 7] {
        let mut s = setup(start, false);
        s.cast("Test Stinging Drop").target_player(B).pass_all();
        let mut g = Script::new(load_json(&save_json(&s.st)).unwrap());
        g.pass_all();
        assert_eq!(g.st.player(B).counters_of(CounterKind::POISON), 9);
        assert_eq!(g.st.player(A).counters_of(CounterKind::POISON), 1);
        assert_eq!(
            g.count(|e| matches!(
                e,
                Event::PlayerCountersPut {
                    player: B,
                    kind: CounterKind::POISON,
                    n: 3
                }
            )),
            usize::from(start == 4)
        );
        assert!(!g.st.player(B).has_lost);
    }
}
#[test]
fn amount_is_replaceable_and_a_target_already_at_the_bound_is_legal() {
    for (start, lose) in [(8, true), (9, false)] {
        let mut s = setup(start, true);
        s.pass_all();
        assert_eq!(s.st.player(B).has_lost, lose);
        assert_eq!(
            s.count(|e| matches!(e, Event::PlayerCountersPut { player: B, .. })),
            usize::from(lose)
        );
    }
}
#[test]
fn unrelated_comparisons_and_differences_are_rejected() {
    for bad in [
        GAP.replace("LT9", "LE9"),
        GAP.replace("LT9", "LT8"),
        GAP.replace("Minus.Now", "Plus.Now"),
        GAP.replace(
            "TargetedPlayer$Counters.Poison",
            "TargetedPlayer$Counters.Energy",
        ),
        GAP.replace("ValidTgts$ Player", "ValidTgts$ Player | TargetMax$ 2"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
