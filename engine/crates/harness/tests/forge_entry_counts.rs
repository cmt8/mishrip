//! D-2409. CR 603.6a, 603.10a, 614.12 (2026-11-06).
use card_model::{CounterKind as K, describe::rules_text};
use engine_core::{Event, GameConfig, PlayerId, testing::Scenario, turn::Step, zones::Zone::*};
use harness::{
    forge_test_blockers_with_tokens, forge_test_catalog, load_json, save_json, script::Script,
};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const COACH: &str = "Name:Test Grove Coach\nManaCost:0\nTypes:Creature Elf\nPT:0/0\n\
 K:etbCounter:P1P1:Start:no Condition:Text.\n\
 SVar:Start:Count$LastStateBattlefield Creature.YouCtrl+Other/Plus.1\n\
 T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Creature.Other+YouCtrl | TriggerZones$ Battlefield | Execute$ Grow | TriggerDescription$ Text.\n\
 SVar:Grow:DB$ PutCounter | CounterType$ P1P1\n\
 T:Mode$ ChangesZone | Origin$ Battlefield | Destination$ Graveyard | ValidCard$ Card.Self | Execute$ Help | TriggerDescription$ Text.\n\
 SVar:Help:DB$ Token | TokenAmount$ Final | TokenScript$ test_grove_mouse\n\
 SVar:Final:TriggeredCard$CardCounters.P1P1\nOracle:Text.";
const BEAR: &str = "Name:Test Grove Bear\nManaCost:0\nTypes:Creature Bear\nPT:2/2\nOracle:";
const FIELD: &str = "Name:Test Grove Field\nManaCost:0\nTypes:Kindred Enchantment Bear\nOracle:";
const MOUSE: &str =
    "Name:Test Grove Mouse\nManaCost:no cost\nTypes:Creature Mouse\nPT:1/1\nOracle:";
const PACK: &str = "Name:Test Grove Pack\nManaCost:0\nTypes:Sorcery\nA:SP$ ChangeZoneAll | Origin$ Graveyard | Destination$ Battlefield | ChangeType$ Creature.YouOwn | SpellDescription$ Text.\nOracle:Text.";
const CLOSE: &str = "Name:Test Grove Fall\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const SHIFT: &str = "Name:Test Grove Wind\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Battlefield | Destination$ Hand | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";

fn scene(card: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(
            &[card, BEAR, FIELD, PACK, CLOSE, SHIFT],
            &[("test_grove_mouse", MOUSE)],
        ),
        2409,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    sc.card(B, Battlefield, "Test Grove Bear");
    sc
}

#[test]
fn simultaneous_entries_contribute_only_through_the_later_trigger() {
    let mut sc = scene(COACH);
    let id = sc.card(A, Graveyard, "Test Grove Coach");
    sc.card(A, Graveyard, "Test Grove Bear");
    sc.card(A, Battlefield, "Test Grove Bear");
    sc.card(A, Battlefield, "Test Grove Field");
    sc.cards(A, Hand, &["Test Grove Pack", "Test Grove Fall"]);
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(id)).join(" ");
    assert!(
        text.contains("other creatures you control plus 1"),
        "{text}"
    );
    s.cast("Test Grove Pack").pass_all();
    let coach = s.find(A, Battlefield, "Test Grove Coach").unwrap();
    assert_eq!(s.st.object(coach).counters_of(K::PlusOne), 2);
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all();
    assert_eq!(s.st.object(coach).counters_of(K::PlusOne), 3);
    s.cast("Test Grove Fall").target_object(coach).pass_all();
    assert_eq!(s.st.stack.len(), 1);
    let gone = s.find(A, Graveyard, "Test Grove Coach").unwrap();
    assert_eq!(s.st.object(gone).counters_of(K::PlusOne), 0);
    s.st = load_json(&save_json(&s.st)).unwrap();
    s.pass_all();
    assert_eq!(s.count(|e| matches!(e, Event::TokenCreated { .. })), 3);
}

#[test]
fn pre_entry_counts_see_changes_in_response_to_the_spell() {
    let mut sc = scene(COACH);
    let bear = sc.card(A, Battlefield, "Test Grove Bear");
    sc.cards(A, Hand, &["Test Grove Coach", "Test Grove Wind"]);
    let mut s = Script::new(sc.build());
    s.cast("Test Grove Coach")
        .cast("Test Grove Wind")
        .target_object(bear)
        .pass_all()
        .pass_all();
    let coach = s.find(A, Battlefield, "Test Grove Coach").unwrap();
    assert_eq!(s.st.object(coach).counters_of(K::PlusOne), 1);
    assert!(s.st.stack.is_empty());
}

#[test]
fn an_unqualified_subtype_includes_kindred_permanents_and_uses_no_bonus() {
    let card = "Name:Test Grove Friend\nManaCost:0\nTypes:Creature Bear\nPT:1/1\n\
    K:etbCounter:P1P1:Start:no Condition:Text.\nSVar:Start:Count$LastStateBattlefield Bear.YouCtrl+Other\nOracle:Text.";
    let mut sc = scene(card);
    sc.card(A, Battlefield, "Test Grove Field");
    sc.card(A, Battlefield, "Test Grove Bear");
    sc.card(A, Hand, "Test Grove Friend");
    let mut s = Script::new(sc.build());
    s.cast("Test Grove Friend").pass_all();
    let id = s.find(A, Battlefield, "Test Grove Friend").unwrap();
    assert_eq!(s.st.object(id).counters_of(K::PlusOne), 2);
}

#[test]
fn the_pre_entry_expression_is_not_a_general_battlefield_measurement() {
    let check = |card: &str| forge_test_blockers_with_tokens(card, &[("test_grove_mouse", MOUSE)]);
    assert_eq!(check(COACH), Vec::<String>::new());
    for bad in [
        COACH.replace("Creature.YouCtrl+Other", "Creature.OppCtrl+Other"),
        COACH.replace("Plus.1", "Plus.Unknown"),
        COACH.replace("Plus.1", "Times.2"),
        COACH.replace("Creature.YouCtrl+Other", "Creature.YouCtrl+Other+Missing"),
        COACH.replace(
            "TriggeredCard$CardCounters.P1P1",
            "Count$LastStateBattlefield Creature.YouCtrl+Other",
        ),
    ] {
        assert!(!check(&bad).is_empty(), "{bad}");
    }
}

#[test]
fn a_return_under_another_players_control_counts_the_incoming_controllers_creatures() {
    let call = "Name:Test Grove Call\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Graveyard | Destination$ Battlefield | ValidTgts$ Creature | GainControl$ True | SpellDescription$ Text.\nOracle:Put target creature card from a graveyard onto the battlefield under your control.";
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(&[COACH, BEAR, call], &[("test_grove_mouse", MOUSE)]),
        2409,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Island", 4);
    }
    let card = sc.card(B, Graveyard, "Test Grove Coach");
    sc.cards(A, Battlefield, &["Test Grove Bear"; 2]);
    sc.card(A, Hand, "Test Grove Call");
    let mut s = Script::new(sc.build());
    s.cast("Test Grove Call").target_object(card).pass_all();
    let coach =
        s.st.zones
            .battlefield
            .iter()
            .copied()
            .find(|&id| s.name(id) == "Test Grove Coach")
            .unwrap();
    assert_eq!(s.st.object(coach).owner, B);
    assert_eq!(s.st.object(coach).controller, A);
    assert_eq!(s.st.object(coach).counters_of(K::PlusOne), 3);
}
