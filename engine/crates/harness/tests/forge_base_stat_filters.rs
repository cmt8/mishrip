//! D-1403. See docs/rules-notes/d1403-base-stat-filters.md.
use card_model::{
    ContinuousEffect::{self, *},
    CounterKind::PlusOne,
    describe::rules_text,
};
use engine_core::{
    GameConfig, ObjectId, PlayerId,
    actions::{GameAction, execute},
    layers::chars,
    testing::Scenario,
    turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const STAFF:&str="Name:Test Meadow Staff
ManaCost:2
Types:Artifact Equipment
S:Mode$ Continuous | AffectedDefined$ Equipped | Affected$ Creature | AddPower$ X | AddToughness$ X | Description$ Text.
K:Equip:2
SVar:X:Count$Valid Creature.basePowerEQ1+YouCtrl,Creature.baseToughnessEQ1+YouCtrl
Oracle:Text.";
const WATCH:&str="Name:Test Meadow Hall
ManaCost:1
Types:Enchantment
T:Mode$ ChangesZoneAll | ValidCards$ Creature.basePowerEQ1+baseToughnessEQ1+YouCtrl | Destination$ Battlefield | TriggerZones$ Battlefield | Execute$ Heal | TriggerDescription$ Text.
SVar:Heal:DB$ GainLife | LifeAmount$ 2
Oracle:Whenever one or more creatures enter, gain life.";
const WISP: &str = "Name:Test Meadow Wisp\nManaCost:0\nTypes:Creature Spirit\nPT:1/1\nK:etbCounter:P1P1:2\nOracle:Text.";
const FOX: &str = "Name:Test Meadow Fox\nManaCost:0\nTypes:Creature Fox\nPT:3/1\nOracle:";
const CAT: &str = "Name:Test Meadow Cat\nManaCost:0\nTypes:Creature Cat\nPT:1/4\nOracle:";
const RAT: &str = "Name:Test Meadow Rat\nManaCost:0\nTypes:Creature Rat\nPT:3/3\nOracle:";
const TREE: &str = "Name:Test Meadow Tree\nManaCost:1\nTypes:Creature Treefolk\nPT:*/*\nS:Mode$ Continuous | CharacteristicDefining$ True | SetPower$ X | SetToughness$ X | Description$ Text.\nSVar:X:Count$Valid Creature.YouCtrl\nOracle:Text.";
const GAIN: &str = "Name:Test Meadow Wish\nManaCost:0\nTypes:Sorcery\nA:SP$ GainLife | LifeAmount$ X | SpellDescription$ Text.\nSVar:X:Count$Valid Creature.YouCtrl+basePowerEQ1+baseToughnessEQ4\nOracle:Text.";
fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[STAFF, WATCH, WISP, FOX, CAT, RAT, TREE, GAIN], &[]),
        1403,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 6);
    }
    sc
}
fn affect(s: &mut Script, id: ObjectId, effects: Vec<ContinuousEffect>) {
    let card = s.st.object(id).card;
    execute(
        &mut s.st,
        GameAction::AddContinuous {
            source: id,
            card,
            controller: A,
            affected: vec![id],
            effects,
            until_end_of_turn: false,
        },
    );
}
fn stats(s: &Script, id: ObjectId) -> (i32, i32) {
    let c = chars(&s.st, id);
    (c.power.unwrap(), c.toughness.unwrap())
}
#[test]
fn cr_208_4b_count_once_after_setting_and_before_modifiers() {
    let mut sc = scene();
    let staff = sc.card(A, Battlefield, "Test Meadow Staff");
    let bearer = sc.card(A, Battlefield, "Test Meadow Wisp");
    let fox = sc.card(A, Battlefield, "Test Meadow Fox");
    sc.counters(fox, PlusOne, 1);
    let cat = sc.card(A, Battlefield, "Test Meadow Cat");
    let rat = sc.card(A, Battlefield, "Test Meadow Rat");
    sc.card(B, Battlefield, "Test Meadow Wisp");
    sc.attach(staff, bearer);
    sc.card(A, Hand, "Test Meadow Wish");
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(staff)).join(" ");
    assert!(
        text.contains("base power 1") && text.contains("base toughness 1"),
        "{text}"
    );
    assert_eq!(stats(&s, bearer), (4, 4));
    affect(&mut s, rat, vec![ModifyPT(-2, -2)]);
    assert_eq!(stats(&s, rat), (1, 1));
    assert_eq!(stats(&s, bearer), (4, 4));
    affect(&mut s, fox, vec![SetPT(3, 2)]);
    assert_eq!(stats(&s, bearer), (3, 3));
    affect(&mut s, cat, vec![SwitchPT]);
    assert_eq!(stats(&s, cat), (4, 1));
    affect(&mut s, rat, vec![SetPT(1, 4), ModifyPT(5, 5)]);
    assert_eq!(stats(&s, bearer), (4, 4));
    s.cast("Test Meadow Wish").pass_all();
    assert_eq!(s.st.player(A).life, 42);
}
#[test]
fn cr_603_6a_entry_checks_both_base_values_ignoring_entry_counters() {
    let mut sc = scene();
    sc.card(A, Battlefield, "Test Meadow Hall");
    sc.cards(A, Hand, &["Test Meadow Fox", "Test Meadow Wisp"]);
    let mut s = Script::new(sc.build());
    s.cast("Test Meadow Fox").pass_all();
    assert!(s.st.stack.is_empty());
    s.cast("Test Meadow Wisp").pass_all();
    let wisp = s.find(A, Battlefield, "Test Meadow Wisp").unwrap();
    assert_eq!(stats(&s, wisp), (3, 3));
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.pass_all();
        assert_eq!(g.st.player(A).life, 42);
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
#[test]
fn cr_613_4a_base_pair_includes_a_changing_characteristic_definition() {
    let mut sc = scene();
    let staff = sc.card(A, Battlefield, "Test Meadow Staff");
    let tree = sc.card(A, Battlefield, "Test Meadow Tree");
    let bearer = sc.card(B, Battlefield, "Test Meadow Rat");
    sc.attach(staff, bearer);
    sc.counters(tree, PlusOne, 1);
    sc.card(A, Hand, "Test Meadow Rat");
    let mut s = Script::new(sc.build());
    assert_eq!(stats(&s, tree), (2, 2));
    assert_eq!(stats(&s, bearer), (4, 4));
    s.cast("Test Meadow Rat").pass_all();
    assert_eq!(stats(&s, bearer), (3, 3));
}
#[test]
fn reject_circular_counts_repeated_properties_and_earlier_sublayers() {
    for bad in [
        TREE.replace("Creature.YouCtrl", "Creature.YouCtrl+basePowerEQ1"),
        STAFF.replace("basePowerEQ1", "powerEQ1"),
        STAFF
            .replace("AddPower$", "SetPower$")
            .replace("AddToughness$", "SetToughness$"),
        WATCH.replace("basePowerEQ1", "basePowerEQ2+basePowerEQ1"),
        WATCH.replace("baseToughnessEQ1", "baseToughnessEQX"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
