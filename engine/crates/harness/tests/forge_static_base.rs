//! D-398. See docs/rules-notes/d398-static-base.md.
use card_model::{CardType, CounterKind, describe::rules_text};
use engine_core::{
    GameConfig, GameState, ObjectId, PlayerId, layers::chars, testing::Scenario, turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const AURA: &str = "Name:Test Tiny Aura\nManaCost:0\nTypes:Enchantment Aura\nK:Enchant:Creature\nOracle:Enchant creature";
const NAME: &str = "Test Twilight Loom";
const BASE: &str = "Name:Test Twilight Loom\nManaCost:0\nTypes:Enchantment\nS:Mode$ Continuous | Affected$ Creature.OppCtrl | SetToughness$ 1 | Description$ Text.\nOracle:Text.";
const CAT: &str = "Name:Test Glaring Cat\nManaCost:0\nTypes:Creature Cat\nPT:4/6\nOracle:";
const RELIC: &str = "Name:Test Late Bell\nManaCost:3\nTypes:Artifact\nOracle:";
const EMBLEM: &str = "Name:Test Banner Cloth\nManaCost:1 G\nTypes:Enchantment\nOracle:";
const NONE: &str = "Name:Test Empty Bell\nManaCost:0\nTypes:Artifact\nOracle:";
const GOLEM: &str =
    "Name:Test Glass Guardian\nManaCost:3\nTypes:Artifact Creature Golem\nPT:3/5\nOracle:";
const DROP: &str = "Name:Test Fade Cloth\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Battlefield | Destination$ Hand | ValidTgts$ Enchantment | SpellDescription$ Text.\nOracle:Text.";
const DONATE: &str = "Name:Test Calm Dawn\nManaCost:0\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 2 | SpellDescription$ Text.\nOracle:Text.";
fn dynamic(affected: &str, key: &str, count: &str) -> String {
    format!(
        "Name:{NAME}\nManaCost:0\nTypes:Enchantment\nS:Mode$ Continuous | {affected} | SetPower$ {key} | SetToughness$ {key} | Description$ Text.\nSVar:{key}:Count${count}\nOracle:Text."
    )
}
fn scene(source: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(
            &[source, CAT, AURA, RELIC, EMBLEM, NONE, GOLEM, DROP, DONATE],
            &[],
        ),
        398,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    sc.turn(A, Step::PrecombatMain);
    sc
}
fn stats(st: &GameState, id: ObjectId) -> (i32, i32) {
    let c = chars(st, id);
    (c.power.unwrap(), c.toughness.unwrap())
}
#[test]
fn cr_613_4b_set_one_half_then_apply_counter_modifiers() {
    for (what, expected) in [("SetToughness", (5, 2)), ("SetPower", (2, 7))] {
        let mut sc = scene(&BASE.replace("SetToughness", what));
        let effect = sc.card(A, Battlefield, NAME);
        let mine = sc.card(A, Battlefield, "Test Glaring Cat");
        let theirs = sc.card(B, Battlefield, "Test Glaring Cat");
        sc.counters(theirs, CounterKind::PlusOne, 1);
        sc.card(A, Hand, "Test Fade Cloth");
        let mut s = Script::new(sc.build());
        assert_eq!(stats(&s.st, mine), (4, 6));
        assert_eq!(stats(&s.st, theirs), expected);
        s.cast("Test Fade Cloth")
            .target_object(effect)
            .pay()
            .pass_all();
        assert_eq!(stats(&s.st, theirs), (5, 7));
    }
}
#[test]
fn cr_613_6_layer_four_animation_keeps_its_set_through_layer_seven() {
    let spell = dynamic(
        "Affected$ Artifact.nonCreature | AddType$ Creature",
        "AffectedX",
        "CardManaCost",
    );
    let mut sc = scene(&spell);
    let animated = sc.card(A, Battlefield, "Test Late Bell");
    let already = sc.card(B, Battlefield, "Test Glass Guardian");
    sc.card(B, Battlefield, "Test Empty Bell");
    sc.counters(animated, CounterKind::PlusOne, 1);
    sc.card(A, Hand, NAME);
    let mut s = Script::new(sc.build());
    s.cast(NAME).pay().pass_all();
    assert!(chars(&s.st, animated).is(CardType::Artifact));
    assert_eq!(stats(&s.st, animated), (4, 4));
    assert_eq!(stats(&s.st, already), (3, 5));
    assert!(s.find(B, Graveyard, "Test Empty Bell").is_some());
}
#[test]
fn an_enchantment_threshold_is_checked_continuously_and_each_uses_its_own_cost() {
    let spell = dynamic(
        "Affected$ Enchantment.YouCtrl+nonAura+Other | IsPresent$ Enchantment.YouCtrl | PresentCompare$ GE3 | AddType$ Creature",
        "AffectedX",
        "CardManaCost",
    );
    let mut sc = scene(&spell);
    let source = sc.card(A, Battlefield, NAME);
    let first = sc.card(A, Battlefield, "Test Banner Cloth");
    let second = sc.card(A, Battlefield, "Test Banner Cloth");
    let third = sc.card(B, Battlefield, "Test Banner Cloth");
    sc.card(A, Hand, "Test Fade Cloth");
    let mut s = Script::new(sc.build());
    assert_eq!(stats(&s.st, first), (2, 2));
    assert!(!chars(&s.st, source).is(CardType::Creature));
    assert!(!chars(&s.st, third).is(CardType::Creature));
    let words = rules_text(s.st.card_def(source)).join(" ");
    assert!(words.contains("its mana value"), "{words}");
    s.cast("Test Fade Cloth").target_object(second).pay();
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.pass_all();
        assert!(!chars(&g.st, first).is(CardType::Creature));
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
#[test]
fn cr_109_5_use_the_equipment_controllers_current_life() {
    let spell = dynamic(
        "AffectedDefined$ Equipped | Affected$ Creature",
        "X",
        "YourLifeTotal",
    )
    .replace("Types:Enchantment", "Types:Artifact Equipment\nK:Equip:1");
    let mut sc = scene(&spell);
    let source = sc.card(A, Battlefield, NAME);
    let bearer = sc.card(B, Battlefield, "Test Glaring Cat");
    sc.attach(source, bearer);
    sc.life(A, 3);
    sc.card(A, Hand, "Test Calm Dawn");
    let mut s = Script::new(sc.build());
    assert_eq!(stats(&s.st, bearer), (3, 3));
    s.cast("Test Calm Dawn").pay().pass_all();
    assert_eq!(stats(&s.st, bearer), (5, 5));
}
#[test]
fn cr_107_1b_keep_signed_life_when_setting_a_base_value() {
    let mut sc = scene(&dynamic("Affected$ Creature", "X", "YourLifeTotal"));
    sc.card(A, Battlefield, NAME);
    let bearer = sc.card(B, Battlefield, "Test Glaring Cat");
    sc.life(A, -3);
    assert_eq!(stats(&sc.build(), bearer), (-3, -3));
}
#[test]
fn each_uses_its_own_counters_and_a_global_count_uses_the_source_controller() {
    let spell = dynamic("Affected$ Creature", "AffectedX", "CardCounters.LOYALTY");
    let mut sc = scene(&spell);
    sc.card(A, Battlefield, NAME);
    let a = sc.card(A, Battlefield, "Test Glaring Cat");
    let b = sc.card(B, Battlefield, "Test Glaring Cat");
    sc.counters(a, CounterKind::LOYALTY, 2);
    sc.counters(b, CounterKind::LOYALTY, 4);
    let st = sc.build();
    assert_eq!(stats(&st, a), (2, 2));
    assert_eq!(stats(&st, b), (4, 4));
    let mut sc = scene(&dynamic(
        "Affected$ Creature",
        "X",
        "Valid Creature.YouCtrl",
    ));
    sc.card(A, Battlefield, NAME);
    sc.card(A, Battlefield, "Test Glaring Cat");
    let b = sc.card(B, Battlefield, "Test Glaring Cat");
    sc.card(A, Hand, "Test Glaring Cat");
    let mut s = Script::new(sc.build());
    assert_eq!(stats(&s.st, b), (1, 1));
    s.cast("Test Glaring Cat").pay().pass_all();
    assert_eq!(stats(&s.st, b), (2, 2));
}
#[test]
fn reject_power_dependent_and_mixed_base_values() {
    for bad in [
        dynamic("Affected$ Creature", "X", "CardPower"),
        dynamic("Affected$ Creature", "AffectedX", "YourLifeTotal"),
        dynamic("Affected$ Creature", "X", "YourLifeTotal").replace("SetPower$ X", "SetPower$ 2"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
