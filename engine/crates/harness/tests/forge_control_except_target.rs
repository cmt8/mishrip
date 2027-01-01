//! D-1567. See docs/rules-notes/d1567-control-except-target.md.
use card_model::{CounterKind, Keyword, describe::rules_text};
use engine_core::{
    GameConfig, ObjectId, PlayerId, layers::chars, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const SOURCE: &str = "Name:Test Chalk Sage\nManaCost:3 W\nTypes:Legendary Planeswalker Ajani\nLoyalty:4\n\
A:AB$ GainControl | Cost$ SubCounter<2/LOYALTY> | Planeswalker$ True | Ultimate$ True | ValidTgts$ Creature | SubAbility$ Shape | SpellDescription$ Text.\n\
SVar:Shape:DB$ Animate | Defined$ Targeted | Types$ Vampire | Duration$ Permanent | SubAbility$ Mark\n\
SVar:Mark:DB$ PutCounter | Defined$ Targeted | CounterType$ Lifelink | CounterNum$ 1 | ConditionPresent$ Permanent.White+YouCtrl+Other+NotDefinedTargeted\nOracle:Text.";
const BEAR: &str = "Name:Test Chalk Bear\nManaCost:W\nTypes:Creature Bear\nPT:2/2\nOracle:";
const GEM: &str = "Name:Test Chalk Star\nManaCost:W\nTypes:Artifact\nOracle:";
const KILL: &str = "Name:Test Chalk Dust\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Permanent | SpellDescription$ Text.\nOracle:Destroy target permanent.";
fn scene(loyalty: u32) -> (Scenario, ObjectId, ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[SOURCE, BEAR, GEM, KILL], &[]),
        1567,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 5);
    }
    let sage = sc.card(A, Battlefield, "Test Chalk Sage");
    sc.counters(sage, CounterKind::LOYALTY, loyalty);
    let bear = sc.card(B, Battlefield, "Test Chalk Bear");
    sc.card(B, Battlefield, "Test Chalk Star");
    sc.card(B, Hand, "Test Chalk Dust");
    (sc, sage, bear)
}
fn assert_taken(g: &Script, bear: ObjectId, marked: bool) {
    let c = chars(&g.st, bear);
    assert_eq!(c.controller, A);
    assert!(c.has_subtype("Bear") && c.has_subtype("Vampire"));
    assert_eq!(c.keywords.contains(&Keyword::Lifelink), marked);
}
#[test]
fn exclude_the_white_source_and_the_white_creature_just_taken() {
    for another in [false, true] {
        let (mut sc, sage, bear) = scene(4);
        if another {
            sc.card(A, Battlefield, "Test Chalk Bear");
        }
        let mut s = Script::new(sc.build());
        let text = rules_text(s.st.card_def(sage)).join(" ");
        assert!(
            text.contains("is also a Vampire")
                && text.contains(
                    "if you control a white permanent other than that creature or this planeswalker"
                ),
            "{text}"
        );
        s.activate("Test Chalk Sage").target_object(bear);
        let mut g = Script::new(load_json(&save_json(&s.st)).unwrap());
        for s in [&mut s, &mut g] {
            s.pass_all();
            assert_taken(s, bear, another);
        }
        assert_eq!(s.st.state_hash(), g.st.state_hash());
    }
}
#[test]
fn recheck_the_battlefield_after_the_source_is_gone() {
    for remove in [false, true] {
        let (mut sc, sage, bear) = scene(2);
        let gem = sc.card(A, Battlefield, "Test Chalk Star");
        let mut s = Script::new(sc.build());
        s.activate("Test Chalk Sage").target_object(bear);
        assert!(!s.st.still_there(sage));
        if remove {
            s.pass()
                .cast("Test Chalk Dust")
                .target_object(gem)
                .pass_all();
        }
        s.pass_all();
        assert_taken(&s, bear, !remove);
    }
}
#[test]
fn a_destroyed_only_target_leaves_no_recipient() {
    let (mut sc, _, bear) = scene(4);
    let other = sc.card(A, Battlefield, "Test Chalk Bear");
    let mut s = Script::new(sc.build());
    s.activate("Test Chalk Sage")
        .target_object(bear)
        .pass()
        .cast("Test Chalk Dust")
        .target_object(bear)
        .pass_all()
        .pass_all();
    assert!(s.find(B, Graveyard, "Test Chalk Bear").is_some());
    assert!(!chars(&s.st, other).has_subtype("Vampire"));
    assert!(!chars(&s.st, other).keywords.contains(&Keyword::Lifelink));
}
#[test]
fn reject_other_boundaries_and_extra_conditions() {
    for bad in [
        SOURCE.replace("+Other+NotDefinedTargeted", "+NotDefinedTargeted"),
        SOURCE.replace("YouCtrl", "OppCtrl"),
        SOURCE.replace(
            "NotDefinedTargeted",
            "NotDefinedTargeted | ConditionZone$ Graveyard",
        ),
        SOURCE.replace(
            "NotDefinedTargeted",
            "NotDefinedTargeted | ConditionCompare$ GE2",
        ),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
