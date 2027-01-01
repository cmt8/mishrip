//! D-464. Printed copy permissions during Commander deck validation.
use card_db::{Deck, validate_commander_deck};
use card_model::{CardCatalog, describe::rules_text};
use harness::{forge_test_blockers, forge_test_catalog};
const GUIDE: &str =
    "Name:Test Wayfinder\nManaCost:G\nTypes:Legendary Creature Elf\nPT:2/2\nOracle:";
const ANY: &str = "Name:Test Fern Rat\nManaCost:G\nTypes:Creature Rat\nPT:1/1\n\
    K:A deck can have any number of cards named CARDNAME.\n\
    Oracle:A deck can have any number of cards named Test Fern Rat.";
const SEVEN: &str = "Name:Test Quartz\nVariant:UniversesWithin:FlavorName:Test Crystal\nManaCost:G\nTypes:Legendary Creature Golem\nPT:2/2\n\
    K:DeckLimit:7:A deck can have up to seven cards named CARDNAME.\n\
    Oracle:A deck can have up to seven cards named Test Quartz.";
fn list(c: &CardCatalog, name: &str, n: usize) -> Deck {
    let mut cards = vec![c.find(name).unwrap(); n];
    cards.resize(99, c.find("Forest").unwrap());
    Deck {
        name: "Test trail".to_string(),
        commander: c.find("Test Wayfinder"),
        partner: None,
        companion: None,
        cards,
    }
}
#[test]
fn unrestricted_copies_apply_to_just_the_printed_name() {
    let c = forge_test_catalog(&[GUIDE, ANY], &[]);
    let mut deck = list(&c, "Test Fern Rat", 99);
    assert!(validate_commander_deck(&c, &deck).is_empty());
    let rat = c.get(deck.cards[0]);
    assert_eq!(rat.deck_copy_limit(4), None);
    assert!(!rat.can_command());
    assert!(
        rules_text(rat)
            .join(" ")
            .contains("any number of cards named Test Fern Rat.")
    );
    deck.cards[0] = deck.commander.unwrap();
    assert!(
        validate_commander_deck(&c, &deck)
            .iter()
            .any(|s| s.contains("903.5b"))
    );
    deck.cards.remove(0);
    assert!(
        validate_commander_deck(&c, &deck)
            .iter()
            .any(|s| s.contains("903.5a"))
    );
}
#[test]
fn color_identity_still_applies() {
    let c = forge_test_catalog(&[GUIDE, &ANY.replace("ManaCost:G", "ManaCost:U")], &[]);
    let issues = validate_commander_deck(&c, &list(&c, "Test Fern Rat", 2));
    assert!(issues.iter().any(|s| s.contains("903.5c")));
    assert!(!issues.iter().any(|s| s.contains("903.5b")));
}
#[test]
fn the_seventh_copy_includes_the_commander_and_uses_the_shared_printing_id() {
    let c = forge_test_catalog(&[GUIDE, SEVEN], &[]);
    let deck = list(&c, "Test Crystal", 7);
    let quartz = c.find("Test Quartz").unwrap();
    assert_eq!(quartz, deck.cards[0]);
    assert_eq!(c.get(quartz).deck_copy_limit(4), Some(7));
    assert!(
        rules_text(c.get(quartz))
            .join(" ")
            .contains("up to seven cards named Test Quartz.")
    );
    assert!(validate_commander_deck(&c, &deck).is_empty());
    let mut second = list(&c, "Test Crystal", 6);
    second.commander = c.find("Test Quartz");
    assert!(validate_commander_deck(&c, &second).is_empty());
    second.cards[6] = second.commander.unwrap();
    let issues = validate_commander_deck(&c, &second);
    assert_eq!(issues.len(), 1, "{issues:?}");
    assert!(issues[0].contains("more than 7 copies"));
}
#[test]
fn reject_bad_numbers_conflicting_permissions_and_other_names() {
    for k in [
        "DeckLimit:8:A deck can have up to seven cards named CARDNAME.",
        "DeckLimit:0:A deck can have up to 0 cards named CARDNAME.",
        "DeckLimit:-1:A deck can have up to -1 cards named CARDNAME.",
        "DeckLimit:7:A deck can have up to seven cards named Test Other.",
        "A deck can have any number of cards named Test Other.",
        "A deck can have any number of cards named CARDNAME.\nK:DeckLimit:7:A deck can have up to seven cards named CARDNAME.",
    ] {
        let bad = ANY.replace(
            "K:A deck can have any number of cards named CARDNAME.",
            &format!("K:{k}"),
        );
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
