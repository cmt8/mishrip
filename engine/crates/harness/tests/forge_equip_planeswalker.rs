//! D-1602. CR 208.5, 613.4c, 702.6e. See docs/rules-notes/d1602-equip-planeswalker.md.
use card_model::{CardType, CounterKind, describe::rules_text};
use engine_core::{
    Event, GameConfig, ObjectId, OptionDesc, PlayerId, layers::chars, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const STAFF:&str="Name:Test Emerald Staff
ManaCost:1
Types:Artifact Equipment
K:Equip:1:Planeswalker.YouCtrl:planeswalker
K:Equip:2
S:Mode$ Continuous | AffectedDefined$ Equipped | Affected$ Creature | AddPower$ N | AddToughness$ N | Description$ Text.
SVar:N:Equipped$CardCounters.ALL
S:Mode$ Continuous | AffectedDefined$ Equipped | Affected$ Permanent | RemoveType$ Planeswalker | AddType$ Creature | Description$ Text.
Oracle:Equipped creature gets +1/+1 for each counter on it.\\nEquipped permanent is a creature and isn't a planeswalker.\\nEquip planeswalker {1}\\nEquip {2}";
const PLAIN: &str = "Name:Test Faded Staff\nManaCost:2\nTypes:Artifact Equipment\nK:Equip:1:Planeswalker.YouCtrl:planeswalker\nOracle:Equip planeswalker {1}";
const WALKER: &str = "Name:Test Emerald Guide\nManaCost:2\nTypes:Planeswalker\nLoyalty:3\n\
A:AB$ GainLife | Cost$ AddCounter<1/LOYALTY> | Planeswalker$ True | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:[+1]: You gain 1 life.";
const FOX: &str = "Name:Test Emerald Fox\nManaCost:2\nTypes:Creature Fox\nPT:2/3\nOracle:";
const HIT: &str = "Name:Test Emerald Spark\nManaCost:0\nTypes:Instant\nA:SP$ DealDamage | ValidTgts$ Any | NumDmg$ 2 | SpellDescription$ Text.\nOracle:Text.";
const TAKE: &str = "Name:Test Emerald Capture\nManaCost:0\nTypes:Instant\nA:SP$ GainControl | ValidTgts$ Permanent | SpellDescription$ Text.\nOracle:Text.";
fn setup() -> (Scenario, ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[STAFF, PLAIN, WALKER, FOX, HIT, TAKE], &[]),
        1602,
    );
    for p in [A, B] {
        sc.library(p, "Island", 10);
    }
    sc.turn(A, Step::PrecombatMain);
    sc.cards(A, Battlefield, &["Forest"; 3]);
    let guide = sc.card(A, Battlefield, "Test Emerald Guide");
    sc.counters(guide, CounterKind::LOYALTY, 3);
    (sc, guide)
}
fn offered(s: &Script, id: ObjectId) -> bool {
    s.has(|_, o| matches!(o,OptionDesc::ActivateAbility{source,..} if *source==id))
}
#[test]
fn the_creature_keeps_loyalty_abilities_and_damage_no_longer_removes_loyalty() {
    let (mut sc, guide) = setup();
    let staff = sc.card(A, Battlefield, "Test Emerald Staff");
    sc.card(A, Hand, "Test Emerald Spark");
    let other = sc.card(B, Battlefield, "Test Emerald Guide");
    sc.counters(other, CounterKind::LOYALTY, 3);
    let fox = sc.card(A, Battlefield, "Test Emerald Fox");
    sc.counters(fox, CounterKind::PlusOne, 2);
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(staff)).join(" ");
    assert!(
        text.contains("target planeswalker you control")
            && text.contains("for each counter on it")
            && text.contains("Equipped permanent becomes a creature"),
        "{text}"
    );
    s.activate("Test Emerald Staff");
    assert_eq!(s.options().len(), 1);
    s.target_object(guide).pay();
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.pass_all();
        assert_eq!(g.st.object(staff).attached_to, Some(guide));
        let c = chars(&g.st, guide);
        assert!(c.is(CardType::Creature) && !c.is(CardType::Planeswalker));
        assert_eq!((c.power, c.toughness), (Some(3), Some(3)));
        g.activate("Test Emerald Guide").pass_all();
        assert!(!offered(g, guide));
        assert_eq!(chars(&g.st, guide).power, Some(4));
        g.cast("Test Emerald Spark").target_object(guide).pass_all();
        assert_eq!(g.st.object(guide).counters_of(CounterKind::LOYALTY), 4);
        assert_eq!(g.st.object(guide).damage_marked, 2);
        // Only the ordinary equip ability is available now.
        g.activate("Test Emerald Staff")
            .target_object(fox)
            .pay()
            .pass_all();
        assert!(chars(&g.st, guide).is(CardType::Planeswalker));
        assert_eq!(chars(&g.st, guide).power, None);
        assert_eq!(g.st.object(staff).attached_to, Some(fox));
        assert_eq!(chars(&g.st, fox).power, Some(6));
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
#[test]
fn every_counter_counts_including_plus_one_counters_in_their_own_right() {
    let (mut sc, guide) = setup();
    sc.counters(guide, CounterKind::PlusOne, 1);
    sc.card(A, Battlefield, "Test Emerald Staff");
    let mut s = Script::new(sc.build());
    s.activate("Test Emerald Staff")
        .target_object(guide)
        .pay()
        .pass_all();
    assert_eq!(chars(&s.st, guide).power, Some(5));
}
#[test]
fn a_noncreature_is_attached_then_loses_the_equipment_at_the_next_check() {
    let (mut sc, guide) = setup();
    let staff = sc.card(A, Battlefield, "Test Faded Staff");
    let mut s = Script::new(sc.build());
    s.activate("Test Faded Staff")
        .target_object(guide)
        .pay()
        .pass_all();
    assert_eq!(
        s.count(|e| matches!(e,Event::Attached{aura,to} if *aura==staff&&*to==guide)),
        1
    );
    assert_eq!(
        s.count(|e| matches!(e,Event::Unattached{object} if *object==staff)),
        1
    );
    assert_eq!(s.st.object(staff).attached_to, None);
}
#[test]
fn a_target_that_changes_controllers_is_illegal() {
    let (mut sc, guide) = setup();
    let staff = sc.card(A, Battlefield, "Test Emerald Staff");
    sc.card(B, Hand, "Test Emerald Capture");
    let mut s = Script::new(sc.build());
    s.activate("Test Emerald Staff")
        .target_object(guide)
        .pay()
        .pass()
        .cast("Test Emerald Capture")
        .target_object(guide)
        .pass_all()
        .pass_all();
    assert_eq!(chars(&s.st, guide).controller, B);
    assert_eq!(s.st.object(staff).attached_to, None);
    assert!(!offered(&s, staff));
}
#[test]
fn reject_qualified_walkers_and_mismatched_counter_references() {
    for name in [
        STAFF.replace("Planeswalker.YouCtrl", "Planeswalker.OppCtrl"),
        STAFF.replace("Planeswalker.YouCtrl", "Planeswalker.YouCtrl+Legendary"),
        STAFF.replace("Equipped$CardCounters.ALL", "Equipped$CardCounters.UNKNOWN"),
    ] {
        assert!(!forge_test_blockers(&name).is_empty(), "{name}");
    }
}
