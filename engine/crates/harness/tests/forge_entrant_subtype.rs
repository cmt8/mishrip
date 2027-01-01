//! D-1269. CR 608.2h. Check the entrant at the counter instruction.
use card_model::{CounterKind::PlusOne, describe::rules_text};
use engine_core::{GameConfig, PlayerId, testing::Scenario, zones::Zone::*};
use harness::{forge_test_blockers, forge_test_catalog, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const WATCH: &str = "Name:Test Pond Keeper\nManaCost:1\nTypes:Creature Human\nPT:1/1\n\
 T:Mode$ ChangesZone | Destination$ Battlefield | ValidCard$ Creature.Other+YouCtrl | TriggerZones$ Battlefield | Execute$ Cheer | TriggerDescription$ Text.\n\
 SVar:Cheer:DB$ GainLife | Defined$ You | LifeAmount$ 2 | SubAbility$ Mark\n\
 SVar:Mark:DB$ PutCounter | Defined$ TriggeredCardLKICopy.Frog | CounterType$ P1P1 | CounterNum$ 2\nOracle:Text.";
const FROG: &str = "Name:Test Pond Frog\nManaCost:0\nTypes:Creature Frog\nPT:2/2\nOracle:";
const CAT: &str = "Name:Test Pond Cat\nManaCost:0\nTypes:Creature Cat\nPT:2/2\nOracle:";
const MIMIC: &str = "Name:Test Pond Mimic\nManaCost:0\nTypes:Creature Shapeshifter\nPT:2/2\nK:Changeling\nOracle:Changeling";
const RETURN: &str = "Name:Test Pond Departure\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Battlefield | Destination$ Hand | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const SHAPE: &str = "Name:Test Pond Leap\nManaCost:0\nTypes:Instant\nA:SP$ Animate | ValidTgts$ Creature | Power$ 1 | Toughness$ 1 | Types$ Frog | RemoveCreatureTypes$ True | Colors$ Blue | OverwriteColors$ True | SpellDescription$ Text.\nOracle:Text.";

fn scene(name: &str) -> Script {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[WATCH, FROG, CAT, MIMIC, RETURN, SHAPE], &[]),
        1269,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    sc.card(A, Battlefield, "Test Pond Keeper");
    sc.cards(A, Hand, &[name, "Test Pond Departure", "Test Pond Leap"]);
    let mut s = Script::new(sc.build());
    s.cast(name).pay().pass_all();
    assert_eq!(s.st.stack.len(), 1);
    s
}

#[test]
fn only_the_counter_depends_on_the_subtype() {
    for (name, want) in [
        ("Test Pond Frog", 2),
        ("Test Pond Cat", 0),
        ("Test Pond Mimic", 2),
    ] {
        let mut s = scene(name);
        let observer = s.find(A, Battlefield, "Test Pond Keeper").unwrap();
        let words = rules_text(s.st.card_def(observer)).join(" ");
        assert!(
            words.contains("Frog") && words.contains("gain 2 life"),
            "{words}"
        );
        s.pass_all();
        let id = s.find(A, Battlefield, name).unwrap();
        assert_eq!(s.st.player(A).life, 42);
        assert_eq!(s.st.object(id).counters_of(PlusOne), want);
        assert_eq!(s.st.object(observer).counters_of(PlusOne), 0);
    }
}

#[test]
fn cr_608_2h_use_the_current_type_of_the_same_entrant() {
    let mut s = scene("Test Pond Cat");
    s.cast("Test Pond Leap")
        .target("Test Pond Cat")
        .pay()
        .pass_all()
        .pass_all();
    let id = s.find(A, Battlefield, "Test Pond Cat").unwrap();
    assert_eq!(s.st.object(id).counters_of(PlusOne), 2);
    let mut s = scene("Test Pond Frog");
    s.cast("Test Pond Departure")
        .target("Test Pond Frog")
        .pay()
        .pass_all()
        .pass_all();
    assert_eq!(s.st.player(A).life, 42);
    let id = s.find(A, Hand, "Test Pond Frog").unwrap();
    assert_eq!(s.st.object(id).counters_of(PlusOne), 0);
}

#[test]
fn keep_compound_and_unknown_conditions_blocked() {
    assert!(forge_test_blockers(WATCH).is_empty());
    for (old, new) in [
        (".Frog", ".Frog+tapped"),
        (".Frog", ".MadeUpType"),
        (".Frog", ".Frog | ValidTgts$ Creature"),
        (
            "Destination$ Battlefield",
            "Origin$ Battlefield | Destination$ Graveyard",
        ),
    ] {
        assert!(
            !forge_test_blockers(&WATCH.replace(old, new)).is_empty(),
            "{new}"
        );
    }
}
