//! D-994. See docs/rules-notes/d994-first-counter-event.md.
use card_model::{CounterKind as C, describe::rules_text};
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, PlayerId, Response, testing::Scenario, turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const GRANT: &str = "Name:Test Slate Bell\nManaCost:0\nTypes:Enchantment\n\
 S:Mode$ Continuous | Affected$ Creature.YouCtrl | AddTrigger$ Watch | Description$ Text.\n\
 SVar:Watch:Mode$ CounterTypeAddedAll | ValidObject$ Card.Self | FirstTime$ True | TriggerZones$ Battlefield | Execute$ Reward | TriggerDescription$ Text.\n\
 SVar:Reward:DB$ Draw\nOracle:Text.";
const FOX: &str = "Name:Test Slate Fox\nManaCost:0\nTypes:Creature Fox\nPT:2/3\nK:etbCounter:P1P1:2\nOracle:Text.";
const BOTH: &str = "Name:Test Slate Pair\nManaCost:0\nTypes:Instant\nA:SP$ PutCounter | ValidTgts$ Creature | CounterTypes$ P1P1,Trample | CounterNum$ 1 | SpellDescription$ Text.\nOracle:Text.";
const ONE: &str = "Name:Test Slate Mark\nManaCost:0\nTypes:Instant\nA:SP$ PutCounter | ValidTgts$ Creature | CounterType$ CHARGE | CounterNum$ 2 | SpellDescription$ Text.\nOracle:Text.";
const CLEAR: &str = "Name:Test Slate Clear\nManaCost:0\nTypes:Instant\nA:SP$ RemoveCounter | ValidTgts$ Creature | CounterType$ CHARGE | CounterNum$ All | SpellDescription$ Text.\nOracle:Text.";
const LOCK: &str = "Name:Test Slate Lock\nManaCost:0\nTypes:Artifact\nS:Mode$ CantPutCounter | ValidCard$ Creature.YouCtrl | CounterType$ P1P1 | Description$ Text.\nOracle:Text.";
const WATCH: &str = "Name:Test Slate Clock\nManaCost:0\nTypes:Artifact\n\
 T:Mode$ CounterAddedOnce | ValidCard$ Creature.YouCtrl | CounterType$ P1P1 | FirstTime$ True | TriggerZones$ Battlefield | Execute$ Heal | TriggerDescription$ Text.\n\
 SVar:Heal:DB$ GainLife | LifeAmount$ 2\nOracle:Text.";
fn game() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[GRANT, FOX, ONE, BOTH, CLEAR, LOCK, WATCH], &[]),
        994,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    sc.turn(A, Step::PrecombatMain);
    sc.cards(
        A,
        Hand,
        &[
            "Test Slate Pair",
            "Test Slate Mark",
            "Test Slate Mark",
            "Test Slate Clear",
        ],
    );
    sc
}
fn hits(s: &Script, id: ObjectId) -> usize {
    s.count(|e| matches!(e,Event::Triggered{source,..}if *source==id))
}
#[test]
fn two_kinds_are_one_event_and_each_creature_has_its_own_history() {
    let mut sc = game();
    let bell = sc.card(A, Battlefield, "Test Slate Bell");
    let left = sc.card(A, Battlefield, "Test Slate Fox");
    let right = sc.card(A, Battlefield, "Test Slate Fox");
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(bell)).join(" ");
    assert!(
        text.contains("one or more counters") && text.contains("first time each turn"),
        "{text}"
    );
    s.cast("Test Slate Pair").target_object(left).pass_all();
    assert_eq!(s.st.stack.len(), 1);
    assert_eq!(hits(&s, left), 1);
    let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut replay] {
        g.pass_all()
            .cast("Test Slate Mark")
            .target_object(left)
            .pass_all();
        assert!(g.st.stack.is_empty());
        g.cast("Test Slate Mark").target_object(right).pass_all();
        assert_eq!(hits(g, right), 1);
        g.pass_all();
        assert_eq!(g.st.zones.list(Library, A).len(), 6);
    }
    assert_eq!(s.st.state_hash(), replay.st.state_hash());
}
#[test]
fn counters_removed_before_the_grant_still_count_but_only_for_their_own_kind() {
    let mut sc = game();
    sc.card(A, Hand, "Test Slate Bell");
    let watch = sc.card(A, Battlefield, "Test Slate Clock");
    let fox = sc.card(A, Battlefield, "Test Slate Fox");
    let mut s = Script::new(sc.build());
    s.cast("Test Slate Mark")
        .target_object(fox)
        .pass_all()
        .cast("Test Slate Clear")
        .target_object(fox)
        .pass_all();
    assert_eq!(s.st.object(fox).counters_of(C::CHARGE), 0);
    s.cast("Test Slate Bell")
        .pass_all()
        .cast("Test Slate Pair")
        .target_object(fox)
        .pass_all();
    assert_eq!(hits(&s, fox), 0);
    assert_eq!(hits(&s, watch), 1);
    s.pass_all();
    assert_eq!(s.st.player(A).life, 42);
}
#[test]
fn positive_entry_counters_trigger_but_prohibited_counters_leave_the_first_event_available() {
    for lock in [true, false] {
        let mut sc = game();
        sc.card(A, Battlefield, "Test Slate Bell");
        if lock {
            sc.card(A, Battlefield, "Test Slate Lock");
        }
        sc.card(A, Hand, "Test Slate Fox");
        let mut s = Script::new(sc.build());
        s.cast("Test Slate Fox").pass_all();
        let fox = s.find(A, Battlefield, "Test Slate Fox").unwrap();
        assert_eq!(hits(&s, fox), usize::from(!lock));
        if !lock {
            s.pass_all();
        }
        s.cast("Test Slate Pair").target_object(fox).pass_all();
        assert_eq!(hits(&s, fox), 1);
    }
}
#[test]
fn first_resets_on_an_opponents_turn() {
    let mut sc = game();
    sc.card(A, Battlefield, "Test Slate Bell");
    let fox = sc.card(A, Battlefield, "Test Slate Fox");
    let mut s = Script::new(sc.build());
    s.cast("Test Slate Mark")
        .target_object(fox)
        .pass_all()
        .pass_all();
    for _ in 0..64 {
        if s.st.turn.active == B && s.who() == A && s.kind() == ChoiceKind::Priority {
            break;
        }
        match s.kind() {
            ChoiceKind::Priority => {
                s.pass();
            }
            ChoiceKind::DeclareAttackers | ChoiceKind::DeclareBlockers => {
                s.respond(Response::Pick(vec![]));
            }
            k => panic!("{k:?}"),
        }
    }
    assert_eq!(s.st.turn.active, B);
    s.cast("Test Slate Mark").target_object(fox).pass_all();
    assert_eq!(hits(&s, fox), 2);
}
#[test]
fn mismatched_sources_and_timing_stay_blocked() {
    for bad in [
        GRANT.replace("Card.Self", "Player"),
        GRANT.replace("FirstTime$ True", "FirstTime$ False"),
        GRANT.replace("FirstTime$ True", "FirstTime$ True | CounterType$ P1P1"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
