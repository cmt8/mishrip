//! D-978. See docs/rules-notes/d978-linked-stats.md.
use card_model::{AbilityDef, CardType, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, Response, layers::chars, stack::Target,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Desert Cart";
const CART: &str = "Name:Test Desert Cart\nManaCost:3\nTypes:Artifact Vehicle\nPT:*/*\n\
 A:AB$ ChangeZone | Cost$ T | Origin$ Graveyard | Destination$ Exile | ValidTgts$ Card | TargetsWithSameController$ True | TargetMax$ 2 | TargetMin$ 0 | SpellDescription$ Text.\n\
 S:Mode$ Continuous | SetPower$ N | SetToughness$ N | CharacteristicDefining$ True | Description$ Text.\n\
 SVar:N:Count$ValidExile Card.ExiledWithSource\nK:Crew:2\nOracle:Text.\\nCrew 2";
const PILOT: &str = "Name:Test Desert Guide\nManaCost:1\nTypes:Creature Human\nPT:2/1\nOracle:";
const EXILE: &str = "Name:Test Dust Wind\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Graveyard | Destination$ Exile | ValidTgts$ Card\nOracle:Text.";
const WAKE: &str = "Name:Test Desert Wind\nManaCost:0\nTypes:Instant\nA:SP$ Untap | ValidTgts$ Artifact\nOracle:Text.";
const BOUNCE: &str = "Name:Test Sand Blast\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Battlefield | Destination$ Hand | ValidTgts$ Artifact\nOracle:Text.";

fn scene(cart: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[cart, PILOT, EXILE, BOUNCE, WAKE], &[]),
        978,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    sc.turn(A, Step::PrecombatMain);
    sc.card(A, Battlefield, "Test Desert Guide");
    sc
}
fn activate(s: &mut Script, id: ObjectId, tap: bool) {
    s.pick("cart activation", |s,o| matches!(o,OptionDesc::ActivateAbility{source,ability} if *source==id && matches!(s.st.catalog.ability(*ability),AbilityDef::Activated{cost,..} if cost.tap==tap)));
}
fn crew(s: &mut Script, id: ObjectId) {
    activate(s, id, false);
    assert_eq!(s.kind(), ChoiceKind::TapForCost);
    s.pick(
        "pilot",
        |s, o| matches!(o,OptionDesc::Card{card} if s.name(*card)=="Test Desert Guide"),
    );
    if s.kind() == ChoiceKind::TapForCost {
        s.pick("stop", |_, o| *o == OptionDesc::Decline);
    }
    s.pass_all();
}
#[test]
fn cr_115_3_choose_distinct_targets_from_one_graveyard_and_recheck_individually() {
    let mut sc = scene(CART);
    let cart = sc.card(A, Battlefield, NAME);
    let first = sc.card(B, Graveyard, "Plains");
    let second = sc.card(B, Graveyard, "Mountain");
    sc.card(A, Graveyard, "Island");
    sc.card(A, Exile, "Swamp");
    sc.card(B, Hand, "Test Dust Wind");
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(cart)).join(" ");
    assert!(
        text.contains("from a single graveyard")
            && text.contains("power and toughness")
            && text.contains("number of cards exiled with it"),
        "{text}"
    );
    activate(&mut s, cart, true);
    assert_eq!(s.options().len(), 3);
    s.target_object(first);
    assert_eq!(
        s.options(),
        [OptionDesc::Target {
            target: Target::Object(second)
        }]
    );
    s.target_object(second)
        .pay()
        .pass()
        .cast("Test Dust Wind")
        .target_object(first)
        .pass_all()
        .pass_all();
    assert_eq!(s.st.zones.exile.len(), 3);
    assert_eq!(chars(&s.st, cart).power, None);
    let mut loaded = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut loaded] {
        crew(g, cart);
        let c = chars(&g.st, cart);
        assert!(c.is(CardType::Creature));
        assert_eq!((c.power, c.toughness), (Some(1), Some(1)));
    }
    assert_eq!(s.st.state_hash(), loaded.st.state_hash());
}
#[test]
fn cr_607_2a_and_604_3_independent_objects_and_new_zone_have_separate_counts() {
    let mut sc = scene(CART);
    let cart = sc.card(A, Battlefield, NAME);
    let other = sc.card(A, Battlefield, NAME);
    sc.cards(A, Graveyard, &["Forest", "Plains"]);
    sc.card(A, Hand, "Test Sand Blast");
    let mut s = Script::new(sc.build());
    activate(&mut s, other, true);
    s.respond(Response::Pick(Vec::new())).pay().pass_all();
    assert!(s.st.object(other).tapped);
    assert!(s.st.zones.exile.is_empty());
    activate(&mut s, cart, true);
    s.target("Forest").target("Plains").pay().pass_all();
    crew(&mut s, cart);
    let c = chars(&s.st, cart);
    assert_eq!((c.power, c.toughness), (Some(2), Some(2)));
    s.cast("Test Sand Blast").target_object(cart).pass_all();
    let c = chars(&s.st, s.find(A, Hand, NAME).unwrap());
    assert_eq!((c.power, c.toughness), (Some(0), Some(0)));
    assert_eq!(s.st.zones.exile.len(), 2);
}
#[test]
fn cr_613_4a_count_each_activation_and_update_an_already_crewed_vehicle() {
    let mut sc = scene(CART);
    let cart = sc.card(A, Battlefield, NAME);
    sc.card(A, Hand, "Test Desert Wind");
    sc.cards(A, Graveyard, &["Forest", "Plains"]);
    sc.cards(B, Graveyard, &["Island", "Swamp"]);
    let mut s = Script::new(sc.build());
    activate(&mut s, cart, true);
    s.target("Forest").target("Plains").pay().pass_all();
    crew(&mut s, cart);
    assert_eq!(chars(&s.st, cart).power, Some(2));
    s.cast("Test Desert Wind").target_object(cart).pass_all();
    activate(&mut s, cart, true);
    s.target("Island").target("Swamp").pay().pass_all();
    assert_eq!(chars(&s.st, cart).power, Some(4));
    assert_eq!(
        engine_core::layers::count_amount(&s.st, &card_model::Amount::LinkedCardCount, cart, A),
        4
    );
}
#[test]
fn cr_208_3_an_empty_vehicle_dies_only_after_becoming_a_creature() {
    let mut sc = scene(CART);
    let cart = sc.card(A, Battlefield, NAME);
    let mut s = Script::new(sc.build());
    crew(&mut s, cart);
    assert!(s.find(A, Graveyard, NAME).is_some());
}
#[test]
fn reject_unknown_filters_and_unlinked_stats() {
    for bad in [
        CART.replace(
            "TargetsWithSameController$ True",
            "TargetsWithSameController$ False",
        ),
        CART.replace("Card.ExiledWithSource", "Creature.ExiledWithSource"),
        CART.replace("TargetMax$ 2", "TargetMax$ 1"),
        CART.replace("Destination$ Exile", "Destination$ Hand"),
        CART.replace("SetToughness$ N", "SetToughness$ 3"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
