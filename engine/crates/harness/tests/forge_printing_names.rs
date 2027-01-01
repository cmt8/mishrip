//! D-200. CR 201.3 and 903.5b. See docs/rules-notes/d200-printing-names.md.
use card_db::forge::{Library, parse};
use card_db::{Source, load_deck_file, validate_commander_deck};
use card_model::CardCatalog;
use engine_core::testing::Scenario;
use engine_core::turn::Step;
use engine_core::zones::Zone;
use engine_core::{GameConfig, PlayerId};
use harness::{catalog, forge_test_blockers, script::Script};
use std::sync::Arc;

const PRIMARY: &str = "Name:Test Gardener\nVariant:UniversesWithin:FlavorName:Test Tender\nManaCost:0\n\
    Types:Legendary Creature Elf\nPT:1/2\n\
    T:Mode$ ChangesZone | ValidCard$ Card.Self | Origin$ Any | Destination$ Battlefield | Execute$ Mend | TriggerDescription$ Text.\n\
    SVar:Mend:DB$ GainLife | LifeAmount$ 2\nOracle:Text.";
const SECOND: &str = "Name:Test Other\nManaCost:1\nTypes:Creature Cat\nPT:1/1\nOracle:Text.";

fn library(cards: &[&str]) -> Library {
    let scripts = cards
        .iter()
        .enumerate()
        .map(|(i, s)| (format!("test{i}"), s.to_string()))
        .collect::<Vec<_>>();
    Library::build(&scripts, &[], None)
}

#[test]
fn alternate_printing_enters_once_and_survives_save_load_with_one_definition() {
    let lib = library(&[PRIMARY]);
    assert_eq!(lib.cards.len(), 1);
    assert!(lib.compiles("Test Tender"));
    let first = lib.catalog_for(&catalog(), ["Test Tender"]).unwrap();
    let both = lib
        .catalog_for(&catalog(), ["Test Gardener", "Test Tender"])
        .unwrap();
    assert_eq!(first, both);
    let id = first.find("Test Tender").unwrap();
    assert_eq!(first.find("Test Gardener"), Some(id));
    assert_eq!(first.get(id).name, "Test Gardener");
    let p = PlayerId(0);
    let mut sc = Scenario::new(GameConfig::commander(2), Arc::new(first), 200);
    sc.turn(p, Step::PrecombatMain);
    for who in [p, PlayerId(1)] {
        sc.library(who, "Forest", 8);
    }
    sc.card(p, Zone::Hand, "Test Tender");
    let mut s = Script::new(sc.build());
    s.cast("Test Gardener").pass_all();
    let mut copy = Script::new(harness::load_json(&harness::save_json(&s.st)).unwrap());
    assert_eq!(copy.st.catalog.find("Test Tender"), Some(id));
    for game in [&mut s, &mut copy] {
        game.pass_all();
        assert_eq!(game.st.player(p).life, 42);
        assert!(game.find(p, Zone::Battlefield, "Test Gardener").is_some());
    }
    assert_eq!(s.st.state_hash(), copy.st.state_hash());
}

#[test]
fn an_interchangeable_printing_does_not_bypass_singleton() {
    let lib = library(&[PRIMARY]);
    let all = lib
        .catalog_for(&CardCatalog::default(), ["Test Gardener"])
        .unwrap();
    let deck = load_deck_file(
        Source {
            path: "test.ron",
            text: r#"DeckFile(
                name: "Test",
                commander: Some("Test Tender"),
                cards: [(1, "Test Gardener")],
            )"#,
        },
        &all,
    )
    .unwrap();
    assert_eq!(deck.commander, Some(deck.cards[0]));
    assert!(
        validate_commander_deck(&all, &deck)
            .iter()
            .any(|m| m.contains("903.5b"))
    );
}

#[test]
fn alternate_name_applies_to_its_own_face_only() {
    let modal = "Name:Test Dawn\nVariant:UniversesWithin:FlavorName:Test Sunrise\nManaCost:1\nTypes:Creature Bird\nPT:1/1\nAlternateMode:Modal\nOracle:Text.\nALTERNATE\nName:Test Dusk\nVariant:UniversesWithin:FlavorName:Test Sunset\nManaCost:2\nTypes:Creature Bat\nPT:2/2\nOracle:Text.";
    let s = parse(modal).unwrap();
    assert_eq!(
        s.faces[1].universes_within_name.as_deref(),
        Some("Test Sunset")
    );
    let lib = library(&[modal]);
    let mut c = lib
        .catalog_for(&CardCatalog::default(), ["Test Sunrise"])
        .unwrap();
    assert_eq!(c.defs.len(), 2);
    let id = c.find("Test Dawn").unwrap();
    assert_eq!(c.find("Test Sunrise"), Some(id));
    assert_eq!(c.find("Test Sunset"), None);
    assert!(!c.add_printing_name("Test Sunset".into(), c.face(id, 1)));
}

#[test]
fn no_functional_overrides_or_unrecognized_variants() {
    for line in [
        "Variant:UniversesWithin:FlavorName:",
        "Variant:UniversesWithin:FlavorName:Test Tender:Extra",
        "Variant:UniversesWithin:FlavorName:Test Tender | Something$ More",
        "Variant:Other:FlavorName:Test Tender",
        "Variant:UniversesWithin:PT:2/3",
        "Variant:UniversesWithin:K:Flying",
        "Variant:UniversesWithin:Oracle:Text.",
        "Variant:UniversesWithin:FlavorName:Test Mist\nVariant:UniversesWithin:FlavorName:Test Dawn",
        "Variant:UniversesWithin:FlavorName:Test Mist\nVariant:UniversesWithin:T:Mode$ DamageDone",
    ] {
        let text = format!("{SECOND}\n{line}");
        assert!(!forge_test_blockers(&text).is_empty(), "{line}");
    }
    let blocked = PRIMARY.replace("GainLife", "Subgame");
    let lib = library(&[&blocked]);
    assert!(!lib.compiles("Test Tender"));
    let err = lib
        .catalog_for(&CardCatalog::default(), ["Test Tender"])
        .unwrap_err();
    assert!(err[0].contains("Subgame"));
}

#[test]
fn a_printing_name_cannot_shadow_an_existing_or_ambiguous_card() {
    let colliding = SECOND.replace("Test Other", "Test Tender");
    let shared = format!("{SECOND}\nVariant:UniversesWithin:FlavorName:Test Tender");
    for cards in [[PRIMARY, colliding.as_str()], [colliding.as_str(), PRIMARY]] {
        let lib = library(&cards);
        let c = lib
            .catalog_for(&CardCatalog::default(), ["Test Tender", "Test Gardener"])
            .unwrap();
        assert_ne!(c.find("Test Tender"), c.find("Test Gardener"));
        assert_eq!(c.get(c.find("Test Tender").unwrap()).name, "Test Tender");
    }
    for cards in [[PRIMARY, shared.as_str()], [shared.as_str(), PRIMARY]] {
        let lib = library(&cards);
        assert!(!lib.compiles("Test Tender"));
        assert_eq!(lib.cards.len(), 2);
        assert!(
            lib.catalog_for(&CardCatalog::default(), ["Test Tender"])
                .is_err()
        );
    }
}
