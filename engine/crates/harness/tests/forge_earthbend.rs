//! D-299. CR 701.66, 603.7c and 400.7. Invented scripts.
use card_model::{CardType, CounterKind, Keyword};
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, Response, layers::chars, stack::Target,
    testing::Scenario, turn::Step, zones::Zone,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const GROW: &str = "Name:Test Valley Rise\nManaCost:0\nTypes:Instant\nA:SP$ Earthbend | Num$ 2 | SpellDescription$ Text.\nOracle:Earthbend 2.";
const BREAK: &str = "Name:Test Break\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const EXILE: &str = "Name:Test Expel\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Battlefield | Destination$ Exile | ValidTgts$ Permanent | SpellDescription$ Text.\nOracle:Text.";
const BOUNCE: &str = "Name:Test Evacuate\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Battlefield | Destination$ Hand | ValidTgts$ Permanent | SpellDescription$ Text.\nOracle:Text.";
const TAKE: &str = "Name:Test Seize\nManaCost:0\nTypes:Instant\nA:SP$ GainControl | ValidTgts$ Permanent | SpellDescription$ Text.\nOracle:Text.";
const BANISH: &str = "Name:Test Banish\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Graveyard | Destination$ Exile | ValidTgts$ Land | TgtZone$ Graveyard | SpellDescription$ Text.\nOracle:Text.";

const SCALE: &str = "Name:Test Fertile Ground\nManaCost:0\nTypes:Enchantment\n\
R:Event$ AddCounter | ActiveZones$ Battlefield | ValidCard$ Creature.YouCtrl+inZoneBattlefield | ValidCounterType$ P1P1 | ReplaceWith$ Bonus | Description$ Text.\n\
SVar:Bonus:DB$ ReplaceCounter | ChooseCounter$ True | Amount$ X\n\
SVar:X:ReplaceCount$CounterNum/Plus.1\nOracle:Text.";

fn scene(grow: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::free_for_all(2),
        forge_test_catalog(&[grow, BREAK, EXILE, BOUNCE, TAKE, BANISH, SCALE], &[]),
        299,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Island", 8);
    }
    sc.card(A, Zone::Hand, "Test Valley Rise");
    sc
}

#[test]
fn a_land_you_control_is_animated_before_counters_then_returns_tapped() {
    for (spell, zone) in [("Test Break", Zone::Graveyard), ("Test Expel", Zone::Exile)] {
        let mut sc = scene(GROW);
        let id = sc.card(A, Zone::Battlefield, "Forest");
        sc.card(B, Zone::Battlefield, "Forest");
        sc.card(A, Zone::Hand, spell);
        let mut s = Script::new(sc.build());
        s.cast("Test Valley Rise");
        assert_eq!(
            s.options(),
            &[OptionDesc::Target {
                target: Target::Object(id)
            }]
        );
        s.target_object(id).pass_all();
        let c = chars(&s.st, id);
        assert!(c.is(CardType::Land) && c.is(CardType::Creature) && c.has(Keyword::Haste));
        assert_eq!((c.power, c.toughness), (Some(2), Some(2)));
        assert_eq!(s.st.object(id).counters_of(CounterKind::PlusOne), 2);
        assert_eq!(s.st.delayed.len(), 1);
        let mut s = Script::new(load_json(&save_json(&s.st)).unwrap());
        s.cast(spell).target_object(id).pass_all();
        assert!(s.find(A, zone, "Forest").is_some());
        assert_eq!(s.st.stack.len(), 1);
        assert!(s.st.delayed.is_empty());
        s.pass_all();
        let now = s.find(A, Zone::Battlefield, "Forest").unwrap();
        assert_ne!(id, now);
        assert!(s.st.object(now).tapped);
        assert!(!chars(&s.st, now).is(CardType::Creature));
        assert_eq!(s.st.object(now).counters_of(CounterKind::PlusOne), 0);
    }
}

#[test]
fn a_response_can_move_the_card_out_of_the_graveyard() {
    let mut sc = scene(GROW);
    let id = sc.card(A, Zone::Battlefield, "Forest");
    sc.cards(A, Zone::Hand, &["Test Break", "Test Banish"]);
    let mut s = Script::new(sc.build());
    s.cast("Test Valley Rise").target_object(id).pass_all();
    s.cast("Test Break").target_object(id).pass_all();
    let card = s.find(A, Zone::Graveyard, "Forest").unwrap();
    s.cast("Test Banish")
        .target_object(card)
        .pass_all()
        .pass_all();
    assert!(s.find(A, Zone::Exile, "Forest").is_some());
    assert!(s.find(A, Zone::Battlefield, "Forest").is_none());
}

#[test]
fn returning_to_hand_expires_the_delayed_ability_without_triggering() {
    let mut sc = scene(GROW);
    let id = sc.card(A, Zone::Battlefield, "Forest");
    sc.card(A, Zone::Hand, "Test Evacuate");
    let mut s = Script::new(sc.build());
    s.cast("Test Valley Rise").target_object(id).pass_all();
    s.cast("Test Evacuate").target_object(id).pass_all();
    assert!(s.st.stack.is_empty());
    assert!(s.st.delayed.is_empty());
    assert!(s.find(A, Zone::Hand, "Forest").is_some());
}

#[test]
fn return_to_the_player_who_earthbent_a_borrowed_land() {
    let mut sc = scene(GROW);
    let id = sc.card(B, Zone::Battlefield, "Forest");
    sc.cards(A, Zone::Hand, &["Test Seize", "Test Break"]);
    let mut s = Script::new(sc.build());
    s.cast("Test Seize").target_object(id).pass_all();
    s.cast("Test Valley Rise").target_object(id).pass_all();
    s.cast("Test Break").target_object(id).pass_all().pass_all();
    let card = s.find(B, Zone::Battlefield, "Forest").unwrap();
    assert_eq!(s.st.object(card).controller, A);
    assert!(s.st.object(card).tapped);
}

#[test]
fn zero_toughness_waits_for_the_whole_instruction() {
    let mut sc = scene(
        &GROW
            .replace("Num$ 2", "Num$ 0")
            .replace("Earthbend 2.", "Earthbend 0."),
    );
    let id = sc.card(A, Zone::Battlefield, "Forest");
    let mut s = Script::new(sc.build());
    s.cast("Test Valley Rise").target_object(id).pass_all();
    assert_eq!(s.st.stack.len(), 1);
    assert!(s.find(A, Zone::Graveyard, "Forest").is_some());
    s.pass_all();
    assert!(s.find(A, Zone::Battlefield, "Forest").is_some());
}

#[test]
fn counter_replacements_see_a_creature_even_on_the_first_earthbend() {
    let mut sc = scene(GROW);
    let id = sc.card(A, Zone::Battlefield, "Forest");
    sc.card(A, Zone::Battlefield, "Test Fertile Ground");
    let mut s = Script::new(sc.build());
    s.cast("Test Valley Rise").target_object(id).pass_all();
    assert_eq!(s.st.object(id).counters_of(CounterKind::PlusOne), 3);
}

#[test]
fn a_second_earthbend_adds_an_independent_trigger_but_returns_the_card_once() {
    let mut sc = scene(GROW);
    let id = sc.card(A, Zone::Battlefield, "Forest");
    sc.cards(A, Zone::Hand, &["Test Valley Rise", "Test Break"]);
    let mut s = Script::new(sc.build());
    for _ in 0..2 {
        s.cast("Test Valley Rise").target_object(id).pass_all();
    }
    assert_eq!(s.st.object(id).counters_of(CounterKind::PlusOne), 4);
    assert_eq!(s.st.delayed.len(), 2);
    s.cast("Test Break").target_object(id).pass_all();
    assert!(s.st.delayed.is_empty());
    assert_eq!(s.kind(), ChoiceKind::OrderTriggers);
    s.respond(Response::Order(vec![1, 0]));
    assert_eq!(s.st.stack.len(), 2);
    s.pass_all();
    let first = s.find(A, Zone::Battlefield, "Forest").unwrap();
    s.pass_all();
    assert_eq!(s.find(A, Zone::Battlefield, "Forest"), Some(first));
}

#[test]
fn removing_the_only_target_in_response_cannot_schedule_a_return() {
    let mut sc = scene(GROW);
    let id = sc.card(A, Zone::Battlefield, "Forest");
    sc.card(A, Zone::Hand, "Test Expel");
    let mut s = Script::new(sc.build());
    s.cast("Test Valley Rise").target_object(id);
    s.cast("Test Expel").target_object(id).pass_all().pass_all();
    assert!(s.st.stack.is_empty() && s.st.delayed.is_empty());
    assert!(s.find(A, Zone::Exile, "Forest").is_some());
}

#[test]
fn require_a_known_count_and_only_the_implicit_target() {
    for bad in [
        GROW.replace("Num$ 2 | ", ""),
        GROW.replace("Num$ 2", "Num$ Unknown"),
        GROW.replace("Num$ 2", "Num$ 2 | ValidTgts$ Land.OppCtrl"),
        GROW.replace("Num$ 2", "Num$ 2 | TargetMax$ 2"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
