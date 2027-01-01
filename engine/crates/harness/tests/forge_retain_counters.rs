//! D-2376. See docs/rules-notes/d2376-retained-counters.md.
use card_model::{CounterKind as C, describe::rules_text};
use engine_core::{GameConfig, ObjectId, PlayerId, testing::Scenario, turn::Step, zones::Zone::*};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const BEAR:&str="Name:Test Old Bear
ManaCost:1 G
Types:Creature Bear
PT:0/0
K:Vigilance
K:etbCounter:P1P1:2
T:Mode$ Phase | Phase$ Upkeep | ValidPlayer$ You | TriggerZones$ Battlefield | Execute$ Check | TriggerDescription$ Text.
SVar:Check:DB$ Branch | BranchConditionSVar$ Strength | BranchConditionSVarCompare$ GT16 | TrueSubAbility$ Shrink | FalseSubAbility$ Grow
SVar:Strength:Count$CardPower
SVar:Grow:DB$ MultiplyCounter | CounterType$ P1P1 | Defined$ Self
SVar:Shrink:DB$ RemoveCounter | Defined$ Self | CounterType$ P1P1 | CounterNum$ Extra | RememberRemoved$ True | SubAbility$ Heal
SVar:Extra:Count$CardCounters.P1P1/Minus.1
SVar:Heal:DB$ GainLife | LifeAmount$ Used | SubAbility$ End
SVar:Used:Count$RememberedSize
SVar:End:DB$ Cleanup | ClearRemembered$ True
Oracle:Text.";
const LEAVE: &str = "Name:Test Old Mist\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | ValidTgts$ Creature | Origin$ Battlefield | Destination$ Hand | SpellDescription$ Text.\nOracle:Text.";
const BOOST: &str = "Name:Test Old Growth\nManaCost:0\nTypes:Instant\nA:SP$ Pump | ValidTgts$ Creature | NumAtt$ +4 | NumDef$ +4 | SpellDescription$ Text.\nOracle:Text.";
const DOUBLE:&str="Name:Test Old Grove
ManaCost:2
Types:Enchantment
R:Event$ AddCounter | ActiveZones$ Battlefield | ValidCard$ Creature.YouCtrl+inZoneBattlefield | EffectOnly$ True | ValidCounterType$ P1P1 | ReplaceWith$ More | Description$ Text.
SVar:More:DB$ ReplaceCounter | ChooseCounter$ True | Amount$ Added
SVar:Added:ReplaceCount$CounterNum/Twice
Oracle:Text.";

fn setup(card: &str, n: u32, doubler: bool) -> (Script, ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[card, LEAVE, BOOST, DOUBLE], &[]),
        2376,
    );
    sc.turn(B, Step::End);
    for p in [A, B] {
        sc.library(p, "Forest", 5);
    }
    let id = sc.card(A, Battlefield, "Test Old Bear");
    if n > 0 {
        sc.counters(id, C::PlusOne, n);
    }
    sc.counters(id, C::CHARGE, 3);
    if doubler {
        sc.card(A, Battlefield, "Test Old Grove");
    }
    sc.cards(B, Hand, &["Test Old Growth", "Test Old Mist"]);
    let mut s = Script::new(sc.build());
    s.pass_all();
    assert_eq!(s.st.turn.step, Step::Upkeep);
    assert_eq!(s.st.stack.len(), 1);
    (s, id)
}
#[test]
fn at_the_limit_double_by_placing_counters_and_allow_placement_replacements() {
    for (doubler, after) in [(false, 32), (true, 48)] {
        let (mut s, id) = setup(BEAR, 16, doubler);
        let text = rules_text(s.st.card_def(id)).join(" ");
        assert!(
            text.contains("all but") && text.contains("removed this way"),
            "{text}"
        );
        s.pass_all();
        assert_eq!(s.st.object(id).counters_of(C::PlusOne), after);
        assert_eq!(s.st.object(id).counters_of(C::CHARGE), 3);
        assert_eq!(s.st.player(A).life, 40);
    }
}
#[test]
fn above_the_limit_leave_one_and_use_only_the_removed_kind() {
    let (mut s, id) = setup(BEAR, 17, true);
    s.pass_all();
    assert_eq!(s.st.object(id).counters_of(C::PlusOne), 1);
    assert_eq!(s.st.object(id).counters_of(C::CHARGE), 3);
    assert_eq!(s.st.player(A).life, 56);
}
#[test]
fn power_is_checked_on_resolution_but_only_removed_counters_give_life() {
    let (mut s, id) = setup(BEAR, 14, false);
    s.pass()
        .cast("Test Old Growth")
        .target_object(id)
        .pay()
        .pass_all();
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.pass_all();
        assert_eq!(g.st.object(id).counters_of(C::PlusOne), 1);
        assert_eq!(g.st.player(A).life, 53);
    }
    assert_eq!(save_json(&s.st), save_json(&saved.st));
}
#[test]
fn no_removal_for_a_departed_source() {
    let (mut s, id) = setup(BEAR, 20, false);
    s.pass()
        .cast("Test Old Mist")
        .target_object(id)
        .pay()
        .pass_all()
        .pass_all();
    assert!(s.find(A, Hand, "Test Old Bear").is_some());
    assert_eq!(s.st.player(A).life, 40);
}
#[test]
fn keep_an_arbitrary_positive_number_or_fewer_without_adding_any() {
    let large = BEAR
        .replace("PT:0/0", "PT:18/1")
        .replace("Minus.1", "Minus.3");
    for n in [0, 1, 2, 3, 4, 8] {
        let (mut s, id) = setup(&large, n, false);
        s.pass_all();
        assert_eq!(s.st.object(id).counters_of(C::PlusOne), n.min(3));
        assert_eq!(s.st.player(A).life, 40 + n.saturating_sub(3) as i32);
    }
}
#[test]
fn mismatched_counts_and_result_variables_remain_blocked() {
    for change in [
        "CardCounters.CHARGE/Minus.1",
        "CardCounters.P1P1/Minus.0",
        "CardCounters.P1P1/Minus.2/Plus.1",
        "CardPower/Minus.1",
    ] {
        let bad = BEAR.replace("CardCounters.P1P1/Minus.1", change);
        assert!(!forge_test_blockers(&bad).is_empty(), "{change}");
    }
    assert!(!forge_test_blockers(&BEAR.replace("RememberedSize", "RememberedNumber")).is_empty());
}
