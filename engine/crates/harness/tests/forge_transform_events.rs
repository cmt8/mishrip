//! D-1432. See docs/rules-notes/d1432-transform-events.md.
use card_model::{CounterKind::PlusOne, describe::rules_text};
use engine_core::{
    Event, GameConfig, PlayerId,
    layers::chars,
    testing::Scenario,
    turn::{Step, TimeOfDay},
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const MAP: &str = r#"Name:Test Paper Chart
ManaCost:0
Types:Artifact
T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ Home | TriggerDescription$ Text.
T:Mode$ Transformed | ValidCard$ Card.Self | Execute$ Home | Secondary$ True | TriggerDescription$ Text.
SVar:Home:DB$ GainLife | LifeAmount$ 2
AlternateMode:DoubleFaced
Oracle:Text.

ALTERNATE

Name:Test Paper Isle
ManaCost:no cost
Types:Land
T:Mode$ Transformed | ValidCard$ Card.Self | Execute$ Away | TriggerDescription$ Text.
T:Mode$ Phase | Phase$ Main1 | Secondary$ True | ValidPlayer$ You | TriggerZones$ Battlefield | Execute$ Away | TriggerDescription$ Text.
SVar:Away:DB$ GainLife | LifeAmount$ 4
Oracle:Text."#;
const CHANGE: &str = "Name:Test Paper Turn\nManaCost:0\nTypes:Instant\nA:SP$ SetState | ValidTgts$ Permanent | Mode$ Transform | SpellDescription$ Text.\nOracle:Text.";
const SHIFT: &str = "Name:Test Paper Sky\nManaCost:0\nTypes:Instant\nA:SP$ SetState | Defined$ Valid Permanent.Elf | Mode$ Transform | SpellDescription$ Text.\nOracle:Transform all Elves.";
const WATCH: &str = "Name:Test Paper Seat\nManaCost:1\nTypes:Creature Elf\nPT:1/2\nAlternateMode:DoubleFaced\nOracle:\n\nALTERNATE\n\n\
 Name:Test Paper Judge\nManaCost:no cost\nTypes:Creature Wizard\nPT:3/3\n\
 T:Mode$ Transformed | ValidCard$ Wolf.YouCtrl+inZoneBattlefield | TriggerZones$ Battlefield | Execute$ Lift | TriggerDescription$ Text.\n\
 SVar:Lift:DB$ PutCounter | Defined$ TriggeredCard | CounterType$ P1P1 | CounterNum$ 1\nOracle:Text.";
const ELF: &str = "Name:Test Paper Elf\nManaCost:1\nTypes:Creature Elf\nPT:1/2\nAlternateMode:DoubleFaced\nOracle:\n\nALTERNATE\n\nName:Test Paper Wolf\nManaCost:no cost\nTypes:Creature Wolf\nPT:2/3\nOracle:";
const DAY: &str = "Name:Test Paper Morning\nManaCost:0\nTypes:Creature Elf\nPT:1/2\nK:Daybound\nAlternateMode:DoubleFaced\nOracle:Daybound\n\nALTERNATE\n\n\
 Name:Test Paper Evening\nManaCost:no cost\nTypes:Creature Wolf\nPT:2/3\nK:Nightbound\nT:Mode$ Transformed | ValidCard$ Card.Self | Execute$ Lift | TriggerDescription$ Text.\nSVar:Lift:DB$ GainLife | LifeAmount$ 1\nOracle:Nightbound\\nText.";
fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(&[MAP, CHANGE, SHIFT, WATCH, ELF, DAY], &[]),
        1432,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 10);
    }
    sc
}
#[test]
fn entry_and_real_transformations_use_the_resulting_ability_once() {
    let mut sc = scene();
    sc.cards(
        A,
        Hand,
        &["Test Paper Chart", "Test Paper Turn", "Test Paper Turn"],
    );
    let mut s = Script::new(sc.build());
    s.cast("Test Paper Chart").pay().pass_all().pass_all();
    let chart = s.find(A, Battlefield, "Test Paper Chart").unwrap();
    let text = rules_text(s.st.card_def(chart)).join(" ");
    assert!(text.contains("enters or transforms"), "{text}");
    assert_eq!(s.st.player(A).life, 22);
    s.cast("Test Paper Turn")
        .target_object(chart)
        .pay()
        .pass_all();
    assert_eq!(s.st.stack.len(), 1, "first main has already begun");
    assert_eq!(s.st.object(chart).face, 1);
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.pass_all();
        assert_eq!(g.st.player(A).life, 26);
        g.cast("Test Paper Turn")
            .target_object(chart)
            .pay()
            .pass_all();
        assert_eq!(g.st.stack.len(), 1);
        g.pass_all();
        assert_eq!(g.st.player(A).life, 28);
        assert_eq!(g.st.object(chart).face, 0);
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
#[test]
fn simultaneous_turns_expose_new_listener_and_check_new_types_and_control() {
    for first in [false, true] {
        let mut sc = scene();
        let [ours, watch] = if first {
            let host = sc.card(A, Battlefield, "Test Paper Seat");
            [sc.card(A, Battlefield, "Test Paper Elf"), host]
        } else {
            [
                sc.card(A, Battlefield, "Test Paper Elf"),
                sc.card(A, Battlefield, "Test Paper Seat"),
            ]
        };
        let foe = sc.card(B, Battlefield, "Test Paper Elf");
        sc.card(A, Hand, "Test Paper Sky");
        let mut s = Script::new(sc.build());
        s.cast("Test Paper Sky").pay().pass_all();
        assert_eq!(s.st.stack.len(), 1);
        assert_eq!(s.st.stack[0].subject, Some(ours));
        assert_eq!(s.count(|e| matches!(e, Event::Transformed { .. })), 3);
        s.pass_all();
        assert_eq!(chars(&s.st, ours).power, Some(3));
        assert_eq!(s.st.object(ours).counters_of(PlusOne), 1);
        for id in [foe, watch] {
            assert_eq!(s.st.object(id).counters_of(PlusOne), 0);
        }
    }
}
#[test]
fn arriving_on_the_back_face_is_not_an_event_but_day_changing_to_night_is() {
    for already_night in [false, true] {
        let mut sc = scene();
        if already_night {
            sc.st.time_of_day = Some(TimeOfDay::Night);
            sc.card(A, Hand, "Test Paper Morning");
        } else {
            sc.turn(A, Step::End);
            sc.card(A, Battlefield, "Test Paper Morning");
        }
        let mut s = Script::new(sc.build());
        if already_night {
            s.cast("Test Paper Morning").pay().pass_all();
            assert!(s.st.stack.is_empty());
            assert_eq!(s.count(|e| matches!(e, Event::Transformed { .. })), 0);
        } else {
            s.pass_all();
            assert_eq!(s.st.time_of_day, Some(TimeOfDay::Night));
            assert_eq!(s.st.stack.len(), 1);
            s.pass_all();
            assert_eq!(s.st.player(A).life, 21);
        }
        let id = s.find(A, Battlefield, "Test Paper Evening").unwrap();
        assert_eq!(s.st.object(id).face, 1);
    }
}
#[test]
fn uncertain_event_modifiers_and_zones_remain_blocked() {
    for bad in [
        MAP.replace("Mode$ Transformed", "Mode$ Transformed | ValidCause$ Spell"),
        MAP.replace(
            "Mode$ Transformed",
            "Mode$ Transformed | TriggerZones$ Graveyard",
        ),
        MAP.replace("Mode$ Transformed", "Mode$ Transformed | FirstTime$ True"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
