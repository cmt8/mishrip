//! D-1051. The recipient and model are distinct targets. CR 608.2b, 707.4.
use card_model::{CardType, CounterKind, Supertype, describe::rules_text};
use engine_core::{
    GameConfig, ObjectId, OptionDesc, PlayerId, layers::chars, stack::Target, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const WALKER: &str = "Name:Test Sculptor\nManaCost:2\nTypes:Legendary Planeswalker Jace\nLoyalty:1\n\
A:AB$ Pump | Cost$ SubCounter<1/LOYALTY> | Planeswalker$ True | ValidTgts$ Artifact.YouCtrl | SubAbility$ Copy | SpellDescription$ Text.\n\
SVar:Copy:DB$ Clone | CloneTarget$ ParentTarget | ValidTgts$ Artifact.YouCtrl,Creature.YouCtrl | AddTypes$ Artifact | Duration$ UntilEndOfTurn\n\
Oracle:[-1]: Target artifact you control becomes a copy of another target artifact or creature you control until end of turn, except it's also an artifact.";
const TOOL: &str = "Name:Test Mold\nManaCost:2\nTypes:Enchantment\n\
A:AB$ Pump | Cost$ T | SorcerySpeed$ True | ValidTgts$ Artifact.YouCtrl | SubAbility$ Copy | SpellDescription$ Text.\n\
SVar:Copy:DB$ Clone | CloneTarget$ ParentTarget | ValidTgts$ Artifact.YouCtrl | TargetUnique$ True | NonLegendary$ True | Duration$ UntilEndOfTurn\nOracle:{T}: Target artifact you control becomes a copy of a second target artifact you control until end of turn, except it is not legendary. Activate only as a sorcery.";
const SPELL: &str = "Name:Test Reshape\nManaCost:0\nTypes:Instant\n\
A:SP$ Pump | ValidTgts$ Artifact,Creature | SubAbility$ Copy | SpellDescription$ Text.\n\
SVar:Copy:DB$ Clone | CloneTarget$ ParentTarget | ValidTgts$ Artifact,Creature | TargetUnique$ True\nOracle:Text.";
const LIFT: &str = "Name:Test Lift\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | ValidTgts$ Permanent | Origin$ Battlefield | Destination$ Hand | SpellDescription$ Text.\nOracle:Text.";
const CUBE: &str = "Name:Test Cube\nManaCost:2\nTypes:Artifact\nOracle:Text.";
const BEAR: &str = "Name:Test Sky Bear\nManaCost:1 G\nTypes:Creature Bear\nPT:2/2\nK:etbCounter:P1P1:2\nOracle:Text.";
const RING: &str = "Name:Test Crown\nManaCost:2\nTypes:Legendary Artifact\nOracle:Text.";
fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::free_for_all(2),
        forge_test_catalog(&[WALKER, TOOL, SPELL, LIFT, CUBE, BEAR, RING], &[]),
        1051,
    );
    sc.turn(A, Step::PostcombatMain);
    for p in [A, B] {
        sc.library(p, "Island", 10);
    }
    sc
}
fn target(id: ObjectId) -> OptionDesc {
    OptionDesc::Target {
        target: Target::Object(id),
    }
}
fn next_turn(s: &mut Script) {
    for _ in 0..12 {
        if s.st.turn.active == B {
            return;
        }
        s.pass_all();
    }
    panic!("turn failed to advance");
}
#[test]
fn a_temporary_artifact_copy_keeps_its_counters_and_tap_status_after_source_leaves() {
    let mut sc = scene();
    let walker = sc.card(A, Battlefield, "Test Sculptor");
    sc.counters(walker, CounterKind::LOYALTY, 1);
    let cube = sc.card(A, Battlefield, "Test Cube");
    sc.counters(cube, CounterKind::PlusOne, 1);
    sc.tapped(cube);
    let bear = sc.card(A, Battlefield, "Test Sky Bear");
    sc.counters(bear, CounterKind::PlusOne, 4);
    sc.card(B, Battlefield, "Test Cube");
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(walker)).join(" ");
    assert!(
        text.contains("Target artifact you control becomes a copy of another target")
            && text.contains("until end of turn"),
        "{text}"
    );
    s.activate("Test Sculptor");
    assert_eq!(s.options(), &[target(cube)]);
    s.target_object(cube);
    assert_eq!(s.options(), &[target(bear)]);
    s.target_object(bear).pay();
    assert!(s.find(A, Graveyard, "Test Sculptor").is_some());
    s.st = load_json(&save_json(&s.st)).unwrap();
    s.pass_all();
    let c = chars(&s.st, cube);
    assert_eq!(c.name, "Test Sky Bear");
    assert!(c.is(CardType::Artifact) && c.is(CardType::Creature));
    assert_eq!(c.power, Some(3));
    assert_eq!(s.st.object(cube).counters_of(CounterKind::PlusOne), 1);
    assert!(s.st.object(cube).tapped);
    s.st = load_json(&save_json(&s.st)).unwrap();
    next_turn(&mut s);
    assert_eq!(chars(&s.st, cube).name, "Test Cube");
    assert!(!chars(&s.st, cube).is(CardType::Creature));
}
#[test]
fn a_second_artifact_is_mandatory_and_the_exception_keeps_both_copies() {
    for pair in [false, true] {
        let mut sc = scene();
        let tool = sc.card(A, Battlefield, "Test Mold");
        let cube = sc.card(A, Battlefield, "Test Cube");
        let model = sc.card(if pair { A } else { B }, Battlefield, "Test Crown");
        let mut s = Script::new(sc.build());
        assert_eq!(
            s.has(|_, o| matches!(o,OptionDesc::ActivateAbility{source,..} if *source==tool)),
            pair
        );
        if !pair {
            continue;
        }
        s.activate("Test Mold").target_object(cube);
        assert_eq!(s.options(), &[target(model)]);
        s.target_object(model).pass_all();
        assert_eq!(chars(&s.st, cube).name, "Test Crown");
        assert!(
            !chars(&s.st, cube)
                .supertypes
                .contains(&Supertype::Legendary)
        );
        assert!(
            chars(&s.st, model)
                .supertypes
                .contains(&Supertype::Legendary)
        );
        assert!(s.st.object(tool).tapped);
    }
}
#[test]
fn either_illegal_target_prevents_copying_and_a_permanent_copy_survives_cleanup() {
    for remove in [Some(0), Some(1), None] {
        let mut sc = scene();
        sc.cards(A, Hand, &["Test Reshape", "Test Lift"]);
        let cube = sc.card(A, Battlefield, "Test Cube");
        let bear = sc.card(B, Battlefield, "Test Sky Bear");
        let mut s = Script::new(sc.build());
        s.cast("Test Reshape")
            .target_object(cube)
            .target_object(bear);
        if let Some(i) = remove {
            s.cast("Test Lift")
                .target_object([cube, bear][i])
                .pass_all();
        }
        s.pass_all();
        assert!(s.st.stack.is_empty());
        next_turn(&mut s);
        if remove == Some(0) {
            assert!(s.find(A, Hand, "Test Cube").is_some());
            assert_eq!(chars(&s.st, bear).name, "Test Sky Bear");
        } else {
            assert_eq!(
                chars(&s.st, cube).name,
                if remove.is_none() {
                    "Test Sky Bear"
                } else {
                    "Test Cube"
                }
            );
            assert_eq!(chars(&s.st, cube).controller, A);
            assert_eq!(chars(&s.st, cube).is(CardType::Artifact), remove.is_some());
        }
    }
}
#[test]
fn reject_unsupported_parents_target_counts_and_durations() {
    for bad in [
        WALKER.replace("another target", "target"),
        WALKER.replace("ParentTarget", "Targeted"),
        TOOL.replace("TargetUnique$ True", "TargetUnique$ False"),
        TOOL.replace(
            "SubAbility$ Copy",
            "TargetMin$ 0 | TargetMax$ 1 | SubAbility$ Copy",
        ),
        TOOL.replace("TargetUnique$ True", "TargetMin$ 0 | TargetUnique$ True"),
        TOOL.replace("Duration$ UntilEndOfTurn", "Duration$ UntilYourNextTurn"),
        SPELL.replace(
            "ValidTgts$ Artifact,Creature | TargetUnique",
            "ValidTgts$ Player | TargetUnique",
        ),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
