//! D-566. See docs/rules-notes/d566-graveyard-alternatives.md.
use card_model::describe::rules_text;
use engine_core::{
    Event, GameConfig, OptionDesc, PlayerId, stack::Target, testing::Scenario, turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const GATE: &str = "Test Paired Sanctuary";
const TAKE:&str="Name:Test Paired Sanctuary
ManaCost:no cost
Types:Land
A:AB$ ChangeZone | Cost$ T Sac<1/CARDNAME> | ValidTgts$ Creature.Fox+YouCtrl,Planeswalker.Ajani+YouCtrl | Origin$ Graveyard | Destination$ Hand | SpellDescription$ Text.
Oracle:{T}, Sacrifice this land: Return target Fox creature card or Ajani planeswalker card from your graveyard to your hand.";
const FOX: &str = "Test Sanctuary Fox";
const WALKER: &str = "Test Sanctuary Sage";
const HOUND: &str = "Test Sanctuary Hound";
fn scene() -> Scenario {
    let fox = "Name:Test Sanctuary Fox\nManaCost:1\nTypes:Creature Fox\nPT:2/1\nOracle:";
    let walker = "Name:Test Sanctuary Sage\nManaCost:4\nTypes:Legendary Planeswalker Ajani\nLoyalty:4\nA:AB$ GainLife | Cost$ AddCounter<1/LOYALTY> | Planeswalker$ True | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";
    let dog = "Name:Test Sanctuary Hound\nManaCost:1\nTypes:Creature Dog\nPT:2/1\nOracle:";
    let remove = "Name:Test Sanctuary Rite\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Graveyard | Destination$ Exile | ValidTgts$ Card | SpellDescription$ Text.\nOracle:Text.";
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[TAKE, fox, walker, dog, remove], &[]),
        566,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    sc.card(A, Battlefield, GATE);
    sc.card(A, Hand, "Test Sanctuary Rite");
    sc.card(A, Graveyard, HOUND);
    sc.cards(B, Graveyard, &[FOX, WALKER]);
    sc
}
#[test]
fn the_graveyard_is_shared_but_each_type_keeps_its_own_subtype() {
    let mut sc = scene();
    let fox = sc.card(A, Graveyard, FOX);
    let walker = sc.card(A, Graveyard, WALKER);
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(s.find(A, Battlefield, GATE).unwrap())).join(" ");
    assert!(
        text.contains("Fox creature card or Ajani planeswalker card from your graveyard"),
        "{text}"
    );
    s.activate(GATE);
    assert_eq!(
        s.options(),
        [fox, walker].map(|id| OptionDesc::Target {
            target: Target::Object(id)
        })
    );
    let save = save_json(&s.st);
    for (id, name) in [(fox, FOX), (walker, WALKER)] {
        let mut s = Script::new(load_json(&save).unwrap());
        s.target_object(id).pay().pass_all();
        assert!(s.find(A, Hand, name).is_some());
        assert!(s.find(A, Graveyard, GATE).is_some());
    }
}
#[test]
fn no_matching_card_prevents_activation_and_removal_makes_the_ability_fizzle() {
    let s = Script::new(scene().build());
    assert!(!s.has(|_, o| matches!(o, OptionDesc::ActivateAbility { .. })));
    let mut sc = scene();
    let fox = sc.card(A, Graveyard, FOX);
    let mut s = Script::new(sc.build());
    s.activate(GATE).target_object(fox).pay();
    s.cast("Test Sanctuary Rite")
        .target_object(fox)
        .pay()
        .pass_all()
        .pass_all();
    assert_eq!(s.count(|e| matches!(e, Event::Fizzled { .. })), 1);
    assert!(s.find(A, Hand, FOX).is_none());
}
#[test]
fn mixed_owners_and_source_relative_tests_stay_blocked() {
    for bad in [
        TAKE.replace("Ajani+YouCtrl", "Ajani+OppCtrl"),
        TAKE.replace("Ajani+YouCtrl", "Ajani+YouCtrl+Other"),
        TAKE.replace("Ajani+YouCtrl", "Ajani+YouCtrl+attacking"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
