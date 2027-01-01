//! D-1762. See docs/rules-notes/d1762-distinct-graveyard-targets.md.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, Response, stack::Target,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Tide Call";
const SPELL: &str = "Name:Test Tide Call\nManaCost:0\nTypes:Sorcery\n\
A:SP$ ChangeZone | Origin$ Graveyard | Destination$ Battlefield | ValidTgts$ Creature.YouOwn | TargetsWithDifferentNames$ True | TargetMin$ 0 | TargetMax$ 2 | SpellDescription$ Text.\nOracle:Text.";
const FOX: &str = "Name:Test Tide Fox\nManaCost:2\nTypes:Creature Fox\nPT:1/2\nOracle:";
const BEAR: &str = "Name:Test Tide Bear\nManaCost:2\nTypes:Creature Bear\nPT:2/2\nOracle:";
const WOLF: &str = "Name:Test Tide Wolf\nManaCost:2\nTypes:Creature Wolf\nPT:3/1\nAlternateMode:Modal\nOracle:\n\nALTERNATE\n\nName:Test Tide Trail\nManaCost:no cost\nTypes:Land\nOracle:";
const REMOVE: &str = "Name:Test Tide Wash\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Graveyard | Destination$ Exile | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const COPY: &str = "Name:Test Tide Echo\nManaCost:0\nTypes:Instant\nA:SP$ CopySpellAbility | ValidTgts$ Instant,Sorcery | TargetType$ Spell | MayChooseTarget$ True | SpellDescription$ Text.\nOracle:Copy target spell. You may choose new targets for the copy.";
fn scene() -> (Script, [ObjectId; 5]) {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[SPELL, FOX, BEAR, WOLF, REMOVE, COPY], &[]),
        1762,
    );
    for p in [A, B] {
        sc.library(p, "Island", 7);
    }
    sc.turn(A, Step::PrecombatMain);
    sc.cards(A, Hand, &[NAME, "Test Tide Wash", "Test Tide Echo"]);
    let ids = [
        "Test Tide Fox",
        "Test Tide Fox",
        "Test Tide Bear",
        "Test Tide Bear",
        "Test Tide Wolf",
    ]
    .map(|name| sc.card(A, Graveyard, name));
    sc.card(A, Graveyard, "Forest");
    sc.card(B, Graveyard, "Test Tide Wolf");
    (Script::new(sc.build()), ids)
}
fn offered(s: &Script) -> Vec<ObjectId> {
    s.options()
        .iter()
        .filter_map(|o| match o {
            OptionDesc::Target {
                target: Target::Object(id),
            } => Some(*id),
            _ => None,
        })
        .collect()
}
#[test]
fn cap_the_count_and_exclude_other_instances_of_the_chosen_name() {
    let (mut s, ids @ [fox, _, bear, twin, wolf]) = scene();
    let text = rules_text(s.st.card_def(s.find(A, Hand, NAME).unwrap())).join(" ");
    assert!(
        text.contains("up to two target creature cards with different names from your graveyard"),
        "{text}"
    );
    s.cast(NAME);
    assert_eq!(offered(&s), ids);
    s.target_object(fox);
    assert_eq!(offered(&s), [bear, twin, wolf]);
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.target_object(wolf);
        assert_eq!(g.kind(), ChoiceKind::Priority);
        g.pass_all();
        assert_eq!(g.st.zones.battlefield.len(), 2);
        assert!(g.find(A, Battlefield, "Test Tide Fox").is_some());
        assert!(g.find(A, Battlefield, "Test Tide Wolf").is_some());
        assert!(g.find(A, Graveyard, "Test Tide Fox").is_some());
        assert!(g.find(B, Graveyard, "Test Tide Wolf").is_some());
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
#[test]
fn zero_targets_resolve_and_invalid_targets_do_not_interfere_with_survivors() {
    for count in 0..=2 {
        let (mut s, [fox, _, bear, ..]) = scene();
        s.cast(NAME);
        if count > 0 {
            s.target_object(fox);
        }
        if count == 2 {
            s.target_object(bear);
        } else {
            s.respond(Response::Pick(vec![]));
        }
        if count > 0 {
            s.cast("Test Tide Wash").target_object(fox).pass_all();
        }
        s.pass_all();
        assert_eq!(
            s.count(|e| matches!(e, Event::Fizzled { .. })),
            usize::from(count == 1)
        );
        assert_eq!(
            s.find(A, Battlefield, "Test Tide Bear").is_some(),
            count == 2
        );
        assert!(s.find(A, Battlefield, "Test Tide Fox").is_none());
    }
}
#[test]
fn a_copy_may_use_a_later_name_if_the_final_set_is_distinct() {
    let (mut s, [fox, second, bear, twin, wolf]) = scene();
    s.cast(NAME).target_object(fox).target_object(bear);
    let original = s.st.stack[0].id;
    s.cast("Test Tide Echo").target_object(original).pass_all();
    assert!(offered(&s).contains(&twin));
    s.target_object(twin);
    assert_eq!(offered(&s), [fox, second, wolf]);
    s.target_object(second).pass_all().pass_all();
    assert_eq!(s.st.zones.battlefield.len(), 4);
    assert!(s.find(A, Graveyard, "Test Tide Wolf").is_some());
}
#[test]
fn malformed_groups_and_different_zones_stay_blocked() {
    for bad in [
        SPELL.replace("TargetMin$ 0", "TargetMin$ 1"),
        SPELL.replace("DifferentNames$ True", "DifferentNames$ False"),
        SPELL.replace("Creature.YouOwn", "Creature.OppOwn"),
        SPELL.replace("Destination$ Battlefield", "Destination$ Hand"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
