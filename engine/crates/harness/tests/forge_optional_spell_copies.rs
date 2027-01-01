//! D-335. See docs/rules-notes/d335-optional-spell-copies.md.
//! These spells and permanents are invented.

use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId,
    testing::Scenario,
    turn::Step,
    zones::Zone::{self, *},
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const RETURN: &str = "Name:Test Echo Shed\nManaCost:0\nTypes:Sorcery\nK:Flashback:1\n\
 A:SP$ ChangeZone | Origin$ Graveyard | Destination$ Battlefield | ValidTgts$ Permanent.cmcLE2+YouCtrl | SubAbility$ Echo | SpellDescription$ Text.\n\
 SVar:Echo:DB$ CopySpellAbility | Defined$ Parent | Optional$ True | MayChooseTarget$ True | ConditionDefined$ Self | ConditionPresent$ Card.wasCastFromGraveyard\n\
 Oracle:Return target permanent card from your graveyard. If this spell was cast from a graveyard, you may copy this spell and may choose a new target for the copy.";
const PETAL: &str = "Name:Test Petal\nManaCost:1\nTypes:Artifact\nOracle:Text.";
const STONE: &str = "Name:Test Pebble\nManaCost:2\nTypes:Artifact\nOracle:Text.";
const PICKUP: &str = "Name:Test Pickup\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Graveyard | Destination$ Hand | ValidTgts$ Card.YouCtrl | SpellDescription$ Text.\nOracle:Return target card from your graveyard to your hand.";

fn start(from: Zone) -> (Script, ObjectId, ObjectId) {
    start_with(from, RETURN)
}

fn start_with(from: Zone, spell: &str) -> (Script, ObjectId, ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::free_for_all(2),
        forge_test_catalog(&[spell, PETAL, STONE, PICKUP], &[]),
        335,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 5);
    }
    sc.turn(A, Step::PrecombatMain);
    sc.card(A, Battlefield, "Forest");
    sc.card(A, from, "Test Echo Shed");
    sc.card(A, Hand, "Test Pickup");
    let first = sc.card(A, Graveyard, "Test Petal");
    let second = sc.card(A, Graveyard, "Test Pebble");
    let mut s = Script::new(sc.build());
    if from == Graveyard {
        s.cast_with("Test Echo Shed");
    } else {
        s.cast("Test Echo Shed");
    }
    s.target_object(first).pay();
    (s, first, second)
}

fn copies(s: &Script) -> usize {
    s.count(|e| matches!(e, Event::CopiedOnStack { .. }))
}

#[test]
fn choose_another_target_for_a_single_copy_and_never_copy_it_recursively() {
    let (mut s, _, second) = start(Graveyard);
    s.pass_all();
    assert_eq!(s.kind(), ChoiceKind::MayAbility);
    assert!(s.find(A, Battlefield, "Test Petal").is_some());
    assert_eq!(copies(&s), 0);
    s.st = load_json(&save_json(&s.st)).unwrap();
    s.pick("copy", |_, o| matches!(o, OptionDesc::Accept));
    assert_eq!(s.who(), A);
    assert!(matches!(s.kind(), ChoiceKind::NewTarget { slot: 0, .. }));
    s.target_object(second);
    assert_eq!(s.st.stack.len(), 1);
    assert!(s.find(A, Exile, "Test Echo Shed").is_some());
    s.pass_all();
    assert_eq!(s.kind(), ChoiceKind::Priority);
    assert!(s.st.stack.is_empty());
    assert_eq!(copies(&s), 1);
    assert!(s.find(A, Battlefield, "Test Pebble").is_some());
    assert!(s.find(A, Exile, "Test Echo Shed").is_some());
}

#[test]
fn keeping_a_departed_target_is_legal_but_the_copy_will_fail() {
    let (mut s, first, _) = start(Graveyard);
    s.pass_all()
        .pick("copy", |_, o| matches!(o, OptionDesc::Accept));
    s.target_object(first).pass_all();
    assert!(s.st.stack.is_empty());
    assert_eq!(copies(&s), 1);
    assert!(s.find(A, Battlefield, "Test Petal").is_some());
    assert!(s.find(A, Graveyard, "Test Pebble").is_some());
}

#[test]
fn declining_and_casting_from_hand_do_not_copy() {
    for from in [Graveyard, Hand] {
        let (mut s, _, _) = start(from);
        s.pass_all();
        if from == Graveyard {
            assert_eq!(s.kind(), ChoiceKind::MayAbility);
            s.pick("decline", |_, o| !matches!(o, OptionDesc::Accept));
        }
        assert!(s.find(A, Battlefield, "Test Petal").is_some());
        assert_eq!(s.kind(), ChoiceKind::Priority);
        assert!(s.st.stack.is_empty());
        assert_eq!(copies(&s), 0);
        assert!(
            s.find(
                A,
                if from == Hand { Graveyard } else { Exile },
                "Test Echo Shed"
            )
            .is_some()
        );
    }
}

#[test]
fn an_illegal_target_before_resolution_prevents_the_offer() {
    let (mut s, first, _) = start(Graveyard);
    s.cast("Test Pickup")
        .target_object(first)
        .pay()
        .pass_all()
        .pass_all();
    assert!(s.find(A, Hand, "Test Petal").is_some());
    assert!(s.find(A, Exile, "Test Echo Shed").is_some());
    assert!(s.st.stack.is_empty());
    assert_eq!(copies(&s), 0);
}

#[test]
fn explicit_you_keeps_both_the_offer_and_the_copy_with_the_caster() {
    let explicit = RETURN.replace("Defined$ Parent", "Defined$ Parent | Controller$ You");
    let (mut s, _, second) = start_with(Graveyard, &explicit);
    s.pass_all();
    assert_eq!(s.kind(), ChoiceKind::MayAbility);
    assert_eq!(s.who(), A);
    s.pick("copy", |_, o| matches!(o, OptionDesc::Accept));
    assert_eq!(s.who(), A);
    s.target_object(second);
    assert_eq!(s.st.stack.last().unwrap().controller, A);
    s.pass_all();
    assert_eq!(copies(&s), 1);
    assert!(s.find(A, Battlefield, "Test Pebble").is_some());

    let (mut from_hand, _, _) = start_with(Hand, &explicit);
    from_hand.pass_all();
    assert_eq!(from_hand.kind(), ChoiceKind::Priority);
    assert_eq!(copies(&from_hand), 0);
}

#[test]
fn reject_unguarded_copies_and_unsupported_controllers() {
    for bad in [
        RETURN.replace(
            " | ConditionDefined$ Self | ConditionPresent$ Card.wasCastFromGraveyard",
            "",
        ),
        RETURN.replace("Card.wasCastFromGraveyard", "Card.!wasCastFromGraveyard"),
        RETURN.replace("Optional$ True", "Optional$ Maybe"),
        RETURN.replace("Defined$ Parent", "Defined$ Parent | Controller$ Opponent"),
        RETURN.replace(
            "Defined$ Parent",
            "Defined$ Parent | ValidTgts$ Instant,Sorcery | TargetType$ Spell",
        ),
        RETURN.replace(
            "Defined$ Parent",
            "Defined$ Parent | Controller$ TargetedController",
        ),
        RETURN.replace("Defined$ Parent", "Defined$ Targeted"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
