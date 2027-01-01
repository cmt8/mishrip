//! D-612. See docs/rules-notes/d612-no-counters.md.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, Response, player_view, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Fading Gate";
const WATCH: &str = "Name:Test Fading Gate\nManaCost:no cost\nTypes:Land\n\
 K:etbCounter:CHARGE:2\n\
 A:AB$ RemoveCounter | Cost$ 1 | CounterType$ CHARGE | CounterNum$ 1 | SpellDescription$ Text.\n\
 T:Mode$ Always | TriggerZones$ Battlefield | IsPresent$ Card.Self+counters_EQ0_CHARGE | Execute$ Open | TriggerDescription$ Text.\n\
 SVar:Open:AB$ Token | TokenScript$ test_cat | TokenOwner$ You | Cost$ Mandatory Sac<1/CARDNAME>\n\
 Oracle:Test Fading Gate enters with two charge counters on it.\\n{1}: Remove a charge counter from Test Fading Gate.\\nWhen Test Fading Gate has no charge counters on it, sacrifice it. If you do, create a 2/2 white Cat creature token.";
const TOKEN: (&str, &str) = (
    "test_cat",
    "Name:Test Gate Cat\nManaCost:no cost\nColors:white\nTypes:Creature Cat\nPT:2/2\nOracle:",
);
const EXTRA: &str = "Name:Test Recharge\nManaCost:0\nTypes:Instant\nA:SP$ PutCounter | ValidTgts$ Permanent | CounterType$ CHARGE | CounterNum$ 1 | SpellDescription$ Text.\nOracle:Text.";
const BOTH: &str = "Name:Test Flicker Charge\nManaCost:0\nTypes:Instant\nA:SP$ RemoveCounter | ValidTgts$ Permanent | CounterType$ CHARGE | CounterNum$ All | SubAbility$ Add | SpellDescription$ Text.\nSVar:Add:DB$ PutCounter | Defined$ Targeted | CounterType$ CHARGE | CounterNum$ 1\nOracle:Text.";
const TAKE: &str = "Name:Test Borrow Gate\nManaCost:0\nTypes:Instant\nA:SP$ GainControl | ValidTgts$ Permanent | SpellDescription$ Text.\nOracle:Text.";
const STOP: &str = "Name:Test Halt\nManaCost:0\nTypes:Instant\nA:SP$ Counter | TargetType$ Triggered | ValidTgts$ Card | SpellDescription$ Text.\nOracle:Counter target triggered ability.";
const COPY: &str = "Name:Test Gate Echo\nManaCost:1\nTypes:Artifact\nA:AB$ CopySpellAbility | Cost$ T | TargetType$ Triggered.YouCtrl | ValidTgts$ Card,Emblem | MayChooseTarget$ True | SpellDescription$ Text.\nOracle:Copy target triggered ability you control. You may choose new targets for the copy.";
const KILL: &str = "Name:Test Gate Ruin\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Permanent | SpellDescription$ Text.\nOracle:Text.";
const REPLACE: &str = "Name:Test Yellow Ash\nManaCost:2\nTypes:Enchantment\n\
 R:Event$ Moved | ActiveZones$ Battlefield | Destination$ Graveyard | ValidCard$ Card.!token+OppOwn | ReplaceWith$ Banish | Description$ Text.\n\
 SVar:Banish:DB$ ChangeZone | Hidden$ True | Origin$ All | Destination$ Exile | Defined$ ReplacedCard\nOracle:Text.";
fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(
            &[WATCH, EXTRA, BOTH, TAKE, STOP, COPY, KILL, REPLACE],
            &[TOKEN],
        ),
        612,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    sc.cards(A, Battlefield, &["Forest", "Forest", "Test Gate Echo"]);
    sc.cards(
        A,
        Hand,
        &[
            "Test Gate Ruin",
            "Test Flicker Charge",
            "Test Halt",
            "Test Recharge",
        ],
    );
    sc.card(B, Hand, "Test Borrow Gate");
    sc
}
fn cats(s: &Script) -> usize {
    s.st.zones
        .battlefield
        .iter()
        .filter(|&&id| s.name(id) == "Test Gate Cat")
        .count()
}
#[test]
fn the_last_counter_causes_a_single_trigger_adding_a_counter_later_does_not_cancel_it() {
    let mut sc = scene();
    let card = sc.card(A, Hand, NAME);
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(card)).join(" ");
    assert!(
        text.contains("has no charge counters on it") && text.contains("If you do"),
        "{text}"
    );
    s.pick("play", |_, o| *o == OptionDesc::PlayLand { card });
    let id = s.find(A, Battlefield, NAME).unwrap();
    assert_eq!(s.st.object(id).counters_of(CounterKind::CHARGE), 2);
    s.activate(NAME).pay().pass_all();
    assert!(s.st.stack.is_empty());
    s.activate(NAME).pay().pass_all();
    assert_eq!(s.st.stack.len(), 1);
    let n = s.events.len();
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.cast("Test Recharge").target_object(id).pass_all();
        assert_eq!(g.st.object(id).counters_of(CounterKind::CHARGE), 1);
        g.pass_all();
        assert_eq!(cats(g), 1);
        assert!(g.find(A, Graveyard, NAME).is_some());
    }
    assert_eq!(&s.events[n..], saved.events);
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
    assert_eq!(
        s.count(|e| matches!(e,Event::Triggered{source,..} if *source==id)),
        1
    );
}
#[test]
fn a_transient_zero_during_resolution_is_enough() {
    let mut sc = scene();
    let id = sc.card(A, Battlefield, NAME);
    sc.counters(id, CounterKind::CHARGE, 2);
    let mut s = Script::new(sc.build());
    s.cast("Test Flicker Charge").target_object(id).pass_all();
    assert_eq!(s.st.object(id).counters_of(CounterKind::CHARGE), 1);
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all();
    assert_eq!(cats(&s), 1);
}
#[test]
fn zero_from_the_start_can_trigger_again_even_if_a_copy_is_waiting() {
    let mut sc = scene();
    sc.card(A, Battlefield, NAME);
    let mut s = Script::new(sc.build());
    assert_eq!(s.st.stack.len(), 1);
    let id = s.st.stack[0].id;
    s.activate("Test Gate Echo")
        .target_object(id)
        .pay()
        .pass_all();
    assert_eq!(s.st.stack.len(), 2);
    s.cast("Test Halt").target_object(id).pass_all();
    assert_eq!(s.st.stack.len(), 2);
    assert_eq!(
        s.st.stack
            .iter()
            .filter(|so| so.facts.state_trigger)
            .count(),
        1
    );
    assert_eq!(s.count(|e| matches!(e, Event::Triggered { .. })), 2);
    s.pass_all().pass_all();
    assert_eq!(cats(&s), 1);
}
#[test]
fn the_new_controller_gets_a_fresh_trigger_only_when_the_old_one_leaves() {
    let mut sc = scene();
    let id = sc.card(A, Battlefield, NAME);
    let mut s = Script::new(sc.build());
    s.pass()
        .cast("Test Borrow Gate")
        .target_object(id)
        .pass_all();
    assert_eq!(s.st.stack.len(), 1);
    assert_eq!(s.st.stack[0].controller, A);
    s.pass_all();
    assert_eq!(cats(&s), 0);
    assert_eq!(s.st.stack[0].controller, B);
    s.pass_all();
    assert!(s.find(B, Battlefield, "Test Gate Cat").is_some());
    assert!(s.find(A, Graveyard, NAME).is_some());
}
#[test]
fn simultaneous_instances_stay_pending_once_each_even_during_ordering() {
    let mut sc = scene();
    sc.cards(A, Battlefield, &[NAME, NAME]);
    sc.card(B, Battlefield, "Test Yellow Ash");
    let mut s = Script::new(sc.build());
    assert_eq!(s.kind(), ChoiceKind::OrderTriggers);
    assert!(player_view(&s.st, B).decision.is_none());
    assert_eq!(s.options().len(), 2);
    s.respond(Response::Order(vec![0, 1]));
    assert_eq!(s.st.stack.len(), 2);
    let one = s.st.stack[0].kind.clone();
    let engine_core::stack::StackKind::Ability { source, .. } = one else {
        panic!()
    };
    s.cast("Test Gate Ruin")
        .target_object(source)
        .pass_all()
        .pass_all()
        .pass_all();
    assert!(s.st.stack.is_empty());
    assert_eq!(s.count(|e| matches!(e, Event::Triggered { .. })), 2);
    assert_eq!(cats(&s), 1);
    assert!(s.find(A, Exile, NAME).is_some());
}
#[test]
fn other_state_conditions_and_optional_costs_are_not_equivalent() {
    let compiles = |card: &str| {
        let lib = card_db::forge::Library::build(
            &[("watch".into(), card.into())],
            &[(TOKEN.0.into(), TOKEN.1.into())],
            None,
        );
        assert_eq!(lib.unreadable, 0);
        lib.blocked.is_empty()
    };
    assert!(compiles(WATCH));
    for bad in [
        WATCH.replace("EQ0_CHARGE", "EQ1_CHARGE"),
        WATCH.replace("EQ0_CHARGE", "EQ0_ICE"),
        WATCH.replace("Always |", "Always | Static$ True |"),
        WATCH.replace("Mandatory Sac", "Sac"),
        WATCH.replace("Sac<1/CARDNAME>", "Sac<1/Land>"),
        WATCH.replace("If you do,", "Then"),
    ] {
        assert!(!compiles(&bad), "{bad}");
    }
}
