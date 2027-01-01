//! D-2351, CR 608.2c. A tap instruction has a player as well as an object.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, Response, testing::Scenario, turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);

const BIRD: &str = "Name:Test Icy Bird\nManaCost:1\nTypes:Creature Bird\nPT:1/1\nOracle:";
const TAP: &str = "Name:Test Icy Wind\nManaCost:0\nTypes:Instant\nA:SP$ Tap | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const WAKE: &str = "Name:Test Icy Wake\nManaCost:0\nTypes:Instant\nA:SP$ Untap | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const MASS: &str = "Name:Test Icy Rain\nManaCost:0\nTypes:Instant\nA:SP$ TapAll | ValidCards$ Creature | SpellDescription$ Text.\nOracle:Text.";
const TOKEN: &str = "Name:Test Snow Guard\nManaCost:no cost\nTypes:Creature Elemental\nColors:white,blue\nPT:4/4\nOracle:";
const WATCH: &str = "T:Mode$ Taps | ValidCard$ Creature.OppCtrl | ValidPlayer$ You | TriggerZones$ Battlefield | Execute$ See | TriggerDescription$ Text.";
const FREEZE: &str = "T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ Tap | TriggerDescription$ Text.
SVar:Tap:DB$ Tap | ValidTgts$ Creature.OppCtrl | SubAbility$ Freeze
SVar:Freeze:DB$ PutCounter | Defined$ Targeted | CounterType$ STUN | CounterNum$ 1";

fn crown() -> String {
    format!(
        "Name:Test Icy Crown
ManaCost:2
Types:Creature Wizard
PT:3/4
{WATCH}
SVar:See:AB$ ImmediateTrigger | Cost$ 1 | Execute$ Choose | TriggerDescription$ Text.
SVar:Choose:DB$ Charm | Choices$ Token,Boost,Study
SVar:Token:DB$ Token | TokenScript$ test_guard
SVar:Boost:DB$ PutCounterAll | ValidCards$ Creature.YouCtrl | CounterType$ P1P1 | CounterNum$ 1
SVar:Study:DB$ Scry | ScryNum$ 2 | SubAbility$ Draw
SVar:Draw:DB$ Draw
Oracle:You may pay {{1}}. When you do, choose one —"
    )
}
fn depth(grouped: bool) -> String {
    let (limit, oracle) = if grouped {
        (
            " | ActivationLimit$ 1",
            "You tap one or more untapped creatures your opponents control.",
        )
    } else {
        ("", "Text.")
    };
    format!(
        "Name:Test Deep Gate
ManaCost:0
Types:Enchantment
{FREEZE}
{WATCH}{limit}
SVar:See:DB$ Draw
Oracle:{oracle}"
    )
}
fn shrine() -> String {
    format!(
        "Name:Test Icy Shrine
ManaCost:0
Types:Enchantment
{FREEZE}
{WATCH}
SVar:See:DB$ PutCounter | ValidTgts$ Creature.YouCtrl | CounterType$ P1P1 | CounterNum$ 1
Oracle:Put a counter on target creature you control."
    )
}
fn scene(watcher: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[watcher, BIRD, TAP, MASS, WAKE], &[("test_guard", TOKEN)]),
        2351,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B, C] {
        sc.library(p, "Island", 9);
    }
    sc
}

#[test]
fn payment_precedes_reflexive_mode_and_separate_priority_round() {
    let mut sc = scene(&crown());
    let source = sc.card(A, Battlefield, "Test Icy Crown");
    let bird = sc.card(B, Battlefield, "Test Icy Bird");
    sc.card(A, Battlefield, "Island");
    sc.card(A, Hand, "Test Icy Wind");
    let mut game = Script::new(sc.build());
    game.cast("Test Icy Wind").target_object(bird).pass_all();
    assert!(game.st.object(bird).tapped);
    assert_eq!(game.st.stack.len(), 1);
    game.pass_all();
    assert_eq!(game.kind(), ChoiceKind::PayUnlessCost);
    let paused = save_json(&game.st);
    game.pick("decline", |_, o| *o == OptionDesc::Decline);
    assert!(game.st.stack.is_empty());
    for mode in 0..3 {
        let mut s = Script::new(load_json(&paused).unwrap());
        s.pick("pay", |_, o| *o == OptionDesc::Accept).pay();
        assert_eq!((s.who(), s.kind()), (A, ChoiceKind::ChooseModes));
        s.mode(mode);
        assert_eq!((s.who(), s.kind()), (A, ChoiceKind::Priority));
        assert_eq!(s.st.stack.len(), 1);
        assert_eq!(s.st.object(source).counters_of(CounterKind::PlusOne), 0);
        assert!(s.find(A, Battlefield, "Test Snow Guard").is_none());
        s.pass_all();
        match mode {
            0 => assert!(s.find(A, Battlefield, "Test Snow Guard").is_some()),
            1 => {
                assert_eq!(s.st.object(source).counters_of(CounterKind::PlusOne), 1);
                assert_eq!(s.st.object(bird).counters_of(CounterKind::PlusOne), 0);
            }
            _ => {
                assert_eq!((s.who(), s.kind()), (A, ChoiceKind::ScryBottom));
                s.respond(Response::Pick(vec![0]));
                assert!(s.find(A, Hand, "Island").is_some());
            }
        }
    }
}

#[test]
fn another_players_spell_and_a_repeat_tap_do_not_count() {
    let mut sc = scene(&depth(false));
    let source = sc.card(A, Battlefield, "Test Deep Gate");
    let bird = sc.card(B, Battlefield, "Test Icy Bird");
    sc.card(C, Hand, "Test Icy Wind");
    sc.card(A, Hand, "Test Icy Wind");
    let mut s = Script::new(sc.build());
    assert!(
        rules_text(s.st.card_def(source))
            .join(" ")
            .contains("you tap an untapped creature an opponent controls")
    );
    s.pass()
        .pass()
        .cast("Test Icy Wind")
        .target_object(bird)
        .pass_all();
    assert!(s.st.object(bird).tapped);
    assert!(s.st.stack.is_empty());
    s.cast("Test Icy Wind").target_object(bird).pass_all();
    assert!(s.st.stack.is_empty());
}

#[test]
fn only_untapped_opposing_creatures_in_a_batch_and_once_across_batches() {
    for grouped in [false, true] {
        let mut sc = scene(&depth(grouped));
        let source = sc.card(A, Battlefield, "Test Deep Gate");
        sc.card(A, Battlefield, "Test Icy Bird");
        let old = sc.card(B, Battlefield, "Test Icy Bird");
        sc.tapped(old);
        sc.card(B, Battlefield, "Test Icy Bird");
        let bird = sc.card(C, Battlefield, "Test Icy Bird");
        sc.cards(
            A,
            Hand,
            &["Test Icy Rain", "Test Icy Wind", "Test Icy Wake"],
        );
        let mut s = Script::new(sc.build());
        assert_eq!(
            rules_text(s.st.card_def(source))
                .join(" ")
                .contains("you tap one or more"),
            grouped
        );
        s.cast("Test Icy Rain").pass_all();
        if grouped {
            assert_eq!(s.st.stack.len(), 1);
            s.pass_all();
        } else {
            assert_eq!(s.kind(), ChoiceKind::OrderTriggers);
            s.respond(Response::Order(vec![0, 1]));
            assert_eq!(s.st.stack.len(), 2);
            s.pass_all().pass_all();
        }
        assert!(s.st.stack.is_empty());
        s.cast("Test Icy Wake").target_object(bird).pass_all();
        s.cast("Test Icy Wind").target_object(bird).pass_all();
        assert_eq!(s.st.stack.len(), usize::from(!grouped));
    }
}

#[test]
fn a_counter_on_an_already_tapped_target_does_not_create_another_trigger() {
    for tapped in [true, false] {
        let mut sc = scene(&shrine());
        let mine = sc.card(A, Battlefield, "Test Icy Bird");
        let bird = sc.card(B, Battlefield, "Test Icy Bird");
        if tapped {
            sc.tapped(bird);
        }
        sc.card(A, Hand, "Test Icy Shrine");
        let mut s = Script::new(sc.build());
        s.cast("Test Icy Shrine")
            .pass_all()
            .target_object(bird)
            .pass_all();
        assert_eq!(s.st.object(bird).counters_of(CounterKind::STUN), 1);
        if !tapped {
            s.target_object(mine).pass_all();
        }
        assert_eq!(
            s.st.object(mine).counters_of(CounterKind::PlusOne),
            u32::from(!tapped)
        );
        assert!(s.st.stack.is_empty());
    }
}

#[test]
fn other_tappers_filters_and_zones_stay_blocked() {
    let base = depth(false);
    for bad in [
        base.replace("ValidPlayer$ You", "ValidPlayer$ Opponent"),
        base.replace("ValidCard$ Creature.OppCtrl", "ValidCard$ Creature"),
        base.replace("TriggerZones$ Battlefield", "TriggerZones$ Graveyard"),
        base.replace("ValidPlayer$ You", "ValidPlayer$ You | Attacker$ False"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

#[test]
fn an_attackers_paid_tap_can_trigger_the_pump_before_blocks() {
    let sentry = format!(
        "Name:Test Ice Sentry
ManaCost:2 U
Types:Creature Soldier
PT:2/3
K:Vigilance
T:Mode$ Attacks | ValidCard$ Card.Self | Execute$ Pay | TriggerDescription$ Text.
SVar:Pay:AB$ ImmediateTrigger | Cost$ 1 U | Execute$ Tap | TriggerDescription$ Text.
SVar:Tap:DB$ Tap | ValidTgts$ Creature.OppCtrl
{WATCH}
SVar:See:DB$ Pump | Defined$ Self | NumAtt$ +2 | NumDef$ +1
Oracle:You may pay {{1}}{{U}}. When you do, tap target creature an opponent controls."
    );
    let mut sc = scene(&sentry);
    sc.turn(A, Step::BeginningOfCombat);
    let soldier = sc.card(A, Battlefield, "Test Ice Sentry");
    sc.cards(A, Battlefield, &["Island"; 2]);
    let bird = sc.card(B, Battlefield, "Test Icy Bird");
    let mut s = Script::new(sc.build());
    s.pass_all().pick("attack", |_, o| {
        matches!(o, OptionDesc::Attack { defender: B, .. })
    });
    if s.kind() == ChoiceKind::DeclareAttackers {
        s.respond(Response::Pick(vec![]));
    }
    s.pass_all()
        .pick("pay", |_, o| *o == OptionDesc::Accept)
        .pay()
        .target_object(bird)
        .pass_all();
    assert!(s.st.object(bird).tapped);
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all();
    assert_eq!(engine_core::layers::chars(&s.st, soldier).power, Some(4));
}
