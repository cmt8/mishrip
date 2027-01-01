//! D-450. See docs/rules-notes/d450-greatest-mana-value.md.
use card_model::describe::rules_text;
use engine_core::{
    GameConfig, PlayerId,
    testing::Scenario,
    turn::Step,
    zones::Zone::{Battlefield, Hand},
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const WATCH: &str = "Name:Test Fair Judge\nManaCost:8\nTypes:Creature Bird\nPT:1/2\n\
 T:Mode$ Phase | Phase$ Upkeep | ValidPlayer$ You | TriggerZones$ Battlefield | CheckSVar$ Best | Execute$ Prize | TriggerDescription$ Text.\n\
 SVar:Prize:DB$ GainLife | Defined$ You | LifeAmount$ 3\n\
 SVar:Best:Count$Valid Artifact.greatestCMC_Artifact+YouCtrl\n\
 Oracle:At the beginning of your upkeep, if you control the artifact with the highest mana value or tied for the highest mana value, you gain 3 life.";
const GEAR: &str = "Name:Test Fair Gear\nManaCost:3\nTypes:Artifact\nOracle:";
const TAKE: &str = "Name:Test Fair Trade\nManaCost:0\nTypes:Instant\nA:SP$ GainControl | ValidTgts$ Permanent | SpellDescription$ Text.\nOracle:Text.";
const REMOVE: &str = "Name:Test Fair Melt\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Artifact | SpellDescription$ Text.\nOracle:Text.";
const OURS: &str = "Test Fair Bell";
const THEIRS: &str = "Test Fair Flag";

fn setup(ours: Option<&str>, theirs: Option<&str>) -> Scenario {
    let artifact = |name, cost: Option<&str>| {
        format!(
            "Name:{name}\nManaCost:{}\nTypes:Artifact\nOracle:",
            cost.unwrap_or("0")
        )
    };
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(
            &[
                WATCH,
                GEAR,
                TAKE,
                REMOVE,
                &artifact(OURS, ours),
                &artifact(THEIRS, theirs),
            ],
            &[],
        ),
        450,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    sc.turn(B, Step::End);
    sc.card(A, Battlefield, "Test Fair Judge");
    sc.card(B, Hand, "Test Fair Trade");
    sc.card(A, Hand, "Test Fair Melt");
    if ours.is_some() {
        sc.card(A, Battlefield, OURS);
    }
    if theirs.is_some() {
        sc.card(B, Battlefield, THEIRS);
    }
    sc
}

#[test]
fn maximum_is_global_within_the_type_and_includes_ties_at_zero() {
    for (ours, theirs, eligible) in [
        (None, None, false),
        (None, Some("0"), false),
        (Some("0"), None, true),
        (Some("X"), Some("0"), true),
        (Some("1"), Some("2"), false),
        (Some("3"), Some("2"), true),
        (Some("3"), Some("3"), true),
    ] {
        let mut s = Script::new(setup(ours, theirs).build());
        let life = s.st.player(A).life;
        s.pass_all();
        assert_eq!(s.st.turn.step, Step::Upkeep);
        assert_eq!(s.st.stack.len(), usize::from(eligible));
        if eligible {
            s.pass_all();
        }
        assert_eq!(s.st.player(A).life, life + if eligible { 3 } else { 0 });
    }
}

#[test]
fn a_new_leader_can_qualify_on_resolution_after_the_original_leaves() {
    for also_tied in [false, true] {
        let mut sc = setup(Some("5"), Some("3"));
        if also_tied {
            sc.card(A, Battlefield, "Test Fair Gear");
        }
        let mut s = Script::new(sc.build());
        let life = s.st.player(A).life;
        s.pass_all();
        assert_eq!(s.st.stack.len(), 1);
        s.cast("Test Fair Melt").target(OURS).pay().pass_all();
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        s.pass_all();
        saved.pass_all();
        assert_eq!(s.st.player(A).life, life + if also_tied { 3 } else { 0 });
        assert_eq!(save_json(&s.st), save_json(&saved.st));
    }
}

#[test]
fn recheck_uses_current_artifact_control_and_original_trigger_control() {
    for target in [OURS, "Test Fair Judge"] {
        let mut s = Script::new(setup(Some("2"), None).build());
        let life = s.st.player(A).life;
        s.pass_all();
        assert_eq!(s.st.stack.len(), 1);
        s.pass()
            .cast("Test Fair Trade")
            .target(target)
            .pay()
            .pass_all()
            .pass_all();
        assert_eq!(
            s.st.player(A).life,
            life + if target == OURS { 0 } else { 3 }
        );
        assert_eq!(s.st.player(B).life, life);
    }
}

#[test]
fn description_keeps_the_tie_and_the_type() {
    let watch = WATCH
        .replace("Artifact", "Creature")
        .replace("artifact", "creature");
    let cat = forge_test_catalog(&[&watch], &[]);
    let text = rules_text(cat.get(cat.find("Test Fair Judge").unwrap())).join(" ");
    assert!(text.contains(", if you control the creature with the greatest mana value or tied for the greatest mana value,"),"{text}");
}

#[test]
fn reject_mismatched_groups_uncontrolled_results_and_strict_comparisons() {
    for bad in [
        WATCH.replace("CMC_Artifact", "CMC_Creature"),
        WATCH.replace("+YouCtrl", "+OppCtrl"),
        WATCH.replace("Best | Execute", "Best | SVarCompare$ GE2 | Execute"),
        WATCH.replace(" or tied for the highest mana value", ""),
        WATCH
            .replace("Artifact", "Instant")
            .replace("artifact", "instant"),
        WATCH.replace("Valid Artifact", "Valid Artifact.Other"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
