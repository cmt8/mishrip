//! D-2031. See docs/rules-notes/d2031-nonactive-activator.md.
use card_model::describe::rules_text;
use engine_core::{
    GameConfig, OptionDesc, PlayerId, mana::ManaType, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const PORT: &str = "Name:Test Echo Wharf\nManaCost:no cost\nTypes:Land\n\
 A:AB$ Mana | Cost$ T | Produced$ G | SpellDescription$ Text.\n\
 A:AB$ ChangeZone | Cost$ 0 | Origin$ Battlefield | Destination$ Hand | Activator$ You.!Active | SpellDescription$ Text.\nOracle:Text.";
const QUIT: &str = "Name:Test Echo Mist\nManaCost:0\nTypes:Instant\nA:SP$ LoseLife | Defined$ You | LifeAmount$ 100 | SpellDescription$ Text.\nOracle:Text.";

fn scene(active: PlayerId) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[PORT, QUIT], &[]),
        2031,
    );
    sc.turn(active, Step::PrecombatMain);
    sc.card(A, Hand, "Test Echo Mist");
    for p in [A, B, C] {
        sc.library(p, "Island", 20);
    }
    sc
}

#[test]
fn cr102_1_only_the_nonactive_controller_can_activate() {
    for active in [A, B, C] {
        let mut sc = scene(active);
        let port = sc.card(B, Battlefield, "Test Echo Wharf");
        let mut s = Script::new(sc.build());
        assert!(
            rules_text(s.st.card_def(port))
                .join(" ")
                .contains("Activate only if it's not your turn")
        );
        while s.who() != B {
            assert!(
                !s.has(|_, o| matches!(o,OptionDesc::ActivateAbility{source,..} if *source==port))
            );
            s.pass();
        }
        s.tap("Test Echo Wharf", ManaType::Green);
        assert_eq!(
            s.has(|_, o| matches!(o,OptionDesc::ActivateAbility{source,..} if *source==port)),
            active != B
        );
        if active != B {
            s.activate("Test Echo Wharf").pay().pass_all();
            assert!(s.find(B, Hand, "Test Echo Wharf").is_some());
            assert_eq!(s.st.player(B).mana_pool.total(), 1);
        }
    }
}

#[test]
fn cr800_4j_remains_legal_after_the_active_player_leaves() {
    let mut sc = scene(A);
    sc.card(B, Battlefield, "Test Echo Wharf");
    let mut s = Script::new(sc.build());
    s.cast("Test Echo Mist").pass_all();
    assert!(!s.st.in_game(A));
    assert_eq!(s.who(), B);
    s.activate("Test Echo Wharf").pay().pass_all();
    assert!(s.find(B, Hand, "Test Echo Wharf").is_some());
}

#[test]
fn reject_mixed_timing_and_other_activators() {
    for field in [
        "Player.!Active",
        "You.!Active | PlayerTurn$ True",
        "You.!Active | SorcerySpeed$ True",
        "You.!Active | IsPresent$ Artifact.YouCtrl",
    ] {
        assert!(
            !forge_test_blockers(&PORT.replace("You.!Active", field)).is_empty(),
            "{field}"
        );
    }
}
