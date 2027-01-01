//! D-711. See docs/rules-notes/d711-job-select.md.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, layers::chars, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Hero Staff";
const JOB: &str = "Name:Test Hero Staff\nManaCost:0\nTypes:Artifact Equipment\nK:Job select\nK:Equip:2\n\
S:Mode$ Continuous | AffectedDefined$ Equipped | Affected$ Creature | AddPower$ 1 | AddType$ Wizard | Description$ Text.\nOracle:Job select\\nEquip {2}";
const HERO: (&str, &str) = (
    "c_1_1_hero",
    "Name:Test Hero\nManaCost:no cost\nTypes:Creature Hero\nPT:1/1\nOracle:",
);
const DOUBLE: &str = "Name:Test Duplicate\nManaCost:1\nTypes:Enchantment\n\
R:Event$ CreateToken | ActiveZones$ Battlefield | ValidToken$ Card.YouCtrl | ReplaceWith$ Twice | Description$ Text.\nSVar:Twice:DB$ ReplaceToken | Type$ Amount\nOracle:Text.";
const KILL: &str = "Name:Test Smash\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Artifact | SpellDescription$ Text.\nOracle:Destroy target artifact.";
fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[JOB, DOUBLE, KILL], &[HERO]),
        711,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 3);
    }
    sc.turn(A, Step::PrecombatMain);
    sc.card(A, Hand, NAME);
    sc
}
#[test]
fn cr_702_182a_choose_among_created_tokens_and_grant_only_the_host_its_new_type() {
    let mut sc = scene();
    sc.card(A, Battlefield, "Test Duplicate");
    let mut s = Script::new(sc.build());
    s.cast(NAME).pass_all();
    let gear = s.find(A, Battlefield, NAME).unwrap();
    let text = rules_text(s.st.card_def(gear)).join(" ");
    assert!(
        text.contains("attach") || text.contains("Job select"),
        "{text}"
    );
    s.pass_all();
    assert_eq!(s.kind(), ChoiceKind::AuraHost);
    let [
        OptionDesc::Card { card: first },
        OptionDesc::Card { card: second },
    ] = s.options()
    else {
        panic!("expected the two new Heroes")
    };
    let (first, second) = (*first, *second);
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.pick("second Hero", |_, o| {
            *o == OptionDesc::Card { card: second }
        });
        assert_eq!(g.st.object(gear).attached_to, Some(second));
        for (hero, equipped) in [(first, false), (second, true)] {
            let c = chars(&g.st, hero);
            assert!(c.has_subtype("Hero"));
            assert!(c.colors.is_empty());
            assert_eq!(c.has_subtype("Wizard"), equipped);
            assert_eq!(c.power, Some(if equipped { 2 } else { 1 }));
            assert_eq!(c.toughness, Some(1));
        }
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
#[test]
fn cr_113_7a_the_trigger_still_makes_a_hero_without_the_equipment() {
    let mut sc = scene();
    sc.card(B, Hand, "Test Smash");
    let mut s = Script::new(sc.build());
    s.cast(NAME)
        .pass_all()
        .pass()
        .cast("Test Smash")
        .target(NAME)
        .pass_all()
        .pass_all();
    assert!(s.find(A, Graveyard, NAME).is_some());
    let hero = s.find(A, Battlefield, "Test Hero").unwrap();
    assert!(!chars(&s.st, hero).has_subtype("Wizard"));
    assert_eq!(s.count(|e| matches!(e, Event::Attached { .. })), 0);
}
#[test]
fn unrecognized_job_forms_are_blocked() {
    assert!(!forge_test_blockers(&JOB.replace("Job select", "Job select:2")).is_empty());
    assert!(
        forge_test_blockers(&JOB.replace("Artifact Equipment", "Artifact"))
            .iter()
            .any(|b| b.contains("without Equipment"))
    );
}
