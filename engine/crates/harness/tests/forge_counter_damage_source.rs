//! D-2339. See docs/rules-notes/d2339-counter-damage-source.md.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, Response, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Trial Tally";
const WATCH:&str="Name:Trial Tally
ManaCost:2
Types:Enchantment
T:Mode$ DamageDone | ValidSource$ Creature.YouCtrl | ValidTarget$ Player | CombatDamage$ True | TriggerZones$ Battlefield | Execute$ Read | TriggerDescription$ Text.
SVar:Read:DB$ Draw | ConditionDefined$ TriggeredSourceLKICopy | ConditionPresent$ Creature.counters_GE1_P1P1 | SubAbility$ Mark
SVar:Mark:DB$ PutCounter | Defined$ TriggeredSourceLKICopy | ConditionDefined$ TriggeredSourceLKICopy | ConditionPresent$ Creature.counters_EQ0_P1P1 | CounterType$ P1P1 | CounterNum$ 1
Oracle:Text.";
const FOX: &str = "Name:Trial Fleet\nManaCost:1\nTypes:Creature Fox\nPT:1/2\nOracle:Text.";
const BOOST: &str = "Name:Trial Boost\nManaCost:0\nTypes:Instant\nA:SP$ PutCounter | ValidTgts$ Creature | CounterType$ P1P1 | CounterNum$ 1 | SpellDescription$ Text.\nOracle:Text.";
const DRAIN: &str = "Name:Trial Drain\nManaCost:0\nTypes:Instant\nA:SP$ RemoveCounter | ValidTgts$ Creature | CounterType$ P1P1 | CounterNum$ 1 | SpellDescription$ Text.\nOracle:Text.";
const BREAK: &str = "Name:Trial Cancel\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Permanent | SpellDescription$ Text.\nOracle:Text.";
fn attack(marked: &[bool]) -> (Script, Vec<ObjectId>) {
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(&[WATCH, FOX, BOOST, DRAIN, BREAK], &[]),
        2339,
    );
    sc.turn(A, Step::BeginningOfCombat);
    sc.card(A, Battlefield, NAME);
    sc.cards(A, Hand, &["Trial Boost", "Trial Drain", "Trial Cancel"]);
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    let ids = marked
        .iter()
        .map(|marked| {
            let id = sc.card(A, Battlefield, "Trial Fleet");
            if *marked {
                sc.counters(id, CounterKind::PlusOne, 1);
            }
            id
        })
        .collect::<Vec<_>>();
    let mut s = Script::new(sc.build());
    s.pass_all();
    for &attacker in &ids {
        s.pick("attack", |_, o| {
            *o == OptionDesc::Attack {
                attacker,
                defender: B,
            }
        });
    }
    if s.kind() == ChoiceKind::DeclareAttackers {
        s.respond(Response::Pick(vec![]));
    }
    s.pass_all().pass_all();
    (s, ids)
}
#[test]
fn multiple_sources_make_separate_triggers_and_only_one_draw() {
    let (mut s, ids) = attack(&[true, false]);
    let text = rules_text(s.st.card_def(s.find(A, Battlefield, NAME).unwrap())).join(" ");
    assert!(
        text.contains("+1/+1 counter") && text.contains("draw a card if"),
        "{text}"
    );
    assert_eq!(s.kind(), ChoiceKind::OrderTriggers);
    let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut replay] {
        g.respond(Response::Order(vec![1, 0])).pass_all().pass_all();
        assert_eq!(g.st.player(A).drawn_this_turn, 1);
        for &id in &ids {
            assert_eq!(g.st.object(id).counters_of(CounterKind::PlusOne), 1);
        }
    }
    assert_eq!(s.st.state_hash(), replay.st.state_hash());
}
#[test]
fn counter_test_waits_for_resolution() {
    for (marked, spell, n) in [(false, "Trial Boost", 1), (true, "Trial Drain", 0)] {
        let (mut s, ids) = attack(&[marked]);
        assert_eq!(s.st.stack.len(), 1);
        s.cast(spell).target_object(ids[0]).pass_all().pass_all();
        assert_eq!(s.st.player(A).drawn_this_turn, n);
        assert_eq!(s.st.object(ids[0]).counters_of(CounterKind::PlusOne), 1);
    }
}
#[test]
fn use_last_counters_when_the_creature_leaves_after_dealing_damage() {
    for marked in [false, true] {
        let (mut s, ids) = attack(&[marked]);
        s.cast("Trial Cancel")
            .target_object(ids[0])
            .pass_all()
            .pass_all();
        assert_eq!(s.st.player(A).drawn_this_turn, u32::from(marked));
        let dead = s.find(A, Graveyard, "Trial Fleet").unwrap();
        assert_eq!(s.st.object(dead).counters_of(CounterKind::PlusOne), 0);
    }
}
#[test]
fn reject_different_sources_or_incomplete_alternatives() {
    for bad in [
        WATCH.replace("counters_EQ0", "counters_EQ1"),
        WATCH.replace("counters_GE1", "counters_GE2"),
        WATCH.replace("CounterType$ P1P1", "CounterType$ M1M1"),
        WATCH.replace(
            "PutCounter | Defined$ TriggeredSourceLKICopy",
            "PutCounter | Defined$ Self",
        ),
        WATCH.replace("Draw | Condition", "Draw | NumCards$ 2 | Condition"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
