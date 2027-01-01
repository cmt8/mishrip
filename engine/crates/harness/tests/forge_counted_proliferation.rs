//! D-1133. See docs/rules-notes/d1133-counted-proliferation.md.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, Response, testing::Scenario, turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const DEVICE: &str = "Name:Test Bloom Dial\nManaCost:2\nTypes:Artifact\n\
A:AB$ Proliferate | Cost$ T | Amount$ X | SpellDescription$ Text.\n\
SVar:X:Count$Valid Creature.YouCtrl+!token+ThisTurnEntered\nOracle:Text.";
const SPELL: &str = "Name:Test Waves\nManaCost:X U\nTypes:Sorcery\n\
A:SP$ Proliferate | Amount$ X | SpellDescription$ Text.\nSVar:X:Count$xPaid\nOracle:Proliferate X times.";
const FOX: &str = "Name:Test Field Fox\nManaCost:0\nTypes:Creature Fox\nPT:2/2\nOracle:";
const KILL: &str = "Name:Test Winter\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const DOUBLE: &str = "Name:Test Bloom Echo\nManaCost:2\nTypes:Enchantment\n\
R:Event$ Proliferate | ActiveZones$ Battlefield | ValidPlayer$ You | ReplaceWith$ More | Description$ Text.\n\
SVar:More:DB$ ReplaceEffect | VarName$ Num | VarValue$ ReplaceCount$Num/Twice\nOracle:If you would proliferate, proliferate twice instead.";
fn scene(device: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[device, SPELL, FOX, KILL, DOUBLE], &[]),
        1133,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Island", 8);
    }
    sc.cards(A, Battlefield, &["Island", "Island", "Island"]);
    sc
}
#[test]
fn read_the_current_creatures_at_resolution_excluding_earlier_entries_and_departures() {
    for kill in [true, false] {
        let mut sc = scene(DEVICE);
        let dial = sc.card(A, Battlefield, "Test Bloom Dial");
        sc.counters(dial, CounterKind::CHARGE, 1);
        sc.card(A, Battlefield, "Test Field Fox");
        sc.cards(A, Hand, &["Test Field Fox", "Test Winter"]);
        let mut g = Script::new(sc.build());
        let words = rules_text(g.st.card_def(dial)).join(" ");
        assert!(
            words.contains("Proliferate X times")
                && words.contains("nontoken creatures you control")
                && words.contains("entered this turn"),
            "{words}"
        );
        g.cast("Test Field Fox").pass_all();
        let fox = *g.st.zones.battlefield.last().unwrap();
        g.activate("Test Bloom Dial").pay();
        if kill {
            g.cast("Test Winter").target_object(fox).pass_all();
        }
        g.pass_all();
        if !kill {
            assert_eq!(g.kind(), ChoiceKind::Proliferate);
            g.pick("dial", |_, o| *o == OptionDesc::Card { card: dial });
        }
        assert_eq!(g.kind(), ChoiceKind::Priority);
        assert_eq!(
            g.st.object(dial).counters_of(CounterKind::CHARGE),
            if kill { 1 } else { 2 }
        );
    }
}
#[test]
fn the_first_proliferation_cannot_change_the_number_remaining() {
    let mut sc = scene(&DEVICE.replace("!token+ThisTurnEntered", "counters_EQ1_P1P1"));
    sc.card(A, Battlefield, "Test Bloom Dial");
    let ids = sc.cards(A, Battlefield, &["Test Field Fox", "Test Field Fox"]);
    for &id in &ids {
        sc.counters(id, CounterKind::PlusOne, 1);
    }
    let mut g = Script::new(sc.build());
    g.activate("Test Bloom Dial").pay().pass_all();
    g.respond(Response::Pick(vec![0, 1]));
    assert_eq!(g.kind(), ChoiceKind::Proliferate);
    let mut saved = Script::new(load_json(&save_json(&g.st)).unwrap());
    for s in [&mut g, &mut saved] {
        s.pick("first", |_, o| *o == OptionDesc::Card { card: ids[0] });
        assert_eq!(s.st.object(ids[0]).counters_of(CounterKind::PlusOne), 3);
        assert_eq!(s.st.object(ids[1]).counters_of(CounterKind::PlusOne), 2);
        assert_eq!(s.kind(), ChoiceKind::Priority);
    }
    assert_eq!(g.st.state_hash(), saved.st.state_hash());
}
#[test]
fn x_is_paid_once_and_replacements_apply_to_each_proliferation() {
    for x in [0, 2] {
        let mut sc = scene(DEVICE);
        let echo = sc.card(A, Battlefield, "Test Bloom Echo");
        sc.counters(echo, CounterKind::CHARGE, 1);
        sc.card(A, Hand, "Test Waves");
        let mut g = Script::new(sc.build());
        g.cast("Test Waves").x(x).pay().pass_all();
        for i in 0..2 * x {
            assert_eq!(g.kind(), ChoiceKind::Proliferate);
            g.respond(Response::Pick(if i == 1 { vec![] } else { vec![0] }));
        }
        assert_eq!(g.kind(), ChoiceKind::Priority);
        assert_eq!(
            g.st.object(echo).counters_of(CounterKind::CHARGE),
            if x == 0 { 1 } else { 4 }
        );
    }
}
#[test]
fn unsupported_values_stay_blocked() {
    for bad in [
        DEVICE.replace("Amount$ X", "Amount$ 0"),
        DEVICE.replace("Amount$ X", "Amount$ Y"),
        DEVICE.replace(
            "Count$Valid Creature.YouCtrl+!token+ThisTurnEntered",
            "Count$YourLifeTotal",
        ),
        DEVICE.replace("ThisTurnEntered", "ThisTurnEntered_Zone"),
        SPELL.replace("X U", "U"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
