//! D-990. See docs/rules-notes/d990-existing-counter.md.
use card_model::{CounterKind as C, describe::rules_text};
use engine_core::{
    ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, stack::Target, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const ONE: &str = "Name:Test Rain Gauge\nManaCost:0\nTypes:Artifact\n\
 A:AB$ PutCounter | Cost$ T | ValidTgts$ Permanent,Player | CounterType$ ExistingCounter | CounterNum$ 1 | SpellDescription$ Text.\nOracle:Text.";
const EACH: &str = "Name:Test Rainstorm\nManaCost:0\nTypes:Instant\n\
 A:SP$ PutCounter | ValidTgts$ Player,Permanent | CounterType$ ExistingCounter | EachExistingCounter$ True | CounterNum$ 1 | SpellDescription$ Text.\nOracle:Text.";
const WATCH: &str = "Name:Test Rain Lantern\nManaCost:0\nTypes:Enchantment\n\
 T:Mode$ SpellCast | ValidCard$ Card.nonCreature | ValidActivatingPlayer$ You | TriggerZones$ Battlefield | Execute$ Grow | TriggerDescription$ Text.\n\
 SVar:Grow:DB$ PutCounter | ValidTgts$ Permanent | CounterType$ ExistingCounter | CounterNum$ 1\nOracle:Text.";
const FOX: &str = "Name:Test Rain Fox\nManaCost:0\nTypes:Creature Fox\nPT:1/3\nOracle:";
const SEED: &str = "Name:Test Rain Mist\nManaCost:0\nTypes:Instant\nA:SP$ PutCounter | ValidTgts$ Permanent | CounterType$ CHARGE | CounterNum$ 2 | SpellDescription$ Text.\nOracle:Text.";
const BOUNCE: &str = "Name:Test Rain Gust\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | ValidTgts$ Permanent | Origin$ Battlefield | Destination$ Hand | SpellDescription$ Text.\nOracle:Text.";
const LOCK: &str = "Name:Test Rain Lock\nManaCost:0\nTypes:Artifact\nS:Mode$ CantPutCounter | ValidPlayer$ Player | CounterType$ POISON | Description$ Text.\nOracle:Text.";
const TWICE: &str = "Name:Test Rain Pool\nManaCost:0\nTypes:Enchantment\n\
 R:Event$ AddCounter | ActiveZones$ Battlefield | ValidCard$ Permanent.YouCtrl+inZoneBattlefield | EffectOnly$ True | ReplaceWith$ Raise | Description$ Text.\n\
 SVar:Raise:DB$ ReplaceCounter | ChooseCounter$ True | Amount$ N\n\
 SVar:N:ReplaceCount$CounterNum/Twice\nOracle:Text.";
fn game() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[ONE, EACH, WATCH, FOX, SEED, BOUNCE, LOCK, TWICE], &[]),
        990,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 5);
    }
    sc.turn(A, Step::PrecombatMain);
    sc.card(A, Battlefield, "Test Rain Gauge");
    sc.cards(
        A,
        Hand,
        &["Test Rain Mist", "Test Rainstorm", "Test Rain Gust"],
    );
    sc
}
fn choose(s: &mut Script, to: Target, kind: C) {
    assert_eq!((s.who(), s.kind()), (A, ChoiceKind::ChooseCounter));
    assert_eq!(s.options().len(), 2);
    s.pick("choose a kind", |_, o| {
        *o == OptionDesc::ExistingCounter { target: to, kind }
    });
}
#[test]
fn choose_one_kind_after_a_response_changes_the_options() {
    let mut sc = game();
    let fox = sc.card(B, Battlefield, "Test Rain Fox");
    sc.counters(fox, C::PlusOne, 3);
    let mut s = Script::new(sc.build());
    s.activate("Test Rain Gauge")
        .target_object(fox)
        .cast("Test Rain Mist")
        .target_object(fox)
        .pass_all()
        .pass_all();
    let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut replay] {
        choose(g, Target::Object(fox), C::CHARGE);
        assert_eq!(g.st.object(fox).counters_of(C::PlusOne), 3);
        assert_eq!(g.st.object(fox).counters_of(C::CHARGE), 3);
    }
    assert_eq!(s.st.state_hash(), replay.st.state_hash());
}
#[test]
fn empty_targets_are_legal_but_a_departed_target_fizzles() {
    for remove in [false, true] {
        let mut sc = game();
        let fox = sc.card(B, Battlefield, "Test Rain Fox");
        let mut s = Script::new(sc.build());
        s.activate("Test Rain Gauge").target_object(fox);
        if remove {
            s.cast("Test Rain Gust").target_object(fox).pass_all();
        }
        s.pass_all();
        assert_eq!(s.kind(), ChoiceKind::Priority);
        assert_eq!(
            s.count(|e| matches!(e, Event::Fizzled { .. })),
            usize::from(remove)
        );
        if !remove {
            assert!(s.st.object(fox).counters.is_empty());
        }
    }
}
#[test]
fn a_spell_trigger_allows_no_player_target_and_uses_ordinary_replacements() {
    let mut sc = game();
    let watch = sc.card(A, Battlefield, "Test Rain Lantern");
    sc.card(A, Battlefield, "Test Rain Pool");
    let fox = sc.card(A, Battlefield, "Test Rain Fox");
    sc.counters(fox, C::PlusOne, 2);
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(watch)).join(" ");
    assert!(
        text.contains("choose a counter on target permanent"),
        "{text}"
    );
    s.cast("Test Rain Mist").target_object(watch);
    assert!(matches!(s.kind(), ChoiceKind::ChooseTargets { .. }));
    assert!(!s.has(|_, o| matches!(
        o,
        OptionDesc::Target {
            target: Target::Player(_)
        }
    )));
    s.target_object(fox).pass_all();
    assert_eq!(s.st.object(fox).counters_of(C::PlusOne), 4);
    assert_eq!(s.st.object(watch).counters_of(C::CHARGE), 0);
}
#[test]
fn existing_player_counters_allow_one_choice_or_all_kinds_with_prohibitions() {
    for each in [true, false] {
        for lock in [true, false] {
            let mut sc = game();
            if lock {
                sc.card(A, Battlefield, "Test Rain Lock");
            }
            let mut st = sc.build();
            st.players[B.index()].counters.insert(C::ENERGY, 3);
            st.players[B.index()].counters.insert(C::POISON, 1);
            let mut s = Script::new(st);
            if each {
                s.cast("Test Rainstorm").target_player(B).pass_all();
            } else {
                s.activate("Test Rain Gauge").target_player(B).pass_all();
                choose(&mut s, Target::Player(B), C::POISON);
            }
            assert_eq!(s.st.player(B).counters_of(C::ENERGY), 3 + u32::from(each));
            assert_eq!(s.st.player(B).counters_of(C::POISON), 1 + u32::from(!lock));
        }
    }
}
#[test]
fn all_kinds_adds_one_of_each_regardless_of_prior_counts() {
    let mut sc = game();
    let fox = sc.card(A, Battlefield, "Test Rain Fox");
    sc.counters(fox, C::STUN, 1);
    sc.counters(fox, C::PlusOne, 4);
    let mut s = Script::new(sc.build());
    s.cast("Test Rainstorm").target_object(fox).pass_all();
    assert_eq!(s.st.object(fox).counters_of(C::STUN), 2);
    assert_eq!(s.st.object(fox).counters_of(C::PlusOne), 5);
}
#[test]
fn different_counter_sources_and_unsupported_restrictions_stay_blocked() {
    for bad in [
        ONE.replace("CounterNum$ 1", "CounterNum$ 2"),
        ONE.replace(
            "Permanent,Player",
            "Permanent,Player | Choices$ Permanent.YouCtrl",
        ),
        EACH.replace(
            "EachExistingCounter$ True",
            "EachExistingCounter$ Sometimes",
        ),
        WATCH.replace(
            "ValidTgts$ Permanent",
            "ValidTgts$ Permanent | TargetMax$ 2",
        ),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
