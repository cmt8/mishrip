//! D-1187. See docs/rules-notes/d1187-presence-control.md.
use card_model::describe::rules_text;
use engine_core::{
    GameConfig, PlayerId, layers::controller_of, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Tether Guide";
const TETHER:&str="Name:Test Tether Guide
ManaCost:0
Types:Creature Wizard
PT:2/2
T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ Link | TriggerDescription$ Text.
SVar:Link:DB$ GainControl | ValidTgts$ Creature | LoseControl$ LeavesPlay
Oracle:When this creature enters, gain control of target creature for as long as this creature remains on the battlefield.";
const ROD:&str="Name:Test Tether Rod
ManaCost:1
Types:Artifact
A:AB$ GainControl | Cost$ T | ValidTgts$ Creature | LoseControl$ LeavesPlay | SpellDescription$ Text.
Oracle:{T}: Gain control of target creature for as long as this artifact remains on the battlefield.";
const CAT: &str = "Name:Test Jet Cat\nManaCost:1\nTypes:Creature Cat\nPT:1/1\nOracle:";
const CLAIM: &str = "Name:Test Reassign\nManaCost:0\nTypes:Instant\nA:SP$ GainControl | ValidTgts$ Permanent | SpellDescription$ Text.\nOracle:Text.";
const KILL: &str = "Name:Test Break\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Permanent | SpellDescription$ Text.\nOracle:Text.";
const PHASE: &str = "Name:Test Dissolve\nManaCost:0\nTypes:Instant\nA:SP$ Phases | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const RETURN: &str = "Name:Test Relay\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | ValidTgts$ Artifact | Origin$ Battlefield | Destination$ Exile | RememberChanged$ True | SubAbility$ Back | SpellDescription$ Text.\nSVar:Back:DB$ ChangeZone | Defined$ Remembered | Origin$ Exile | Destination$ Battlefield | SubAbility$ Done\nSVar:Done:DB$ Cleanup | ClearRemembered$ True\nOracle:Text.";
fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[TETHER, ROD, CAT, CLAIM, KILL, PHASE, RETURN], &[]),
        1187,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    sc.card(A, Hand, NAME);
    sc.card(A, Hand, "Test Break");
    sc
}
#[test]
fn losing_control_of_the_source_before_or_after_resolution_does_not_end_the_effect() {
    for early in [false, true] {
        let mut sc = scene();
        let cat = sc.card(B, Battlefield, "Test Jet Cat");
        sc.card(B, Hand, "Test Reassign");
        let mut s = Script::new(sc.build());
        s.cast(NAME).pass_all().target_object(cat);
        let guide = s.find(A, Battlefield, NAME).unwrap();
        let desc = rules_text(s.st.card_def(guide)).join(" ");
        assert!(desc.contains("gain control of target creature for as long as this creature remains on the battlefield"),"{desc}");
        if !early {
            s.pass_all();
        }
        s.pass()
            .cast("Test Reassign")
            .target_object(guide)
            .pass_all();
        if early {
            s.pass_all();
        }
        assert_eq!(controller_of(&s.st, guide), B);
        assert_eq!(controller_of(&s.st, cat), A);
        assert_eq!(s.st.object(cat).owner, B);
        s.st = load_json(&save_json(&s.st)).unwrap();
        s.cast("Test Break").target_object(guide).pass_all();
        assert_eq!(controller_of(&s.st, cat), B);
    }
}
#[test]
fn removal_or_phasing_before_or_after_resolution() {
    for spell in ["Test Break", "Test Dissolve"] {
        for early in [false, true] {
            let mut sc = scene();
            let cat = sc.card(B, Battlefield, "Test Jet Cat");
            sc.card(B, Hand, spell);
            let mut s = Script::new(sc.build());
            s.cast(NAME).pass_all().target_object(cat);
            let guide = s.find(A, Battlefield, NAME).unwrap();
            if !early {
                s.pass_all();
                assert_eq!(controller_of(&s.st, cat), A);
            }
            s.pass().cast(spell).target_object(guide).pass_all();
            if early {
                s.pass_all();
            }
            assert_eq!(controller_of(&s.st, cat), B);
        }
    }
}
#[test]
fn a_returning_source_is_a_new_object() {
    let mut sc = scene();
    let cat = sc.card(B, Battlefield, "Test Jet Cat");
    let rod = sc.card(A, Battlefield, "Test Tether Rod");
    sc.card(B, Hand, "Test Relay");
    let mut s = Script::new(sc.build());
    s.activate("Test Tether Rod")
        .target_object(cat)
        .pass()
        .cast("Test Relay")
        .target_object(rod)
        .pass_all()
        .pass_all();
    let new = s.find(A, Battlefield, "Test Tether Rod").unwrap();
    assert_ne!(rod, new);
    assert_eq!(controller_of(&s.st, cat), B);
    s.activate("Test Tether Rod").target_object(cat).pass_all();
    assert_eq!(controller_of(&s.st, cat), A);
}
#[test]
fn require_a_battlefield_duration_with_no_unsupported_riders() {
    assert!(
        forge_test_blockers(TETHER).is_empty(),
        "{:?}",
        forge_test_blockers(TETHER)
    );
    for (from, to) in [
        ("LeavesPlay", "LeavesPlay,Untap"),
        ("LeavesPlay", "LeavesPlay | AddKWs$ Haste"),
        ("LeavesPlay", "LeavesPlay | Untap$ True"),
        ("ValidTgts$ Creature", "AllValid$ Creature"),
        (
            "this creature remains on the battlefield",
            "you control this creature",
        ),
    ] {
        assert!(
            !forge_test_blockers(&TETHER.replace(from, to)).is_empty(),
            "{to}"
        );
    }
}
