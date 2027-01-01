//! D-2817. CR 115.3, 115.7d–e, 205.3m, 400.7, 608.2b,h, 700.2a, 702.73a.
//! See docs/rules-notes/d2817-graveyard-creature-type-pair.md.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, Response, stack::Target,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const SPELL:&str="Name:Test Moon Bridge
ManaCost:0
Types:Sorcery
A:SP$ Charm | Choices$ Alone,Pair
SVar:Alone:DB$ ChangeZone | Origin$ Graveyard | Destination$ Hand | Mandatory$ True | ValidTgts$ Creature.YouOwn
SVar:Pair:DB$ ChangeZone | Origin$ Graveyard | Destination$ Hand | Mandatory$ True | ValidTgts$ Creature.YouOwn | TargetMin$ 2 | TargetMax$ 2 | TargetsWithSameCreatureType$ True
Oracle:Choose one.";
const BRIDGE: &str = "Test Moon Bridge";
const FOX: &str = "Test Moon Fox";
const DOG: &str = "Test Moon Dog";
const SHAPE: &str = "Test Moon Mist";
const MASK: &str = "Test Moon Mask";
const ECHO: &str = "Name:Test Moon Echo\nManaCost:0\nTypes:Instant\nA:SP$ CopySpellAbility | ValidTgts$ Instant,Sorcery | TargetType$ Spell | MayChooseTarget$ True | SpellDescription$ Text.\nOracle:Make a spell copy. You may choose new targets for the copy.";
const EXILE: &str = "Name:Test Moon Wind\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Graveyard | Destination$ Exile | ValidTgts$ Card | SpellDescription$ Text.\nOracle:Text.";
const RETURN: &str = "Name:Test Moon Spring\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Graveyard | Destination$ Battlefield | ValidTgts$ Creature.YouCtrl | SpellDescription$ Text.\nOracle:Text.";
const KILL: &str = "Name:Test Moon Storm\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
fn scene_with(spell: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(
            &[
                spell,
                ECHO,
                EXILE,
                RETURN,
                KILL,
                "Name:Test Moon Fox\nManaCost:1\nTypes:Artifact Creature Fox\nPT:1/1\nOracle:",
                "Name:Test Moon Dog\nManaCost:2\nTypes:Artifact Creature Dog\nPT:2/2\nOracle:",
                "Name:Test Moon Mist\nManaCost:2\nTypes:Creature Shapeshifter\nPT:2/2\nK:Changeling\nOracle:Changeling",
                "Name:Test Moon Mask\nManaCost:2\nTypes:Artifact\nOracle:",
            ],
            &[],
        ),
        2817,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    sc.cards(
        A,
        Hand,
        &[
            BRIDGE,
            "Test Moon Echo",
            "Test Moon Wind",
            "Test Moon Spring",
            "Test Moon Storm",
        ],
    );
    sc.card(B, Graveyard, SHAPE);
    sc
}
fn pair(s: &mut Script) {
    s.cast(BRIDGE);
    assert_eq!(s.kind(), ChoiceKind::ChooseModes);
    s.pick("pair", |_, o| *o == OptionDesc::Mode { index: 1 });
}
fn option(id: ObjectId) -> OptionDesc {
    OptionDesc::Target {
        target: Target::Object(id),
    }
}
#[test]
fn a_shared_card_type_alone_does_not_enable_the_pair() {
    let mut sc = scene_with(SPELL);
    let fox = sc.card(A, Graveyard, FOX);
    sc.cards(A, Graveyard, &[DOG, MASK]);
    let mut s = Script::new(sc.build());
    s.cast(BRIDGE);
    if s.kind() == ChoiceKind::ChooseModes {
        assert_eq!(s.options(), [OptionDesc::Mode { index: 0 }]);
        s.respond(Response::Pick(vec![0]));
    }
    assert_eq!(s.options().len(), 2);
    s.target_object(fox).pass_all();
    assert!(s.find(A, Hand, FOX).is_some());
    assert!(s.find(A, Graveyard, DOG).is_some());
}
#[test]
fn both_orderings_require_a_possible_partner_and_never_repeat_a_target() {
    let mut sc = scene_with(SPELL);
    let ids = sc.cards(A, Graveyard, &[FOX, FOX, DOG, MASK]);
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(s.find(A, Hand, BRIDGE).unwrap()))
        .join(" ")
        .to_lowercase();
    assert!(
        text.contains("two target creature cards")
            && text.contains("share a creature type")
            && text.contains("your graveyard"),
        "{text}"
    );
    pair(&mut s);
    assert_eq!(s.options().len(), 2);
    for &id in &ids[..2] {
        assert!(s.options().contains(&option(id)));
    }
    s.target_object(ids[1]);
    assert_eq!(s.options(), [option(ids[0])]);
    s.target_object(ids[0]).pass_all();
    assert_eq!(s.st.zones.list(Graveyard, A).len(), 3);
    assert!(s.st.still_there(ids[2]));
    assert!(s.st.still_there(ids[3]));
}
#[test]
fn changeling_works_in_the_graveyard_and_a_departed_card_supplies_its_last_type() {
    for first in [0, 1] {
        let mut sc = scene_with(SPELL);
        let ids = sc.cards(A, Graveyard, &[DOG, SHAPE]);
        let mut s = Script::new(sc.build());
        pair(&mut s);
        s.target_object(ids[first]).target_object(ids[1 - first]);
        s.cast("Test Moon Wind").target_object(ids[1]).pass_all();
        assert_eq!(s.st.stack[0].departed_targets.len(), 1);
        let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut replay] {
            g.pass_all();
            assert!(g.find(A, Hand, DOG).is_some());
            assert!(g.find(A, Exile, SHAPE).is_some());
            assert_eq!(g.count(|e| matches!(e, Event::Fizzled { .. })), 0);
        }
        assert_eq!(s.st.state_hash(), replay.st.state_hash());
    }
}
#[test]
fn the_returned_card_is_a_new_object_and_cannot_take_its_original_slot() {
    let mut sc = scene_with(SPELL);
    let ids = sc.cards(A, Graveyard, &[FOX, SHAPE]);
    let mut s = Script::new(sc.build());
    pair(&mut s);
    s.target_object(ids[0])
        .target_object(ids[1])
        .cast("Test Moon Spring")
        .target_object(ids[1])
        .pass_all();
    let raised = s.find(A, Battlefield, SHAPE).unwrap();
    s.cast("Test Moon Storm").target_object(raised).pass_all();
    let again = s.find(A, Graveyard, SHAPE).unwrap();
    assert_ne!(again, ids[1]);
    s.pass_all();
    assert!(s.find(A, Hand, FOX).is_some());
    assert_eq!(s.find(A, Graveyard, SHAPE), Some(again));
}
#[test]
fn a_copy_can_change_both_cards_to_another_creature_type() {
    let mut sc = scene_with(SPELL);
    let ids = sc.cards(A, Graveyard, &[FOX, FOX, DOG, DOG, DOG]);
    let mut s = Script::new(sc.build());
    pair(&mut s);
    s.target_object(ids[0]).target_object(ids[1]);
    let spell = s.st.stack[0].id;
    s.cast("Test Moon Echo").target_object(spell).pass_all();
    s.target_object(ids[2]);
    assert_eq!(s.options().len(), 2);
    for id in &ids[3..] {
        assert!(s.options().contains(&option(*id)));
    }
    s.target_object(ids[3]).pass_all().pass_all();
    assert!(s.find(A, Hand, FOX).is_some() && s.find(A, Hand, DOG).is_some());
    assert_eq!(s.st.zones.list(Graveyard, A).len(), 3);
}
#[test]
fn unrelated_graveyard_targets_do_not_retain_characteristics() {
    let spell = SPELL.replace(" | TargetsWithSameCreatureType$ True", "");
    let mut sc = scene_with(&spell);
    let ids = sc.cards(A, Graveyard, &[FOX, DOG]);
    let mut s = Script::new(sc.build());
    pair(&mut s);
    s.target_object(ids[0])
        .target_object(ids[1])
        .cast("Test Moon Wind")
        .target_object(ids[0])
        .pass_all();
    assert!(s.st.stack[0].departed_targets.is_empty());
    s.pass_all();
    assert!(s.find(A, Hand, DOG).is_some());
}
#[test]
fn only_a_complete_pair_with_the_same_creature_type_is_supported() {
    assert!(forge_test_blockers(SPELL).is_empty());
    for bad in [
        SPELL.replace("TargetMin$ 2", "TargetMin$ 0"),
        SPELL.replace("TargetMax$ 2", "TargetMax$ 3"),
        SPELL.replace("Creature.YouOwn", "Artifact.YouOwn"),
        SPELL.replace(
            "TargetsWithSameCreatureType$ True",
            "TargetsWithSameCreatureType$ False",
        ),
        SPELL.replace("Destination$ Hand", "Destination$ Exile"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
