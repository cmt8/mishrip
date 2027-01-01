//! D-2134. CR 603.10a, 608.2h, 704.7 and 903.9a–b.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, testing::Scenario, turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Lantern Keeper";
const KEEPER: &str = "Name:Test Lantern Keeper\nManaCost:4\nTypes:Legendary Creature Human\nPT:2/2\n\
T:Mode$ ChangesZone | Origin$ Battlefield | Destination$ Graveyard,Command | ValidCard$ Creature.YouCtrl+counters_GE1_P1P1 | TriggerZones$ Battlefield | OptionalDecider$ You | Execute$ Grant | TriggerDescription$ Text.\n\
SVar:Grant:DB$ PutCounter | ValidTgts$ Creature | CounterType$ P1P1 | CounterNum$ Amount\n\
SVar:Amount:TriggeredCard$CardCounters.P1P1\nOracle:Text.";
const BIRD: &str = "Name:Test Day Kite\nManaCost:1\nTypes:Creature Bird\nPT:2/2\nOracle:";
const END: &str = "Name:Test Close\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const RETURN: &str = "Name:Test Rewind\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Battlefield | Destination$ Hand | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const AWAY: &str = "Name:Test Vanish\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Battlefield | Destination$ Exile | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const SHRINK: &str = "Name:Test Darken\nManaCost:0\nTypes:Instant\nA:SP$ PutCounter | ValidTgts$ Creature | CounterType$ M1M1 | CounterNum$ 6 | SpellDescription$ Text.\nOracle:Text.";
const SWEEP: &str = "Name:Test Closing Dawn\nManaCost:0\nTypes:Sorcery\nA:SP$ DestroyAll | ValidCards$ Creature.YouCtrl | SpellDescription$ Text.\nOracle:Text.";

fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[KEEPER, BIRD, END, RETURN, AWAY, SHRINK, SWEEP], &[]),
        2134,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    sc.turn(A, Step::PrecombatMain);
    sc.cards(
        A,
        Hand,
        &[
            "Test Close",
            "Test Rewind",
            "Test Vanish",
            "Test Darken",
            "Test Closing Dawn",
        ],
    );
    sc
}
fn answer(s: &mut Script, yes: bool) {
    s.pick("accept or decline", |_, o| {
        *o == if yes {
            OptionDesc::Accept
        } else {
            OptionDesc::Decline
        }
    });
}

#[test]
fn command_replacement_and_death_followed_by_command_each_trigger_just_once() {
    for spell in ["Test Rewind", "Test Close", "Test Vanish"] {
        let mut sc = scene();
        let source = sc.commander(A, Battlefield, NAME);
        sc.counters(source, CounterKind::PlusOne, 3);
        sc.counters(source, CounterKind::CHARGE, 2);
        let target = sc.card(B, Battlefield, "Test Day Kite");
        let mut s = Script::new(sc.build());
        let text = rules_text(s.st.card_def(source)).join(" ");
        assert!(text.contains("the command zone"), "{text}");
        s.cast(spell).target_object(source).pass_all();
        assert_eq!(
            s.kind(),
            if spell == "Test Rewind" {
                ChoiceKind::ChooseReplacement
            } else {
                ChoiceKind::CommanderToCommandZone
            }
        );
        answer(&mut s, true);
        assert!(s.find(A, Command, NAME).is_some());
        if spell == "Test Vanish" {
            assert!(s.st.stack.is_empty());
            continue;
        }
        s.target_object(target);
        assert_eq!(s.st.stack.len(), 1);
        let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut replay] {
            g.pass_all();
            answer(g, true);
            assert_eq!(g.st.object(target).counters_of(CounterKind::PlusOne), 3);
            assert!(g.st.stack.is_empty());
        }
        assert_eq!(s.st.state_hash(), replay.st.state_hash());
    }
}

#[test]
fn decline_after_choosing_a_target_or_lose_the_target_in_response() {
    for lose in [false, true] {
        let mut sc = scene();
        let source = sc.card(A, Battlefield, NAME);
        let bird = sc.card(A, Battlefield, "Test Day Kite");
        sc.counters(bird, CounterKind::PlusOne, 3);
        let mut s = Script::new(sc.build());
        s.cast("Test Close")
            .target_object(bird)
            .pass_all()
            .target_object(source);
        if lose {
            s.cast("Test Rewind")
                .target_object(source)
                .pass_all()
                .pass_all();
            assert_eq!(s.count(|e| matches!(e, Event::Fizzled { .. })), 1);
        } else {
            s.pass_all();
            answer(&mut s, false);
            assert_eq!(s.st.object(source).counters_of(CounterKind::PlusOne), 0);
        }
    }
}

#[test]
fn lethal_counters_and_a_simultaneously_departing_observer_use_the_previous_state() {
    for simultaneous in [false, true] {
        let mut sc = scene();
        sc.card(A, Battlefield, NAME);
        let bird = sc.card(A, Battlefield, "Test Day Kite");
        let target = sc.card(B, Battlefield, "Test Day Kite");
        sc.counters(bird, CounterKind::PlusOne, 3);
        let mut s = Script::new(sc.build());
        if simultaneous {
            s.cast("Test Closing Dawn");
        } else {
            s.cast("Test Darken").target_object(bird);
        }
        s.pass_all()
            .keep_graveyard_order()
            .target_object(target)
            .pass_all();
        answer(&mut s, true);
        assert_eq!(s.st.object(target).counters_of(CounterKind::PlusOne), 3);
    }
}

#[test]
fn other_departures_do_not_trigger() {
    for (p, kind, spell) in [
        (B, CounterKind::PlusOne, "Test Close"),
        (A, CounterKind::PlusOne, "Test Rewind"),
        (A, CounterKind::CHARGE, "Test Close"),
    ] {
        let mut sc = scene();
        sc.card(A, Battlefield, NAME);
        let bird = sc.card(p, Battlefield, "Test Day Kite");
        sc.counters(bird, kind, 2);
        let mut s = Script::new(sc.build());
        s.cast(spell).target_object(bird).pass_all();
        assert!(s.st.stack.is_empty());
    }
}

#[test]
fn grouped_or_unrelated_departures_cannot_read_one_permanent() {
    for bad in [
        KEEPER
            .replace("ChangesZone", "ChangesZoneAll")
            .replace("ValidCard$", "ValidCards$"),
        KEEPER.replace(
            "Origin$ Battlefield | Destination$ Graveyard,Command",
            "Origin$ Graveyard | Destination$ Exile",
        ),
        KEEPER.replace("TriggeredCard$", "TriggeredNewCard$"),
        KEEPER.replace("TriggeredCard$CardCounters.P1P1", "TriggeredCard$CardPower"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
