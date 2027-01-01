//! D-256. A targeted permanent's owner picks its library position.
//! Invented scripts. Rules in docs/rules-notes/d256-library-choice.md.

use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, testing::Scenario, turn::Step, zones::Zone,
};
use harness::{forge_test_blockers, forge_test_catalog, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const MOVE: &str = "Name:Test Whirlpool\nManaCost:0\nTypes:Instant\n\
    A:SP$ ChangeZone | ValidTgts$ Creature | Origin$ Battlefield | Destination$ Library | AlternativeDecider$ TargetedOwner | DestinationAlternative$ Library | LibraryPositionAlternative$ -1 | SpellDescription$ Text.\nOracle:Text.";
const BIRD: &str = "Name:Test Tern\nManaCost:1\nTypes:Creature Bird\nPT:2/2\nOracle:Text.";
const BOUNCE: &str = "Name:Test Rescue\nManaCost:0\nTypes:Instant\n\
    A:SP$ ChangeZone | ValidTgts$ Creature | Origin$ Battlefield | Destination$ Hand | SpellDescription$ Text.\nOracle:Text.";

fn setup(spell: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::free_for_all(2),
        forge_test_catalog(&[spell, BIRD, BOUNCE], &[]),
        256,
    );
    sc.library(A, "Forest", 5);
    sc.turn(A, Step::PrecombatMain);
    sc
}

#[test]
fn the_owner_chooses_on_resolution_even_if_the_caster_controls_it() {
    for (below, pick, expected) in [(0, 0, 4), (0, 1, 0), (1, 0, 3), (1, 1, 0)] {
        let spell = MOVE.replace(
            "AlternativeDecider$",
            &format!("LibraryPosition$ {below} | AlternativeDecider$"),
        );
        let mut sc = setup(&spell);
        sc.library(B, "Forest", 4);
        let card = sc.card(A, Zone::Hand, "Test Whirlpool");
        let id = sc.card(B, Zone::Battlefield, "Test Tern");
        sc.st.objects.get_mut(&id).unwrap().controller = A;
        let mut s = Script::new(sc.build());
        let sentence = &rules_text(s.st.card_def(card))[0];
        assert_eq!(sentence.matches("target creature").count(), 1, "{sentence}");
        assert!(
            sentence.contains("owner") && sentence.contains("bottom"),
            "{sentence}"
        );
        s.cast("Test Whirlpool").target_object(id);
        assert_eq!(s.kind(), ChoiceKind::Priority);
        s.pass_all();
        assert!(matches!(s.kind(), ChoiceKind::ChooseOne { .. }));
        assert_eq!(s.who(), B);
        assert!(
            matches!(&s.options()[0],OptionDesc::Instruction{text,..} if text.contains(if below==1 {"second from the top"} else {"on top"}))
        );
        assert!(
            matches!(&s.options()[1],OptionDesc::Instruction{text,..} if text.contains("bottom"))
        );
        s.pick(
            "library position",
            |_, o| matches!(o,OptionDesc::Instruction{index,..} if *index==pick),
        );
        assert_eq!(
            s.count(|e| matches!(e,Event::InstructionChosen{player,..} if *player==B)),
            1
        );
        assert_eq!(s.st.zones.libraries[0].len(), 5);
        assert_eq!(s.st.zones.libraries[1].len(), 5);
        assert_eq!(s.name(s.st.zones.libraries[1][expected]), "Test Tern");
    }
}

#[test]
fn an_empty_library_accepts_second_from_top() {
    let spell = MOVE.replace(
        "AlternativeDecider$",
        "LibraryPosition$ 1 | AlternativeDecider$",
    );
    let mut sc = setup(&spell);
    sc.card(A, Zone::Hand, "Test Whirlpool");
    let id = sc.card(B, Zone::Battlefield, "Test Tern");
    let mut s = Script::new(sc.build());
    s.cast("Test Whirlpool").target_object(id).pass_all();
    s.pick("second", |_, o| {
        matches!(o, OptionDesc::Instruction { index: 0, .. })
    });
    assert_eq!(s.name(s.st.zones.libraries[1][0]), "Test Tern");
}

#[test]
fn a_departed_target_gives_its_owner_no_choice() {
    let mut sc = setup(MOVE);
    sc.cards(A, Zone::Hand, &["Test Whirlpool", "Test Rescue"]);
    let id = sc.card(B, Zone::Battlefield, "Test Tern");
    let mut s = Script::new(sc.build());
    s.cast("Test Whirlpool").target_object(id);
    s.cast("Test Rescue")
        .target_object(id)
        .pass_all()
        .pass_all();
    assert!(s.find(B, Zone::Hand, "Test Tern").is_some());
    assert_eq!(s.kind(), ChoiceKind::Priority);
    assert!(s.st.stack.is_empty());
    assert_eq!(s.count(|e| matches!(e, Event::InstructionChosen { .. })), 0);
}

#[test]
fn reject_other_deciders_positions_groups_and_destinations() {
    for bad in [
        MOVE.replace("TargetedOwner", "You"),
        MOVE.replace(
            "DestinationAlternative$ Library",
            "DestinationAlternative$ Hand",
        ),
        MOVE.replace("Alternative$ -1", "Alternative$ 2"),
        MOVE.replace(
            "ValidTgts$ Creature",
            "ValidTgts$ Creature | TargetMin$ 2 | TargetMax$ 2",
        ),
        MOVE.replace("Origin$ Battlefield", "Origin$ Battlefield | Shuffle$ True"),
        MOVE.replace(
            "Origin$ Battlefield",
            "Origin$ Battlefield | LibraryPosition$ -1",
        ),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
