//! D-306. See docs/rules-notes/d306-base-power.md.
use card_model::{
    ContinuousEffect::{self, *},
    CounterKind::PlusOne,
};
use engine_core::actions::{GameAction, execute};
use engine_core::layers::chars;
use engine_core::testing::Scenario;
use engine_core::turn::Step;
use engine_core::zones::Zone::*;
use engine_core::{ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, Response};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const FOX: &str = "Test Tide Fox";
const ELF: &str = "Test Growing Elf";
const BASE: &str = "Name:Test Tide Fox\nManaCost:1\nTypes:Creature Fox\nPT:2/5\nOracle:";
const CDA: &str = "Name:Test Growing Elf\nManaCost:G\nTypes:Creature Elf\nPT:*/*\n\
 S:Mode$ Continuous | CharacteristicDefining$ True | SetPower$ X | SetToughness$ X | Description$ Text.\n\
 SVar:X:Count$Valid Creature.YouCtrl\nOracle:Text.";
const SURGE: &str = "Name:Test Tide Surge\nManaCost:0\nTypes:Instant\n\
 A:SP$ PutCounter | Defined$ Valid Creature.YouCtrl+powerGTbasePower | CounterType$ P1P1 | CounterNumPerDefined$ Gain | SpellDescription$ Text.\n\
 SVar:Gain:Count$CardPower/Minus.Count$CardBasePower\nOracle:Text.";
const TWICE: &str = "Name:Test Tide Twice\nManaCost:2\nTypes:Enchantment\n\
 R:Event$ AddCounter | ActiveZones$ Battlefield | ValidCard$ Permanent.YouCtrl+inZoneBattlefield | EffectOnly$ True | ReplaceWith$ Repl | Description$ Text.\n\
 SVar:Repl:DB$ ReplaceCounter | ChooseCounter$ True | Amount$ X\nSVar:X:ReplaceCount$CounterNum/Twice\nOracle:Text.";
const WATCH: &str = "Name:Test Tide Echo\nManaCost:1\nTypes:Enchantment\n\
 T:Mode$ DamageDoneOnce | CombatDamage$ True | ValidSource$ Creature.YouCtrl+powerGTbasePower | ValidTarget$ Player | TriggerZones$ Battlefield | Execute$ Heal | TriggerDescription$ Text.\n\
 SVar:Heal:DB$ GainLife | LifeAmount$ 2\nOracle:Text.";
const END: &str = "Name:Test Tide Bell\nManaCost:1\nTypes:Enchantment\n\
 T:Mode$ Phase | Phase$ End of Turn | ValidPlayer$ You | IsPresent$ Creature.YouCtrl+powerGTbasePower | TriggerZones$ Battlefield | Execute$ Heal | TriggerDescription$ Text.\n\
 SVar:Heal:DB$ GainLife | LifeAmount$ 2\nOracle:Text.";

fn scenario(extra: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[BASE, CDA, TWICE, extra], &[]),
        306,
    );
    for player in [A, B, C] {
        sc.library(player, "Forest", 10);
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

#[test]
fn compare_after_setting_effects_before_modifiers_and_switches() {
    for (effects, bonus, delta) in [
        (vec![SetPT(7, 3)], 0, 0),
        (vec![SetPT(7, 3), ModifyPT(1, 0)], 2, 3),
        (vec![SetPT(-3, 3), ModifyPT(2, 0)], 0, 2),
        (vec![ModifyPT(-1, 2)], 1, 0),
        (vec![SwitchPT], 0, 3),
        (vec![SetPT(4, 2), ModifyPT(5, 0), SwitchPT], 0, 0),
        (vec![SetPT(1, 3), ModifyPT(0, 2), SwitchPT], 0, 4),
    ] {
        let mut sc = scenario(END);
        let id = sc.card(A, Battlefield, FOX);
        sc.card(A, Battlefield, "Test Tide Bell");
        if bonus > 0 {
            sc.counters(id, PlusOne, bonus);
        }
        sc.turn(A, Step::PostcombatMain);
        let mut s = Script::new(sc.build());
        affect(&mut s, id, effects);
        assert_eq!(chars(&s.st, id).power_above_base(), delta);
        s.pass_all();
        assert_eq!(s.st.stack.len(), usize::from(delta > 0));
        if delta > 0 {
            affect(&mut s, id, vec![ModifyPT(-10, 0)]);
            let before = s.st.player(A).life;
            s.pass_all();
            assert_eq!(s.st.player(A).life, before);
        }
    }
}

#[test]
fn cda_and_counters_are_in_different_sublayers() {
    let mut sc = scenario(SURGE);
    let id = sc.card(A, Battlefield, ELF);
    sc.card(A, Battlefield, FOX);
    sc.counters(id, PlusOne, 2);
    sc.card(A, Hand, "Test Tide Surge");
    let mut s = Script::new(sc.build());
    assert_eq!(chars(&s.st, id).power, Some(4));
    assert_eq!(chars(&s.st, id).power_above_base(), 2);
    s.cast("Test Tide Surge").pay().pass_all();
    assert_eq!(s.st.object(id).counters_of(PlusOne), 4);
}

#[test]
fn distinct_positive_gains_get_replaced_independently() {
    let mut sc = scenario(SURGE);
    let smaller = sc.card(A, Battlefield, FOX);
    let larger = sc.card(A, Battlefield, FOX);
    let untouched = sc.card(A, Battlefield, FOX);
    let theirs = sc.card(B, Battlefield, FOX);
    sc.card(A, Battlefield, "Test Tide Twice");
    sc.counters(smaller, PlusOne, 1);
    sc.counters(theirs, PlusOne, 2);
    sc.card(A, Hand, "Test Tide Surge");
    let mut s = Script::new(sc.build());
    affect(&mut s, larger, vec![SetPT(-3, 4), ModifyPT(2, 0)]);
    affect(&mut s, untouched, vec![SetPT(10, 10)]);
    s.cast("Test Tide Surge").pay();
    let mut s = Script::new(load_json(&save_json(&s.st)).unwrap());
    s.pass_all();
    assert_eq!(s.st.object(smaller).counters_of(PlusOne), 3);
    assert_eq!(s.st.object(larger).counters_of(PlusOne), 4);
    assert_eq!(s.st.object(untouched).counters_of(PlusOne), 0);
    assert_eq!(s.st.object(theirs).counters_of(PlusOne), 2);
}

#[test]
fn per_creature_toughness_or_power_includes_modifications() {
    for (measure, n1, n2) in [("Toughness", 5, 6), ("Power", 2, 0)] {
        let spell = SURGE.replace("+powerGTbasePower", "").replace(
            "CardPower/Minus.Count$CardBasePower",
            &format!("Card{measure}"),
        );
        let mut sc = scenario(&spell);
        let one = sc.card(A, Battlefield, FOX);
        let two = sc.card(A, Battlefield, FOX);
        sc.card(A, Hand, "Test Tide Surge");
        let mut s = Script::new(sc.build());
        affect(&mut s, two, vec![ModifyPT(-3, 1)]);
        s.cast("Test Tide Surge").pay().pass_all();
        assert_eq!(s.st.object(one).counters_of(PlusOne), n1);
        assert_eq!(s.st.object(two).counters_of(PlusOne), n2);
    }
}

#[test]
fn one_or_more_qualified_sources_trigger_per_damaged_player() {
    for (boosted, split, expected) in [(0, false, 0), (1, false, 1), (2, false, 1), (2, true, 2)] {
        let mut sc = scenario(WATCH);
        let one = sc.card(A, Battlefield, FOX);
        let two = sc.card(A, Battlefield, FOX);
        sc.card(A, Battlefield, "Test Tide Echo");
        if boosted > 0 {
            sc.counters(one, PlusOne, 1);
        }
        sc.turn(A, Step::BeginningOfCombat);
        let mut s = Script::new(sc.build());
        affect(
            &mut s,
            two,
            if boosted == 2 {
                vec![SwitchPT]
            } else {
                vec![SetPT(5, 5)]
            },
        );
        s.pass_all();
        for (attacker, defender) in [(one, B), (two, if split { C } else { B })] {
            s.pick("attack", |_, o| {
                *o == OptionDesc::Attack { attacker, defender }
            });
        }
        for _ in 0..30 {
            if s.st.turn.step == Step::CombatDamage && s.kind() == ChoiceKind::Priority {
                break;
            }
            match s.kind() {
                ChoiceKind::Priority => s.pass(),
                ChoiceKind::DeclareBlockers => s.respond(Response::Pick(vec![])),
                ChoiceKind::OrderTriggers => {
                    s.respond(Response::Order((0..s.options().len()).collect()))
                }
                kind => panic!("{kind:?}"),
            };
        }
        assert_eq!(s.st.turn.step, Step::CombatDamage);
        assert_eq!(s.st.stack.len(), expected);
    }
}

#[test]
fn unbound_amounts_different_counters_and_circular_statics_are_blocked() {
    for bad in [
        SURGE.replace("P1P1","M1M1"),
        SURGE.replace("Creature.YouCtrl","Card.YouCtrl"),
        SURGE.replace("+powerGTbasePower",""),
        SURGE.replace("CardBasePower","CardBaseToughness"),
        SURGE.replace("CounterType$","CounterNum$ 1 | CounterType$"),
        SURGE.replace("Defined$ Valid Creature.YouCtrl+powerGTbasePower","ValidTgts$ Creature"),
        END.replace("powerGTbasePower","powerGEbasePower"),
        "Name:Test Tide Cycle\nManaCost:2\nTypes:Enchantment\nS:Mode$ Continuous | Affected$ Creature.YouCtrl+powerGTbasePower | AddPower$ -1 | Description$ Text.\nOracle:Text.".into(),
    ]{assert!(!forge_test_blockers(&bad).is_empty(),"{bad}");}
}
