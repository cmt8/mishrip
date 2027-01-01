//! D-1144. A counter instruction during resolution of a mana ability.
use card_model::{CounterKind as C, describe::rules_text};
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, Response,
    mana::ManaType::{Blue, Colorless, Green},
    testing::Scenario,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const CELL: &str = "Name:Test Storage Cell\nManaCost:0\nTypes:Artifact\n\
 A:AB$ PutCounter | Cost$ T | CounterType$ CHARGE | CounterNum$ 1 | SubAbility$ Supply | SpellDescription$ Text.\n\
 SVar:Supply:DB$ Mana | Produced$ Any | Amount$ Power\nSVar:Power:Count$CardCounters.CHARGE\nOracle:Text.";
const LOCK: &str = "Name:Test Storage Lock\nManaCost:0\nTypes:Enchantment\n\
 S:Mode$ CantPutCounter | AffectedZone$ Battlefield | ValidCard$ Creature.inZoneBattlefield,Artifact.inZoneBattlefield | Description$ Text.\nOracle:Text.";
const SCALE: &str = "Name:Test Storage Scale\nManaCost:0\nTypes:Enchantment\n\
 R:Event$ AddCounter | ActiveZones$ Battlefield | ValidCard$ Permanent.YouCtrl+inZoneBattlefield | EffectOnly$ True | ReplaceWith$ Scale | Description$ Text.\n\
 SVar:Scale:DB$ ReplaceCounter | ChooseCounter$ True | Amount$ N\nSVar:N:ReplaceCount$CounterNum/Twice\nOracle:Text.";
const SPELL: &str = "Name:Test Storage Drain\nManaCost:G G G\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 3 | SpellDescription$ Text.\nOracle:Text.";
const WATCH: &str = "Name:Test Storage Meter\nManaCost:0\nTypes:Artifact\n\
 T:Mode$ CounterAddedOnce | CounterType$ CHARGE | ValidCard$ Artifact.YouCtrl | TriggerZones$ Battlefield | Execute$ Reward | TriggerDescription$ Text.\n\
 SVar:Reward:DB$ GainLife | LifeAmount$ 2\nOracle:Text.";

fn game(start: u32, extras: &[&str]) -> (Script, ObjectId) {
    let plus = SCALE
        .replace("Test Storage Scale", "Test Storage Boost")
        .replace("Twice", "Plus.1");
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[CELL, LOCK, SCALE, &plus, SPELL, WATCH], &[]),
        1144,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 10);
    }
    let id = sc.card(A, Battlefield, "Test Storage Cell");
    if start > 0 {
        sc.counters(id, C::CHARGE, start);
    }
    sc.cards(A, Battlefield, extras);
    sc.card(A, Hand, "Test Storage Drain");
    (Script::new(sc.build()), id)
}

#[test]
fn tap_before_counters_then_add_one_color_using_the_new_total() {
    for start in [0, 2] {
        let (mut s, id) = game(start, &[]);
        let text = rules_text(s.st.card_def(id)).join(" ");
        assert!(
            text.contains("Put a charge counter")
                && text.contains("any one color")
                && text.contains("number of charge counters"),
            "{text}"
        );
        assert_eq!(s.can_cast("Test Storage Drain"), start == 2);
        assert!(!s.has(
            |_, o| matches!(o,OptionDesc::TapForMana {source,mana:Colorless,..} if *source==id)
        ));
        s.tap("Test Storage Cell", Blue);
        assert!(s.st.object(id).tapped && s.st.stack.is_empty());
        assert_eq!(s.st.object(id).counters_of(C::CHARGE), start + 1);
        assert_eq!(s.st.player(A).mana_pool.amounts[Blue.index()], start + 1);
        assert!(!s.can_cast("Test Storage Drain"));
        let placed = s
            .events
            .iter()
            .position(|e| matches!(e,Event::CountersPut{object,..} if *object==id))
            .unwrap();
        let made = s
            .events
            .iter()
            .position(|e| matches!(e,Event::ManaAdded{source:Some(source),..} if *source==id))
            .unwrap();
        assert!(placed < made);
    }
}

#[test]
fn a_payment_can_count_an_effect_only_multiplier_and_triggers_wait_for_the_cast() {
    let (mut s, id) = game(1, &["Test Storage Scale", "Test Storage Meter"]);
    assert!(s.can_cast("Test Storage Drain"));
    s.cast("Test Storage Drain").pay();
    assert_eq!(s.st.object(id).counters_of(C::CHARGE), 3);
    assert_eq!(s.st.player(A).mana_pool.total(), 0);
    assert_eq!(s.st.stack.len(), 2);
    s.pass_all();
    assert_eq!(s.st.player(A).life, 42);
    s.pass_all();
    assert_eq!(s.st.player(A).life, 45);
}

#[test]
fn prohibition_skips_the_instruction_but_not_the_activation() {
    for start in [0, 2, 3] {
        let (mut s, id) = game(start, &["Test Storage Lock", "Test Storage Scale"]);
        assert_eq!(s.can_cast("Test Storage Drain"), start == 3);
        if start == 0 {
            s.activate("Test Storage Cell");
        } else {
            s.tap("Test Storage Cell", Green);
        }
        assert!(s.st.object(id).tapped);
        assert_eq!(s.st.object(id).counters_of(C::CHARGE), start);
        assert_eq!(s.st.player(A).mana_pool.amounts[Green.index()], start);
    }
}

#[test]
fn the_affected_player_orders_replacements_during_payment_and_can_resume() {
    let mut outputs = Vec::new();
    for option in [0, 1] {
        let (mut s, id) = game(0, &["Test Storage Scale", "Test Storage Boost"]);
        s.cast("Test Storage Drain").tap("Test Storage Cell", Green);
        assert_eq!(s.kind(), ChoiceKind::ChooseReplacement);
        assert!(s.st.object(id).tapped);
        assert_eq!(s.st.player(A).mana_pool.total(), 0);
        let mut repeat = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut repeat] {
            g.respond(Response::Pick(vec![option])).pay();
            let count = g.st.object(id).counters_of(C::CHARGE);
            assert_eq!(g.st.player(A).mana_pool.amounts[Green.index()], count - 3);
            g.pass_all();
            assert_eq!(g.st.player(A).life, 43);
        }
        assert_eq!(s.st.state_hash(), repeat.st.state_hash());
        outputs.push(s.st.object(id).counters_of(C::CHARGE));
    }
    outputs.sort_unstable();
    assert_eq!(outputs, vec![3, 4]);
}

#[test]
fn different_instructions_and_payment_costs_remain_blocked() {
    for bad in [
        CELL.replace("Cost$ T", "Cost$ 1 T"),
        CELL.replace("CounterNum$ 1", "CounterNum$ 2"),
        CELL.replace("CounterType$ CHARGE", "CounterType$ OIL"),
        CELL.replace("CHARGE", "FLYING"),
        CELL.replace("CHARGE", "P1P1"),
        CELL.replace("Produced$ Any", "Produced$ C"),
        CELL.replace("CardCounters.CHARGE", "CardCounters.CHARGE/Plus.1"),
        CELL.replace("Cost$ T", "Cost$ T | ValidTgts$ Artifact"),
        CELL.replace("Produced$ Any", "Produced$ Any | Optional$ True"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
