//! CR 601.3a. A prohibition at a mana-value boundary applies after announcing X.
use card_model::describe::rules_text;
use engine_core::{
    GameConfig, OptionDesc, PlayerId, Primitive,
    layers::chars,
    testing::Scenario,
    turn::Step,
    zones::Zone::{Battlefield, Hand},
};
use harness::{forge_test_blockers, forge_test_catalog, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const LAW: &str = "Name:Test Light Barrier\nManaCost:3\nTypes:Enchantment\nS:Mode$ CantBeCast | ValidCard$ Card.cmcLE3 | Caster$ Opponent | Description$ Text.\nOracle:Text.";
const ODD: &str = "Name:Test Odd Barrier\nManaCost:1\nTypes:Artifact\nS:Mode$ CantBeCast | ValidCard$ Card.cmcEven | Caster$ Opponent | Description$ Text.\nOracle:Text.";
const FIXED: &str =
    "Name:Test Fixed Barrier\nManaCost:3\nTypes:Creature Angel\nPT:3/3\nOracle:Text.";
const LARGE: &str =
    "Name:Test Larger Barrier\nManaCost:4\nTypes:Creature Angel\nPT:3/3\nOracle:Text.";
const LIFE: &str = "Name:Test Barrier Growth\nManaCost:X\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ X | SpellDescription$ Text.\nSVar:X:Count$xPaid\nOracle:Text.";
const TAPS: &str = "Name:Test Barrier Fog\nManaCost:X\nTypes:Instant\nA:SP$ Tap | ValidTgts$ Creature | TargetMin$ X | TargetMax$ X | SpellDescription$ Text.\nSVar:X:Count$xPaid\nOracle:Text.";
const CUT: &str = "Name:Test Barrier Shortcut\nManaCost:0\nTypes:Artifact\nS:Mode$ ReduceCost | Type$ Spell | Activator$ You | ValidCard$ Card.cmcGE5 | Amount$ 5\nOracle:Text.";
const FREE: &str = "Name:Test Barrier Grant\nManaCost:4\nTypes:Instant\n\
A:SP$ Draw | NumCards$ 1 | SubAbility$ Use | SpellDescription$ Text.\n\
SVar:Use:DB$ Play | Valid$ Card.nonLand+YouOwn | ValidSA$ Spell.cmcLE2 | ValidZone$ Hand | WithoutManaCost$ True | Amount$ 1 | Controller$ You | Optional$ True\nOracle:Text.";

fn scene(owner: PlayerId, cost: &str, n: usize) -> Scenario {
    let x = LIFE.replace("ManaCost:X", &format!("ManaCost:{cost}"));
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[LAW, ODD, FIXED, LARGE, &x, TAPS, CUT, FREE], &[]),
        694,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 10);
    }
    for _ in 0..n {
        sc.card(A, Battlefield, "Forest");
    }
    sc.card(owner, Battlefield, "Test Light Barrier");
    sc
}
#[test]
fn an_opponents_exact_threshold_and_a_larger_spell() {
    for owner in [A, B] {
        let mut sc = scene(owner, "X", 4);
        sc.cards(A, Hand, &["Test Fixed Barrier", "Test Larger Barrier"]);
        let s = Script::new(sc.build());
        let text =
            rules_text(s.st.card_def(s.find(owner, Battlefield, "Test Light Barrier").unwrap()))
                .join(" ");
        assert!(
            text.contains("Your opponents can't cast spells with mana value 3 or less"),
            "{text}"
        );
        assert_eq!(s.can_cast("Test Fixed Barrier"), owner == A);
        assert!(s.can_cast("Test Larger Barrier"));
    }
}
#[test]
fn every_x_counts_and_the_cheapest_legal_announcement_must_be_payable() {
    for (cost, minimum, maximum) in [("X", 4, 6), ("X X", 2, 3), ("1 X X", 2, 2), ("2 X", 2, 4)] {
        let mut sc = scene(B, cost, 6);
        sc.card(A, Hand, "Test Barrier Growth");
        let mut s = Script::new(sc.build());
        s.cast("Test Barrier Growth");
        assert_eq!(
            s.decision().prim,
            Primitive::PickNumber {
                min: minimum,
                max: maximum
            },
            "{cost}"
        );
        s.x(minimum).pay();
        assert!(chars(&s.st, s.st.stack[0].id).mana_value() > 3);
        s.pass_all();
        assert_eq!(s.st.player(A).life, 40 + minimum as i32);
    }
    let mut sc = scene(B, "X", 3);
    sc.card(A, Hand, "Test Barrier Growth");
    assert!(!Script::new(sc.build()).can_cast("Test Barrier Growth"));
}
#[test]
fn combine_the_threshold_with_independent_parity_and_payment_rules() {
    for n in [4, 7] {
        let mut sc = scene(B, "X", n);
        sc.card(B, Battlefield, "Test Odd Barrier");
        sc.card(A, Hand, "Test Barrier Growth");
        let mut s = Script::new(sc.build());
        assert_eq!(s.can_cast("Test Barrier Growth"), n == 7);
        if n == 7 {
            s.cast("Test Barrier Growth");
            assert_eq!(
                s.options(),
                [
                    OptionDesc::AnnounceX { value: 5 },
                    OptionDesc::AnnounceX { value: 7 }
                ]
            );
        }
    }
    let mut sc = scene(B, "X", 0);
    sc.card(A, Battlefield, "Test Barrier Shortcut");
    sc.card(A, Hand, "Test Barrier Growth");
    let mut s = Script::new(sc.build());
    s.cast("Test Barrier Growth");
    assert_eq!(s.decision().prim, Primitive::PickNumber { min: 5, max: 5 });
    s.x(5);
    assert_eq!(chars(&s.st, s.st.stack[0].id).mana_value(), 5);
}
#[test]
fn exactly_x_requires_enough_legal_targets_and_a_free_cast_cannot_change_x() {
    for n in [3, 4] {
        let mut sc = scene(B, "X", 5);
        for _ in 0..n {
            sc.card(B, Battlefield, "Test Fixed Barrier");
        }
        sc.cards(
            A,
            Hand,
            &[
                "Test Barrier Fog",
                "Test Barrier Growth",
                "Test Barrier Grant",
            ],
        );
        let mut s = Script::new(sc.build());
        assert_eq!(s.can_cast("Test Barrier Fog"), n == 4);
        s.cast("Test Barrier Grant").pay().pass_all();
        assert!(s.st.stack.is_empty());
        assert!(
            !s.options()
                .iter()
                .any(|o| matches!(o, OptionDesc::Card { .. }))
        );
    }
}
#[test]
fn other_filters_and_per_turn_limits_are_not_this_rule() {
    for bad in [
        LAW.replace("cmcLE3", "cmcLE4+nonCreature"),
        LAW.replace("cmcLE3", "cmcLE3 | NumLimitEachTurn$ 1"),
        LAW.replace("cmcLE3", "cmcLE3 | Origin$ Hand"),
        LAW.replace("cmcLE3", "cmcLEX"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
