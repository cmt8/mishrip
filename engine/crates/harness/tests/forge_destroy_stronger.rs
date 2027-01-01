//! D-724. See docs/rules-notes/d724-target-power.md.
use card_model::describe::rules_text;
use engine_core::{GameConfig, PlayerId, testing::Scenario, turn::Step, zones::Zone::*};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const SPELL: &str = "Name:Test Thin Air\nManaCost:0\nTypes:Sorcery\nA:SP$ DestroyAll | ValidCards$ Creature.powerGTX | ValidTgts$ Creature | SpellDescription$ Text.\nSVar:X:Targeted$CardPower\nOracle:Destroy all creatures with power greater than target creature's power.";
const CUB: &str = "Name:Test Dark Cub\nManaCost:1\nTypes:Creature Bear\nPT:1/1\nOracle:";
const HIDDEN: &str =
    "Name:Test Hidden Cub\nManaCost:1\nTypes:Creature Bear\nPT:1/2\nK:Shroud\nOracle:Shroud";
const WALL: &str = "Name:Test Stony Wall\nManaCost:1\nTypes:Creature Wall\nPT:0/5\nOracle:";
const IRON: &str = "Name:Test Iron Orb\nManaCost:1\nTypes:Creature Construct\nPT:2/2\nK:Indestructible\nOracle:Indestructible";
const SHRINK: &str = "Name:Test Diminish\nManaCost:0\nTypes:Instant\nA:SP$ Pump | ValidTgts$ Creature | NumAtt$ -2 | SpellDescription$ Text.\nOracle:Target creature gets -2/-0 until end of turn.";
const KILL: &str = "Name:Test Burst\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Destroy target creature.";
fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[SPELL, CUB, HIDDEN, WALL, IRON, SHRINK, KILL], &[]),
        724,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 6);
    }
    sc.card(A, Hand, "Test Thin Air");
    sc.card(A, Battlefield, "Test Dark Cub");
    sc.cards(
        B,
        Battlefield,
        &["Test Hidden Cub", "Test Stony Wall", "Test Iron Orb"],
    );
    sc.cards(B, Hand, &["Test Diminish", "Test Burst"]);
    sc
}
#[test]
fn comparison_uses_signed_layered_power_at_resolution() {
    for shrink in [false, true] {
        let mut s = Script::new(scene().build());
        let words = rules_text(s.st.card_def(s.find(A, Hand, "Test Thin Air").unwrap())).join(" ");
        assert!(
            words.contains("power greater than target creature's power"),
            "{words}"
        );
        s.cast("Test Thin Air").target("Test Dark Cub");
        if shrink {
            s.pass()
                .cast("Test Diminish")
                .target("Test Dark Cub")
                .pass_all();
        }
        let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut replay] {
            g.pass_all();
            assert!(g.find(A, Battlefield, "Test Dark Cub").is_some());
            assert!(g.find(B, Battlefield, "Test Iron Orb").is_some());
            for name in ["Test Stony Wall", "Test Hidden Cub"] {
                assert_eq!(g.find(B, Graveyard, name).is_some(), shrink);
            }
        }
        assert_eq!(s.st.state_hash(), replay.st.state_hash());
    }
}
#[test]
fn losing_the_sole_target_cancels_the_whole_destruction() {
    let mut s = Script::new(scene().build());
    s.cast("Test Thin Air")
        .target("Test Stony Wall")
        .pass()
        .cast("Test Burst")
        .target("Test Stony Wall")
        .pass_all()
        .pass_all();
    assert!(s.find(A, Battlefield, "Test Dark Cub").is_some());
    assert!(s.find(B, Battlefield, "Test Hidden Cub").is_some());
}
#[test]
fn other_thresholds_and_optional_targets_stay_blocked() {
    for bad in [
        SPELL.replace("Targeted$CardPower", "Targeted$CardToughness"),
        SPELL.replace("ValidTgts$ Creature", "ValidTgts$ Creature | TargetMin$ 0"),
        SPELL.replace("Creature.powerGTX", "Artifact.powerGTX"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
