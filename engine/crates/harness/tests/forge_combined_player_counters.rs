//! D-2176. See docs/rules-notes/d2176-total-player-counters.md.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{GameConfig, PlayerId, testing::Scenario, turn::Step, zones::Zone::*};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const COUNT: &str = "Name:Test Beacon\nManaCost:0\nTypes:Instant\n\
A:SP$ Token | TokenAmount$ Size | TokenScript$ test_gecko | TokenOwner$ You | SpellDescription$ Text.\n\
SVar:Size:PlayerCountPlayers$Counters.RAD\nOracle:Text.";
const RAY: &str = "Name:Test Ray\nManaCost:0\nTypes:Instant\nA:SP$ Radiation | ValidTgts$ Player | Num$ 2 | SpellDescription$ Text.\nOracle:Text.";
const DUST: &str = "Name:Test Fall\nManaCost:0\nTypes:Instant\nA:SP$ Radiation | Defined$ Player | Num$ 1 | SpellDescription$ Text.\nOracle:Text.";
const GECKO: &str =
    "Name:Test Gecko\nManaCost:no cost\nTypes:Creature Lizard Mutant\nPT:1/1\nOracle:";
const GROW: &str = "Name:Test Double Shape\nManaCost:0\nTypes:Instant\nA:SP$ PutCounterAll | ValidCards$ Lizard.YouCtrl,Mutant.YouCtrl | CounterType$ P1P1 | CounterNum$ 2 | SpellDescription$ Text.\nOracle:Text.";

#[test]
fn cr_608_2h_sum_the_current_counters_across_the_specified_players() {
    for (players, expected) in [("Players", 5), ("Opponents", 4)] {
        let script = COUNT.replace("CountPlayers", &format!("Count{players}"));
        let mut sc = Scenario::new(
            GameConfig::commander(3),
            forge_test_catalog(&[&script, RAY, DUST, GROW], &[("test_gecko", GECKO)]),
            2176,
        );
        sc.turn(A, Step::PostcombatMain);
        for p in [A, B, C] {
            sc.library(p, "Forest", 9);
        }
        sc.cards(
            A,
            Hand,
            &["Test Beacon", "Test Ray", "Test Fall", "Test Double Shape"],
        );
        let mut s = Script::new(sc.build());
        let words = rules_text(s.st.card_def(s.find(A, Hand, "Test Beacon").unwrap())).join(" ");
        assert!(words.contains("total number of rad counters"), "{words}");
        s.cast("Test Fall")
            .pass_all()
            .cast("Test Beacon")
            .cast("Test Ray")
            .target_player(B)
            .pass_all();
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut saved] {
            g.pass_all();
            assert_eq!(g.st.zones.battlefield.len(), expected);
            g.cast("Test Double Shape").pass_all();
            for id in &g.st.zones.battlefield {
                assert!(g.st.object(*id).is_token);
                assert_eq!(g.st.object(*id).counters_of(CounterKind::PlusOne), 2);
            }
        }
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
    }
}
#[test]
fn reject_missing_or_unknown_kinds_even_without_a_token_dependency() {
    let script = "Name:Test Count\nManaCost:0\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ Size | SpellDescription$ Text.\nSVar:Size:PlayerCountPlayers$Counters.RAD\nOracle:Text.";
    assert!(forge_test_blockers(script).is_empty());
    for bad in [
        "Counters.",
        "Counters.P1P1",
        "Counters.ALL",
        "Counters.RAD.EXTRA",
        "LowestCounters.RAD",
    ] {
        assert!(
            !forge_test_blockers(&script.replace("Counters.RAD", bad)).is_empty(),
            "{bad}"
        );
    }
}
