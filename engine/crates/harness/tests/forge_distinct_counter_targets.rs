//! D-1871. Distinct target slots with a separate mandatory counter amount each.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    Event, GameConfig, ObjectId, OptionDesc, PlayerId, stack::Target, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Thorn Wind";
const WIND: &str = "Name:Test Thorn Wind\nManaCost:0\nTypes:Sorcery\n\
A:SP$ PutCounter | ValidTgts$ Creature | TargetUnique$ True | CounterType$ M1M1 | CounterNum$ 3 | SubAbility$ More | SpellDescription$ Text.\n\
SVar:More:DB$ PutCounter | ValidTgts$ Creature | TargetUnique$ True | CounterType$ M1M1 | CounterNum$ 1 | SubAbility$ Last\n\
SVar:Last:DB$ PutCounter | ValidTgts$ Creature | TargetUnique$ True | CounterType$ M1M1 | CounterNum$ 2\nOracle:Text.";
const PAIR: &str = "Name:Test Thorn Wind\nManaCost:0\nTypes:Instant\n\
A:SP$ PutCounter | ValidTgts$ Creature | CounterType$ P1P1 | CounterNum$ 2 | SubAbility$ More | SpellDescription$ Text.\n\
SVar:More:DB$ PutCounter | ValidTgts$ Creature | TargetUnique$ True | CounterType$ P1P1 | CounterNum$ 2\nOracle:Text.";
const REMOVE: &str = "Name:Test Unravel\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const GUEST: &str = "Name:Test Quiet Elk\nManaCost:3\nTypes:Creature Elk\nPT:5/5\nOracle:";
fn scene(script: &str, n: usize) -> (Script, Vec<ObjectId>) {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[script, REMOVE, GUEST], &[]),
        1871,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 7);
    }
    let targets = (0..n)
        .map(|i| sc.card(if i == 0 { A } else { B }, Battlefield, "Test Quiet Elk"))
        .collect();
    sc.card(A, Hand, NAME);
    sc.cards(A, Hand, &["Test Unravel"; 3]);
    (Script::new(sc.build()), targets)
}
fn text(s: &Script) -> String {
    rules_text(s.st.card_def(s.find(A, Hand, NAME).unwrap())).join(" ")
}
#[test]
fn cr_115_3_the_entire_mandatory_group_must_be_available() {
    for (script, n) in [(PAIR, 2), (WIND, 3)] {
        for count in 0..=n {
            assert_eq!(scene(script, count).0.can_cast(NAME), count == n);
        }
    }
}
#[test]
fn cr_608_2b_removing_targets_never_shifts_the_announced_shares() {
    for removed in [0, 1, 2, 4, 5, 7] {
        let (mut s, ids) = scene(WIND, 3);
        let words = text(&s);
        assert!(
            words.contains("three -1/-1 counters on target creature")
                && words.contains("a -1/-1 counter on another target creature")
                && words.contains("two -1/-1 counters on a third target creature"),
            "{words}"
        );
        let order = [ids[2], ids[0], ids[1]];
        s.cast(NAME);
        for (i, &id) in order.iter().enumerate() {
            for (j, &other) in order.iter().enumerate() {
                assert_eq!(
                    s.has(|_, o| *o
                        == OptionDesc::Target {
                            target: Target::Object(other)
                        }),
                    j >= i
                );
            }
            s.target_object(id);
        }
        s.pay();
        for (i, &id) in order.iter().enumerate() {
            if removed & (1 << i) != 0 {
                s.cast("Test Unravel").target_object(id).pay().pass_all();
            }
        }
        s.pass_all();
        assert_eq!(
            s.count(|e| matches!(e, Event::Fizzled { .. })),
            usize::from(removed == 7)
        );
        for (i, &id) in order.iter().enumerate() {
            if removed & (1 << i) == 0 {
                assert_eq!(
                    s.st.object(id).counters_of(CounterKind::MinusOne),
                    [3, 1, 2][i]
                );
            }
        }
    }
}
#[test]
fn the_first_slot_need_not_repeat_the_unique_marker() {
    let (mut s, ids) = scene(PAIR, 2);
    let words = text(&s);
    assert!(
        words.contains("two +1/+1 counters on another target creature"),
        "{words}"
    );
    s.cast(NAME).target_object(ids[0]);
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        assert!(!g.has(|_, o| *o
            == OptionDesc::Target {
                target: Target::Object(ids[0])
            }));
        g.target_object(ids[1]).pay().pass_all();
        for &id in &ids {
            assert_eq!(g.st.object(id).counters_of(CounterKind::PlusOne), 2);
        }
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
#[test]
fn decline_mixed_filters_missing_uniqueness_and_unpriced_amounts() {
    assert!(forge_test_blockers(WIND).is_empty());
    for bad in [
        WIND.replacen("ValidTgts$ Creature", "ValidTgts$ Artifact", 1),
        WIND.replace("TargetUnique$ True", "TargetUnique$ False"),
        WIND.replacen("CounterType$ M1M1", "CounterType$ P1P1", 1),
        WIND.replace("CounterNum$ 1", "CounterNum$ 0"),
        WIND.replace("CounterNum$ 2", "CounterNum$ 2 | TargetMin$ 0"),
        WIND.replace("CounterNum$ 2", "CounterNum$ 2 | SubAbility$ More"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
