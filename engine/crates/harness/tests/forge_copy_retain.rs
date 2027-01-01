//! D-371. The ability creating the copy can itself be copied.
use card_model::{AbilityDef, CounterKind, describe::rules_text};
use engine_core::{
    GameConfig, ObjectId, OptionDesc, PlayerId, layers::chars, testing::Scenario, turn::Step,
    zones::Zone,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const LAND: &str = "Name:Test Fluid Shore\nManaCost:no cost\nTypes:Land\n\
A:AB$ GainLife | Cost$ T | LifeAmount$ 1 | SpellDescription$ Text.\n\
A:AB$ Clone | Cost$ 0 | ValidTgts$ Land | GainThisAbility$ True | SpellDescription$ Text.\nOracle:Text.";
const NONE: &str = "Name:Test Still Shore\nManaCost:no cost\nTypes:Land\n\
A:AB$ Clone | Cost$ 0 | ValidTgts$ Land | SpellDescription$ Text.\nOracle:Text.";
const ENTER: &str = "Name:Test Reflected Shape\nManaCost:0\nTypes:Creature Shapeshifter\nPT:1/1\n\
T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Creature.Other | TriggerZones$ Battlefield | Execute$ Reflect | TriggerDescription$ Text.\n\
SVar:Reflect:DB$ Clone | Defined$ TriggeredCardLKICopy | GainThisAbility$ True\nOracle:Text.";
const DIES: &str = "Name:Test Mourning Shape\nManaCost:0\nTypes:Creature Shapeshifter\nPT:1/1\n\
T:Mode$ ChangesZone | Origin$ Battlefield | Destination$ Graveyard | ValidCard$ Creature | TriggerZones$ Battlefield | Execute$ Reflect | TriggerDescription$ Text.\n\
SVar:Reflect:AB$ Clone | Cost$ 1 | Defined$ TriggeredCardLKICopy | GainThisAbility$ True\nOracle:Text.";
const CAT: &str = "Name:Test Calm Cat\nManaCost:0\nTypes:Creature Cat\nPT:2/2\nOracle:Text.";
const BEAR: &str = "Name:Test Calm Bear\nManaCost:0\nTypes:Creature Bear\nPT:3/3\nOracle:Text.";
const KILL: &str = "Name:Test Sudden End\nManaCost:0\nTypes:Instant\n\
A:SP$ Destroy | ValidTgts$ Permanent | SpellDescription$ Text.\nOracle:Destroy target permanent.";

fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::free_for_all(2),
        forge_test_catalog(&[LAND, NONE, ENTER, DIES, CAT, BEAR, KILL], &[]),
        371,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 10);
    }
    sc
}
fn activate(s: &mut Script, source: ObjectId, target: ObjectId) {
    s.pick(
        "change shape",
        |_, o| matches!(o,OptionDesc::ActivateAbility{source:id,..}if *id==source),
    )
    .target_object(target)
    .pay();
}
fn activated(s: &Script, id: ObjectId) -> usize {
    chars(&s.st, id)
        .abilities
        .iter()
        .filter(|a| matches!(s.st.catalog.ability(**a), AbilityDef::Activated { .. }))
        .count()
}

#[test]
fn only_the_resolving_ability_is_retained_and_later_copies_get_it() {
    let mut sc = scene();
    let land = sc.card(A, Zone::Battlefield, "Test Fluid Shore");
    let other = sc.card(A, Zone::Battlefield, "Test Still Shore");
    let forest = sc.card(B, Zone::Battlefield, "Forest");
    let island = sc.card(B, Zone::Battlefield, "Island");
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(land)).join(" ");
    assert!(text.contains("except it has this ability"), "{text}");
    // Select by index because this object has two activated abilities.
    s.pick("copy land",|_,o|matches!(o,OptionDesc::ActivateAbility{source,ability,..} if *source==land && ability.index==1)).target_object(forest).pass_all();
    assert_eq!(chars(&s.st, land).name, "Forest");
    assert_eq!(activated(&s, land), 1);
    s.st = load_json(&save_json(&s.st)).unwrap();
    activate(&mut s, other, land);
    s.pass_all();
    assert_eq!(chars(&s.st, other).name, "Forest");
    assert_eq!(activated(&s, other), 1);
    activate(&mut s, other, island);
    s.pass_all();
    assert_eq!(chars(&s.st, other).name, "Island");
    assert_eq!(chars(&s.st, land).name, "Forest");
    assert_eq!(activated(&s, other), 1);
}

#[test]
fn copying_itself_adds_another_instance() {
    let mut sc = scene();
    let land = sc.card(A, Zone::Battlefield, "Test Fluid Shore");
    let mut s = Script::new(sc.build());
    let count = activated(&s, land);
    s.pick("copy itself",|_,o|matches!(o,OptionDesc::ActivateAbility{source,ability,..} if *source==land && ability.index==1)).target_object(land).pass_all();
    assert_eq!(activated(&s, land), count + 1);
}

#[test]
fn no_copy_of_a_target_that_left_in_response() {
    let mut sc = scene();
    let land = sc.card(A, Zone::Battlefield, "Test Fluid Shore");
    let other = sc.card(A, Zone::Battlefield, "Forest");
    sc.card(B, Zone::Hand, "Test Sudden End");
    let mut s = Script::new(sc.build());
    s.pick("copy land",|_,o|matches!(o,OptionDesc::ActivateAbility{source,ability,..} if *source==land && ability.index==1)).target_object(other);
    s.pass()
        .cast("Test Sudden End")
        .target_object(other)
        .pass_all()
        .pass_all();
    assert_eq!(chars(&s.st, land).name, "Test Fluid Shore");
}

#[test]
fn an_entering_creature_can_leave_before_its_values_are_copied() {
    let mut sc = scene();
    let shape = sc.card(A, Zone::Battlefield, "Test Reflected Shape");
    sc.counters(shape, CounterKind::PlusOne, 1);
    sc.cards(A, Zone::Hand, &["Test Calm Cat", "Test Calm Bear"]);
    sc.card(B, Zone::Hand, "Test Sudden End");
    let mut s = Script::new(sc.build());
    s.cast("Test Calm Cat").pass_all();
    let cat = s.find(A, Zone::Battlefield, "Test Calm Cat").unwrap();
    s.pass()
        .cast("Test Sudden End")
        .target_object(cat)
        .pass_all();
    s.st = load_json(&save_json(&s.st)).unwrap();
    s.pass_all();
    assert_eq!(chars(&s.st, shape).name, "Test Calm Cat");
    assert_eq!(chars(&s.st, shape).power, Some(3));
    s.cast("Test Calm Bear").pass_all().pass_all();
    assert_eq!(chars(&s.st, shape).name, "Test Calm Bear");
    assert_eq!(chars(&s.st, shape).power, Some(4));
}

#[test]
fn a_death_can_be_copied_by_paying_for_its_trigger() {
    let mut sc = scene();
    let shape = sc.card(A, Zone::Battlefield, "Test Mourning Shape");
    let cat = sc.card(B, Zone::Battlefield, "Test Calm Cat");
    sc.counters(cat, CounterKind::PlusOne, 4);
    sc.card(A, Zone::Hand, "Test Sudden End");
    sc.card(A, Zone::Battlefield, "Forest");
    let mut s = Script::new(sc.build());
    s.cast("Test Sudden End")
        .target_object(cat)
        .pass_all()
        .pass_all();
    s.pick("pay", |_, o| {
        matches!(o, OptionDesc::Accept | OptionDesc::PayCost { .. })
    })
    .pay();
    assert_eq!(chars(&s.st, shape).name, "Test Calm Cat");
    assert_eq!(chars(&s.st, shape).power, Some(2));
}

#[test]
fn retaining_the_wrong_kind_of_instruction_is_rejected() {
    for bad in [
        LAND.replace("GainThisAbility$ True", "GainThisAbility$ False"),
        ENTER.replace("TriggeredCardLKICopy", "Self"),
        ENTER.replace("Destination$ Battlefield", "Destination$ Hand"),
        LAND.replace("Name:Test Fluid Shore", "Name:Test Short Spell")
            .replace("Types:Land", "Types:Instant")
            .replace("AB$ Clone | Cost$ 0", "SP$ Clone"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
