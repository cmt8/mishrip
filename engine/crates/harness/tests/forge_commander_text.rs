//! D-825. CR 903.3a. Explicit commander permission in Forge Text.
use card_db::{Deck, validate_commander_deck};
use card_model::{CounterKind, describe::rules_text};
use engine_core::{GameConfig, PlayerId, testing::Scenario, turn::Step, zones::Zone::*};
use harness::{forge_test_blockers, forge_test_catalog, script::Script};
const HERO: &str = "Name:Test Lily Sage\nManaCost:G\nTypes:Legendary Planeswalker Ajani\nLoyalty:3\n\
Text:CARDNAME can be your commander.\n\
A:AB$ GainLife | Cost$ AddCounter<1/LOYALTY> | Planeswalker$ True | LifeAmount$ 2 | SpellDescription$ Text.\nOracle:+1: You gain 2 life.\\nTest Lily Sage can be your commander.";
#[test]
fn a_legendary_planeswalker_needs_permission_and_still_obeys_deck_rules() {
    let other = HERO
        .replace("Lily", "Ivy")
        .replace("Text:CARDNAME can be your commander.\n", "")
        .replace("\\nTest Ivy Sage can be your commander.", "");
    let c = forge_test_catalog(&[HERO, &other], &[]);
    let mut deck = Deck {
        name: "Test Grove".to_string(),
        commander: c.find("Test Lily Sage"),
        partner: None,
        companion: None,
        cards: vec![c.find("Forest").unwrap(); 99],
    };
    let hero = c.get(deck.commander.unwrap());
    assert!(hero.can_command());
    assert!(
        rules_text(hero)
            .join(" ")
            .contains("can be your commander.")
    );
    assert!(validate_commander_deck(&c, &deck).is_empty());
    deck.cards[0] = c.find("Plains").unwrap();
    assert!(!validate_commander_deck(&c, &deck).is_empty());
    deck.cards[0] = c.find("Forest").unwrap();
    deck.commander = c.find("Test Ivy Sage");
    assert!(!c.get(deck.commander.unwrap()).can_command());
    assert!(!validate_commander_deck(&c, &deck).is_empty());
}
#[test]
fn a_commander_planeswalker_uses_its_normal_loyalty_ability() {
    let p = PlayerId(0);
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[HERO], &[]),
        825,
    );
    for owner in [p, PlayerId(1)] {
        sc.library(owner, "Island", 8);
    }
    sc.turn(p, Step::PrecombatMain);
    sc.card(p, Battlefield, "Forest");
    sc.commander(p, Command, "Test Lily Sage");
    let mut s = Script::new(sc.build());
    s.cast("Test Lily Sage").pay().pass_all();
    let id = s.find(p, Battlefield, "Test Lily Sage").unwrap();
    assert!(s.st.is_commander(id));
    assert_eq!(s.st.object(id).counters_of(CounterKind::LOYALTY), 3);
    s.activate("Test Lily Sage").pay().pass_all();
    assert_eq!(s.st.player(p).life, 42);
    assert_eq!(s.st.object(id).counters_of(CounterKind::LOYALTY), 4);
}
#[test]
fn reject_unrecognized_text_and_duplicate_permissions() {
    for bad in [
        HERO.replace("Text:CARDNAME", "Text:Another card"),
        HERO.replace(
            "Text:CARDNAME",
            "K:CARDNAME can be your commander.\nText:CARDNAME",
        ),
        HERO.replace("Legendary ", ""),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
