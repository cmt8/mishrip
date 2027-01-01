//! D-364. Invented scripts. See docs/rules-notes/d364-reflected-amounts.md.
use card_model::CounterKind;
use engine_core::mana::ManaType::{self, Blue, Colorless, Red};
use engine_core::testing::Scenario;
use engine_core::turn::Step;
use engine_core::zones::Zone::{Battlefield, Hand};
use engine_core::{ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId};
use harness::script::Script;
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Prism Student";
const SOURCE: &str = "Name:Test Prism Student\nManaCost:2\nTypes:Creature Human\nPT:1/3\n\
    A:AB$ ManaReflected | Cost$ T | ColorOrType$ Type | Valid$ Land.YouCtrl | ReflectProperty$ Produce | Amount$ Available | SpellDescription$ Text.\n\
    SVar:HasCounter:Count$Valid Card.Self+counters_GE1_P1P1\nSVar:Available:Count$Compare HasCounter GE1.3.1\nOracle:{T}: Add a mana of a type your lands could produce. Add three mana of that type instead if this permanent has a +1/+1 counter.";
const NONE: &str = "Name:Test Prism Wastes\nManaCost:no cost\nTypes:Land\nA:AB$ Mana | Cost$ T | Produced$ C | SpellDescription$ Text.\nOracle:Text.";
const RED: &str = "Name:Test Prism Fire\nManaCost:R R R\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";
const MIX: &str = "Name:Test Prism Steam\nManaCost:R U\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";
const BOOST: &str = "Name:Test Prism Growth\nManaCost:0\nTypes:Instant\nA:SP$ PutCounter | ValidTgts$ Creature | CounterType$ P1P1 | CounterNum$ 1 | SpellDescription$ Text.\nOracle:Text.";

fn game(source: &str, lands: &[&str], n: u32) -> (Script, ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[source, NONE, RED, MIX, BOOST], &[]),
        364,
    );
    sc.turn(A, Step::PrecombatMain);
    sc.library(A, "Forest", 8);
    sc.library(B, "Forest", 8);
    let id = sc.card(A, Battlefield, NAME);
    if n > 0 {
        sc.counters(id, CounterKind::PlusOne, n);
    }
    for land in sc.cards(A, Battlefield, lands) {
        sc.tapped(land);
    }
    sc.card(B, Battlefield, "Forest");
    sc.cards(
        A,
        Hand,
        &["Test Prism Fire", "Test Prism Steam", "Test Prism Growth"],
    );
    (Script::new(sc.build()), id)
}

fn types(s: &Script, id: ObjectId) -> Vec<ManaType> {
    s.options()
        .iter()
        .filter_map(|o| match o {
            OptionDesc::TapForMana { source, mana, .. } if *source == id => Some(*mana),
            _ => None,
        })
        .collect()
}

#[test]
fn cr_106_7_even_tapped_lands_supply_types_and_colorless_is_not_a_color() {
    for (property, mana) in [("Type", Colorless), ("Color", Red)] {
        for n in [0, 1, 2] {
            let (mut s, id) = game(
                &SOURCE
                    .replace("ColorOrType$ Type", &format!("ColorOrType$ {property}"))
                    .replace(
                        "of that type",
                        &format!("of that {}", property.to_lowercase()),
                    ),
                &["Island", "Mountain", "Test Prism Wastes"],
                n,
            );
            let text = card_model::describe::rules_text(s.st.card_def(id)).join(" ");
            assert!(text.contains("Add one mana of any"), "{text}");
            let options = types(&s, id);
            assert_eq!(options.contains(&Colorless), property == "Type");
            assert!(options.contains(&Blue) && options.contains(&Red));
            assert_eq!(options.len(), if property == "Type" { 3 } else { 2 });
            assert_eq!(s.can_cast("Test Prism Fire"), n > 0);
            assert!(!s.can_cast("Test Prism Steam"));
            s.tap(NAME, mana);
            assert_eq!(
                s.st.player(A).mana_pool.amounts[mana.index()],
                if n == 0 { 1 } else { 3 }
            );
            assert!(s.st.object(id).tapped);
            assert!(s.st.stack.is_empty());
        }
    }
}

#[test]
fn cr_605_3b_recompute_the_counter_test_before_payment_and_across_a_save() {
    let (mut s, id) = game(SOURCE, &["Mountain", "Island"], 0);
    assert!(!s.can_cast("Test Prism Fire"));
    s.cast("Test Prism Growth").target_object(id).pass_all();
    assert!(s.can_cast("Test Prism Fire"));
    s.cast("Test Prism Fire");
    assert_eq!(s.kind(), ChoiceKind::PayMana);
    let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut replay] {
        g.tap(NAME, Red).pass_all();
        assert_eq!(g.st.player(A).mana_pool.total(), 0);
        assert_eq!(g.st.player(A).life, 41);
    }
    assert_eq!(save_json(&s.st), save_json(&replay.st));
}

#[test]
fn cr_605_2_no_types_is_a_legal_activation_with_no_output() {
    let (mut s, id) = game(SOURCE, &[], 1);
    assert!(types(&s, id).is_empty());
    assert!(!s.can_cast("Test Prism Fire"));
    s.activate(NAME);
    assert!(s.st.object(id).tapped);
    assert_eq!(s.st.player(A).mana_pool.total(), 0);
}

#[test]
fn cr_608_2h_exact_threshold_and_literal_amounts() {
    let text = SOURCE
        .replace("GE1_P1P1", "GE2_P1P1")
        .replace("GE1.3.1", "GE1.5.2");
    for n in [1, 2] {
        let (mut s, _) = game(&text, &["Mountain"], n);
        s.tap(NAME, Red);
        assert_eq!(s.st.player(A).mana_pool.total(), if n == 1 { 2 } else { 5 });
    }
    let (mut s, _) = game(
        &SOURCE
            .replace("Amount$ Available", "Amount$ 4")
            .replace("of that type", "of this type"),
        &["Mountain"],
        0,
    );
    s.tap(NAME, Red);
    assert_eq!(s.st.player(A).mana_pool.total(), 4);
}

#[test]
fn reject_unhandled_counter_tests_and_mana_costs() {
    for (word, bad) in [
        ("Card.Self", "Card.YouCtrl"),
        ("GE1.3.1", "GE2.3.1"),
        ("GE1.3.1", "GE1.3.1/Plus.1"),
        ("P1P1", "P1P1+YouCtrl"),
        ("Cost$ T", "Cost$ T Sac<1/CARDNAME>"),
        ("ReflectProperty$ Produce", "ReflectProperty$ Is"),
    ] {
        assert!(
            !forge_test_blockers(&SOURCE.replace(word, bad)).is_empty(),
            "{bad}"
        );
    }
}
