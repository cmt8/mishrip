//! D-1137. CR 605.3b, 603.2c, 706.2. A roll made while tapping for mana.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, PlayerId, mana::ManaType::Green, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const WHEEL: &str = "Name:Test Risk Wheel\nManaCost:4\nTypes:Artifact\n\
T:Mode$ RolledDieOnce | TriggerZones$ Battlefield | ValidPlayer$ You | Execute$ Mark | TriggerDescription$ Text.\n\
SVar:Mark:DB$ PutCounter | CounterType$ CHARGE | CounterNum$ Sum\n\
SVar:Sum:TriggerCount$Result\n\
A:AB$ Mana | Cost$ T | Produced$ Any | SubAbility$ Roll | SpellDescription$ Text.\n\
SVar:Roll:DB$ RollDice | Sides$ 12\nOracle:Text.";
const CUB: &str = "Name:Test Spruce Cub\nManaCost:G\nTypes:Creature Bear\nPT:1/2\nOracle:";
const BATCH: &str = "Name:Test Little Match\nManaCost:0\nTypes:Instant\n\
A:SP$ RollDice | Sides$ 1 | Amount$ 2 | Modifier$ 2 | SpellDescription$ Text.\nOracle:Text.";
fn setup() -> (Script, ObjectId, ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(&[WHEEL, CUB, BATCH], &[]),
        1137,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 10);
    }
    let id = sc.card(A, Battlefield, "Test Risk Wheel");
    let other = sc.card(B, Battlefield, "Test Risk Wheel");
    sc.cards(A, Hand, &["Test Spruce Cub", "Test Little Match"]);
    sc.turn(A, Step::PrecombatMain);
    (Script::new(sc.build()), id, other)
}
fn charges(s: &Script, id: ObjectId) -> u32 {
    s.st.object(id).counters_of(CounterKind::CHARGE)
}
#[test]
fn a_roll_while_paying_runs_immediately_and_the_trigger_waits_above_the_spell() {
    let (mut s, id, other) = setup();
    let words = rules_text(s.st.card_def(id)).join(" ");
    assert!(words.contains("one or more dice, put a number of charge counters on this artifact equal to the result."),"{words}");
    assert!(words.contains("Roll a d12."), "{words}");
    s.cast("Test Spruce Cub");
    let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
    let start = s.events.len();
    for g in [&mut s, &mut replay] {
        g.tap("Test Risk Wheel", Green);
        assert_eq!(g.kind(), ChoiceKind::Priority);
        assert_eq!(g.st.stack.len(), 2);
        assert_eq!(charges(g, id), 0);
        assert!(g.st.object(id).tapped);
    }
    assert_eq!(&s.events[start..], &replay.events);
    assert_eq!(s.st.state_hash(), replay.st.state_hash());
    let faces = s
        .events
        .iter()
        .filter_map(|e| match e {
            Event::DiceRolled {
                player: A,
                sides: 12,
                natural,
                modifier: 0,
            } => Some(natural[0]),
            _ => None,
        })
        .collect::<Vec<_>>();
    assert_eq!(faces.len(), 1);
    let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut replay] {
        g.pass_all();
        assert_eq!(charges(g, id), faces[0]);
        assert_eq!(charges(g, other), 0);
        assert_eq!(g.st.stack.len(), 1);
        g.pass_all();
        assert!(g.find(A, Battlefield, "Test Spruce Cub").is_some());
    }
    assert_eq!(s.st.state_hash(), replay.st.state_hash());
}
#[test]
fn manual_activation_puts_only_the_trigger_onto_the_stack() {
    let (mut s, id, _) = setup();
    s.tap("Test Risk Wheel", Green);
    assert_eq!(s.st.stack.len(), 1);
    assert_eq!(charges(&s, id), 0);
    s.pass_all();
    assert!((1..=12).contains(&charges(&s, id)));
    s.cast("Test Spruce Cub").pay().pass_all();
    assert_eq!(s.count(|e| matches!(e, Event::DiceRolled { .. })), 1);
}
#[test]
fn one_batch_uses_all_modified_faces_in_a_single_trigger() {
    let (mut s, id, other) = setup();
    s.cast("Test Little Match").pay().pass_all();
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all();
    assert_eq!(charges(&s, id), 6);
    assert_eq!(charges(&s, other), 0);
}
#[test]
fn reject_extra_roll_instructions_or_qualifiers() {
    for bad in [
        WHEEL.replace("Sides$ 12", "Sides$ 0"),
        WHEEL.replace("Sides$ 12", "Sides$ 12 | Amount$ 2"),
        WHEEL.replace("Sides$ 12", "Sides$ 12 | Modifier$ 1"),
        WHEEL.replace(
            "Sides$ 12",
            "Sides$ 12 | SubAbility$ More\nSVar:More:DB$ Draw | NumCards$ 1",
        ),
        WHEEL.replace("Cost$ T", "Cost$ T PayLife<1>"),
        WHEEL.replace("ValidPlayer$ You", "ValidPlayer$ You | ValidSides$ 12"),
        WHEEL.replace("TriggerCount$Result", "TriggerCount$NaturalResult"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
