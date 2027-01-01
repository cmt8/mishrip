//! D-1725. Combat declarations use the live count. A conditional
//! draw checks after the preceding instruction, including replacements.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    GameConfig, ObjectId, OptionDesc, PlayerId, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Sundial Bear";
const BEAR:&str="Name:Test Sundial Bear
ManaCost:3
Types:Creature Bear
PT:2/4
S:Mode$ CantAttack,CantBlock | ValidCard$ Card.Self | CheckSVar$ Total | SVarCompare$ EQ1 | Description$ Text.
T:Mode$ Phase | Phase$ Main1 | ValidPlayer$ You | TriggerZones$ Battlefield | Execute$ Grow | TriggerDescription$ Text.
SVar:Grow:DB$ PutCounter | Defined$ Self | CounterType$ P1P1 | CounterNum$ 1 | SubAbility$ Cards
SVar:Cards:DB$ Draw | NumCards$ 2 | ConditionCheckSVar$ Total | ConditionSVarCompare$ EQ1
SVar:Total:Count$CardCounters.ALL/Mod.2
Oracle:Text.";
const CELL:&str="Name:Test Sundial Cell
ManaCost:3
Types:Enchantment
R:Event$ AddCounter | ActiveZones$ Battlefield | ValidCard$ Creature.YouCtrl+inZoneBattlefield | EffectOnly$ True | ValidCounterType$ P1P1 | ReplaceWith$ Extra | Description$ Text.
SVar:Extra:DB$ ReplaceCounter | ChooseCounter$ True | Amount$ N
SVar:N:ReplaceCount$CounterNum/Twice
Oracle:Text.";
const WOLF: &str = "Name:Test Sunset Wolf\nManaCost:3\nTypes:Creature Wolf\nPT:3/3\nOracle:";
const REMOVE: &str = "Name:Test Twilight\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
fn scene(text: &str, p: PlayerId, step: Step) -> (Scenario, ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[text, WOLF, CELL, REMOVE], &[]),
        1725,
    );
    sc.turn(A, step);
    for p in [A, B] {
        sc.library(p, "Island", 12);
    }
    let id = sc.card(p, Battlefield, NAME);
    (sc, id)
}
fn attacks(s: &Script, id: ObjectId) -> bool {
    s.has(|_, o| matches!(o,OptionDesc::Attack{attacker,..}if *attacker==id))
}
#[test]
fn both_combat_declarations_count_every_kind_and_zero_is_even() {
    for (charge, time, legal) in [
        (0, 0, true),
        (2, 0, true),
        (2, 1, false),
        (1, 1, true),
        (1, u32::MAX, true),
    ] {
        for p in [A, B] {
            let (mut sc, id) = scene(BEAR, p, Step::BeginningOfCombat);
            if charge != 0 {
                sc.counters(id, CounterKind::CHARGE, charge);
            }
            if time != 0 {
                sc.counters(id, CounterKind::TIME, time);
            }
            let wolf = sc.card(A, Battlefield, "Test Sunset Wolf");
            let mut s = Script::new(sc.build());
            let text = rules_text(s.st.card_def(id)).join(" ");
            assert!(
                text.contains("an even number of counters")
                    && text.contains("an odd number of counters"),
                "{text}"
            );
            s.pass_all();
            if p == A {
                assert_eq!(attacks(&s, id), legal);
            } else {
                s.pick(
                    "wolf",
                    |_, o| matches!(o,OptionDesc::Attack{attacker,..}if *attacker==wolf),
                )
                .pass_all();
                assert_eq!(
                    s.has(|_, o| matches!(o,OptionDesc::Block{blocker,..}if *blocker==id)),
                    legal
                );
            }
        }
    }
}
#[test]
fn draw_uses_the_result_including_counter_doubling_and_last_known_information() {
    for (prior, double, leave, draw) in [
        (0, false, false, true),
        (1, false, false, false),
        (0, true, false, false),
        (1, true, false, true),
        (1, false, true, true),
        (0, false, true, false),
        (u32::MAX, false, false, false),
    ] {
        let (mut sc, id) = scene(BEAR, A, Step::Upkeep);
        if prior != 0 {
            sc.counters(id, CounterKind::CHARGE, prior);
        }
        if double {
            sc.card(A, Battlefield, "Test Sundial Cell");
        }
        sc.card(A, Hand, "Test Twilight");
        let mut s = Script::new(sc.build());
        for _ in 0..3 {
            if s.st.turn.step == Step::PrecombatMain {
                break;
            }
            s.pass_all();
        }
        assert_eq!(s.st.turn.step, Step::PrecombatMain);
        if leave {
            s.cast("Test Twilight").target_object(id).pay().pass_all();
        }
        let before = s.st.zones.hands[A.index()].len();
        let mut resumed = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut resumed] {
            g.pass_all();
            if !leave {
                assert_eq!(
                    g.st.object(id).counters_of(CounterKind::PlusOne),
                    if double { 2 } else { 1 }
                );
            }
            assert_eq!(
                g.st.zones.hands[A.index()].len(),
                before + if draw { 2 } else { 0 },
                "{prior} {double} {leave}"
            );
        }
        assert_eq!(s.st.state_hash(), resumed.st.state_hash());
    }
}
#[test]
fn a_different_positive_divisor_can_apply_to_a_permanent_count() {
    for n in 0..=4 {
        let (mut sc, id) = scene(
            &BEAR.replace("CardCounters.ALL/Mod.2", "Valid Permanent/Mod.3"),
            A,
            Step::BeginningOfCombat,
        );
        for _ in 0..n {
            sc.card(B, Battlefield, "Island");
        }
        let mut s = Script::new(sc.build());
        s.pass_all();
        assert_eq!(attacks(&s, id), (n + 1) % 3 != 1);
    }
}
#[test]
fn reject_invalid_divisors_or_signed_operands() {
    for bad in [
        "CardCounters.ALL/Mod.0",
        "CardCounters.ALL/Mod.-2",
        "CardCounters.ALL/Mod.M",
        "CardCounters.ALL/Mod.2/Plus.1",
        "CardPower/Mod.2",
    ] {
        assert!(
            !forge_test_blockers(&BEAR.replace("CardCounters.ALL/Mod.2", bad)).is_empty(),
            "{bad}"
        );
    }
}
