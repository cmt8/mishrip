//! D-1140. CR 106.5, 400.7, 605.2, 607, 608.2c. Noted mana types.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId,
    mana::ManaType::{self, Colorless, Green},
    player_view,
    testing::Scenario,
    turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const BANK: &str = "Name:Test Crystal Depot\nManaCost:2\nTypes:Artifact\n\
A:AB$ PutCounter | Cost$ 1 T | RememberCostMana$ True | CounterType$ CHARGE | CounterNum$ 1 | CheckSVar$ N | SVarCompare$ EQ0 | SpellDescription$ Text.\n\
SVar:N:Count$CardCounters.CHARGE\n\
A:AB$ Mana | Cost$ T SubCounter<1/CHARGE> | Produced$ Special LastNotedType | SpellDescription$ Text.\nOracle:Text.";
const CLEAR: &str = "Name:Test Winding Key\nManaCost:0\nTypes:Instant\n\
A:SP$ Untap | ValidTgts$ Artifact | SpellDescription$ Text.\nOracle:Untap target artifact.";
const GIVE: &str = "Name:Test Crystal Seed\nManaCost:0\nTypes:Instant\n\
A:SP$ PutCounter | ValidTgts$ Artifact | CounterType$ CHARGE | CounterNum$ 1 | SpellDescription$ Text.\nOracle:Text.";
const STOP: &str = "Name:Test Crystal Fog\nManaCost:0\nTypes:Instant\n\
A:SP$ Counter | TargetType$ Activated | ValidTgts$ Card | SpellDescription$ Text.\nOracle:Counter target activated ability.";
const RETURN: &str = "Name:Test Shifting Crystal\nManaCost:0\nTypes:Instant\n\
A:SP$ ChangeZone | Origin$ Battlefield | Destination$ Exile | ValidTgts$ Artifact | RememberChanged$ True | SubAbility$ Back | SpellDescription$ Text.\n\
SVar:Back:DB$ ChangeZone | Origin$ Exile | Destination$ Battlefield | Defined$ Remembered | SubAbility$ End\n\
SVar:End:DB$ Cleanup | ClearRemembered$ True\nOracle:Text.";
const NEED: &str = "Name:Test Blue Gem\nManaCost:U\nTypes:Artifact\nOracle:";
const GOAL: &str = "Name:Test Emerald Facet\nManaCost:G\nTypes:Artifact\nOracle:";
const VOID: &str = "Name:Test Crystal Mine\nManaCost:no cost\nTypes:Land\nA:AB$ Mana | Cost$ T | Produced$ C | SpellDescription$ Text.\nOracle:{T}: Add {C}.";
fn scene() -> (Script, ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(&[BANK, CLEAR, GIVE, STOP, RETURN, NEED, GOAL, VOID], &[]),
        1140,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 10);
    }
    sc.turn(A, Step::PrecombatMain);
    let id = sc.card(A, Battlefield, "Test Crystal Depot");
    sc.cards(A, Battlefield, &["Forest", "Test Crystal Mine"]);
    sc.cards(
        A,
        Hand,
        &[
            "Test Winding Key",
            "Test Winding Key",
            "Test Winding Key",
            "Test Blue Gem",
            "Test Emerald Facet",
            "Test Crystal Seed",
            "Test Crystal Fog",
            "Test Shifting Crystal",
        ],
    );
    (Script::new(sc.build()), id)
}
fn types(g: &Script, id: ObjectId) -> Vec<ManaType> {
    g.options()
        .iter()
        .filter_map(|o| match o {
            OptionDesc::TapForMana { source, mana, .. } if *source == id => Some(*mana),
            _ => None,
        })
        .collect()
}
fn untap(g: &mut Script, id: ObjectId) {
    g.cast("Test Winding Key").target_object(id).pass_all();
}
#[test]
fn actual_payment_is_noted_on_resolution_and_can_be_replaced() {
    let (mut g, id) = scene();
    let words = rules_text(g.st.card_def(id)).join(" ");
    assert!(
        words.contains("type of mana spent to pay this activation cost"),
        "{words}"
    );
    assert!(words.contains("last noted type"), "{words}");
    for (source, kind) in [("Forest", Green), ("Test Crystal Mine", Colorless)] {
        g.activate("Test Crystal Depot").tap(source, kind);
        assert_eq!(g.st.stack.len(), 1);
        assert_eq!(g.st.stack[0].facts.activation_mana, Some(kind));
        assert_eq!(g.st.object(id).counters_of(CounterKind::CHARGE), 0);
        g.st = load_json(&save_json(&g.st)).unwrap();
        g.pass_all();
        assert_eq!(g.st.object(id).counters_of(CounterKind::CHARGE), 1);
        let view = player_view(&g.st, B);
        let shown = view.battlefield.iter().find(|o| o.id == id).unwrap();
        assert_eq!(shown.noted_mana.len(), 1);
        assert_eq!(shown.noted_mana[0].1, kind);
        g.st = load_json(&save_json(&g.st)).unwrap();
        untap(&mut g, id);
        assert_eq!(types(&g, id), [kind]);
        assert!(!g.has(|_, o| matches!(o,OptionDesc::ActivateAbility{source,..} if *source==id)));
        assert!(!g.can_cast("Test Blue Gem"));
        g.tap("Test Crystal Depot", kind);
        assert_eq!(g.st.player(A).mana_pool.amounts[kind.index()], 1);
        assert_eq!(g.st.object(id).counters_of(CounterKind::CHARGE), 0);
        if kind == Green {
            // The next step empties this pool before we recharge.
            g.pass_all();
            untap(&mut g, id);
        }
    }
}
#[test]
fn a_counter_from_another_effect_uses_the_type_only_if_noted() {
    for cancel in [false, true] {
        let (mut g, id) = scene();
        g.activate("Test Crystal Depot").tap("Forest", Green);
        if cancel {
            let activation = g.st.stack[0].id;
            g.cast("Test Crystal Fog")
                .target_object(activation)
                .pass_all();
        } else {
            g.pass_all();
            untap(&mut g, id);
            g.tap("Test Crystal Depot", Green);
        }
        untap(&mut g, id);
        g.cast("Test Crystal Seed").target_object(id).pass_all();
        if cancel {
            assert!(types(&g, id).is_empty());
            assert!(!g.can_cast("Test Blue Gem"));
            g.activate("Test Crystal Depot");
            assert!(g.st.object(id).tapped);
            assert_eq!(g.st.object(id).counters_of(CounterKind::CHARGE), 0);
            assert_eq!(g.st.player(A).mana_pool.total(), 0);
            assert_eq!(g.kind(), ChoiceKind::Priority);
            assert!(g.st.stack.is_empty());
        } else {
            assert_eq!(types(&g, id), [Green]);
        }
    }
}
#[test]
fn leaving_and_returning_forgets_the_old_payment() {
    let (mut g, id) = scene();
    g.activate("Test Crystal Depot")
        .tap("Forest", Green)
        .pass_all();
    g.cast("Test Shifting Crystal").target_object(id).pass_all();
    let new = g.find(A, Battlefield, "Test Crystal Depot").unwrap();
    assert_ne!(new, id);
    g.cast("Test Crystal Seed").target_object(new).pass_all();
    assert!(g.st.object(new).noted_mana.is_empty());
    assert!(types(&g, new).is_empty());
}
#[test]
fn the_planner_can_use_the_note_but_never_the_counter_alone() {
    for charged in [false, true] {
        let (mut g, id) = scene();
        g.activate("Test Crystal Depot").tap("Forest", Green);
        if charged {
            g.pass_all();
        } else {
            let activation = g.st.stack[0].id;
            g.cast("Test Crystal Fog")
                .target_object(activation)
                .pass_all();
            g.cast("Test Crystal Seed").target_object(id).pass_all();
        }
        untap(&mut g, id);
        assert_eq!(g.can_cast("Test Emerald Facet"), charged);
        if charged {
            g.cast("Test Emerald Facet")
                .tap("Test Crystal Depot", Green)
                .pass_all();
            assert!(g.find(A, Battlefield, "Test Emerald Facet").is_some());
            assert_eq!(g.st.object(id).counters_of(CounterKind::CHARGE), 0);
        }
    }
}
#[test]
fn unsupported_notes_and_unmatched_counters_remain_blocked() {
    for bad in [
        BANK.replace("RememberCostMana$ True", "RememberCostMana$ False"),
        BANK.replace("Cost$ 1 T", "Cost$ 2 T"),
        BANK.replace("1/CHARGE", "1/STORAGE"),
        BANK.replace("CardCounters.CHARGE", "CardCounters.STORAGE"),
        BANK.replace("SVarCompare$ EQ0", "SVarCompare$ EQ1"),
        BANK.replace("Special LastNotedType", "Any"),
        BANK.replace("CounterNum$ 1", "CounterNum$ 2"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
