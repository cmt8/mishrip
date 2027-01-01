//! D-320. Invented games. See docs/rules-notes/d320-devotion-mana.md.
use engine_core::mana::ManaType::{self, Black, Blue, Colorless, Green, Red};
use engine_core::testing::Scenario;
use engine_core::zones::Zone::{Battlefield, Hand};
use engine_core::{GameConfig, ObjectId, OptionDesc, PlayerId};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const TOWER: &str = "Name:Test High Tower\nManaCost:no cost\nTypes:Land\n\
    A:AB$ Mana | Cost$ T | Produced$ C | SpellDescription$ Text.\n\
    A:AB$ ChooseColor | Cost$ 2 T | SubAbility$ Light | SpellDescription$ Text.\n\
    SVar:Light:DB$ Mana | Produced$ Chosen | Amount$ X | SubAbility$ End\n\
    SVar:X:Count$Devotion.Chosen\nSVar:End:DB$ Cleanup | ClearChosenColor$ True\nOracle:Text.";
const MARK: &str = "Name:Test High Mark\nManaCost:R R RG G\nTypes:Enchantment\nOracle:Text.";
const REFLECT: &str = "Name:Test High Mirror\nManaCost:no cost\nTypes:Land\n\
    A:AB$ ManaReflected | Cost$ T | ColorOrType$ Color | Valid$ Land.OppCtrl | ReflectProperty$ Produce | SpellDescription$ Text.\nOracle:Text.";
const EXTRA: &str = "Name:Test High Echo\nManaCost:1\nTypes:Enchantment\n\
    T:Mode$ TapsForMana | ValidCard$ Land | Execute$ Extra | TriggerZones$ Battlefield | Static$ True | TriggerDescription$ Text.\n\
    SVar:Extra:DB$ ManaReflected | ColorOrType$ Type | ReflectProperty$ Produced | Defined$ TriggeredActivator\nOracle:Text.";
const SPELL: &str = "Name:Test High Spark\nManaCost:R R R\nTypes:Instant\n\
    A:SP$ GainLife | LifeAmount$ 2 | SpellDescription$ Text.\nOracle:Text.";

fn setup(cost: &str) -> Scenario {
    let spell = SPELL.replace("R R R", cost);
    let beacon = TOWER
        .replace("High Tower", "High Beacon")
        .replace("2 T", "T")
        .replace("no cost\nTypes:Land", "3\nTypes:Artifact");
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[TOWER, MARK, REFLECT, EXTRA, &spell, &beacon], &[]),
        320,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 20);
    }
    sc
}

fn offered(s: &Script, id: ObjectId) -> Vec<ManaType> {
    s.options()
        .iter()
        .filter_map(|o| match o {
            OptionDesc::TapForMana { source, mana, .. } if *source == id => Some(*mana),
            _ => None,
        })
        .collect()
}

#[test]
fn cr_700_5_amount_varies_per_color_with_hybrid_symbols_and_control() {
    for (mana, count) in [(Red, 3), (Green, 2), (Black, 0)] {
        let mut sc = setup("R");
        sc.card(A, Battlefield, "Test High Mark");
        sc.card(B, Battlefield, "Test High Mark");
        let beacon = sc.card(A, Battlefield, "Test High Beacon");
        let mut s = Script::new(sc.build());
        assert!(card_model::color_identity(s.st.card_def(beacon)).is_empty());
        s.tap("Test High Beacon", mana);
        let pool = s.st.player(A).mana_pool;
        assert_eq!(pool.total(), count);
        assert_eq!(pool.amounts[mana.index()], count);
        assert!(s.st.object(beacon).tapped);
        assert!(s.st.object(beacon).chosen.is_empty());
        assert!(s.st.stack.is_empty());
    }
}

#[test]
fn cr_601_2g_one_activation_can_supply_only_one_color() {
    for (cost, ok) in [
        ("R R R", true),
        ("G G", true),
        ("G G G", false),
        ("R G", false),
        ("3", true),
        ("4", false),
    ] {
        let mut sc = setup(cost);
        sc.cards(A, Battlefield, &["Test High Beacon", "Test High Mark"]);
        sc.card(A, Hand, "Test High Spark");
        let mut s = Script::new(sc.build());
        assert_eq!(s.can_cast("Test High Spark"), ok, "{cost}");
        if ok {
            s.cast("Test High Spark").pay().pass_all();
            assert_eq!(s.st.player(A).life, 42);
        }
    }
}

#[test]
fn cr_605_3b_tap_and_mana_cost_needs_funding_before_it_pays_the_spell() {
    for enough in [false, true] {
        let mut sc = setup("R R R");
        let tower = sc.card(A, Battlefield, "Test High Tower");
        sc.cards(A, Battlefield, &["Test High Mark", "Island"]);
        if enough {
            sc.card(A, Battlefield, "Island");
        }
        sc.card(A, Hand, "Test High Spark");
        let mut s = Script::new(sc.build());
        assert_eq!(offered(&s, tower), [Colorless]);
        assert_eq!(s.can_cast("Test High Spark"), enough);
        if enough {
            s.cast("Test High Spark")
                .tap("Island", Blue)
                .tap("Island", Blue);
            assert_eq!(offered(&s, tower), [Red]);
            s.tap("Test High Tower", Red);
            s.st = load_json(&save_json(&s.st)).unwrap();
            s.pay().pass_all();
            assert_eq!(s.st.player(A).life, 42);
            assert!(s.st.player(A).mana_pool.is_empty());
        }
    }
}

#[test]
fn cr_106_7_reflect_positive_devotion_even_if_the_cost_cannot_be_paid() {
    let mut sc = setup("R");
    sc.cards(B, Battlefield, &["Test High Tower", "Test High Mark"]);
    let mirror = sc.card(A, Battlefield, "Test High Mirror");
    let mut s = Script::new(sc.build());
    let types = offered(&s, mirror);
    assert_eq!(types.len(), 2);
    assert!(types.contains(&Red) && types.contains(&Green));
    s.tap("Test High Mirror", Green);
    assert_eq!(s.st.player(A).mana_pool.total(), 1);
}

#[test]
fn cr_106_12a_no_extra_unit_when_the_chosen_color_produces_nothing() {
    for (mana, made) in [(Black, 0), (Red, 4)] {
        let mut sc = setup("G");
        sc.cards(
            A,
            Battlefield,
            &[
                "Test High Mark",
                "Test High Tower",
                "Test High Echo",
                "Island",
            ],
        );
        let mut s = Script::new(sc.build());
        s.tap("Island", Blue);
        assert_eq!(s.st.player(A).mana_pool.total(), 2);
        s.tap("Test High Tower", mana).pay();
        assert_eq!(s.st.player(A).mana_pool.total(), made);
        assert_eq!(s.st.player(A).mana_pool.amounts[mana.index()], made);
    }
}

#[test]
fn decline_other_payment_or_persistent_color_scripts() {
    for bad in [
        TOWER.replace("2 T", "T Sac<1/CARDNAME>"),
        TOWER.replace("2 T", "2"),
        TOWER.replace("2 T", "X T"),
        TOWER.replace("Devotion.Chosen", "Devotion.Red"),
        TOWER.replace("Produced$ Chosen", "Produced$ Any"),
        TOWER.replace("ClearChosenColor$ True", "ClearChosenColor$ False"),
        TOWER.replace(" | SubAbility$ End", ""),
        TOWER.replace("ChooseColor |", "ChooseColor | ValidTgts$ Player |"),
        TOWER.replace("ChooseColor |", "ChooseColor | Planeswalker$ True |"),
        TOWER.replace("Amount$ X", "Amount$ X | Defined$ Opponent"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
