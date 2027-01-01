//! D-1142. CR 106.6, 701.10f. Doubling each type of unspent mana.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId,
    mana::ManaType::{self, Blue, Colorless, Green, Red},
    testing::Scenario,
    turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const TWIN: &str = "Name:Test Twin Prism\nManaCost:1\nTypes:Artifact\n\
A:AB$ Mana | Cost$ 3 T | Produced$ Special DoubleManaInPool | SpellDescription$ Text.\nOracle:{3}, {T}: Double the amount of each type of unspent mana you have.";
const SLATE: &str = "Name:Test Twinned Slate\nManaCost:8\nTypes:Artifact\nOracle:";
const GREEN: &str = "Name:Test Twinned Canopy\nManaCost:G G G G G G G G\nTypes:Artifact\nOracle:";
const RED: &str = "Name:Test Twinned Mist\nManaCost:R\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";
const RESTRICT: &str = "Name:Test Twinned Lamp\nManaCost:1\nTypes:Artifact\n\
A:AB$ Mana | Cost$ T | Produced$ R | RestrictValid$ Spell.Creature | SpellDescription$ Text.\nOracle:Text.";
const VOID: &str = "Name:Test Twinned Stone\nManaCost:1\nTypes:Artifact\n\
A:AB$ Mana | Cost$ T | Produced$ C | SpellDescription$ Text.\nOracle:Text.";
const EXTRA: &str = "Name:Test Twinned Seas\nManaCost:2\nTypes:Enchantment\n\
R:Event$ ProduceMana | ActiveZones$ Battlefield | ValidActivator$ You | ValidCard$ Permanent | ReplaceWith$ Twice | Description$ Text.\n\
SVar:Twice:DB$ ReplaceMana | ReplaceAmount$ 2\nOracle:Text.";
fn scene(forests: usize) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(&[TWIN, SLATE, GREEN, RED, RESTRICT, VOID, EXTRA], &[]),
        1142,
    );
    for p in [A, B] {
        sc.library(p, "Island", 12);
    }
    sc.turn(A, Step::PrecombatMain);
    sc.card(A, Battlefield, "Test Twin Prism");
    sc.cards(A, Battlefield, &vec!["Forest"; forests]);
    sc.cards(
        A,
        Hand,
        &[
            "Test Twinned Slate",
            "Test Twinned Canopy",
            "Test Twinned Mist",
        ],
    );
    sc
}
fn pool(s: &Script, t: ManaType) -> u32 {
    s.st.player(A).mana_pool.amounts[t.index()]
}
fn tap_forest(s: &mut Script, n: usize) {
    for _ in 0..n {
        s.tap("Forest", Green);
    }
}
#[test]
fn actual_generic_payment_precedes_the_snapshot_and_replays() {
    let mut sc = scene(4);
    sc.cards(A, Battlefield, &["Island", "Island", "Test Twinned Stone"]);
    let mut s = Script::new(sc.build());
    let prism = s.find(A, Battlefield, "Test Twin Prism").unwrap();
    assert_eq!(
        rules_text(s.st.card_def(prism)).join(" "),
        "{3}, {T}: Double the amount of each type of unspent mana you have."
    );
    tap_forest(&mut s, 4);
    s.tap("Island", Blue)
        .tap("Island", Blue)
        .tap("Test Twinned Stone", Colorless);
    s.activate("Test Twin Prism");
    assert_eq!(s.kind(), ChoiceKind::PayMana);
    let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut replay] {
        while g.kind() == ChoiceKind::PayMana {
            g.pick("generic from green", |_, o| {
                matches!(o, OptionDesc::Mana { mana: Green })
            });
        }
        assert_eq!(
            (pool(g, Green), pool(g, Blue), pool(g, Colorless)),
            (2, 4, 2)
        );
        assert!(g.st.object(prism).tapped);
        assert!(g.st.stack.is_empty());
    }
    assert_eq!(s.st.state_hash(), replay.st.state_hash());
}
#[test]
fn the_activation_is_legal_with_exactly_its_cost_and_adds_no_mana() {
    let mut s = Script::new(scene(3).build());
    tap_forest(&mut s, 2);
    assert!(!s.has(|_, o| matches!(o, OptionDesc::ActivateAbility { .. })));
    tap_forest(&mut s, 1);
    s.activate("Test Twin Prism");
    assert_eq!(s.st.player(A).mana_pool.total(), 0);
    assert!(s.st.stack.is_empty());
    assert_eq!(s.kind(), ChoiceKind::Priority);
}
#[test]
fn the_plan_reserves_the_tap_and_actual_price() {
    for n in 5..=8 {
        let mut s = Script::new(scene(n).build());
        assert_eq!(s.can_cast("Test Twinned Slate"), n >= 7, "{n}");
        if n == 7 {
            s.cast("Test Twinned Slate");
            tap_forest(&mut s, 7);
            s.activate("Test Twin Prism");
            assert_eq!(s.st.stack.len(), 1);
            assert_eq!(pool(&s, Green), 0);
            s.pass_all();
            assert!(s.find(A, Battlefield, "Test Twinned Slate").is_some());
        }
    }
}
#[test]
fn only_the_activation_allocation_preserving_the_needed_colors_is_legal() {
    let mut sc = scene(4);
    sc.cards(A, Battlefield, &["Island"; 3]);
    let mut s = Script::new(sc.build());
    s.cast("Test Twinned Canopy").pay();
    assert_eq!(s.kind(), ChoiceKind::Priority);
    assert_eq!(s.st.stack.len(), 1);
    assert!(s.st.player(A).mana_pool.is_empty());
    s.pass_all();
    assert!(s.find(A, Battlefield, "Test Twinned Canopy").is_some());
}
#[test]
fn the_new_units_have_no_restrictions_and_do_not_change_the_old_ones() {
    let mut sc = scene(3);
    sc.card(A, Battlefield, "Test Twinned Lamp");
    let mut s = Script::new(sc.build());
    tap_forest(&mut s, 3);
    s.tap("Test Twinned Lamp", Red);
    assert_eq!(pool(&s, Red), 0);
    assert_eq!(s.st.player(A).restricted_mana.len(), 1);
    s.cast("Test Twinned Mist")
        .activate("Test Twin Prism")
        .pass_all();
    assert_eq!(s.st.player(A).life, 21);
    assert_eq!(s.st.player(A).restricted_mana[0].amount, 1);
    assert_eq!(pool(&s, Red), 0);
}
#[test]
fn production_replacement_scales_the_new_units_only() {
    let mut sc = scene(2);
    sc.card(A, Battlefield, "Test Twinned Seas");
    let mut s = Script::new(sc.build());
    tap_forest(&mut s, 2);
    assert_eq!(pool(&s, Green), 4);
    s.activate("Test Twin Prism");
    assert_eq!(pool(&s, Green), 3);
}
#[test]
fn unsupported_prices_and_instructions_do_not_become_pool_doubling() {
    for bad in [
        TWIN.replace("Cost$ 3 T", "Cost$ 3"),
        TWIN.replace("Cost$ 3 T", "Cost$ U T"),
        TWIN.replace("Cost$ 3 T", "Cost$ 3 T Sac<1/CARDNAME>"),
        TWIN.replace("DoubleManaInPool", "DoubleManaInPool | Amount$ 2"),
        TWIN.replace(
            "DoubleManaInPool",
            "DoubleManaInPool | RestrictValid$ Spell.Creature",
        ),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
