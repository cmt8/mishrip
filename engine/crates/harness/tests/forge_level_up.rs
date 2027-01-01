//! A creature's current level determines its base stats and granted abilities.

use card_model::{CounterKind, Keyword, describe::rules_text};
use engine_core::{
    GameConfig, ObjectId, OptionDesc, PlayerId,
    layers::chars,
    mana::ManaType,
    testing::Scenario,
    turn::Step,
    zones::Zone::{Battlefield, Hand},
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const LEADER: &str = "Name:Test Moon Scholar\nManaCost:U\nTypes:Creature Wizard\nPT:1/1\nK:Level up:1\n\
    S:Mode$ Continuous | AffectedDefined$ Self | SetPower$ 2 | SetToughness$ 3 | AddKeyword$ Flying | AddAbility$ Pool | IsPresent$ Card.Self+counters_GE1_LEVEL+counters_LE2_LEVEL | PresentCompare$ EQ1 | Description$ Text.\n\
    S:Mode$ Continuous | AffectedDefined$ Self | SetPower$ 4 | SetToughness$ 5 | AddKeyword$ Vigilance | IsPresent$ Card.Self+counters_GE3_LEVEL | Description$ Text.\n\
    S:Mode$ Continuous | Affected$ Wizard.YouCtrl | AddAbility$ Pool | IsPresent$ Card.Self+counters_GE3_LEVEL | Description$ Text.\n\
    SVar:Pool:AB$ Mana | Cost$ T | Produced$ U | Amount$ 2 | SpellDescription$ Text.\nOracle:Level up {1}\\nLEVEL 1-2\\n{T}: Add {U}{U}.\\nLEVEL 3+\\nWizards you control have \"{T}: Add {U}{U}.\"";
const MAGE: &str = "Name:Test Sand Scholar\nManaCost:1\nTypes:Creature Wizard\nPT:1/2\nOracle:";
const DRAIN: &str = "Name:Test Erase Lesson\nManaCost:0\nTypes:Instant\n\
    A:SP$ RemoveCounter | ValidTgts$ Permanent | CounterType$ LEVEL | CounterNum$ 1 | SpellDescription$ Text.\nOracle:Text.";
const RETURN: &str = "Name:Test End Lesson\nManaCost:0\nTypes:Instant\n\
    A:SP$ ChangeZone | Origin$ Battlefield | Destination$ Hand | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const PAY: &str = "Name:Test Double Tune\nManaCost:U U\nTypes:Instant\n\
    A:SP$ GainLife | LifeAmount$ 2 | SpellDescription$ Text.\nOracle:Text.";

fn setup(step: Step) -> (Scenario, ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[LEADER, MAGE, DRAIN, RETURN, PAY], &[]),
        1199,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 12);
    }
    sc.turn(A, step);
    let leader = sc.card(A, Battlefield, "Test Moon Scholar");
    sc.card(A, Battlefield, "Test Sand Scholar");
    sc.card(B, Battlefield, "Test Sand Scholar");
    sc.cards(A, Battlefield, &["Forest", "Forest", "Forest", "Forest"]);
    sc.cards(
        A,
        Hand,
        &["Test Erase Lesson", "Test End Lesson", "Test Double Tune"],
    );
    (sc, leader)
}
fn can_level(s: &Script, id: ObjectId) -> bool {
    s.has(|_, o| matches!(o,OptionDesc::ActivateAbility{source,..} if *source==id))
}
fn mana(s: &Script, id: ObjectId) -> bool {
    s.has(|_, o| matches!(o,OptionDesc::TapForMana{source,mana:ManaType::Blue,..} if *source==id))
}

#[test]
fn each_band_sets_base_stats_and_grants_abilities_while_it_applies() {
    let (mut sc, id) = setup(Step::PrecombatMain);
    sc.counters(id, CounterKind::PlusOne, 1);
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(id)).join(" ");
    assert!(
        text.contains("LEVEL 1–2") && text.contains("LEVEL 3+"),
        "{text}"
    );
    assert_eq!(text.matches("{T}: Add {U}{U}.").count(), 2, "{text}");
    assert_eq!(text.matches("\"{T}: Add {U}{U}.\"").count(), 1, "{text}");
    assert!(text.contains("three or more level counters"), "{text}");
    assert!(
        text.contains("Level up {1}") && text.contains("Activate only as a sorcery"),
        "{text}"
    );
    let mage = s.find(A, Battlefield, "Test Sand Scholar").unwrap();
    for level in 0..=4 {
        let c = chars(&s.st, id);
        let mid = (1..=2).contains(&level);
        let (p, t) = match level {
            0 => (2, 2),
            1 | 2 => (3, 4),
            _ => (5, 6),
        };
        assert_eq!((c.power, c.toughness), (Some(p), Some(t)));
        assert_eq!(c.has(Keyword::Flying), mid);
        assert_eq!(c.has(Keyword::Vigilance), level >= 3);
        assert_eq!(mana(&s, id), level > 0);
        assert_eq!(mana(&s, mage), level >= 3);
        if level < 4 {
            assert!(can_level(&s, id));
            s.activate("Test Moon Scholar")
                .tap("Forest", ManaType::Green);
            assert!(!can_level(&s, id));
            assert_eq!(s.st.object(id).counters_of(CounterKind::LEVEL), level);
            s.st = load_json(&save_json(&s.st)).unwrap();
            s.pass_all();
        }
    }
    s.cast("Test Double Tune")
        .tap("Test Sand Scholar", ManaType::Blue)
        .pass_all();
    assert_eq!(s.st.player(A).life, 42);
    assert!(s.st.object(mage).tapped);
}

#[test]
fn removing_a_level_restores_the_previous_band_and_ends_a_grant() {
    let (mut sc, id) = setup(Step::PrecombatMain);
    sc.counters(id, CounterKind::LEVEL, 3);
    let mut s = Script::new(sc.build());
    let mage = s.find(A, Battlefield, "Test Sand Scholar").unwrap();
    assert!(mana(&s, mage));
    s.cast("Test Erase Lesson").target_object(id).pass_all();
    assert_eq!(s.st.object(id).counters_of(CounterKind::LEVEL), 2);
    assert!(!mana(&s, mage));
    assert!(mana(&s, id));
    assert!(chars(&s.st, id).has(Keyword::Flying));
}
#[test]
fn sorcery_timing_and_a_departed_source() {
    let (sc, id) = setup(Step::BeginningOfCombat);
    assert!(!can_level(&Script::new(sc.build()), id));
    let (mut sc, id) = setup(Step::PrecombatMain);
    sc.tapped(id);
    let mut s = Script::new(sc.build());
    s.activate("Test Moon Scholar").pay();
    s.cast("Test End Lesson")
        .target_object(id)
        .pass_all()
        .pass_all();
    let moved = s.find(A, Hand, "Test Moon Scholar").unwrap();
    assert_eq!(s.st.object(moved).counters_of(CounterKind::LEVEL), 0);
    assert!(s.st.stack.is_empty());
}
#[test]
fn unsupported_level_costs_and_unread_symbol_parameters_are_blocked() {
    for bad in [
        LEADER.replace("Level up:1", "Level up:X"),
        LEADER.replace("Level up:1", "Level up:2 T"),
        LEADER.replace("Level up:1", "Level up:1:extra"),
        LEADER.replace("LE2_LEVEL", "LE2_LEVEL+Unknown"),
        LEADER.replace("Cost$ T", "Cost$ 2"),
        PAY.replace("Types:Instant", "Types:Instant\nK:Level up:1"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
