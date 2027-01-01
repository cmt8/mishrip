//! D-790. CR 110.2a, 400.7j, 707.9a. An upkeep return granted by a copy.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, layers::chars, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Tidal Reflection";
const COPY:&str="Name:Test Tidal Reflection
ManaCost:0
Types:Enchantment
K:Flash
K:ETBReplacement:Copy:Echo:Optional
SVar:Echo:DB$ Clone | Choices$ Enchantment.Other+YouCtrl | AddTriggers$ Tide | AddSVars$ Rise,Fall,Tide | SpellDescription$ Text.
SVar:Tide:Mode$ Phase | Phase$ Upkeep | TriggerZones$ Battlefield | ValidPlayer$ You | OptionalDecider$ You | IsPresent$ Card.Self | Execute$ Fall | TriggerDescription$ Text.
SVar:Fall:DB$ ChangeZone | Defined$ Self | Origin$ Battlefield | Destination$ Exile | SubAbility$ Rise
SVar:Rise:DB$ ChangeZone | Defined$ CorrectedSelf | Origin$ All | Destination$ Battlefield | GainControl$ True
Oracle:You may copy an enchantment with an additional ability that lets you exile this permanent, then return it to the battlefield under its owner's control.";
const ONE: &str = "Name:Test Calm Sea\nManaCost:1\nTypes:Enchantment\nOracle:";
const TWO: &str = "Name:Test Rough Sea\nManaCost:3\nTypes:Enchantment\nOracle:";
const TAKE: &str = "Name:Test Tide Theft\nManaCost:0\nTypes:Instant\nA:SP$ GainControl | ValidTgts$ Enchantment | SpellDescription$ Text.\nOracle:Text.";
const BOUNCE: &str = "Name:Test Tide Lift\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | ValidTgts$ Enchantment | Origin$ Battlefield | Destination$ Hand | SpellDescription$ Text.\nOracle:Text.";
fn setup() -> (Script, ObjectId, ObjectId, ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[COPY, ONE, TWO, TAKE, BOUNCE], &[]),
        790,
    );
    sc.turn(B, Step::End);
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    let one = sc.card(B, Battlefield, "Test Calm Sea");
    let two = sc.card(B, Battlefield, "Test Rough Sea");
    let other = sc.card(A, Battlefield, "Test Rough Sea");
    sc.cards(A, Hand, &["Test Tide Theft", "Test Tide Lift"]);
    let spell = sc.card(B, Hand, NAME);
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(spell)).join(" ");
    assert!(
        text.contains("your upkeep")
            && text.contains("you may exile")
            && text.contains("return it to the battlefield under its owner's control"),
        "{text}"
    );
    s.cast(NAME).pass_all();
    assert!(!s.options().contains(&OptionDesc::Card { card: other }));
    s.pick("copy", |_, o| *o == OptionDesc::Card { card: one });
    let id = s.find(B, Battlefield, NAME).unwrap();
    s.pass()
        .cast("Test Tide Theft")
        .target_object(id)
        .pass_all();
    assert_eq!(chars(&s.st, id).controller, A);
    s.pass_all();
    assert_eq!(s.st.turn.step, Step::Upkeep);
    assert_eq!(s.st.stack.len(), 1);
    assert_eq!(s.st.stack[0].controller, A);
    (s, id, two, other)
}
#[test]
fn a_stolen_copy_returns_to_its_owner_with_a_new_copy_choice() {
    let (mut s, id, two, other) = setup();
    s.pass_all();
    assert_eq!(s.kind(), ChoiceKind::MayAbility);
    assert_eq!(s.who(), A);
    s.pick("accept", |_, o| *o == OptionDesc::Accept);
    assert!(matches!(s.kind(), ChoiceKind::AsEnters { .. }));
    assert_eq!(s.who(), B);
    assert!(s.find(B, Exile, NAME).is_some());
    assert!(!s.options().contains(&OptionDesc::Card { card: other }));
    let mut copy = Script::new(load_json(&save_json(&s.st)).unwrap());
    for game in [&mut s, &mut copy] {
        game.pick("copy", |_, o| *o == OptionDesc::Card { card: two });
        let new = game.find(B, Battlefield, NAME).unwrap();
        assert_ne!(new, id);
        let c = chars(&game.st, new);
        assert_eq!(c.controller, B);
        assert_eq!(c.name, "Test Rough Sea");
    }
    assert_eq!(s.st.state_hash(), copy.st.state_hash());
}
#[test]
fn declining_leaves_the_object_in_place_and_removal_prevents_a_return() {
    let (mut s, id, ..) = setup();
    let removed = s.st.clone();
    s.pass_all()
        .pick("decline", |_, o| *o == OptionDesc::Decline);
    assert_eq!(chars(&s.st, id).name, "Test Calm Sea");
    let mut s = Script::new(removed);
    s.cast("Test Tide Lift")
        .target_object(id)
        .pass_all()
        .pass_all();
    assert_eq!(s.kind(), ChoiceKind::Priority);
    assert!(s.find(B, Hand, NAME).is_some());
}
#[test]
fn reject_other_zones_other_references_and_unspecified_control() {
    assert!(forge_test_blockers(COPY).is_empty());
    for bad in [
        COPY.replace("CorrectedSelf", "Self"),
        COPY.replace("Origin$ All", "Origin$ Graveyard"),
        COPY.replace("under its owner's control", "under your control"),
        COPY.replace("GainControl$ True", "GainControl$ True | Tapped$ True"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
