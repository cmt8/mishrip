//! D-833. CR 603.2c, 603.6 and 608.2d. Invented Forge cards.
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, Primitive, testing::Scenario, turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const SOURCE: &str = "Name:Test Tide Singer\nManaCost:0\nTypes:Creature Siren\nPT:1/1\n\
T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ Tide | TriggerDescription$ Text.\n\
T:Mode$ Attacks | ValidCard$ Card.Self | Execute$ Tide | Secondary$ True | TriggerZones$ Battlefield | TriggerDescription$ Text.\n\
SVar:Tide:DB$ Mill | Defined$ You | NumCards$ 3\n\
T:Mode$ ChangesZoneAll | ValidCards$ Creature.YouOwn | Origin$ Library | Destination$ Graveyard | TriggerZones$ Battlefield | Execute$ Rescue | TriggerDescription$ Whenever one or more creature cards are put into your graveyard from your library, put one of them onto the battlefield.\n\
SVar:Rescue:DB$ ChangeZone | ChooseFromDefined$ TriggeredCards | ChangeNum$ 1 | Mandatory$ True | Hidden$ True | Origin$ Graveyard | Destination$ Battlefield\n\
Oracle:Whenever this creature enters or attacks, mill three cards.\\nWhenever one or more creature cards are put into your graveyard from your library, put one of them onto the battlefield.";
const FOX: &str = "Name:Test Foam Fox\nManaCost:1\nTypes:Creature Fox\nPT:1/1\nOracle:";
const DRAKE: &str = "Name:Test Foam Drake\nManaCost:2\nTypes:Creature Drake\nPT:2/2\nR:Event$ Moved | ValidCard$ Card.Self | Destination$ Battlefield | ReplaceWith$ TapMe | ReplacementResult$ Updated | Description$ Text.\nSVar:TapMe:DB$ Tap | ETB$ True | Defined$ Self\nOracle:";
const EXILE: &str = "Name:Test Sink\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Graveyard | Destination$ Exile | ValidTgts$ Card | SpellDescription$ Text.\nOracle:Exile target card from a graveyard.";
const BLOCK: &str = "Name:Test Drought\nManaCost:0\nTypes:Enchantment\nR:Event$ Moved | ActiveZones$ Battlefield | Destination$ Graveyard | ValidCard$ Card.!token+OppOwn | ReplaceWith$ Dry | Description$ Text.\nSVar:Dry:DB$ ChangeZone | Hidden$ True | Origin$ All | Destination$ Exile | Defined$ ReplacedCard\nOracle:Text.";
fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(&[SOURCE, FOX, DRAKE, EXILE, BLOCK], &[]),
        833,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    sc.cards(A, Hand, &["Test Tide Singer", "Test Sink", "Test Sink"]);
    sc.cards(
        A,
        Library,
        &["Test Foam Fox", "Mountain", "Test Foam Drake"],
    );
    sc.card(A, Graveyard, "Test Foam Fox");
    sc
}
fn mill(s: &mut Script) {
    s.cast("Test Tide Singer")
        .pay()
        .pass_all()
        .pass_all()
        .keep_graveyard_order();
}
#[test]
fn cr_608_2d_a_mandatory_choice_only_among_new_cards() {
    let mut s = Script::new(scene().build());
    let old = s.find(A, Graveyard, "Test Foam Fox").unwrap();
    mill(&mut s);
    assert_eq!(s.st.stack.len(), 1);
    assert_eq!(s.st.stack[0].remembered.len(), 2);
    s.pass_all();
    assert_eq!(s.kind(), ChoiceKind::ChooseCards);
    assert_eq!(s.decision().prim, Primitive::PickN { min: 1, max: 1 });
    assert_eq!(s.options().len(), 2);
    assert!(!s.has(|_, o| matches!(o,OptionDesc::Card{card} if *card==old)));
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    let start = s.events.len();
    for g in [&mut s, &mut saved] {
        g.pick(
            "drake",
            |s, o| matches!(o,OptionDesc::Card{card} if s.name(*card)=="Test Foam Drake"),
        );
        let drake = g.find(A, Battlefield, "Test Foam Drake").unwrap();
        assert!(g.st.object(drake).tapped);
        assert!(g.st.still_there(old));
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
    assert_eq!(&s.events[start..], &saved.events);
}
#[test]
fn cr_603_6_removed_cards_cannot_be_returned_and_do_not_force_a_choice() {
    for count in [1, 2] {
        let mut s = Script::new(scene().build());
        mill(&mut s);
        let ids = s.st.stack[0].remembered.clone();
        for id in &ids[..count] {
            s.cast("Test Sink").target_object(*id).pass_all();
        }
        s.pass_all();
        assert_eq!(s.kind(), ChoiceKind::Priority);
        assert_eq!(s.st.zones.battlefield.len(), 3 - count);
        assert!(s.find(A, Graveyard, "Test Foam Fox").is_some());
    }
}
#[test]
fn cr_603_2g_no_trigger_for_cards_exiled_instead() {
    let mut sc = scene();
    sc.card(B, Battlefield, "Test Drought");
    let mut s = Script::new(sc.build());
    mill(&mut s);
    assert_eq!(s.st.zones.exile.len(), 3);
    assert!(s.st.stack.is_empty());
}
#[test]
fn unsupported_group_ownership_counts_and_instructions_are_rejected() {
    for bad in [
        SOURCE.replace("Creature.YouOwn", "Creature.OppOwn"),
        SOURCE.replace("ChangeNum$ 1", "ChangeNum$ 2"),
        SOURCE.replace("Mandatory$ True", "Mandatory$ False"),
        SOURCE.replace("TriggeredCards", "TriggeredCard"),
        SOURCE.replace("Origin$ Library", "Origin$ Hand"),
        SOURCE.replace("Hidden$ True", "Hidden$ True | Tapped$ True"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
