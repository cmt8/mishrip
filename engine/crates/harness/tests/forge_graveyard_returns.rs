//! D-2301. CR 400.7, 110.2a, 608.2h. See docs/rules-notes/d2301-graveyard-returns.md.
use card_model::describe::rules_text;
use engine_core::{
    GameConfig, PlayerId, layers::controller_of, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Green Renewal";
const OLD: &str = "Name:Test Old Moth\nManaCost:1\nTypes:Creature Insect\nPT:1/1\nOracle:";
const MILLED: &str = "Name:Test Moss Moth\nManaCost:1\nTypes:Creature Insect\nPT:1/1\nOracle:";
const OWN: &str = "Name:Test Tin Moth\nManaCost:1\nTypes:Artifact Creature Insect\nPT:1/1\nOracle:";
const OTHER: &str = "Name:Test Leaf Moth\nManaCost:1\nTypes:Creature Insect\nPT:1/1\nOracle:";
const MILL: &str = "Name:Test Erode\nManaCost:0\nTypes:Instant\nA:SP$ Mill | Defined$ You | NumCards$ 1 | SpellDescription$ Text.\nOracle:Text.";
const KILL: &str = "Name:Test Leaf Storm\nManaCost:0\nTypes:Instant\nA:SP$ DestroyAll | ValidCards$ Creature | SpellDescription$ Text.\nOracle:Text.";
const WATCH: &str = "Name:Test Attendance\nManaCost:1\nTypes:Artifact\nT:Mode$ ChangesZoneAll | ValidCards$ Creature | Destination$ Battlefield | TriggerZones$ Battlefield | Execute$ Gain | TriggerDescription$ Text.\nSVar:Gain:DB$ GainLife | LifeAmount$ 1\nOracle:Whenever one or more creatures enter, test.";
fn group(filter: &str, to: &str) -> String {
    let oracle = if to.contains("GainControl$ True") {
        "Return them to the battlefield under your control."
    } else {
        "Text."
    };
    format!(
        "Name:{NAME}\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Graveyard | Defined$ ValidGraveyard {filter} | Destination$ {to} | SpellDescription$ Text.\nOracle:{oracle}"
    )
}
fn play(script: &str) -> Script {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[script, OLD, MILLED, OWN, OTHER, MILL, KILL, WATCH], &[]),
        2301,
    );
    sc.turn(A, Step::PrecombatMain);
    sc.library(A, "Forest", 6);
    sc.library(B, "Forest", 6);
    sc.card(A, Library, "Test Moss Moth");
    sc.card(A, Graveyard, "Test Old Moth");
    sc.card(A, Battlefield, "Test Tin Moth");
    sc.card(B, Battlefield, "Test Leaf Moth");
    sc.card(A, Battlefield, "Test Attendance");
    sc.cards(A, Hand, &["Test Erode", "Test Leaf Storm", NAME]);
    let mut s = Script::new(sc.build());
    s.cast("Test Erode").pass_all();
    s.cast("Test Leaf Storm").pass_all();
    s.cast(NAME).pass_all();
    assert!(s.find(A, Graveyard, "Test Old Moth").is_some());
    s
}
#[test]
fn owner_and_turn_filter_one_card_even_with_two_matching_types() {
    for (selector, tapped) in [
        ("Permanent.YouOwn+ThisTurnEnteredFrom_Battlefield", false),
        (
            "Artifact.YouOwn+ThisTurnEnteredFrom_Battlefield,Creature.YouOwn+ThisTurnEnteredFrom_Battlefield",
            true,
        ),
    ] {
        let s = play(&group(
            selector,
            if tapped {
                "Battlefield | Tapped$ True"
            } else {
                "Battlefield"
            },
        ));
        let id = s.find(A, Battlefield, "Test Tin Moth").unwrap();
        assert_eq!(s.st.object(id).tapped, tapped);
        assert!(s.find(B, Graveyard, "Test Leaf Moth").is_some());
        assert!(s.find(A, Graveyard, "Test Moss Moth").is_some());
        let text = rules_text(s.st.card_def(s.find(A, Graveyard, NAME).unwrap())).join(" ");
        assert!(
            text.contains("from the battlefield this turn") && text.contains("your graveyard"),
            "{text}"
        );
    }
}
#[test]
fn multiple_graveyards_return_together_under_owner_or_spell_controller() {
    for gain in [true, false] {
        let mut script = group("Creature.ThisTurnEnteredFrom_Battlefield", "Battlefield");
        if gain {
            script = group(
                "Creature.ThisTurnEnteredFrom_Battlefield",
                "Battlefield | GainControl$ True",
            );
        } else {
            script = script.replace("Oracle:Text.", "Oracle:Each player returns test objects.");
        }
        let s = play(&script);
        let id = s.find(B, Battlefield, "Test Leaf Moth").unwrap();
        assert_eq!(controller_of(&s.st, id), if gain { A } else { B });
        assert!(s.find(A, Battlefield, "Test Tin Moth").is_some());
        assert!(s.find(A, Graveyard, "Test Moss Moth").is_some());
        assert_eq!(s.st.stack.len(), 1, "single entry trigger");
    }
}
#[test]
fn return_to_hand_includes_milled_creatures_only_when_origin_is_unrestricted() {
    for (test, include) in [
        ("Creature.YouCtrl+ThisTurnEnteredFrom_Battlefield", false),
        ("Creature.YouOwn+ThisTurnEntered", true),
        ("Card.YouOwn+ThisTurnEnteredFrom_Battlefield", false),
    ] {
        let s = play(&group(test, "Hand"));
        assert!(s.find(A, Hand, "Test Tin Moth").is_some());
        assert_eq!(s.find(A, Hand, "Test Moss Moth").is_some(), include);
        assert!(s.find(B, Graveyard, "Test Leaf Moth").is_some());
    }
    let s = play(&group(
        "Creature.ThisTurnEntered",
        "Battlefield | GainControl$ True",
    ));
    assert!(s.find(A, Battlefield, "Test Moss Moth").is_some());
    assert!(s.find(B, Battlefield, "Test Leaf Moth").is_some());
    assert_eq!(s.st.stack.len(), 1);
}
#[test]
fn refuse_ambiguous_control_mixed_scope_and_unhandled_modifiers() {
    for (filter, to) in [
        ("Creature.ThisTurnEnteredFrom_Battlefield", "Battlefield"),
        ("Card.YouOwn+ThisTurnEnteredFrom_Battlefield", "Battlefield"),
        (
            "Creature.YouOwn+ThisTurnEnteredFrom_Battlefield,Artifact.YouOwn+ThisTurnEntered",
            "Hand",
        ),
        (
            "Creature.YouOwn+ThisTurnEnteredFrom_Battlefield,Land.ThisTurnEnteredFrom_Battlefield",
            "Battlefield",
        ),
        ("Creature.YouOwn+ThisTurnEnteredFrom_Stack", "Hand"),
        ("Creature.YouOwn+ThisTurnEntered", "Hand | Tapped$ True"),
        (
            "Creature.YouOwn+ThisTurnEntered",
            "Battlefield | ChangeNum$ 1",
        ),
        (
            "Creature.YouOwn+ThisTurnEntered",
            "Battlefield | GainControl$ False",
        ),
    ] {
        let script = group(filter, to);
        assert!(!forge_test_blockers(&script).is_empty(), "{script}");
    }
}

#[test]
fn a_missing_source_does_not_cancel_the_following_return() {
    const CALLER:&str="Name:Test Tin Caller
ManaCost:0
Types:Creature Insect
PT:1/1
T:Mode$ ChangesZone | Origin$ Battlefield | Destination$ Graveyard | ValidCard$ Card.Self | Execute$ Clear | TriggerDescription$ Text.
SVar:Clear:DB$ ChangeZone | Defined$ TriggeredNewCardLKICopy | Origin$ Graveyard | Destination$ Exile | SubAbility$ Back
SVar:Back:DB$ ChangeZone | Origin$ Graveyard | Destination$ Battlefield | Defined$ ValidGraveyard Creature.YouOwn+ThisTurnEnteredFrom_Battlefield
Oracle:Text.";
    const PICK: &str = "Name:Test Tin Hook\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Graveyard | Destination$ Hand | ValidTgts$ Creature.YouOwn | SpellDescription$ Text.\nOracle:Text.";
    const KILL_ONE: &str = "Name:Test Tin Wreck\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
    for rescue in [true, false] {
        let mut sc = Scenario::new(
            GameConfig::commander(2),
            forge_test_catalog(&[CALLER, PICK, KILL_ONE, OWN], &[]),
            2301,
        );
        sc.turn(A, Step::PrecombatMain);
        for p in [A, B] {
            sc.library(p, "Forest", 5);
        }
        sc.card(A, Battlefield, "Test Tin Moth");
        sc.cards(
            A,
            Hand,
            &[
                "Test Tin Wreck",
                "Test Tin Caller",
                "Test Tin Wreck",
                "Test Tin Hook",
            ],
        );
        let mut s = Script::new(sc.build());
        s.cast("Test Tin Wreck").target("Test Tin Moth").pass_all();
        s.cast("Test Tin Caller").pass_all();
        s.cast("Test Tin Wreck")
            .target("Test Tin Caller")
            .pass_all();
        assert_eq!(s.st.stack.len(), 1);
        if rescue {
            s.cast("Test Tin Hook").target("Test Tin Caller").pass_all();
        }
        s.pass_all();
        assert!(
            s.find(A, if rescue { Hand } else { Exile }, "Test Tin Caller")
                .is_some()
        );
        assert!(s.find(A, Battlefield, "Test Tin Moth").is_some());
    }
}
