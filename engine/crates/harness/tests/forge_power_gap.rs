//! D-1556. Signed powers and the source of a granted attack trigger.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    GameConfig, ObjectId, OptionDesc, PlayerId, stack::Target, testing::Scenario, turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const GEAR:&str="Name:Test Bronze Rope
ManaCost:2
Types:Artifact Equipment
K:Equip:1
S:Mode$ Continuous | AffectedDefined$ Equipped | Affected$ Creature | AddTrigger$ Chase | Description$ Text.
SVar:Chase:Mode$ Attacks | ValidCard$ Card.Self | TriggerZones$ Battlefield | Execute$ Halt | TriggerDescription$ Text.
SVar:Halt:DB$ Tap | ValidTgts$ Creature.ControlledBy TriggeredDefendingPlayer | SubAbility$ Grow
SVar:Grow:DB$ PutCounter | CounterType$ P1P1 | CounterNum$ Gap
SVar:Them:ParentTargeted$CardPower
SVar:Me:Count$CardPower
SVar:Gap:SVar$Them/Minus.Me
Oracle:Equip {1}";
const FOX: &str = "Name:Test Bronze Fox\nManaCost:1\nTypes:Creature Fox\nPT:2/3\nOracle:";
const OX: &str = "Name:Test Bronze Ox\nManaCost:5\nTypes:Creature Ox\nPT:5/5\nOracle:";
const SHRINK: &str = "Name:Test Bronze Mist\nManaCost:0\nTypes:Instant\nA:SP$ Pump | ValidTgts$ Creature | NumAtt$ -4 | NumDef$ 0\nOracle:Text.";
const CUT: &str = "Name:Test Bronze Cut\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Permanent\nOracle:Text.";

fn scene(ox_power: u32, tapped: bool) -> (Script, ObjectId, ObjectId, ObjectId) {
    let ox = OX.replace("5/5", &format!("{ox_power}/5"));
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[GEAR, FOX, &ox, SHRINK, CUT], &[]),
        1556,
    );
    for p in [A, B, C] {
        sc.library(p, "Forest", 7);
    }
    sc.turn(A, Step::BeginningOfCombat);
    let attacker = sc.card(A, Battlefield, "Test Bronze Fox");
    let gear = sc.card(A, Battlefield, "Test Bronze Rope");
    sc.attach(gear, attacker);
    let target = sc.card(B, Battlefield, "Test Bronze Ox");
    if tapped {
        sc.tapped(target);
    }
    sc.card(C, Battlefield, "Test Bronze Ox");
    sc.cards(A, Hand, &["Test Bronze Mist", "Test Bronze Cut"]);
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(gear)).join(" ");
    assert!(
        text.contains("power exceeds this creature's power"),
        "{text}"
    );
    s.pass_all().pick("attack", |_, o| {
        *o == OptionDesc::Attack {
            attacker,
            defender: B,
        }
    });
    assert_eq!(
        s.options(),
        [OptionDesc::Target {
            target: Target::Object(target)
        }]
    );
    s.target_object(target);
    (s, attacker, target, gear)
}
#[test]
fn use_only_the_positive_difference_even_if_the_defender_is_already_tapped() {
    for (power, tapped, expected) in [(1, false, 0), (2, false, 0), (5, false, 3), (5, true, 3)] {
        let (mut s, attacker, target, gear) = scene(power, tapped);
        s.pass_all();
        assert!(s.st.object(target).tapped);
        assert_eq!(
            s.st.object(attacker).counters_of(CounterKind::PlusOne),
            expected
        );
        assert_eq!(s.st.object(gear).counters_of(CounterKind::PlusOne), 0);
    }
}
#[test]
fn subtract_signed_current_power_even_after_the_grant_ends() {
    let (mut s, attacker, target, gear) = scene(5, false);
    s.cast("Test Bronze Mist")
        .target_object(attacker)
        .pass_all();
    s.cast("Test Bronze Cut").target_object(gear).pass_all();
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.pass_all();
        assert!(g.st.object(target).tapped);
        assert_eq!(g.st.object(attacker).counters_of(CounterKind::PlusOne), 7);
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
#[test]
fn illegal_target_prevents_tap_and_counters() {
    let (mut s, attacker, target, _) = scene(5, false);
    s.cast("Test Bronze Cut")
        .target_object(target)
        .pass_all()
        .pass_all();
    assert_eq!(s.st.object(attacker).counters_of(CounterKind::PlusOne), 0);
}
#[test]
fn require_both_bound_power_operands_and_the_tap() {
    for bad in [
        GEAR.replace("ParentTargeted$CardPower", "ParentTargeted$CardToughness"),
        GEAR.replace("Count$CardPower", "Count$CardToughness"),
        GEAR.replace("DB$ Tap", "DB$ Untap"),
        GEAR.replace("Creature.ControlledBy", "Artifact.ControlledBy"),
        GEAR.replace("Minus.Me", "Minus.Unbound"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
