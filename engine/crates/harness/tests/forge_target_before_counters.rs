//! D-935. CR 603.3d, 608.2b–c and 701.10e.
use card_model::{CounterKind::PlusOne, describe::rules_text};
use engine_core::{
    GameConfig, ObjectId, PlayerId, Response, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Ridge Keeper";
const KEEP: &str = "Name:Test Ridge Keeper\nManaCost:1\nTypes:Creature Rat\nPT:2/3\n\
 T:Mode$ ChangesZone | Destination$ Battlefield | ValidCard$ Land.YouCtrl | TriggerZones$ Battlefield | Execute$ Choose | TriggerDescription$ Text.\n\
 SVar:Choose:DB$ Pump | ValidTgts$ Creature.YouCtrl | SubAbility$ Add\n\
 SVar:Add:DB$ PutCounter | Defined$ Targeted | CounterType$ P1P1 | CounterNum$ 1 | ConditionCheckSVar$ N | ConditionSVarCompare$ NE2 | SubAbility$ Double\n\
 SVar:Double:DB$ MultiplyCounter | Defined$ Targeted | CounterType$ P1P1 | ConditionCheckSVar$ N | ConditionSVarCompare$ EQ2\n\
 SVar:N:Count$ResolvedThisTurn\nOracle:Whenever a land you control enters, put a +1/+1 counter on target creature you control. On the second resolution this turn, double the number of +1/+1 counters on it instead.";
const FOX: &str = "Name:Test Ridge Fox\nManaCost:0\nTypes:Creature Fox\nPT:1/3\nOracle:";
const LAND: &str = "Name:Test Ridge Trail\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Hand | Destination$ Battlefield | ChangeType$ Land | ChangeNum$ 1 | SpellDescription$ Text.\nOracle:You may put a land card from your hand onto the battlefield.";
const KILL: &str = "Name:Test Ridge Squall\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const STOP: &str = "Name:Test Ridge Wall\nManaCost:0\nTypes:Instant\nA:SP$ Counter | TargetType$ Triggered | ValidTgts$ Card | SpellDescription$ Text.\nOracle:Counter target triggered ability.";
fn scene() -> (Script, ObjectId, ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[KEEP, FOX, LAND, KILL, STOP], &[]),
        935,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    sc.turn(A, Step::PrecombatMain);
    sc.cards(A, Hand, &["Test Ridge Trail"; 5]);
    sc.cards(A, Hand, &["Forest"; 5]);
    sc.cards(A, Hand, &["Test Ridge Squall", "Test Ridge Wall"]);
    let keeper = sc.card(A, Battlefield, NAME);
    let fox = sc.card(A, Battlefield, "Test Ridge Fox");
    sc.card(B, Battlefield, "Test Ridge Fox");
    sc.counters(keeper, PlusOne, 2);
    (Script::new(sc.build()), keeper, fox)
}
fn land(s: &mut Script, id: ObjectId) {
    s.cast("Test Ridge Trail")
        .pay()
        .pass_all()
        .respond(Response::Pick(vec![0]));
    assert!(s.options().len() <= 2);
    s.target_object(id);
    assert_eq!(s.st.stack.len(), 1);
}
#[test]
fn exactly_the_second_resolution_doubles_the_current_counter_count() {
    let (mut s, keeper, fox) = scene();
    let text = rules_text(s.st.card_def(keeper)).join(" ");
    assert!(
        text.contains("resolved this turn") && text.contains("double"),
        "{text}"
    );
    for expected in [3, 6, 7] {
        land(&mut s, keeper);
        let mut restored = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut restored] {
            g.pass_all();
            assert_eq!(g.st.object(keeper).counters_of(PlusOne), expected);
            assert_eq!(g.st.object(fox).counters_of(PlusOne), 0);
        }
        assert_eq!(s.st.state_hash(), restored.st.state_hash());
    }
}
#[test]
fn a_countered_trigger_and_a_lost_target_do_not_count() {
    let (mut s, keeper, fox) = scene();
    land(&mut s, keeper);
    let trigger = s.st.stack[0].id;
    s.cast("Test Ridge Wall")
        .target_object(trigger)
        .pay()
        .pass_all();
    land(&mut s, fox);
    s.cast("Test Ridge Squall")
        .target_object(fox)
        .pay()
        .pass_all()
        .pass_all();
    assert!(s.st.resolved_this_turn.is_empty());
    for expected in [3, 6] {
        land(&mut s, keeper);
        s.pass_all();
        assert_eq!(s.st.object(keeper).counters_of(PlusOne), expected);
    }
}
#[test]
fn doubling_zero_still_counts_and_the_next_trigger_can_use_a_different_target() {
    let (mut s, keeper, fox) = scene();
    for (target, expected) in [(keeper, 3), (fox, 0), (keeper, 4)] {
        land(&mut s, target);
        s.pass_all();
        assert_eq!(s.st.object(target).counters_of(PlusOne), expected);
    }
}
#[test]
fn avoid_a_second_target_or_an_unknown_counter_comparison() {
    for bad in [
        KEEP.replace("Pump | ValidTgts", "Pump | TargetMax$ 2 | ValidTgts"),
        KEEP.replace(
            "PutCounter | Defined",
            "PutCounter | ValidTgts$ Creature | Defined",
        ),
        KEEP.replace("NE2", "NEfoo"),
        KEEP.replace("Defined$ Targeted", "Defined$ Mystery"),
        KEEP.replace("Count$ResolvedThisTurn", "Count$Unknown"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
