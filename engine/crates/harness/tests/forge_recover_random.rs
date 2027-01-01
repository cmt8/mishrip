//! D-1385. See docs/rules-notes/d1385-recover-random.md.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, GameConfig, PlayerId, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Mist Wheel";
const WHEEL: &str = "Name:Test Mist Wheel\nManaCost:1\nTypes:Enchantment\n\
T:Mode$ Phase | Phase$ Upkeep | ValidPlayer$ You | Execute$ Pick | TriggerZones$ Battlefield | TriggerDescription$ Text.\n\
SVar:Pick:DB$ ChooseCard | ChoiceZone$ Graveyard | AtRandom$ True | Choices$ Card.YouOwn | SubAbility$ Raise\n\
SVar:Raise:DB$ ChangeZone | Origin$ Graveyard | Destination$ Battlefield | Defined$ ChosenCard | ConditionDefined$ ChosenCard | ConditionPresent$ Creature | ConditionCompare$ GE1 | SubAbility$ Take\n\
SVar:Take:DB$ ChangeZone | Origin$ Graveyard | Destination$ Hand | Defined$ ChosenCard | ConditionDefined$ ChosenCard | ConditionPresent$ Creature | ConditionCompare$ EQ0\n\
Oracle:At your upkeep, pick a card at random from your graveyard. Put a creature onto the battlefield or another card into your hand.";
const BEAR: &str = "Name:Test Mist Bear\nManaCost:1\nTypes:Creature Bear\nPT:1/2\nOracle:";
const SEAL: &str = "Name:Test Mist Seal\nManaCost:1\nTypes:Artifact\n\
R:Event$ Moved | ActiveZones$ Battlefield | Origin$ Graveyard,Library | Destination$ Battlefield | ValidLKI$ Creature.Other | Prevent$ True | Layer$ CantHappen | Description$ Text.\n\
S:Mode$ CantBeCast | Origin$ Graveyard,Library | Description$ Text.\nOracle:Text.";
const EXILE: &str = "Name:Test Mist Wind\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Graveyard | Destination$ Exile | ValidTgts$ Card | SpellDescription$ Text.\nOracle:Text.";
fn scene(seed: u64) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[WHEEL, BEAR, SEAL, EXILE], &[]),
        seed,
    );
    sc.turn(B, Step::End);
    for p in [A, B] {
        sc.library(p, "Forest", 6);
    }
    sc.card(A, Battlefield, NAME);
    sc.card(B, Graveyard, "Test Mist Bear");
    sc
}
fn upkeep(sc: Scenario) -> Script {
    let mut s = Script::new(sc.build());
    s.pass_all();
    assert_eq!(s.st.turn.step, Step::Upkeep);
    assert_eq!(s.st.turn.active, A);
    assert_eq!(s.st.stack.len(), 1);
    s
}
#[test]
fn choose_from_the_whole_graveyard_and_replay_both_destinations() {
    let mut seen = [false; 2];
    for seed in 0..12 {
        let mut sc = scene(seed);
        sc.cards(A, Graveyard, &["Test Mist Bear", "Island"]);
        let mut s = upkeep(sc);
        let text = rules_text(s.st.card_def(s.find(A, Battlefield, NAME).unwrap())).join(" ");
        assert!(
            text.contains("at random") && text.contains("Otherwise"),
            "{text}"
        );
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut saved] {
            g.pass_all();
            assert_eq!(g.kind(), ChoiceKind::Priority);
            let creature = g.find(A, Battlefield, "Test Mist Bear").is_some();
            let land = g.find(A, Hand, "Island").is_some();
            assert_ne!(creature, land);
            assert_eq!(g.st.zones.graveyards[A.index()].len(), 1);
            assert!(g.find(B, Graveyard, "Test Mist Bear").is_some());
            seen[usize::from(creature)] = true;
        }
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
    }
    assert_eq!(seen, [true, true]);
}
#[test]
fn prohibited_entry_does_not_send_the_creature_to_hand() {
    let mut sc = scene(3);
    sc.card(B, Battlefield, "Test Mist Seal");
    let id = sc.card(A, Graveyard, "Test Mist Bear");
    let mut s = upkeep(sc);
    s.pass_all();
    assert_eq!(s.st.object(id).zone, Graveyard);
    assert!(s.st.zones.hands[A.index()].is_empty());
}
#[test]
fn check_graveyard_on_resolution_and_skip_an_empty_one() {
    let mut sc = scene(9);
    let id = sc.card(A, Graveyard, "Test Mist Bear");
    sc.card(B, Hand, "Test Mist Wind");
    let mut s = upkeep(sc);
    s.pass()
        .cast("Test Mist Wind")
        .target_object(id)
        .pay()
        .pass_all()
        .pass_all();
    assert!(s.find(A, Exile, "Test Mist Bear").is_some());
    assert!(s.st.zones.hands[A.index()].is_empty());
    assert!(s.st.stack.is_empty());
}
#[test]
fn reject_changed_selection_or_noncomplementary_conditions() {
    for bad in [
        WHEEL.replace("AtRandom$ True", "AtRandom$ False"),
        WHEEL.replace("at random", "by name"),
        WHEEL.replace("Card.YouOwn", "Card"),
        WHEEL.replace("EQ0", "GT0"),
        WHEEL.replace("GE1", "GE2"),
        WHEEL.replace("ConditionDefined$ ChosenCard", "ConditionDefined$ Self"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
