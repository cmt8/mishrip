//! D-2458. CR 122.6, 608.2b,d, 702.142a and 715.2b.
use card_model::{CounterKind as C, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, Response, stack::Target,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const LEADER: &str = "Trial Keeper";
const KEEPER:&str="Name:Trial Keeper
ManaCost:3
Types:Creature Warrior
PT:3/3
A:AB$ AddOrRemoveCounter | Cost$ 1 | Boast$ True | ValidTgts$ Saga.YouCtrl | CounterType$ LORE | CounterNum$ 1 | SpellDescription$ Text.
T:Mode$ CounterAdded | ValidCard$ Saga.YouCtrl | ValidSource$ You | TriggerZones$ Battlefield | CounterType$ LORE | Execute$ Grow | TriggerDescription$ Text.
SVar:Grow:DB$ PutCounter | ValidTgts$ Creature.Other | TargetMin$ 0 | TargetMax$ 1 | CounterType$ P1P1 | CounterNum$ 1
Oracle:Modify a target Saga you control. When your lore increases, strengthen another target creature.";
const TALE: &str = "Name:Trial Tale
ManaCost:1
Types:Enchantment Saga
K:Chapter:3:Heal,Heal,Heal
SVar:Heal:DB$ GainLife | LifeAmount$ 1 | SpellDescription$ Text.
Oracle:Text.";
const CUB: &str = "Name:Trial Cub\nManaCost:1 G\nTypes:Creature Bear\nPT:2/2\nOracle:Text.";
const LOCK: &str = "Name:Trial Lock\nManaCost:0\nTypes:Artifact\nS:Mode$ CantPutCounter | ValidCard$ Creature.YouCtrl | CounterType$ P1P1 | Description$ Text.\nOracle:Text.";
const SHIFT: &str = "Name:Trial Shift\nManaCost:0\nTypes:Instant\nA:SP$ AddOrRemoveCounter | ValidTgts$ Creature | CounterType$ P1P1 | CounterNum$ 1 | SpellDescription$ Text.\nOracle:Text.";
const RECALL: &str = "Name:Trial Recall\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Battlefield | Destination$ Hand | ValidTgts$ Permanent | SpellDescription$ Text.\nOracle:Text.";
fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[KEEPER, TALE, CUB, LOCK, SHIFT, RECALL], &[]),
        2458,
    );
    sc.turn(A, Step::BeginningOfCombat);
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    sc
}
fn can_boast(s: &Script) -> bool {
    s.has(|_, o| matches!(o, OptionDesc::ActivateAbility { .. }))
}
fn has_target(s: &Script, id: ObjectId) -> bool {
    s.has(|_, o| {
        *o == OptionDesc::Target {
            target: Target::Object(id),
        }
    })
}
fn adjust(s: &mut Script, object: ObjectId, kind: C, add: bool) {
    assert_eq!((s.kind(), s.who()), (ChoiceKind::AdjustCounter, A));
    assert_eq!(s.options().len(), 2);
    s.pick("direction", |_, o| {
        *o == OptionDesc::AdjustCounter { object, kind, add }
    });
}
#[test]
fn boast_targets_a_saga_then_adding_lore_can_trigger_both_chapter_and_counter_watcher() {
    for (start, add) in [(0, true), (1, true), (1, false)] {
        let mut sc = scene();
        let attacker = sc.card(A, Battlefield, LEADER);
        let book = sc.card(A, Battlefield, "Trial Tale");
        let other = sc.card(B, Battlefield, "Trial Tale");
        let cub = sc.card(B, Battlefield, "Trial Cub");
        sc.card(A, Battlefield, "Forest");
        sc.counters(book, C::TIME, 2);
        if start > 0 {
            sc.counters(book, C::LORE, start);
        }
        let mut s = Script::new(sc.build());
        let text = rules_text(s.st.card_def(attacker)).join(" ").to_lowercase();
        assert!(
            text.contains("target saga you control")
                && text.contains("lore counter")
                && text.contains("remove one"),
            "{text}"
        );
        assert!(!can_boast(&s));
        s.pass_all().pick("attack", |_, o| {
            *o == OptionDesc::Attack {
                attacker,
                defender: B,
            }
        });
        while s.kind() == ChoiceKind::DeclareAttackers {
            s.respond(Response::Pick(vec![]));
        }
        assert!(can_boast(&s));
        s.activate(LEADER);
        assert!(has_target(&s, book) && !has_target(&s, other));
        s.target_object(book).pay().pass_all();
        let mut copy = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut copy] {
            if start > 0 {
                adjust(g, book, C::LORE, add);
            }
            assert_eq!(g.st.object(book).counters_of(C::TIME), 2);
            assert_eq!(
                g.st.object(book).counters_of(C::LORE),
                if add { start + 1 } else { 0 }
            );
            if add {
                if g.kind() == ChoiceKind::OrderTriggers {
                    g.respond(Response::Order(vec![0, 1]));
                }
                assert!(has_target(g, cub) && !has_target(g, attacker));
                g.target_object(cub);
                assert_eq!(g.st.stack.len(), 2);
                g.pass_all().pass_all();
            }
            assert_eq!(g.kind(), ChoiceKind::Priority);
            assert_eq!(g.st.object(cub).counters_of(C::PlusOne), u32::from(add));
            assert_eq!(g.st.player(A).life, 40 + i32::from(add));
            assert!(!can_boast(g));
        }
        assert_eq!(s.st.state_hash(), copy.st.state_hash());
    }
}
#[test]
fn prohibiting_addition_forces_removal_or_leaves_no_possible_action() {
    for n in [0, 1] {
        let mut sc = scene();
        sc.card(A, Battlefield, "Trial Lock");
        let id = sc.card(A, Battlefield, "Trial Cub");
        if n > 0 {
            sc.counters(id, C::PlusOne, n);
        }
        sc.counters(id, C::TIME, 1);
        sc.card(A, Hand, "Trial Shift");
        let mut s = Script::new(sc.build());
        s.cast("Trial Shift").target_object(id).pay().pass_all();
        assert_eq!(s.kind(), ChoiceKind::Priority);
        assert_eq!(s.st.object(id).counters_of(C::TIME), 1);
        assert_eq!(s.st.object(id).counters_of(C::PlusOne), 0);
    }
}
#[test]
fn losing_the_target_skips_the_direction_choice() {
    let mut sc = scene();
    let id = sc.card(B, Battlefield, "Trial Cub");
    sc.counters(id, C::PlusOne, 2);
    sc.cards(A, Hand, &["Trial Shift", "Trial Recall"]);
    let mut s = Script::new(sc.build());
    s.cast("Trial Shift").target_object(id).pay();
    s.cast("Trial Recall")
        .target_object(id)
        .pay()
        .pass_all()
        .pass_all();
    assert_eq!(s.kind(), ChoiceKind::Priority);
    assert!(s.find(B, Hand, "Trial Cub").is_some());
}
#[test]
fn ambiguous_counter_kinds_and_other_targets_remain_blocked() {
    for bad in [
        SHIFT.replace("P1P1", "Any"),
        SHIFT.replace("P1P1", "LORE | EachExistingCounter$ True"),
        SHIFT.replace("CounterNum$ 1", "CounterNum$ 2"),
        SHIFT.replace("Creature", "Player"),
        SHIFT.replace("Creature", "Creature | TargetMin$ 0 | TargetMax$ 1"),
        SHIFT.replace("Creature", "Creature | TargetMin$ 2 | TargetMax$ 2"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
