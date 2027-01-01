//! D-1837. A named die result or a roll exceeding combat damage.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, Response, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const GEAR:&str="Name:Test Jump Gear
ManaCost:1
Types:Artifact Equipment
K:Equip:1
T:Mode$ Attacks | ValidCard$ Card.EquippedBy | Execute$ Mark | TriggerDescription$ Text.
SVar:Mark:DB$ PutCounter | Defined$ TriggeredAttackerLKICopy | CounterType$ P1P1 | CounterNum$ 1
T:Mode$ DamageDealtOnce | CombatDamage$ True | ValidSource$ Creature.EquippedBy | Execute$ Try | TriggerZones$ Battlefield | TriggerDescription$ Text.
SVar:Try:DB$ RollDice | Sides$ 6 | ResultSVar$ Face | SubAbility$ More
SVar:More:DB$ MultiplyCounter | Defined$ TriggeredSourceLKICopy | CounterType$ P1P1 | ConditionCheckSVar$ Face | ConditionSVarCompare$ GTLimit
SVar:Limit:TriggerCount$DamageAmount/LimitMax.5
Oracle:If the result is greater than the damage dealt or the result is 6, double the number of +1/+1 counters on that creature.";
const CAT: &str = "Name:Test Spring Cat\nManaCost:1\nTypes:Creature Cat\nPT:2/3\nOracle:";
const BIG: &str = "Name:Test Tiger\nManaCost:4\nTypes:Creature Cat\nPT:8/8\nOracle:";
const BREAK: &str = "Name:Test Gear Crack\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Artifact | SpellDescription$ Text.\nOracle:Text.";
const FOG: &str = "Name:Test Gear Fog\nManaCost:0\nTypes:Instant\nA:SP$ Fog | SpellDescription$ Text.\nOracle:Text.";
fn attack(seed: u64, large: bool, fog: bool) -> (Script, ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[GEAR, CAT, BIG, BREAK, FOG], &[]),
        seed,
    );
    sc.turn(A, Step::BeginningOfCombat);
    for p in [A, B] {
        sc.library(p, "Forest", 5);
    }
    let gear = sc.card(A, Battlefield, "Test Jump Gear");
    let attacker = sc.card(
        A,
        Battlefield,
        if large {
            "Test Tiger"
        } else {
            "Test Spring Cat"
        },
    );
    sc.attach(gear, attacker);
    sc.cards(A, Hand, &["Test Gear Crack", "Test Gear Fog"]);
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(gear)).join(" ");
    assert!(
        text.contains("or the result is 6") && text.contains("double the number of +1/+1 counters"),
        "{text}"
    );
    if fog {
        s.cast("Test Gear Fog").pass_all();
    }
    s.pass_all().pick("attack", |_, o| {
        *o == OptionDesc::Attack {
            attacker,
            defender: B,
        }
    });
    for _ in 0..24 {
        if s.st.turn.step == Step::CombatDamage && s.kind() == ChoiceKind::Priority {
            break;
        }
        match s.kind() {
            ChoiceKind::Priority => s.pass(),
            ChoiceKind::DeclareBlockers => s.respond(Response::Pick(Vec::new())),
            other => panic!("{other:?}"),
        };
    }
    assert_eq!(s.st.turn.step, Step::CombatDamage);
    assert_eq!(s.st.object(attacker).counters_of(CounterKind::PlusOne), 1);
    (s, attacker)
}
fn face(s: &Script) -> u32 {
    let rolls: Vec<_> = s
        .events
        .iter()
        .filter_map(|event| {
            if let Event::DiceRolled {
                sides: 6, natural, ..
            } = event
            {
                Some(natural[0])
            } else {
                None
            }
        })
        .collect();
    assert_eq!(rolls.len(), 1);
    rolls[0]
}
#[test]
fn compare_the_result_to_the_actual_damage_with_a_named_exception() {
    for large in [false, true] {
        let damage = if large { 9 } else { 3 };
        let mut seen = [false; 6];
        for seed in 0..100 {
            let (mut s, attacker) = attack(seed, large, false);
            assert_eq!(s.st.player(B).life, 40 - damage as i32);
            s.pass_all();
            let result = face(&s);
            let succeeds = result > damage || result == 6;
            assert_eq!(
                s.st.object(attacker).counters_of(CounterKind::PlusOne),
                if succeeds { 2 } else { 1 },
                "{damage} vs {result}"
            );
            seen[(result - 1) as usize] = true;
            if seen.iter().all(|ok| *ok) {
                break;
            }
        }
        assert!(seen.iter().all(|ok| *ok));
    }
}
#[test]
fn removing_the_equipment_after_damage_does_not_change_the_dealer() {
    let (mut s, attacker) = attack(35, false, false);
    s.cast("Test Gear Crack")
        .target("Test Jump Gear")
        .pass_all();
    let mut restored = Script::new(load_json(&save_json(&s.st)).unwrap());
    let mark = s.events.len();
    for g in [&mut s, &mut restored] {
        g.pass_all();
        assert_eq!(
            g.st.object(attacker).counters_of(CounterKind::PlusOne),
            if face(g) > 3 { 2 } else { 1 }
        );
    }
    assert_eq!(&s.events[mark..], restored.events);
    assert_eq!(s.st.state_hash(), restored.st.state_hash());
}
#[test]
fn prevented_damage_does_not_prompt_a_roll() {
    let (mut s, attacker) = attack(5, false, true);
    s.pass_all();
    assert_eq!(s.st.player(B).life, 40);
    assert_eq!(s.count(|e| matches!(e, Event::DiceRolled { .. })), 0);
    assert_eq!(s.st.object(attacker).counters_of(CounterKind::PlusOne), 1);
}
#[test]
fn reject_mismatched_result_limit_or_damage_source() {
    for (from, to) in [
        ("LimitMax.5", "LimitMax.4"),
        ("the result is 6", "the result is 5"),
        ("ConditionCheckSVar$ Face", "ConditionCheckSVar$ Spare"),
        ("GTLimit", "GELimit"),
        ("DamageDealtOnce", "DamageDoneOnce"),
        ("TriggeredSourceLKICopy", "Self"),
        ("CombatDamage$ True", "CombatDamage$ False"),
    ] {
        assert!(
            !forge_test_blockers(&GEAR.replace(from, to)).is_empty(),
            "{from}"
        );
    }
}
