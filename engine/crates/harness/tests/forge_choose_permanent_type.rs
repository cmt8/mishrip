//! D-2464. CR 110.4, 205.2b, 608.2d and 702.34a. Invented scripts.
use card_model::{CardType, describe::rules_text};
use engine_core::{
    GameConfig, OptionDesc, PlayerId, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const RETURN: &str = "Name:Test Amber Tide\nManaCost:0\nTypes:Sorcery\nK:Flashback:G\n\
A:SP$ ChooseType | Type$ Card | InvalidTypes$ Instant,Sorcery,Kindred | Defined$ You | SubAbility$ Wake\n\
SVar:Wake:DB$ ChangeZoneAll | ChangeType$ Card.ChosenType+YouCtrl | Destination$ Hand | Origin$ Graveyard\n\
Oracle:Choose a permanent type. Recover your cards of the chosen type.";
const MOTH: &str =
    "Name:Test Amber Moth\nManaCost:0\nTypes:Artifact Creature Insect\nPT:1/1\nOracle:Text.";
const GUIDE: &str = "Name:Test Amber Scout\nManaCost:0\nTypes:Creature Scout\nPT:1/1\nOracle:Text.";
const HYMN: &str = "Name:Test Amber Hymn\nManaCost:0\nTypes:Kindred Enchantment Elf\nOracle:Text.";

fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::free_for_all(2),
        forge_test_catalog(&[RETURN, MOTH, GUIDE, HYMN], &[]),
        2464,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 6);
        sc.cards(
            p,
            Graveyard,
            &[
                "Test Amber Moth",
                "Test Amber Scout",
                "Test Amber Hymn",
                "Island",
            ],
        );
    }
    sc.card(A, Battlefield, "Forest");
    sc.card(A, Hand, "Test Amber Tide");
    sc
}

fn answer(s: &mut Script, kind: CardType) {
    assert_eq!(s.who(), A);
    assert_eq!(s.options().len(), 6);
    for kind in [
        CardType::Artifact,
        CardType::Battle,
        CardType::Creature,
        CardType::Enchantment,
        CardType::Land,
        CardType::Planeswalker,
    ] {
        assert!(s.options().contains(&OptionDesc::CardType { kind }));
    }
    s.pick("permanent type", |_, o| *o == OptionDesc::CardType { kind });
}

#[test]
fn all_matching_cards_from_only_our_graveyard_and_a_fresh_choice_for_flashback() {
    let mut s = Script::new(scene().build());
    let text = rules_text(s.st.card_def(s.find(A, Hand, "Test Amber Tide").unwrap()))
        .join(" ")
        .to_lowercase();
    assert!(
        text.contains("battle") && text.contains("chosen type") && text.contains("flashback"),
        "{text}"
    );
    s.cast("Test Amber Tide").pass_all();
    let mut restored = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut restored] {
        answer(g, CardType::Creature);
        assert!(g.find(A, Hand, "Test Amber Moth").is_some());
        assert!(g.find(A, Hand, "Test Amber Scout").is_some());
        assert!(g.find(A, Graveyard, "Test Amber Hymn").is_some());
        assert!(g.find(A, Graveyard, "Test Amber Tide").is_some());
        assert_eq!(g.st.zones.graveyards[1].len(), 4);
        g.cast_with("Test Amber Tide").pay().pass_all();
        answer(g, CardType::Enchantment);
        assert!(g.find(A, Hand, "Test Amber Hymn").is_some());
        assert!(g.find(A, Exile, "Test Amber Tide").is_some());
        assert!(g.find(A, Graveyard, "Island").is_some());
        assert_eq!(g.st.zones.graveyards[1].len(), 4);
    }
    assert_eq!(s.st.state_hash(), restored.st.state_hash());
}

#[test]
fn permanent_type_can_be_absent_or_one_of_a_cards_types() {
    for (kind, expected) in [
        (CardType::Battle, None),
        (CardType::Artifact, Some("Test Amber Moth")),
        (CardType::Land, Some("Island")),
    ] {
        let mut s = Script::new(scene().build());
        s.cast("Test Amber Tide").pass_all();
        answer(&mut s, kind);
        assert_eq!(s.st.zones.hands[0].len(), usize::from(expected.is_some()));
        if let Some(name) = expected {
            assert!(s.find(A, Hand, name).is_some());
        }
    }
}

#[test]
fn other_exclusions_or_ambiguous_card_type_choices_stay_blocked() {
    for bad in [
        RETURN.replace("Instant,Sorcery,Kindred", "Instant,Sorcery"),
        RETURN.replace("Defined$ You", "Defined$ Opponent"),
        RETURN.replace("Choose a permanent type", "Choose a card type"),
        RETURN.replace("InvalidTypes$", "ValidTypes$ Creature | InvalidTypes$"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
