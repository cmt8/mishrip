//! D-530. See docs/rules-notes/d530-alternative-pair.md.
use engine_core::testing::Scenario;
use engine_core::turn::Step;
use engine_core::zones::Zone::{Battlefield, Graveyard, Hand};
use engine_core::{GameConfig, OptionDesc, PlayerId, player_view};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const HILL: &str = "Name:Test Hillside\nManaCost:no cost\nTypes:Land Mountain Forest\nOracle:";
const SPELL: &str = "Name:Test Cold Wind\nManaCost:4 U\nTypes:Instant\n\
S:Mode$ AlternativeCost | ValidSA$ Spell | ValidCard$ Card.Self | ValidPlayer$ You | Cost$ 0 | EffectZone$ All | CheckSVar$ Woods | CheckSecondSVar$ Hills | Description$ Text.\n\
SVar:Woods:Count$Valid Forest.OppCtrl\nSVar:Hills:Count$Valid Mountain.YouCtrl\n\
A:SP$ GainLife | LifeAmount$ 4 | SpellDescription$ Text.\nOracle:Text.";
fn setup() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[SPELL, HILL], &[]),
        530,
    );
    for p in [A, B, C] {
        sc.library(p, "Forest", 15);
    }
    sc.turn(A, Step::PrecombatMain);
    sc.card(A, Hand, "Test Cold Wind");
    sc
}
#[test]
fn cr_118_9a_both_requirements_enable_a_single_price() {
    let mut sc = setup();
    let land = sc.card(A, Battlefield, "Test Hillside");
    sc.tapped(land);
    sc.card(C, Battlefield, "Forest");
    let mut s = Script::new(sc.build());
    assert!(player_view(&s.st, C).decision.is_none());
    assert_eq!(
        s.options()
            .iter()
            .filter(|o| matches!(o, OptionDesc::CastWith { .. }))
            .count(),
        1
    );
    let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut replay] {
        g.pick("free", |_, o| matches!(o, OptionDesc::CastWith { .. }))
            .pass_all();
        assert_eq!(g.st.player(A).life, 44);
    }
    assert_eq!(save_json(&s.st), save_json(&replay.st));
}
#[test]
fn cr_109_2_check_each_controller_and_zone() {
    for (hill, forest, zone) in [(B, C, Battlefield), (A, A, Battlefield), (A, B, Graveyard)] {
        let mut sc = setup();
        sc.card(hill, Battlefield, "Test Hillside");
        sc.card(forest, zone, "Forest");
        let s = Script::new(sc.build());
        assert!(
            !s.options()
                .iter()
                .any(|o| matches!(o, OptionDesc::CastWith { .. }))
        );
    }
}
#[test]
fn reject_unmodeled_counts_and_missing_first_test() {
    // Only subtypes on the supplied script are available to the
    // single-card blocker probe. Use card types in these mutations.
    let template = SPELL
        .replace("Forest.", "Artifact.")
        .replace("Mountain.", "Creature.");
    assert!(forge_test_blockers(&template).is_empty());
    for script in [
        SPELL.replace("CheckSVar$ Woods | ", ""),
        SPELL.replace("CheckSVar$ Woods", "CheckSVar$ Woods | SVarCompare$ GE2"),
        SPELL.replace(
            "CheckSecondSVar$ Hills",
            "CheckSecondSVar$ Hills | SecondSVarCompare$ EQ0",
        ),
        SPELL.replace("Count$Valid Mountain.YouCtrl", "Count$YourHand"),
    ] {
        let script = script
            .replace("Forest.", "Artifact.")
            .replace("Mountain.", "Creature.");
        assert!(!forge_test_blockers(&script).is_empty(), "{script}");
    }
}
