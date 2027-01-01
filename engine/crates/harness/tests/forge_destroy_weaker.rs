//! D-1348. See docs/rules-notes/d1348-destroy-weaker.md.
use card_model::describe::rules_text;
use engine_core::{
    Event, GameConfig, OptionDesc, PlayerId, stack::Target, testing::Scenario, turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const SPELL:&str="Name:Test Sorting Wind
ManaCost:0
Types:Sorcery
A:SP$ ChooseCard | ValidTgts$ Creature.YouCtrl | SubAbility$ Sweep | SpellDescription$ Text.
SVar:Sweep:DB$ DestroyAll | ValidCards$ Creature.powerLTFloor
SVar:Floor:Targeted$CardPower
Oracle:Choose target creature you control. Destroy all creatures with power less than that creature's power.";
const BEAR: &str = "Name:Test Ash Bear\nManaCost:1\nTypes:Creature Bear\nPT:2/3\nOracle:";
const WALL: &str = "Name:Test Ash Wall\nManaCost:1\nTypes:Creature Wall\nPT:0/3\nOracle:";
const HIDDEN: &str =
    "Name:Test Ash Rat\nManaCost:1\nTypes:Creature Rat\nPT:1/1\nK:Shroud\nOracle:Shroud";
const IRON: &str = "Name:Test Ash Knight\nManaCost:1\nTypes:Creature Knight\nPT:1/2\nK:Indestructible\nOracle:Indestructible";
const WEAKEN: &str = "Name:Test Ashfall\nManaCost:0\nTypes:Instant\nA:SP$ Pump | ValidTgts$ Creature | NumAtt$ -3 | SpellDescription$ Text.\nOracle:Target creature gets -3/-0 until end of turn.";
const TAKE: &str = "Name:Test Pilfer\nManaCost:0\nTypes:Instant\nA:SP$ GainControl | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Gain control of target creature.";
fn scene() -> Script {
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(&[SPELL, BEAR, WALL, HIDDEN, IRON, WEAKEN, TAKE], &[]),
        1348,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    sc.card(A, Hand, "Test Sorting Wind");
    sc.cards(A, Battlefield, &["Test Ash Bear", "Test Ash Wall"]);
    sc.cards(
        B,
        Battlefield,
        &[
            "Test Ash Bear",
            "Test Ash Rat",
            "Test Ash Knight",
            "Test Ash Wall",
        ],
    );
    sc.cards(B, Hand, &["Test Ashfall", "Test Ashfall", "Test Pilfer"]);
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(s.find(A, Hand, "Test Sorting Wind").unwrap())).join(" ");
    assert!(
        text.contains("power less than that creature's power"),
        "{text}"
    );
    let ours = s.find(A, Battlefield, "Test Ash Bear").unwrap();
    let theirs = s.find(B, Battlefield, "Test Ash Bear").unwrap();
    s.cast("Test Sorting Wind");
    assert!(!s.has(|_, o| *o
        == OptionDesc::Target {
            target: Target::Object(theirs)
        }));
    s.target_object(ours).pay();
    s
}
#[test]
fn strict_power_uses_the_same_snapshot_for_both_sides() {
    let mut s = scene();
    s.pass_all();
    for p in [A, B] {
        assert!(s.find(p, Battlefield, "Test Ash Bear").is_some());
        assert!(s.find(p, Graveyard, "Test Ash Wall").is_some());
    }
    assert!(s.find(B, Graveyard, "Test Ash Rat").is_some());
    assert!(s.find(B, Battlefield, "Test Ash Knight").is_some());
}
#[test]
fn compare_two_negative_powers_at_resolution() {
    let mut s = scene();
    for name in ["Test Ash Bear", "Test Ash Wall"] {
        let id = s.find(A, Battlefield, name).unwrap();
        s.pass()
            .cast("Test Ashfall")
            .target_object(id)
            .pay()
            .pass_all();
    }
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.pass_all();
        assert!(g.find(A, Battlefield, "Test Ash Bear").is_some());
        assert!(g.find(A, Graveyard, "Test Ash Wall").is_some());
        assert!(g.find(B, Battlefield, "Test Ash Wall").is_some());
        assert!(g.find(B, Battlefield, "Test Ash Rat").is_some());
    }
    assert_eq!(saved.st.state_hash(), s.st.state_hash());
}
#[test]
fn a_stolen_target_cancels_the_entire_spell() {
    let mut s = scene();
    let id = s.find(A, Battlefield, "Test Ash Bear").unwrap();
    s.pass()
        .cast("Test Pilfer")
        .target_object(id)
        .pay()
        .pass_all()
        .pass_all();
    assert_eq!(s.count(|e| matches!(e, Event::Fizzled { .. })), 1);
    assert!(s.find(B, Battlefield, "Test Ash Rat").is_some());
}
#[test]
fn only_a_single_controlled_target_can_set_the_threshold() {
    for (a, b) in [
        ("Creature.YouCtrl", "Creature"),
        ("CardPower", "CardToughness"),
        ("powerLT", "powerLE"),
        ("Creature.powerLT", "Permanent.powerLT"),
        ("DB$ DestroyAll", "DB$ DestroyAll | NoRegen$ True"),
        ("SP$ ChooseCard", "SP$ ChooseCard | TargetMax$ 2"),
    ] {
        assert!(!forge_test_blockers(&SPELL.replace(a, b)).is_empty(), "{b}");
    }
}
