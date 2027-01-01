//! D-562. See docs/rules-notes/d562-different-values.md.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, Primitive, Response,
    player_view, stack::Target, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const RITE: &str = "Test Grotto Rite";
const SPELL:&str="Name:Test Grotto Rite
ManaCost:X B
Types:Sorcery
A:SP$ ChangeZone | Origin$ Graveyard | Destination$ Battlefield | TargetMin$ 0 | TargetMax$ Remaining | ValidTgts$ Creature.YouOwn+cmcLEX | TargetsWithDifferentCMC$ True | SpellDescription$ Text.
SVar:X:Count$xPaid
SVar:Remaining:Count$ValidGraveyard Creature.YouOwn
Oracle:Text.";
const BANISH: &str = "Name:Test Grotto Guard\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Graveyard | Destination$ Exile | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const COPY: &str = "Name:Test Grotto Echo\nManaCost:0\nTypes:Instant\nA:SP$ CopySpellAbility | ValidTgts$ Instant,Sorcery | TargetType$ Spell | MayChooseTarget$ True | SpellDescription$ Text.\nOracle:Copy target spell. You may choose new targets for the copy.";
const NAMES: [&str; 5] = [
    "Test Grotto Pup",
    "Test Grotto Bear",
    "Test Grotto Ape",
    "Test Grotto Frog",
    "Test Grotto Wolf",
];
fn scene() -> (Script, [ObjectId; 5]) {
    let animals: Vec<_> = NAMES
        .into_iter()
        .zip([0, 1, 1, 2, 3])
        .map(|(name, n)| {
            format!("Name:{name}\nManaCost:{n}\nTypes:Creature Beast\nPT:2/1\nOracle:")
        })
        .collect();
    let mut cards = vec![SPELL, BANISH, COPY];
    cards.extend(animals.iter().map(String::as_str));
    let db = forge_test_catalog(&cards, &[]);
    let mut sc = Scenario::new(GameConfig::commander(2), db, 562);
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 10);
    }
    sc.cards(A, Hand, &[RITE, "Test Grotto Guard", "Test Grotto Echo"]);
    for _ in 0..5 {
        sc.card(A, Battlefield, "Swamp");
    }
    let ids = NAMES.map(|name| sc.card(A, Graveyard, name));
    sc.card(B, Graveyard, NAMES[0]);
    sc.card(A, Graveyard, "Swamp");
    (Script::new(sc.build()), ids)
}
fn options(s: &Script) -> Vec<ObjectId> {
    s.options()
        .iter()
        .map(|o| match o {
            OptionDesc::Target {
                target: Target::Object(id),
            } => *id,
            _ => panic!("{o:?}"),
        })
        .collect()
}
#[test]
fn cap_each_pick_by_x_and_exclude_other_cards_of_that_value() {
    let (mut s, [pup, bear, ape, frog, _]) = scene();
    let text = rules_text(s.st.card_def(s.find(A, Hand, RITE).unwrap())).join(" ");
    assert!(text.contains("any number of target creature cards from your graveyard with different mana values X or less"),"{text}");
    s.cast(RITE).x(2);
    assert_eq!(s.decision().prim, Primitive::PickN { min: 0, max: 1 });
    assert_eq!(options(&s), [pup, bear, ape, frog]);
    s.target_object(ape);
    assert_eq!(options(&s), [pup, frog]);
    let mut s = Script::new(load_json(&save_json(&s.st)).unwrap());
    s.target_object(frog);
    assert_eq!(options(&s), [pup]);
    s.respond(Response::Pick(vec![])).pay();
    assert_eq!(
        player_view(&s.st, B).stack[0].targets,
        [Target::Object(ape), Target::Object(frog)]
    );
    s.pass_all();
    for (i, name) in NAMES.iter().enumerate() {
        assert_eq!(s.find(A, Battlefield, name).is_some(), matches!(i, 2 | 3));
    }
}
#[test]
fn no_choices_resolves_but_losing_every_target_does_not() {
    for choose in [false, true] {
        let (mut s, [pup, ..]) = scene();
        s.cast(RITE).x(0);
        assert_eq!(options(&s), [pup]);
        if choose {
            s.target_object(pup).pay();
            s.cast("Test Grotto Guard")
                .target_object(pup)
                .pay()
                .pass_all();
        } else {
            s.respond(Response::Pick(vec![])).pay();
        }
        s.pass_all();
        assert!(s.st.stack.is_empty());
        assert_eq!(
            s.count(|e| matches!(e, Event::Fizzled { .. })),
            usize::from(choose)
        );
    }
}
#[test]
fn a_departed_target_does_not_stop_the_remaining_cards() {
    let (mut s, [pup, bear, _, frog, _]) = scene();
    s.cast(RITE)
        .x(2)
        .target_object(frog)
        .target_object(pup)
        .target_object(bear)
        .pay();
    s.cast("Test Grotto Guard")
        .target_object(pup)
        .pay()
        .pass_all()
        .pass_all();
    assert!(s.find(A, Exile, NAMES[0]).is_some());
    for name in [NAMES[1], NAMES[3]] {
        assert!(s.find(A, Battlefield, name).is_some());
    }
}
#[test]
fn new_targets_can_use_a_later_value_only_by_replacing_that_target() {
    let (mut s, [pup, bear, ape, frog, wolf]) = scene();
    s.cast(RITE)
        .x(2)
        .target_object(pup)
        .target_object(bear)
        .respond(Response::Pick(vec![]))
        .pay();
    let first = s.st.stack[0].id;
    s.cast("Test Grotto Echo")
        .target_object(first)
        .pay()
        .pass_all();
    assert!(matches!(s.kind(), ChoiceKind::NewTarget { slot: 0, .. }));
    assert!(!options(&s).contains(&wolf));
    s.target_object(ape);
    assert_eq!(options(&s), [pup, frog]);
    s.target_object(frog).pass_all().pass_all();
    for name in &NAMES[..4] {
        assert!(s.find(A, Battlefield, name).is_some());
    }
}
#[test]
fn mismatched_maximum_missing_x_or_different_graveyards_stay_blocked() {
    for bad in [
        SPELL.replace(
            "Count$ValidGraveyard Creature.YouOwn",
            "Count$ValidGraveyard Artifact.YouOwn",
        ),
        SPELL.replace("Count$xPaid", "Count$YourLifeTotal"),
        SPELL.replace(".YouOwn", ".OppOwn"),
        SPELL.replace("TargetMin$ 0", "TargetMin$ 1"),
        SPELL.replace(
            "TargetsWithDifferentCMC$ True",
            "TargetsWithDifferentCMC$ False",
        ),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
