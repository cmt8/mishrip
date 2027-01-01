//! D-165. Rules and Forge representation in docs/rules-notes/d165-conditional-mana.md.

use engine_core::mana::ManaType;
use engine_core::testing::Scenario;
use engine_core::zones::Zone::{Battlefield, Hand};
use engine_core::{GameConfig, PlayerId};
use harness::{forge_test_blockers, forge_test_catalog, script::Script};

const P: PlayerId = PlayerId(0);
const Q: PlayerId = PlayerId(1);
const PRICE: &str = "Name:Test Grand Project\nManaCost:7\nTypes:Artifact\nOracle:Text.";
const TAP: &str = "Name:Test Output\nManaCost:no cost\nTypes:Land Urza's Tower\n\
    A:AB$ Mana | Cost$ T | Produced$ C | Amount$ Yield | SpellDescription$ Text.\n\
    SVar:Yield:Count$UrzaLands.3.1\nOracle:Text.";

fn scenario(scripts: &[&str]) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(scripts, &[]),
        81,
    );
    for p in [P, Q] {
        sc.library(p, "Forest", 20);
    }
    sc
}

fn in_pool(s: &Script, t: ManaType) -> u32 {
    s.st.player(P).mana_pool.amounts[t.index()]
}

#[test]
fn the_three_abilities_have_different_requirements_and_yields() {
    let pit = TAP
        .replace("Output", "Quarry")
        .replace("Tower", "Mine")
        .replace(".3.", ".2.");
    let mill = TAP
        .replace("Output", "Mill")
        .replace("Tower", "Power-Plant")
        .replace(".3.", ".2.");
    let mut sc = scenario(&[TAP, &pit, &mill, PRICE]);
    sc.cards(P, Battlefield, &["Test Output", "Test Quarry", "Test Mill"]);
    sc.card(P, Hand, "Test Grand Project");
    let mut s = Script::new(sc.build());
    assert!(s.can_cast("Test Grand Project"));
    for (name, total) in [("Test Output", 3), ("Test Mill", 5), ("Test Quarry", 7)] {
        s.tap(name, ManaType::Colorless);
        assert_eq!(in_pool(&s, ManaType::Colorless), total);
    }
    s.cast("Test Grand Project").pay().pass_all();
    assert_eq!(in_pool(&s, ManaType::Colorless), 0);
    assert!(s.find(P, Battlefield, "Test Grand Project").is_some());
    let text = card_model::describe::rules_text(
        s.st.catalog.get(s.st.catalog.find("Test Output").unwrap()),
    );
    assert!(
        text[0].contains("Urza's Mine")
            && text[0].contains("Urza's Power-Plant")
            && !text[0].contains("Tower"),
        "{text:?}"
    );
}

#[test]
fn each_required_pair_is_on_one_land_you_control() {
    for (one, two, owner, expected) in [
        ("Urza's Mine", "Urza's Power-Plant", P, 3),
        ("Urza's Mine", "Urza's Power-Plant", Q, 1),
        ("Urza's Mine", "Power-Plant", P, 1),
        ("Mine Power-Plant", "Urza's", P, 1),
        ("Urza's Mine", "Urza's Mine", P, 1),
        ("Urza's Mine Power-Plant", "Gate", Q, 3),
        ("Urza’s Mine Power-Plant", "Gate", Q, 3),
    ] {
        let first = format!("Name:Test First\nManaCost:no cost\nTypes:Land {one}\nOracle:Text.");
        let second = format!("Name:Test Second\nManaCost:no cost\nTypes:Land {two}\nOracle:Text.");
        let price = PRICE.replace("Cost:7", "Cost:3");
        let mut sc = scenario(&[TAP, &first, &second, &price]);
        sc.card(P, Battlefield, "Test Output");
        let a = sc.card(P, Battlefield, "Test First");
        sc.tapped(a);
        sc.card(owner, Battlefield, "Test Second");
        sc.card(P, Hand, "Test Grand Project");
        let mut s = Script::new(sc.build());
        assert_eq!(
            s.can_cast("Test Grand Project"),
            expected == 3,
            "{one} + {two}"
        );
        s.tap("Test Output", ManaType::Colorless);
        assert_eq!(in_pool(&s, ManaType::Colorless), expected, "{one} + {two}");
    }
}

#[test]
fn the_count_sees_the_current_land_types() {
    let partner =
        "Name:Test Junction\nManaCost:no cost\nTypes:Land Urza's Mine Power-Plant\nOracle:Text.";
    let aura = "Name:Test Quarry Seal\nManaCost:U\nTypes:Enchantment Aura\nK:Enchant:Land\n\
        S:Mode$ Continuous | AffectedDefined$ Enchanted | AddType$ Mountain | RemoveLandTypes$ True | Description$ Text.\nOracle:Text.";
    let mut sc = scenario(&[TAP, partner, aura]);
    sc.card(P, Battlefield, "Test Output");
    let land = sc.card(P, Battlefield, "Test Junction");
    let seal = sc.card(Q, Battlefield, "Test Quarry Seal");
    sc.attach(seal, land);
    let mut s = Script::new(sc.build());
    s.tap("Test Output", ManaType::Colorless);
    assert_eq!(in_pool(&s, ManaType::Colorless), 1);
}

const PRISM: &str = "Name:Test Power Prism\nManaCost:1\nTypes:Artifact\n\
    A:AB$ Mana | Cost$ T | Produced$ Any | Amount$ X | SpellDescription$ Text.\n\
    SVar:X:Count$Compare Y GE1.2.1\nSVar:Y:Count$Valid Creature.YouCtrl+powerGE4\nOracle:Text.";

#[test]
fn conditional_mana_is_of_one_color_and_planned_at_its_actual_amount() {
    for (power, expected) in [(3, 1), (4, 2)] {
        let bear = format!(
            "Name:Test Lens Bear\nManaCost:2 G\nTypes:Creature Bear\nPT:{power}/3\nOracle:Text."
        );
        let double = PRICE.replace("Cost:7", "Cost:B B");
        let mixed = PRICE
            .replace("Cost:7", "Cost:B R")
            .replace("Grand Project", "Small Project");
        let mut sc = scenario(&[PRISM, &bear, &double, &mixed]);
        sc.cards(P, Battlefield, &["Test Power Prism", "Test Lens Bear"]);
        sc.cards(P, Hand, &["Test Grand Project", "Test Small Project"]);
        let mut s = Script::new(sc.build());
        assert_eq!(s.can_cast("Test Grand Project"), expected == 2);
        assert!(!s.can_cast("Test Small Project"));
        s.tap("Test Power Prism", ManaType::Black);
        assert_eq!(in_pool(&s, ManaType::Black), expected);
    }
}

#[test]
fn unstable_tests_and_unknown_land_expressions_stay_blocked() {
    for script in [
        TAP.replace("Tower", "Town"),
        TAP.replace("Urza's ", ""),
        TAP.replace(".3.1", ".3.X"),
        TAP.replace(".3.1", ".3.1.2"),
        PRISM.replace("Creature.YouCtrl+powerGE4", "Artifact.YouCtrl+untapped"),
        PRISM.replace("Valid Creature.YouCtrl+powerGE4", "YourLifeTotal"),
    ] {
        assert!(!forge_test_blockers(&script).is_empty(), "{script}");
    }
}
