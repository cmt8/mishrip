//! D-2189. See docs/rules-notes/d2189-entry-connive-once.md.
use card_model::CounterKind;
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const GUIDE: &str = "Name:Test Reed Guide\nManaCost:0\nTypes:Creature Fox\nPT:1/3\n\
 T:Mode$ ChangesZone | Destination$ Battlefield | ValidCard$ Fox.Other+YouCtrl | TriggerZones$ Battlefield | Execute$ Learn | ResolvedLimit$ 1 | OptionalDecider$ You | TriggerDescription$ Text.\n\
 SVar:Learn:DB$ Connive | Defined$ TriggeredCardLKICopy\nOracle:You may have the Fox connive. Do this only once each turn.";
const FOX: &str =
    "Name:Test Reed Fox\nManaCost:0\nTypes:Creature Fox\nPT:2/2\nK:Flash\nOracle:Flash";
const TAKE: &str = "Name:Test Reed Song\nManaCost:0\nTypes:Instant\nA:SP$ GainControl | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
fn scene() -> Script {
    let mut sc = Scenario::new(
        GameConfig::free_for_all(2),
        forge_test_catalog(&[GUIDE, FOX, TAKE], &[]),
        2189,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 5);
        sc.card(p, Hand, "Test Reed Song");
    }
    let guide = sc.card(A, Battlefield, "Test Reed Guide");
    sc.cards(A, Hand, &["Test Reed Fox"; 3]);
    let s = Script::new(sc.build());
    let text = card_model::describe::rules_text(s.st.card_def(guide)).join(" ");
    assert!(text.contains("you may have it connive"), "{text}");
    s
}
#[test]
fn cr_603_2h_decline_keeps_the_option_and_accepting_suppresses_pending_instances() {
    let mut s = scene();
    s.cast("Test Reed Fox")
        .pass_all()
        .pass_all()
        .pick("decline", |_, o| *o == OptionDesc::Decline);
    s.cast("Test Reed Fox")
        .pass_all()
        .cast("Test Reed Fox")
        .pass_all();
    assert_eq!(s.st.stack.len(), 2);
    s.pass_all().pick("accept", |_, o| *o == OptionDesc::Accept);
    assert_eq!(s.kind(), ChoiceKind::Discard);
    let song = s.find(A, Hand, "Test Reed Song").unwrap();
    s.pick("discard", |_, o| *o == OptionDesc::Card { card: song });
    let fox = *s.st.zones.battlefield.last().unwrap();
    assert_eq!(s.st.object(fox).counters_of(CounterKind::PlusOne), 1);
    s.pass_all();
    assert!(s.st.stack.is_empty());
    assert_eq!(s.kind(), ChoiceKind::Priority);
}
#[test]
fn cr_701_50_the_entrant_draws_for_its_new_controller() {
    let mut s = scene();
    s.cast("Test Reed Fox").pass_all();
    let fox = s.find(A, Battlefield, "Test Reed Fox").unwrap();
    s.pass()
        .cast("Test Reed Song")
        .target_object(fox)
        .pass_all()
        .pass_all();
    assert_eq!(s.who(), A);
    s.pick("accept", |_, o| *o == OptionDesc::Accept);
    assert_eq!((s.kind(), s.who()), (ChoiceKind::Discard, B));
    let land = s.find(B, Hand, "Forest").unwrap();
    s.pick("discard the land", |_, o| {
        *o == OptionDesc::Card { card: land }
    });
    assert_eq!(s.st.zones.hands[B.index()].len(), 0);
    assert!(s.find(B, Graveyard, "Forest").is_some());
    assert_eq!(s.st.object(fox).counters_of(CounterKind::PlusOne), 0);
}
#[test]
fn other_actors_and_variable_counts_stay_blocked() {
    for card in [
        GUIDE.replace("TriggeredCardLKICopy", "Self"),
        GUIDE.replace("DB$ Connive", "DB$ Connive | ConniveNum$ 2"),
    ] {
        assert!(!forge_test_blockers(&card).is_empty(), "{card}");
    }
}
