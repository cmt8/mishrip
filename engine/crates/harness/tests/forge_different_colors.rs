//! D-531. See docs/rules-notes/d531-different-colors.md.
use engine_core::mana::ManaType::{Blue, Colorless, Red};
use engine_core::testing::Scenario;
use engine_core::turn::Step;
use engine_core::zones::Zone::{Battlefield, Hand};
use engine_core::{GameConfig, OptionDesc, PlayerId, player_view};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const PAIR: &str = "Name:Test Tuned Glass\nManaCost:4\nTypes:Artifact\nA:AB$ Mana | Cost$ T | Produced$ Combo AnyDifferent | Amount$ 2 | SpellDescription$ Text.\nOracle:Text.";
const CHARGED: &str = "Name:Test Colored Dust\nManaCost:2\nTypes:Artifact\nA:AB$ Mana | Cost$ T SubCounter<1/CHARGE> | Produced$ Combo AnyDifferent | Amount$ 2 | SpellDescription$ Text.\nOracle:Text.";
const RESTRICTED: &str = "Name:Test Singing Gate\nManaCost:no cost\nTypes:Land\nA:AB$ Mana | Cost$ 1 T | Produced$ Combo AnyDifferent | Amount$ 2 | RestrictValid$ Spell.Creature | SpellDescription$ Text.\nOracle:Text.";
const DOUBLE: &str = "Name:Test Crystal\nManaCost:3\nTypes:Artifact\n\
R:Event$ ProduceMana | ActiveZones$ Battlefield | ValidActivator$ You | ValidCard$ Permanent | ReplaceWith$ Again | Description$ Text.\n\
SVar:Again:DB$ ReplaceMana | ReplaceAmount$ 2\nOracle:Text.";
const GOAL: &str = "Test Color Call";
fn setup(price: &str) -> Scenario {
    let goal = format!("Name:{GOAL}\nManaCost:{price}\nTypes:Creature Cat\nPT:1/1\nOracle:");
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(&[PAIR, CHARGED, RESTRICTED, DOUBLE, &goal], &[]),
        531,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 15);
    }
    sc.turn(A, Step::PrecombatMain);
    sc.card(A, Hand, GOAL);
    sc
}
#[test]
fn cr_106_1a_one_pair_cannot_supply_two_of_one_color() {
    for (price, allowed) in [("U R", true), ("U U", false), ("1 C", false), ("U 1", true)] {
        let mut sc = setup(price);
        sc.card(A, Battlefield, "Test Tuned Glass");
        let s = Script::new(sc.build());
        assert_eq!(s.can_cast(GOAL), allowed, "{price}");
    }
}
#[test]
fn cr_106_12b_a_multiplier_increases_the_quantity_of_both_colors() {
    let mut sc = setup("U U R R");
    sc.card(A, Battlefield, "Test Tuned Glass");
    sc.card(A, Battlefield, "Test Crystal");
    let mut s = Script::new(sc.build());
    assert!(s.can_cast(GOAL));
    s.tap("Test Tuned Glass", Blue);
    assert_eq!(s.options().len(), 4);
    assert!(!s.has(|_, o| matches!(
        o,
        OptionDesc::Mana {
            mana: Blue | Colorless
        }
    )));
    assert!(player_view(&s.st, B).decision.is_none());
    let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut replay] {
        g.pick("red", |_, o| matches!(o, OptionDesc::Mana { mana: Red }));
        for t in [Blue, Red] {
            assert_eq!(g.st.player(A).mana_pool.amounts[t.index()], 2);
        }
        g.cast(GOAL).pay().pass_all();
        assert!(g.find(A, Battlefield, GOAL).is_some());
    }
    assert_eq!(save_json(&s.st), save_json(&replay.st));
}
#[test]
fn cr_118_3_reserve_one_counter_and_tap_once() {
    for (n, price, legal) in [(0, "U R", false), (2, "4", false), (2, "U R", true)] {
        let mut sc = setup(price);
        let id = sc.card(A, Battlefield, "Test Colored Dust");
        sc.counters(id, card_model::CounterKind::CHARGE, n);
        let mut s = Script::new(sc.build());
        assert_eq!(s.can_cast(GOAL), legal);
        if legal {
            s.cast(GOAL).tap("Test Colored Dust", Blue).pay().pass_all();
            assert!(s.find(A, Battlefield, GOAL).is_some());
            assert_eq!(
                s.st.object(id).counters_of(card_model::CounterKind::CHARGE),
                1
            );
            assert!(s.st.object(id).tapped);
        }
    }
}
#[test]
fn cr_106_6_pay_the_activation_cost_before_adding_a_restricted_pair() {
    let mut sc = setup("U R");
    sc.card(A, Battlefield, "Test Singing Gate");
    sc.card(A, Battlefield, "Forest");
    let mut s = Script::new(sc.build());
    assert!(s.can_cast(GOAL));
    s.cast(GOAL)
        .tap("Forest", engine_core::mana::ManaType::Green)
        .tap("Test Singing Gate", Blue)
        .pay()
        .pass_all();
    assert!(s.find(A, Battlefield, GOAL).is_some());
}
#[test]
fn reject_other_distinct_counts() {
    for n in ["1", "3", "6"] {
        assert!(
            !forge_test_blockers(&PAIR.replace("Amount$ 2", &format!("Amount$ {n}"))).is_empty()
        );
    }
}
