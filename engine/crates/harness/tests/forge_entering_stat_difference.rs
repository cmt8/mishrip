//! D-1152. Keep both entering characteristics signed until after subtraction.
use card_model::describe::rules_text;
use engine_core::{GameConfig, PlayerId, testing::Scenario, turn::Step, zones::Zone::*};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const WATCH: &str = "Name:Test Scale Bell\nManaCost:1\nTypes:Enchantment\n\
 T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Creature.YouCtrl | TriggerZones$ Battlefield | Execute$ Ring | TriggerDescription$ Text.\n\
 SVar:Ring:DB$ LoseLife | LifeAmount$ Gap | ValidTgts$ Opponent\n\
 SVar:Gap:SVar$Signed/Abs\nSVar:Signed:TriggeredCard$CardPower/Minus.Other\nSVar:Other:TriggeredCard$CardToughness\nOracle:Text.";
const BEAR: &str = "Name:Test Scale Bear\nManaCost:0\nTypes:Creature Bear\nPT:2/5\nOracle:";
const SHRINK: &str = "Name:Test Scale Shrink\nManaCost:0\nTypes:Instant\nA:SP$ Pump | ValidTgts$ Creature | NumAtt$ -4 | NumDef$ 0 | SpellDescription$ Text.\nOracle:Text.";
const LIFT: &str = "Name:Test Scale Lift\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | ValidTgts$ Creature | Origin$ Battlefield | Destination$ Hand | SpellDescription$ Text.\nOracle:Text.";
fn scene(watch: &str, stats: &str, active: PlayerId) -> Script {
    let body = BEAR.replace("2/5", stats);
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(&[watch, &body, SHRINK, LIFT], &[]),
        1152,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    sc.card(A, Battlefield, "Test Scale Bell");
    sc.cards(
        active,
        Hand,
        &["Test Scale Bear", "Test Scale Shrink", "Test Scale Lift"],
    );
    sc.turn(active, Step::PrecombatMain);
    Script::new(sc.build())
}
#[test]
fn either_stat_can_be_larger_and_a_tie_causes_no_loss() {
    for (stats, expected) in [("2/5", 17), ("6/1", 15), ("2/2", 20)] {
        for watch in [
            WATCH.to_owned(),
            WATCH
                .replace("CardPower/Minus.Other", "CardToughness/Minus.Other")
                .replace("$CardToughness\nOracle", "$CardPower\nOracle"),
        ] {
            let mut s = scene(&watch, stats, A);
            let words =
                rules_text(s.st.card_def(s.find(A, Battlefield, "Test Scale Bell").unwrap()))
                    .join(" ");
            assert!(
                words.contains("the difference between that creature's power and its toughness"),
                "{words}"
            );
            s.cast("Test Scale Bear")
                .pass_all()
                .target_player(B)
                .pass_all();
            assert_eq!((s.st.player(A).life, s.st.player(B).life), (20, expected));
        }
    }
}
#[test]
fn use_current_or_last_known_signed_stats_even_after_a_bounce() {
    for leaves in [false, true] {
        let mut s = scene(WATCH, "2/5", A);
        s.cast("Test Scale Bear").pass_all().target_player(B);
        let id = s.find(A, Battlefield, "Test Scale Bear").unwrap();
        s.cast("Test Scale Shrink").target_object(id).pass_all();
        if leaves {
            s.cast("Test Scale Lift").target_object(id).pass_all();
            assert!(s.find(A, Hand, "Test Scale Bear").is_some());
        }
        s.st = load_json(&save_json(&s.st)).unwrap();
        s.pass_all();
        assert_eq!(s.st.player(B).life, 13);
    }
}
#[test]
fn an_opponents_creature_does_not_trigger() {
    let mut s = scene(WATCH, "2/5", B);
    s.cast("Test Scale Bear").pass_all();
    assert!(s.st.stack.is_empty());
    assert_eq!((s.st.player(A).life, s.st.player(B).life), (20, 20));
}
#[test]
fn require_an_entry_and_both_stats_of_the_same_permanent() {
    for bad in [
        WATCH.replace("/Abs", ""),
        WATCH.replace("CardToughness", "CardPower"),
        WATCH.replace("TriggeredCard$CardToughness", "Count$CardToughness"),
        WATCH.replace("Minus.Other", "Plus.Other"),
        WATCH.replace("Minus.Other", "Minus.1"),
        WATCH.replace(
            "Origin$ Any | Destination$ Battlefield",
            "Origin$ Battlefield | Destination$ Graveyard",
        ),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
