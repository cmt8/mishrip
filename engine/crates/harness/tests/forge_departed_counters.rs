//! D-218. Counters on the object that left the battlefield.
//! See docs/rules-notes/d218-departed-counters.md.

use card_model::CounterKind;
use engine_core::layers::chars;
use engine_core::testing::Scenario;
use engine_core::turn::Step;
use engine_core::zones::Zone;
use engine_core::{GameConfig, PlayerId, Response, step};
use harness::script::Script;
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const KILL: &str = "Name:Test Cut\nManaCost:0\nTypes:Instant\n\
    A:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const BOUNCE: &str = "Name:Test Jump\nManaCost:0\nTypes:Instant\n\
    A:SP$ ChangeZone | Origin$ Battlefield | Destination$ Hand | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const BEAR: &str = "Name:Test Bear\nManaCost:0\nTypes:Creature Bear\nPT:3/4\nOracle:";
const SCRIPT: &str = "Name:Test Reader\nManaCost:0\nTypes:Creature Bird\nPT:2/2\n\
    T:Mode$ ChangesZone | Origin$ Battlefield | Destination$ Graveyard | ValidCard$ Card.Self | Execute$ Grant | TriggerDescription$ Text.\n\
    SVar:Grant:DB$ Draw | Defined$ You | NumCards$ X\n\
    SVar:X:TriggeredCard$CardCounters.P1P1\nOracle:Text.";
const BIRD: [(&str, &str); 1] = [(
    "test_bird",
    "Name:Test Bird\nManaCost:no cost\nTypes:Creature Bird\nPT:*/*\nOracle:",
)];

fn scene(script: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[KILL, BOUNCE, BEAR, script], &BIRD),
        218,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 20);
    }
    sc.cards(A, Zone::Hand, &["Test Cut", "Test Jump"]);
    sc
}

#[test]
fn a_trigger_on_leaving_uses_the_old_permanent_and_counts_only_that_kind() {
    let script = SCRIPT.replace("Destination$ Graveyard", "Destination$ Any");
    let mut sc = scene(&script);
    let actor = sc.card(A, Zone::Battlefield, "Test Reader");
    sc.counters(actor, CounterKind::PlusOne, 2);
    sc.counters(actor, CounterKind::CHARGE, 3);
    let mut s = Script::new(sc.build());
    s.cast("Test Jump").target_object(actor).pass_all();
    let fresh = s.find(A, Zone::Hand, "Test Reader").unwrap();
    assert_ne!(actor, fresh);
    assert_eq!(s.st.object(fresh).counters_of(CounterKind::PlusOne), 0);
    let n = s.st.zones.hands[A.index()].len();
    s.pass_all();
    assert_eq!(s.st.zones.hands[A.index()].len(), n + 2);
}

#[test]
fn all_includes_counters_of_every_kind_on_the_other_permanent() {
    let script = SCRIPT
        .replace("Card.Self", "Creature.Other")
        .replace("P1P1", "ALL");
    let mut sc = scene(&script);
    let reader = sc.card(A, Zone::Battlefield, "Test Reader");
    let actor = sc.card(B, Zone::Battlefield, "Test Bear");
    sc.counters(reader, CounterKind::PlusOne, 1);
    sc.counters(actor, CounterKind::MinusOne, 2);
    sc.counters(actor, CounterKind::CHARGE, 3);
    let mut s = Script::new(sc.build());
    s.cast("Test Cut").target_object(actor).pass_all().pass();
    let n = s.st.zones.hands[A.index()].len();
    let mut loaded = load_json(&save_json(&s.st)).unwrap();
    let pass = s
        .options()
        .iter()
        .position(|o| matches!(o, engine_core::OptionDesc::Pass))
        .unwrap();
    step(&mut loaded, Response::Pick(vec![pass])).unwrap();
    s.pass();
    assert_eq!(s.st.state_hash(), loaded.state_hash());
    assert_eq!(s.st.zones.hands[A.index()].len(), n + 5);
}

#[test]
fn arithmetic_and_zero_counters_are_both_supported() {
    for count in [0, 2] {
        let script = SCRIPT.replace("P1P1", "CHARGE/Times.2");
        let mut sc = scene(&script);
        let actor = sc.card(A, Zone::Battlefield, "Test Reader");
        if count > 0 {
            sc.counters(actor, CounterKind::CHARGE, count);
        }
        let mut s = Script::new(sc.build());
        s.cast("Test Cut")
            .target_object(actor)
            .pass_all()
            .pass_all();
        assert_eq!(s.st.zones.hands[A.index()].len(), 1 + count as usize * 2);
    }
}

#[test]
fn a_departed_token_maker_supplies_the_new_tokens_printed_size() {
    let script = SCRIPT.replace(
        "Draw | Defined$ You | NumCards$ X",
        "Token | TokenScript$ test_bird | TokenPower$ X | TokenToughness$ X",
    );
    let mut sc = scene(&script);
    let actor = sc.card(A, Zone::Battlefield, "Test Reader");
    sc.counters(actor, CounterKind::PlusOne, 3);
    let mut s = Script::new(sc.build());
    s.cast("Test Cut")
        .target_object(actor)
        .pass_all()
        .pass_all();
    let token = s.find(A, Zone::Battlefield, "Test Bird").unwrap();
    let c = chars(&s.st, token);
    assert_eq!((c.power, c.toughness), (Some(3), Some(3)));
    assert_eq!(s.st.object(token).counters_of(CounterKind::PlusOne), 0);
}

#[test]
fn counters_are_not_transferred_by_an_illegal_target() {
    let script = SCRIPT.replace(
        "Draw | Defined$ You | NumCards$ X",
        "PutCounter | ValidTgts$ Creature | CounterType$ P1P1 | CounterNum$ X",
    );
    let mut sc = scene(&script);
    let actor = sc.card(A, Zone::Battlefield, "Test Reader");
    let bear = sc.card(A, Zone::Battlefield, "Test Bear");
    sc.counters(actor, CounterKind::PlusOne, 2);
    let mut s = Script::new(sc.build());
    s.cast("Test Cut")
        .target_object(actor)
        .pass_all()
        .target_object(bear);
    s.cast("Test Jump")
        .target_object(bear)
        .pass_all()
        .pass_all();
    assert!(s.find(A, Zone::Hand, "Test Bear").is_some());
    assert!(s.find(A, Zone::Battlefield, "Test Bear").is_none());
}

#[test]
fn a_different_event_or_object_does_not_silently_read_departure_information() {
    for invalid in [
        SCRIPT.replace(
            "Origin$ Battlefield | Destination$ Graveyard",
            "Origin$ Any | Destination$ Battlefield",
        ),
        SCRIPT.replace("TriggeredCard$", "TriggeredNewCard$"),
        SCRIPT.replace("P1P1", "P2P2P2"),
        SCRIPT.replace("TriggeredCard$", "TriggeredSource$"),
        SCRIPT.replace("CardCounters.", "CardCounters"),
    ] {
        assert!(!forge_test_blockers(&invalid).is_empty(), "{invalid}");
    }
}

#[test]
fn read_a_nonunit_counter_on_the_departed_permanent() {
    let mut sc = scene(&SCRIPT.replace("P1P1", "P2P2"));
    let actor = sc.card(A, Zone::Battlefield, "Test Reader");
    sc.counters(actor, CounterKind::stat(false, 2, 2).unwrap(), 2);
    sc.counters(actor, CounterKind::PlusOne, 1);
    let mut s = Script::new(sc.build());
    s.cast("Test Cut").target_object(actor).pass_all();
    let n = s.st.zones.hands[A.index()].len();
    s.pass_all();
    assert_eq!(s.st.zones.hands[A.index()].len(), n + 2);
}

#[test]
fn read_the_counter_total_before_simultaneous_state_based_actions() {
    let shrink = "Name:Test Withering Fog\nManaCost:0\nTypes:Instant\n\
        A:SP$ PutCounter | ValidTgts$ Creature | CounterType$ M1M1 | CounterNum$ 4 | SpellDescription$ Text.\nOracle:Text.";
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[SCRIPT, shrink], &[]),
        218,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    let reader = sc.card(A, Zone::Battlefield, "Test Reader");
    sc.counters(reader, CounterKind::PlusOne, 2);
    sc.card(A, Zone::Hand, "Test Withering Fog");
    let mut s = Script::new(sc.build());
    s.cast("Test Withering Fog")
        .target_object(reader)
        .pass_all()
        .pass_all();
    assert_eq!(s.st.zones.hands[A.index()].len(), 2);
}
