//! D-757. See docs/rules-notes/d757-mana-counter.md.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    ChoiceKind, Event, GameConfig, PlayerId, mana::ManaType::Blue, player_view, testing::Scenario,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const TOWER: &str = "Name:Test Blue Tower\nManaCost:2\nTypes:Artifact\n\
A:AB$ Mana | Cost$ T PayLife<1> | Produced$ U | SubAbility$ Add | SpellDescription$ Text.\n\
SVar:Add:DB$ PutCounter | CounterType$ CHARGE | CounterNum$ 1\nOracle:Text.";
const TWICE: &str = "Name:Test Blue Reflection\nManaCost:2\nTypes:Enchantment\n\
R:Event$ AddCounter | ActiveZones$ Battlefield | ValidCard$ Permanent.YouCtrl+inZoneBattlefield | EffectOnly$ True | ReplaceWith$ More | Description$ Text.\n\
SVar:More:DB$ ReplaceCounter | ChooseCounter$ True | Amount$ X\nSVar:X:ReplaceCount$CounterNum/Twice\nOracle:Text.";
const GOAL: &str = "Name:Test Blue Marble\nManaCost:U\nTypes:Artifact\nOracle:";
const WATCH: &str = "Name:Test Blue Chime\nManaCost:2\nTypes:Enchantment\n\
T:Mode$ CounterAddedOnce | CounterType$ CHARGE | ValidCard$ Permanent.Other+YouCtrl+inZoneBattlefield | TriggerZones$ Battlefield | Execute$ Gain | TriggerDescription$ Text.\n\
SVar:Gain:DB$ GainLife | LifeAmount$ 2\nOracle:Text.";
fn setup(tower: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[tower, TWICE, GOAL, WATCH], &[]),
        757,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 10);
    }
    sc.card(A, Hand, "Test Blue Marble");
    sc
}
#[test]
fn a_tap_with_life_adds_mana_then_a_separately_replaceable_counter() {
    for double in [false, true] {
        let mut sc = setup(TOWER);
        let tower = sc.card(A, Battlefield, "Test Blue Tower");
        if double {
            sc.card(A, Battlefield, "Test Blue Reflection");
        }
        let mut s = Script::new(sc.build());
        let text = rules_text(s.st.card_def(tower)).join(" ");
        assert!(
            text.contains("Add {U}") && text.contains("charge counter"),
            "{text}"
        );
        s.tap("Test Blue Tower", Blue);
        assert_eq!(s.st.player(A).life, 39);
        assert_eq!(s.st.player(A).mana_pool.total(), 1);
        assert!(s.st.stack.is_empty());
        assert!(s.st.object(tower).tapped);
        assert_eq!(
            s.st.object(tower).counters_of(CounterKind::CHARGE),
            if double { 2 } else { 1 }
        );
        let mana = s
            .events
            .iter()
            .position(|e| matches!(e,Event::ManaAdded{source:Some(id),mana:Blue,..} if *id==tower))
            .unwrap();
        let counter = s
            .events
            .iter()
            .position(|e| matches!(e,Event::CountersPut{object,..} if *object==tower))
            .unwrap();
        assert!(mana < counter);
    }
}
#[test]
fn a_nonmana_trigger_waits_until_the_spell_is_paid_for() {
    let text = TOWER
        .replace(" PayLife<1>", "")
        .replace(" | CounterNum$ 1", " | Defined$ Self");
    let mut sc = setup(&text);
    let tower = sc.card(A, Battlefield, "Test Blue Tower");
    sc.card(A, Battlefield, "Test Blue Chime");
    let mut s = Script::new(sc.build());
    s.cast("Test Blue Marble");
    assert_eq!(s.kind(), ChoiceKind::PayMana);
    let mark = s.events.len();
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.tap("Test Blue Tower", Blue);
        assert_eq!(g.st.object(tower).counters_of(CounterKind::CHARGE), 1);
        assert_eq!(g.st.stack.len(), 2);
        assert_eq!(g.st.player(A).life, 40);
        assert_eq!(g.st.player(A).mana_pool.total(), 0);
        g.pass_all();
        assert_eq!(g.st.player(A).life, 42);
        assert_eq!(g.st.stack.len(), 1);
        g.pass_all();
        assert!(g.find(A, Battlefield, "Test Blue Marble").is_some());
    }
    assert_eq!(&s.events[mark..], saved.events);
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
    assert_eq!(player_view(&s.st, B), player_view(&saved.st, B));
}
#[test]
fn leave_targets_changing_stats_and_sacrificed_sources_blocked() {
    for text in [
        TOWER.replace("DB$ PutCounter", "DB$ PutCounter | ValidTgts$ Creature"),
        TOWER.replace("CHARGE", "P1P1"),
        TOWER.replace("CHARGE", "Flying"),
        TOWER.replace("T PayLife<1>", "T Sac<1/CARDNAME>"),
        TOWER.replace(
            "CounterNum$ 1",
            "CounterNum$ X\nSVar:X:Count$Valid Land.YouCtrl",
        ),
    ] {
        assert!(!forge_test_blockers(&text).is_empty(), "{text}");
    }
}
