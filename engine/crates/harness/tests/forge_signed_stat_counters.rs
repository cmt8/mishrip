//! D-992. See docs/rules-notes/d992-signed-stat-counters.md.
use card_model::{
    ContinuousEffect::{SetPT, SwitchPT},
    CounterKind as C,
    describe::rules_text,
};
use engine_core::{
    GameConfig, ObjectId, OptionDesc, PlayerId,
    actions::{GameAction, execute},
    layers::chars,
    testing::Scenario,
    turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const WALL: &str = "Name:Test Shifting Wall\nManaCost:0\nTypes:Artifact Creature Wall\nPT:0/5\nK:Defender\n\
 T:Mode$ Blocks | ValidCard$ Card.Self | TriggerZones$ Battlefield | Execute$ Fade | TriggerDescription$ Text.\n\
 SVar:Fade:DB$ PutCounter | Defined$ Self | CounterType$ M0M1 | CounterNum$ 1\nOracle:Text.";
const HAWK: &str = "Name:Test Shifting Hawk\nManaCost:0\nTypes:Creature Bird\nPT:2/4\nK:etbCounter:P1P2:2\n\
 A:AB$ GainLife | Cost$ SubCounter<1/P1P2> | LifeAmount$ 3 | SpellDescription$ Text.\nOracle:Text.";
const STRIKE: &str = "Name:Test Shifting Strike\nManaCost:0\nTypes:Instant\nA:SP$ PutCounter | ValidTgts$ Creature | CounterType$ M2M1 | CounterNum$ 2 | SpellDescription$ Text.\nOracle:Text.";
const MORE: &str = "Name:Test Shifting Mist\nManaCost:0\nTypes:Instant\nA:SP$ Proliferate | SpellDescription$ Text.\nOracle:Text.";
fn game() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[WALL, HAWK, STRIKE, MORE], &[]),
        992,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 5);
    }
    sc.turn(A, Step::PrecombatMain);
    sc
}
fn stats(s: &Script, id: ObjectId) -> (i32, i32) {
    let c = chars(&s.st, id);
    (c.power.unwrap(), c.toughness.unwrap())
}
#[test]
fn a_block_trigger_changes_just_toughness() {
    let mut sc = game();
    sc.turn(A, Step::BeginningOfCombat);
    let bird = sc.card(A, Battlefield, "Test Shifting Hawk");
    let wall = sc.card(B, Battlefield, "Test Shifting Wall");
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(wall)).join(" ");
    assert!(text.contains("-0/-1 counter"), "{text}");
    s.pass_all()
        .pick(
            "attack",
            |_, o| matches!(o,OptionDesc::Attack{attacker,..}if *attacker==bird),
        )
        .pass_all();
    s.pick(
        "block",
        |_, o| matches!(o,OptionDesc::Block{attacker,..}if *attacker==bird),
    )
    .pass_all();
    assert_eq!(stats(&s, wall), (0, 4));
    assert_eq!(s.st.object(wall).counters_of(C::MinusOne), 0);
}
#[test]
fn entry_and_cost_use_one_counter_per_pair_and_the_save_preserves_them() {
    let mut sc = game();
    sc.cards(A, Hand, &["Test Shifting Hawk", "Test Shifting Strike"]);
    let mut s = Script::new(sc.build());
    s.cast("Test Shifting Hawk").pass_all();
    let bird = s.find(A, Battlefield, "Test Shifting Hawk").unwrap();
    assert_eq!(stats(&s, bird), (4, 8));
    s.activate("Test Shifting Hawk").pass_all();
    assert_eq!(stats(&s, bird), (3, 6));
    s.cast("Test Shifting Strike")
        .target_object(bird)
        .pass_all();
    assert_eq!(stats(&s, bird), (-1, 4));
    let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut replay] {
        g.activate("Test Shifting Hawk").pass_all();
        assert_eq!(stats(g, bird), (-2, 2));
        assert_eq!(g.st.player(A).life, 46);
        assert!(!g.has(|_, o| matches!(o,OptionDesc::ActivateAbility{source,..}if *source==bird)));
    }
    assert_eq!(s.st.state_hash(), replay.st.state_hash());
}
#[test]
fn cancellation_and_proliferation_distinguish_the_kind_from_its_effect() {
    let mut sc = game();
    let bird = sc.card(A, Battlefield, "Test Shifting Hawk");
    let big = C::stat(false, 2, 2).unwrap();
    sc.counters(bird, big, 1);
    sc.counters(bird, C::MinusOne, 3);
    sc.counters(bird, C::PlusOne, 1);
    sc.card(A, Hand, "Test Shifting Mist");
    let mut s = Script::new(sc.build());
    assert_eq!(s.st.object(bird).counters_of(C::PlusOne), 0);
    assert_eq!(s.st.object(bird).counters_of(C::MinusOne), 2);
    assert_eq!(s.st.object(bird).counters_of(big), 1);
    assert_eq!(stats(&s, bird), (2, 4));
    s.cast("Test Shifting Mist")
        .pass_all()
        .pick("bird", |_, o| *o == OptionDesc::Card { card: bird });
    assert_eq!(stats(&s, bird), (3, 5));
    assert_eq!(s.st.object(bird).counters_of(big), 2);
}
#[test]
fn add_after_setting_before_switching_and_also_on_creature_cards() {
    let mut sc = game();
    let bird = sc.card(A, Battlefield, "Test Shifting Hawk");
    let other = sc.card(A, Exile, "Test Shifting Hawk");
    for id in [bird, other] {
        sc.counters(id, C::stat(true, 0, 1).unwrap(), 2);
        sc.counters(id, C::stat(false, 1, 0).unwrap(), 3);
    }
    let mut s = Script::new(sc.build());
    let card = s.st.object(bird).card;
    execute(
        &mut s.st,
        GameAction::AddContinuous {
            source: bird,
            card,
            controller: A,
            affected: vec![bird],
            effects: vec![SetPT(4, 6), SwitchPT],
            until_end_of_turn: false,
        },
    );
    assert_eq!(stats(&s, bird), (4, 7));
    assert_eq!(stats(&s, other), (5, 2));
}
#[test]
fn contradictory_activation_timing_and_split_choices_remain_blocked() {
    let start = "Name:Test Shifting Bell\nManaCost:2\nTypes:Artifact\n";
    let put =
        "A:AB$ PutCounter | Cost$ T | ValidTgts$ Creature | CounterType$ P1P0 | CounterNum$ 1";
    let timing = format!(
        "{start}{put} | ActivationPhases$ Upkeep | PlayerTurn$ True\nOracle:Activate only during any upkeep."
    );
    assert!(!forge_test_blockers(&timing).is_empty());
    assert!(forge_test_blockers(&timing.replace("any upkeep", "your upkeep")).is_empty());
    let split = format!(
        "{start}{put}\n{}\nOracle:Put a +1/+0 counter or a +2/+2 counter on target creature.",
        put.replace("P1P0", "P2P2")
    );
    assert!(!forge_test_blockers(&split).is_empty());
    let test =
        "ConditionDefined$ Self | ConditionPresent$ Creature.powerGE2 | ConditionCompare$ EQ1";
    let repeated = format!(
        "{start}{put} | {test} | SubAbility$ Shrink\nSVar:Shrink:DB$ Pump | NumAtt$ -2 | Defined$ Self | {test}\nOracle:Text."
    );
    assert!(
        forge_test_blockers(&repeated)
            .iter()
            .any(|why| why == "activated:repeated condition across counter placement")
    );
}
#[test]
fn malformed_or_ambiguous_values_remain_blocked() {
    assert_eq!(C::stat(true, 1, 1), Some(C::MinusOne));
    assert_eq!(C::stat(false, 1, 1), Some(C::PlusOne));
    for bad in ["M0M0", "M0P1", "P01P1", "P1P1P1", "P1P256", "PXP1"] {
        assert!(
            !forge_test_blockers(&WALL.replace("M0M1", bad)).is_empty(),
            "{bad}"
        );
    }
}
