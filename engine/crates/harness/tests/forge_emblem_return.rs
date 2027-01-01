//! D-826. CR 114, 400.7, 603.7c. An emblem and the card in its owner's graveyard.
use engine_core::{Event, GameConfig, PlayerId, testing::Scenario, turn::Step, zones::Zone::*};
use harness::{forge_test_blockers, forge_test_catalog, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const REPAIR: &str = "Name:Test Tin Maker\nManaCost:0\nTypes:Legendary Planeswalker Ajani\nLoyalty:3\nText:CARDNAME can be your commander.\n\
A:AB$ Effect | Cost$ SubCounter<2/LOYALTY> | Planeswalker$ True | Ultimate$ True | Name$ Emblem — Test Tin Maker | Stackable$ False | Triggers$ Leave | Duration$ Permanent | SpellDescription$ You get an emblem.\n\
SVar:Leave:Mode$ ChangesZone | ValidCard$ Artifact.YouOwn | Origin$ Battlefield | Destination$ Graveyard | TriggerZones$ Command | Execute$ Later | TriggerDescription$ Text.\n\
SVar:Later:DB$ DelayedTrigger | Mode$ Phase | Phase$ End Of Turn | Execute$ Back | RememberObjects$ TriggeredNewCardLKICopy | TriggerDescription$ Text.\n\
SVar:Back:DB$ ChangeZone | Defined$ DelayTriggerRememberedLKI | Origin$ Graveyard | Destination$ Battlefield\n\
Oracle:−2: You get an emblem with \"Whenever an artifact is put into your graveyard from the battlefield, return that card to the battlefield at the beginning of the next end step.\"\\nTest Tin Maker can be your commander.";
const TOOL: &str = "Name:Test Iron File\nManaCost:1\nTypes:Artifact\nOracle:";
const CRUSH: &str = "Name:Test Tin Crash\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Permanent | SpellDescription$ Text.\nOracle:Text.";
const STEAL: &str = "Name:Test Tool Loan\nManaCost:0\nTypes:Instant\nA:SP$ GainControl | ValidTgts$ Artifact | SpellDescription$ Text.\nOracle:Text.";
const EXILE: &str = "Name:Test Shredder\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | ValidTgts$ Artifact | Origin$ Graveyard | Destination$ Exile | SpellDescription$ Text.\nOracle:Exile target artifact card from a graveyard.";
fn setup() -> Script {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[REPAIR, TOOL, CRUSH, STEAL, EXILE], &[]),
        826,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 10);
    }
    sc.turn(A, Step::PostcombatMain);
    sc.card(A, Hand, "Test Tin Maker");
    sc.cards(
        A,
        Hand,
        &["Test Tin Crash", "Test Tin Crash", "Test Shredder"],
    );
    sc.card(B, Hand, "Test Tool Loan");
    sc.card(A, Battlefield, "Test Iron File");
    sc.card(B, Battlefield, "Test Iron File");
    let mut s = Script::new(sc.build());
    s.cast("Test Tin Maker")
        .pay()
        .pass_all()
        .activate("Test Tin Maker")
        .pay()
        .pass_all();
    assert_eq!(
        s.count(|e| matches!(e, Event::EmblemCreated { player: A, .. })),
        1
    );
    s
}
#[test]
fn the_emblem_tracks_its_owners_card_even_if_stolen_after_the_maker_dies() {
    let mut s = setup();
    let own = s.find(A, Battlefield, "Test Iron File").unwrap();
    let other = s.find(B, Battlefield, "Test Iron File").unwrap();
    s.cast("Test Tin Crash")
        .target("Test Tin Maker")
        .pay()
        .pass_all();
    s.pass()
        .cast("Test Tool Loan")
        .target_object(own)
        .pay()
        .pass_all();
    s.cast("Test Tin Crash").target_object(own).pay().pass_all();
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all();
    assert_eq!(s.st.delayed.len(), 1);
    let mut replay = Script::new(harness::load_json(&harness::save_json(&s.st)).unwrap());
    let index = s.events.len();
    for g in [&mut s, &mut replay] {
        g.pass_all().pass_all();
        let returned = g.find(A, Battlefield, "Test Iron File").unwrap();
        assert_ne!(returned, own);
        assert_eq!(engine_core::layers::chars(&g.st, returned).controller, A);
        assert!(g.st.objects.contains_key(&other));
    }
    assert_eq!(s.st.state_hash(), replay.st.state_hash());
    assert_eq!(&s.events[index..], &replay.events);
}
#[test]
fn the_opponents_artifact_and_a_departed_graveyard_object_never_return() {
    let mut s = setup();
    let other = s.find(B, Battlefield, "Test Iron File").unwrap();
    s.cast("Test Tin Crash")
        .target_object(other)
        .pay()
        .pass_all();
    assert!(s.st.stack.is_empty());
    s.cast("Test Tin Crash")
        .target("Test Iron File")
        .pay()
        .pass_all()
        .pass_all();
    let dead = s.find(A, Graveyard, "Test Iron File").unwrap();
    s.pass_all()
        .cast("Test Shredder")
        .target_object(dead)
        .pay()
        .pass_all()
        .pass_all();
    assert!(s.find(A, Exile, "Test Iron File").is_some());
    assert!(s.find(B, Graveyard, "Test Iron File").is_some());
}
#[test]
fn only_the_delayed_abilitys_own_objects_are_defined() {
    for bad in [
        REPAIR.replace("DelayTriggerRememberedLKI", "Remembered"),
        REPAIR.replace(
            "RememberObjects$ TriggeredNewCardLKICopy",
            "RememberObjects$ Self",
        ),
        REPAIR.replace("Origin$ Graveyard", "Origin$ Exile"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
