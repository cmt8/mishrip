//! D-2801. CR 118.3, 122.1, 500.7, 601.2g–h, 602.2b, 608.2h and 707.10.
use card_model::{CounterKind as K, describe::rules_text};
use engine_core::{
    GameConfig, OptionDesc, PlayerId, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const FOX: &str = "Test Lake Fox";
const FALL: &str = "Test Lake Fall";
const COPY: &str = "Test Lake Echo";
const MACHINE: &str = "Test Lake Gear";
const CLOCK: &str = "Name:Test Lake Fox\nManaCost:1 U\nTypes:Creature Fox\nPT:2/3\n\
T:Mode$ SpellCast | ValidActivatingPlayer$ You | TargetsValid$ Card.Self | TriggerZones$ Battlefield | Execute$ Grow | TriggerDescription$ Text.\n\
SVar:Grow:DB$ PutCounter | Defined$ Self | CounterType$ P1P1 | CounterNum$ 1\n\
A:AB$ AddTurn | Cost$ SubCounter<All/P1P1> | Defined$ You | NumTurns$ Groups | SpellDescription$ Text.\n\
SVar:Groups:SVar$CostCountersRemoved/DivideEvenlyDown.5\nOracle:Text.";
const KILL: &str = "Name:Test Lake Fall\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const ECHO: &str = "Name:Test Lake Echo\nManaCost:0\nTypes:Instant\nA:SP$ CopySpellAbility | TargetType$ Activated | ValidTgts$ Card,Emblem | SpellDescription$ Text.\nOracle:Copy target activated ability.";
const GEAR: &str = "Name:Test Lake Gear\nManaCost:0\nTypes:Artifact\n\
A:AB$ Mana | Cost$ SubCounter<1/CHARGE> | Produced$ U | SpellDescription$ Text.\n\
A:AB$ GainLife | Cost$ U T SubCounter<All/CHARGE> | Defined$ You | LifeAmount$ N | SpellDescription$ Text.\nSVar:N:SVar$CostCountersRemoved/Twice\nOracle:Text.";
const WARD: &str = "Name:Test Lake Mist\nManaCost:0\nTypes:Enchantment\nR:Event$ RemoveCounter | ValidCounterType$ STUN | ValidCard$ Permanent.OppCtrl | Layer$ CantHappen | ActiveZones$ Battlefield | Description$ Text.\nOracle:Text.";
const CRAB: &str = "Name:Test Lake Crab\nManaCost:0\nTypes:Creature Crab\nPT:2/2\nA:AB$ DealDamage | Cost$ SubCounter<All/STUN> | ValidTgts$ Any | NumDmg$ N | SpellDescription$ Text.\nSVar:N:SVar$CostCountersRemoved\nOracle:Text.";
fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::free_for_all(2),
        forge_test_catalog(&[CLOCK, KILL, ECHO, GEAR, WARD, CRAB], &[]),
        2801,
    );
    sc.turn(A, Step::PostcombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 9);
    }
    sc
}
fn earned(s: &Script) -> u32 {
    s.st.turn
        .extra_turns
        .iter()
        .filter(|t| t.player == A)
        .map(|t| t.count)
        .sum()
}
#[test]
fn remove_the_full_amount_at_activation_even_when_it_buys_no_turns() {
    for n in [0, 1, 4, 5, 9, 10, 12] {
        let mut sc = scene();
        let id = sc.card(A, Battlefield, FOX);
        if n > 0 {
            sc.counters(id, K::PlusOne, n);
        }
        sc.counters(id, K::CHARGE, 2);
        let mut s = Script::new(sc.build());
        let text = rules_text(s.st.card_def(id)).join(" ");
        assert!(
            text.contains("Remove all +1/+1 counters") && text.contains("five"),
            "{text}"
        );
        s.activate(FOX);
        assert_eq!(s.st.stack[0].facts.amount, n);
        assert_eq!(s.st.stack[0].x, 0);
        assert_eq!(s.st.object(id).counters_of(K::PlusOne), 0);
        assert_eq!(s.st.object(id).counters_of(K::CHARGE), 2);
        assert_eq!(earned(&s), 0);
        s.pass_all();
        assert_eq!(earned(&s), n / 5);
    }
}
#[test]
fn a_copy_after_a_new_counter_and_the_sources_death_keeps_the_original_payment() {
    let mut sc = scene();
    let id = sc.card(A, Battlefield, FOX);
    sc.counters(id, K::PlusOne, 9);
    sc.cards(A, Hand, &[FALL, COPY]);
    let mut s = Script::new(sc.build());
    s.activate(FOX);
    let activation = s.st.stack[0].id;
    s.cast(FALL).target_object(id).pass_all();
    assert_eq!(s.st.object(id).counters_of(K::PlusOne), 1);
    s.pass_all();
    assert!(!s.st.still_there(id));
    s.cast(COPY).target_object(activation).pass_all();
    assert_eq!(s.st.stack.len(), 2);
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.pass_all();
        assert_eq!(earned(g), 1);
        g.pass_all();
        assert_eq!(earned(g), 2);
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
#[test]
fn count_only_the_counters_left_after_producing_mana() {
    for n in [1, 4] {
        let mut sc = scene();
        let id = sc.card(A, Battlefield, MACHINE);
        sc.counters(id, K::CHARGE, n);
        let mut s = Script::new(sc.build());
        s.activate(MACHINE)
            .tap(MACHINE, engine_core::mana::ManaType::Blue);
        assert_eq!(s.st.stack[0].facts.amount, n - 1);
        assert!(s.st.object(id).tapped);
        assert_eq!(s.st.object(id).counters_of(K::CHARGE), 0);
        s.pass_all();
        assert_eq!(s.st.player(A).life, 20 + 2 * (n as i32 - 1));
    }
}
#[test]
fn the_source_must_be_able_to_pay_for_each_counter_present() {
    for (n, locked) in [(1, false), (2, true), (0, true)] {
        let mut sc = scene();
        let id = sc.card(A, Battlefield, "Test Lake Crab");
        if n > 0 {
            sc.counters(id, K::STUN, n);
        }
        if locked {
            sc.card(B, Battlefield, "Test Lake Mist");
        }
        let mut s = Script::new(sc.build());
        let allowed =
            s.has(|_, o| matches!(o,OptionDesc::ActivateAbility{source,..} if *source==id));
        assert_eq!(allowed, !locked || n == 0);
        if allowed {
            s.activate("Test Lake Crab").target_player(B).pass_all();
            assert_eq!(s.st.player(B).life, 20 - n as i32);
            assert_eq!(s.st.object(id).counters_of(K::STUN), 0);
        } else {
            assert_eq!(s.st.object(id).counters_of(K::STUN), n);
        }
    }
}
#[test]
fn reject_missing_payments_unknown_hosts_and_invalid_divisors() {
    assert!(forge_test_blockers(CLOCK).is_empty());
    for bad in [
        CLOCK.replace("SubCounter<All/P1P1>", "0"),
        CLOCK.replace("All/P1P1", "1/P1P1"),
        CLOCK.replace("All/P1P1", "All/P1P1/OriginalHost"),
        CLOCK.replace("All/P1P1", "All/LOYALTY"),
        CLOCK.replace("Down.5", "Down.0"),
        CLOCK.replace("Down.5", "Down.2/Plus.1"),
        CLOCK.replace("SubCounter<", "Sac<1/CARDNAME> SubCounter<"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
