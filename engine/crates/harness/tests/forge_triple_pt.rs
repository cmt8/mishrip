//! D-1192. See docs/rules-notes/d1192-triple-pt.md.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    GameConfig, ObjectId, OptionDesc, PlayerId, layers::chars, testing::Scenario, turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const SCALE:&str="Name:Test Bloom
ManaCost:G
Types:Instant
K:Tiered
A:SP$ Charm | Choices$ Sprout,Leaf,Flower
SVar:Sprout:DB$ Pump | PrecostDesc$ Sprout | ModeCost$ 0 | ValidTgts$ Creature | NumAtt$ +1 | NumDef$ +1 | SpellDescription$ Text.
SVar:Leaf:DB$ Pump | PrecostDesc$ Leaf | ModeCost$ 1 | ValidTgts$ Creature | NumAtt$ Double | NumDef$ Double | SpellDescription$ Text.
SVar:Flower:DB$ Pump | PrecostDesc$ Flower | ModeCost$ 2 G | ValidTgts$ Creature | NumAtt$ Triple | NumDef$ Triple | SpellDescription$ Text.
Oracle:Tiered (Choose one additional cost.)";
const ROOT: &str = "Name:Test Tubers\nManaCost:1\nTypes:Creature Plant\nPT:2/3\nOracle:";
const GROW: &str = "Name:Test Soak\nManaCost:0\nTypes:Instant\nA:SP$ PutCounter | ValidTgts$ Creature | CounterType$ P1P1 | CounterNum$ 1 | SpellDescription$ Text.\nOracle:Text.";
const SINGLE: &str = "Name:Test Shoot\nManaCost:0\nTypes:Instant\nA:SP$ Pump | ValidTgts$ Creature | NumAtt$ Triple | SpellDescription$ Text.\nOracle:Text.";
const REDUCE: &str = "Name:Test Shadow\nManaCost:0\nTypes:Instant\nA:SP$ Pump | ValidTgts$ Creature | NumAtt$ -4 | SpellDescription$ Text.\nOracle:Text.";
fn setup(lands: usize, single: &str, change: &str) -> (Scenario, ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(&[SCALE, ROOT, GROW, single, change], &[]),
        1192,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    for _ in 0..lands {
        sc.card(A, Battlefield, "Forest");
    }
    sc.cards(
        A,
        Hand,
        &["Test Bloom", "Test Soak", "Test Shoot", "Test Shadow"],
    );
    let id = sc.card(B, Battlefield, "Test Tubers");
    (sc, id)
}
fn pt(s: &Script, id: ObjectId) -> (i32, i32) {
    let c = chars(&s.st, id);
    (c.power.unwrap(), c.toughness.unwrap())
}
#[test]
fn tiered_tripling_locks_in_current_stats_only_for_that_turn() {
    for lands in [3, 4] {
        let (mut sc, id) = setup(lands, SINGLE, REDUCE);
        sc.counters(id, CounterKind::PlusOne, 1);
        let mut s = Script::new(sc.build());
        let text = rules_text(s.st.card_def(s.find(A, Hand, "Test Bloom").unwrap())).join(" ");
        assert!(
            text.contains("Triple the power and toughness of target creature")
                && text.contains("{2}{G}"),
            "{text}"
        );
        s.cast("Test Bloom");
        let flower =
            |_: &Script, o: &OptionDesc| matches!(o,OptionDesc::Spree{modes,..} if modes==&[2]);
        assert_eq!(s.has(flower), lands == 4);
        if lands < 4 {
            continue;
        }
        s.pick("flower", flower).target_object(id).pay().pass_all();
        assert_eq!(pt(&s, id), (9, 12));
        let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut replay] {
            g.cast("Test Soak").target_object(id).pass_all();
            assert_eq!(pt(g, id), (10, 13));
            for _ in 0..14 {
                if g.who() == B {
                    break;
                }
                g.pass_all();
            }
            assert_eq!(g.who(), B);
            assert_eq!(pt(g, id), (4, 5));
        }
        assert_eq!(s.st.state_hash(), replay.st.state_hash());
    }
}
#[test]
fn signed_power_and_toughness_are_independent_and_additions_saturate() {
    for (single, change, expect) in [
        (SINGLE.to_owned(), REDUCE.to_owned(), (-6, 3)),
        (
            SINGLE.replace("NumAtt", "NumDef"),
            REDUCE.to_owned(),
            (-2, 9),
        ),
        (
            SINGLE.to_owned(),
            REDUCE.replace("-4", "+1500000000"),
            (i32::MAX, 3),
        ),
    ] {
        let (sc, id) = setup(0, &single, &change);
        let mut s = Script::new(sc.build());
        for name in ["Test Shadow", "Test Shoot"] {
            s.cast(name).target_object(id).pass_all();
        }
        assert_eq!(pt(&s, id), expect);
    }
}
#[test]
fn mixed_and_unsupported_multipliers_stay_blocked() {
    for bad in [
        SINGLE.replace("Triple", "Triple | NumDef$ Double"),
        SINGLE.replace("Triple", "3x"),
        SINGLE.replace("Pump | ValidTgts", "PumpAll | ValidCards"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
