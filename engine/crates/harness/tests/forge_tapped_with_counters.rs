//! D-532. See docs/rules-notes/d532-tapped-with-counters.md.
use card_model::{CardType, CounterKind, describe::rules_text};
use engine_core::{
    Event, GameConfig, OptionDesc, PlayerId, layers::chars, mana::ManaType, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const RIFT: &str = "Name:Test Charge Rift\nManaCost:no cost\nTypes:Land\n\
R:Event$ Moved | ValidCard$ Card.Self | Destination$ Battlefield | ReplaceWith$ Rest | ReplacementResult$ Updated | Description$ Text.\n\
SVar:Rest:DB$ Tap | Defined$ Self | ETB$ True | SubAbility$ Dust\n\
SVar:Dust:DB$ PutCounter | Defined$ Self | ETB$ True | CounterType$ CHARGE | CounterNum$ 2\n\
A:AB$ Mana | Cost$ T SubCounter<1/CHARGE> | Produced$ Any | SpellDescription$ Text.\nOracle:Text.";
const FLOW: &str = "Name:Test Early Flow\nManaCost:0\nTypes:Enchantment\n\
R:Event$ Moved | ValidCard$ Land.YouCtrl | Destination$ Battlefield | ReplaceWith$ Ready | ReplacementResult$ Updated | ActiveZones$ Battlefield | Description$ Text.\n\
SVar:Ready:DB$ Untap | ETB$ True | Defined$ ReplacedCard\nOracle:Text.";
const BEAST: &str = "Name:Test Mossy Cat\nManaCost:0\nTypes:Creature Cat\nPT:4/4\n\
R:Event$ Moved | ValidCard$ Card.Self | Destination$ Battlefield | ReplaceWith$ Wait | ReplacementResult$ Updated | Description$ Text.\n\
SVar:Wait:DB$ Tap | Defined$ Self | ETB$ True | SubAbility$ Dust\n\
SVar:Dust:DB$ PutCounter | Defined$ Self | ETB$ True | CounterType$ CHARGE | CounterNum$ 3\n\
S:Mode$ Continuous | AffectedDefined$ Self | Affected$ Card.counters_GE1_CHARGE | AddType$ Land | RemoveCardTypes$ True | Description$ Text.\nOracle:Text.";
const DOUBLE: &str = "Name:Test Spark Gone\nManaCost:0\nTypes:Enchantment\n\
R:Event$ AddCounter | ActiveZones$ Battlefield | ValidCard$ Permanent.YouCtrl+inZoneBattlefield | EffectOnly$ True | ReplaceWith$ More | Description$ Text.\n\
SVar:More:DB$ ReplaceCounter | ChooseCounter$ True | Amount$ N\n\
SVar:N:ReplaceCount$CounterNum/Twice\nOracle:Text.";
fn setup() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(&[RIFT, FLOW, BEAST, DOUBLE], &[]),
        532,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 16);
    }
    sc.turn(A, Step::PrecombatMain);
    sc
}
#[test]
fn cr_616_1_apply_the_combined_replacement_once_in_either_order() {
    for ready_first in [false, true] {
        let mut sc = setup();
        let ready = sc.card(A, Battlefield, "Test Early Flow");
        let rift = sc.card(A, Hand, "Test Charge Rift");
        let mut s = Script::new(sc.build());
        let description = rules_text(s.st.card_def(rift)).join(" ");
        assert!(
            description.contains("enters tapped with two charge counters"),
            "{description}"
        );
        s.pick(
            "land",
            |_, o| matches!(o,OptionDesc::PlayLand{card}if *card==rift),
        );
        let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut replay] {
            let first = if ready_first { ready } else { rift };
            g.pick(
                "first",
                |_, o| matches!(o,OptionDesc::Replacement{source,..}if *source==first),
            );
            let id = g.find(A, Battlefield, "Test Charge Rift").unwrap();
            assert_eq!(g.st.object(id).tapped, ready_first);
            assert_eq!(g.st.object(id).counters_of(CounterKind::CHARGE), 2);
            assert_eq!(
                g.count(|e| matches!(e, Event::Tapped { .. } | Event::Untapped { .. })),
                0
            );
            if !ready_first {
                g.tap("Test Charge Rift", ManaType::Blue);
                assert_eq!(g.st.object(id).counters_of(CounterKind::CHARGE), 1);
            }
        }
        assert_eq!(save_json(&s.st), save_json(&replay.st));
    }
}
#[test]
fn cr_122_6_counters_can_be_doubled_and_change_the_permanents_type() {
    let mut sc = setup();
    sc.card(A, Battlefield, "Test Spark Gone");
    sc.card(A, Hand, "Test Mossy Cat");
    let mut s = Script::new(sc.build());
    s.cast("Test Mossy Cat").pass_all();
    let id = s.find(A, Battlefield, "Test Mossy Cat").unwrap();
    assert_eq!(s.st.object(id).counters_of(CounterKind::CHARGE), 6);
    assert!(s.st.object(id).tapped);
    let c = chars(&s.st, id);
    assert!(c.is(CardType::Land) && !c.is(CardType::Creature));
}
#[test]
fn reject_unrelated_secondary_instructions() {
    for script in [
        RIFT.replace("CounterNum$ 2", "CounterNum$ 2 | SubAbility$ Rest"),
        RIFT.replace("Defined$ Self", "Defined$ ReplacedCard"),
        RIFT.replace("CounterNum$ 2", "CounterNum$ X"),
        RIFT.replace("Dust:DB$ PutCounter", "Dust:DB$ Untap"),
    ] {
        assert!(!forge_test_blockers(&script).is_empty(), "{script}");
    }
}
