//! D-437. See docs/rules-notes/d437-harness.md.
use card_model::{AbilityDef, describe::rules_text};
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, Response, layers::abilities,
    player_view, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Renewal Jewel";
const FOX: &str = "Test Amber Fox";
const STONE:&str = "Name:Test Renewal Jewel
ManaCost:1
Types:Artifact
A:AB$ AlterAttribute | Cost$ 0 | Defined$ Self | Attributes$ Harnessed | StackDescription$ SpellDescription | SpellDescription$ Harness CARDNAME.
T:Mode$ Phase | Phase$ End of Turn | ValidPlayer$ You | IsPresent$ Card.Self+harnessed | NoResolvingCheck$ True | TriggerZones$ Battlefield | Execute$ Return | TriggerDescription$ ∞ — Text.
SVar:Return:DB$ ChangeZone | ValidTgts$ Creature.YouOwn | Origin$ Graveyard | Destination$ Battlefield
Oracle:Harness CARDNAME.\\n∞ — Text.";
const CREATURE: &str = "Name:Test Amber Fox\nManaCost:0\nTypes:Creature Fox\nPT:2/2\nOracle:";
const COPY: &str = "Name:Test Copy Jewel\nManaCost:0\nTypes:Instant\nA:SP$ CopyPermanent | ValidTgts$ Artifact | SpellDescription$ Text.\nOracle:Text.";
const DESTROY: &str = "Name:Test Break Jewel\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Artifact | SpellDescription$ Text.\nOracle:Text.";
const FLICKER:&str = "Name:Test Jewel Flicker
ManaCost:0
Types:Instant
A:SP$ ChangeZone | ValidTgts$ Artifact | Origin$ Battlefield | Destination$ Exile | RememberChanged$ True | SubAbility$ Return | SpellDescription$ Text.
SVar:Return:DB$ ChangeZone | Defined$ Remembered | Origin$ All | Destination$ Battlefield | SubAbility$ End
SVar:End:DB$ Cleanup | ClearRemembered$ True
Oracle:Text.";
fn scene(card: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[card, CREATURE, COPY, DESTROY, FLICKER], &[]),
        437,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    sc.turn(A, Step::PostcombatMain);
    sc
}
fn granted(s: &Script, id: ObjectId) -> bool {
    abilities(&s.st, id)
        .iter()
        .any(|(_, a)| matches!(a, AbilityDef::Triggered { .. }))
}
#[test]
fn cr_701_64a_becomes_harnessed_only_once_and_grants_one_trigger() {
    let mut sc = scene(STONE);
    let id = sc.card(A, Battlefield, NAME);
    sc.card(A, Graveyard, FOX);
    let mut s = Script::new(sc.build());
    assert!(!granted(&s, id));
    let text = rules_text(s.st.card_def(id)).join(" ");
    assert!(
        text.contains("Harness this artifact")
            && text.contains("∞ — At the beginning of your end step"),
        "{text}"
    );
    for _ in 0..2 {
        s.activate(NAME).pay().pass_all();
    }
    assert_eq!(s.count(|e| matches!(e, Event::Harnessed { .. })), 1);
    assert!(granted(&s, id));
    assert!(
        player_view(&s.st, B)
            .battlefield
            .iter()
            .any(|o| o.id == id && o.harnessed)
    );
    let mut loaded = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut loaded] {
        g.pass_all().target(FOX);
        assert_eq!(g.st.stack.len(), 1);
        g.pass_all();
        assert!(g.find(A, Battlefield, FOX).is_some());
    }
    assert_eq!(s.st.state_hash(), loaded.st.state_hash());
}
#[test]
fn cr_113_7a_the_trigger_survives_departure() {
    let mut sc = scene(STONE);
    let id = sc.card(A, Battlefield, NAME);
    sc.card(A, Graveyard, FOX);
    sc.card(A, Hand, "Test Break Jewel");
    let mut s = Script::new(sc.build());
    s.activate(NAME).pay().pass_all().pass_all().target(FOX);
    s.cast("Test Break Jewel")
        .target_object(id)
        .pay()
        .pass_all();
    assert!(s.st.harnessed.is_empty());
    s.pass_all();
    assert!(s.find(A, Battlefield, FOX).is_some());
}

#[test]
fn cr_707_2_copies_and_returned_objects_have_no_designation() {
    let mut sc = scene(STONE);
    let id = sc.card(A, Battlefield, NAME);
    sc.card(A, Graveyard, FOX);
    sc.cards(A, Hand, &["Test Copy Jewel", "Test Jewel Flicker"]);
    let mut s = Script::new(sc.build());
    s.activate(NAME).pay().pass_all();
    s.cast("Test Copy Jewel").target_object(id).pay().pass_all();
    let token = *s
        .st
        .zones
        .battlefield
        .iter()
        .find(|&&o| s.st.object(o).is_token)
        .unwrap();
    assert!(granted(&s, id));
    assert!(!granted(&s, token));
    s.cast("Test Jewel Flicker")
        .target_object(id)
        .pay()
        .pass_all();
    assert!(s.st.harnessed.is_empty());
    for &obj in &s.st.zones.battlefield {
        assert!(!granted(&s, obj));
    }
    s.pass_all();
    assert_eq!(s.kind(), ChoiceKind::Priority);
    assert!(s.st.stack.is_empty());
}
#[test]
fn cr_701_64a_exile_is_paid_before_resolution_and_an_absent_source_is_not_harnessed() {
    let mut sc = scene(&STONE.replace("Cost$ 0", "Cost$ T Exile<1/Creature>"));
    let id = sc.card(A, Battlefield, NAME);
    let fox = sc.card(A, Battlefield, FOX);
    sc.card(B, Battlefield, FOX);
    sc.card(A, Hand, "Test Break Jewel");
    let mut s = Script::new(sc.build());
    s.activate(NAME).pay();
    assert_eq!(s.kind(), ChoiceKind::ExilePermanents);
    assert_eq!(s.options(), [OptionDesc::Card { card: fox }]);
    s.respond(Response::Pick(vec![0]));
    assert!(s.find(A, Exile, FOX).is_some());
    assert!(s.st.object(id).tapped);
    s.cast("Test Break Jewel")
        .target_object(id)
        .pay()
        .pass_all()
        .pass_all();
    assert!(s.st.harnessed.is_empty());
    assert_eq!(s.count(|e| matches!(e, Event::Harnessed { .. })), 0);
}
#[test]
fn unsupported_attribute_or_intervening_check_stays_blocked() {
    for s in [
        STONE.replace("Harnessed", "Unknown"),
        STONE.replace("Defined$ Self", "Defined$ Targeted"),
        STONE.replace("NoResolvingCheck$ True", "NoResolvingCheck$ False"),
        STONE.replace("Card.Self+harnessed", "Card.Self+harnessed+untapped"),
        STONE.replace(
            "Attributes$ Harnessed",
            "Attributes$ Harnessed | Activate$ False",
        ),
    ] {
        assert!(!forge_test_blockers(&s).is_empty(), "{s}");
    }
}
