//! D-215. Invented examples. See docs/rules-notes/d215-untap-triggers.md.
use card_model::CounterKind;
use engine_core::testing::Scenario;
use engine_core::turn::Step;
use engine_core::zones::Zone::{Battlefield, Hand};
use engine_core::{ChoiceKind, Event, GameConfig, ObjectId, PlayerId, Response};
use harness::script::Script;
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const SEER: &str = "Name:Test Pale Seer\nManaCost:U\nTypes:Creature Human\nPT:2/3\n\
    T:Mode$ Untaps | ValidCard$ Card.Self | TriggerZones$ Battlefield | Execute$ Inspire | TriggerDescription$ Text.\n\
    SVar:Inspire:DB$ GainLife | LifeAmount$ 3\nOracle:Text.";
const FISH: &str = "Name:Test Grouper\nManaCost:2\nTypes:Creature Fish\nPT:1/1\nOracle:";
const MARK: &str = "Name:Test Rhythm\nManaCost:3\nTypes:Artifact\n\
    T:Mode$ Untaps | ValidCard$ Creature.YouCtrl,Creature.Fish | TriggerZones$ Battlefield | Execute$ Grow | TriggerDescription$ Text.\n\
    SVar:Grow:DB$ PutCounter | Defined$ TriggeredCard | CounterType$ P1P1 | CounterNum$ 1\nOracle:Text.";
const CLEAN: &str = "Name:Test Empty Stage\nManaCost:2\nTypes:Enchantment\n\
    T:Mode$ Untaps | ValidCard$ Creature.YouCtrl | IsPresent$ Creature.YouCtrl+tapped | PresentCompare$ EQ0 | Execute$ Gain | TriggerZones$ Battlefield | TriggerDescription$ Text.\n\
    SVar:Gain:DB$ GainLife | LifeAmount$ 1\nOracle:Text.";
const ONE: &str = "Name:Test Stretch\nManaCost:0\nTypes:Instant\n\
    A:SP$ Untap | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const ALL: &str = "Name:Test Rehearsal\nManaCost:0\nTypes:Instant\n\
    A:SP$ UntapAll | ValidCards$ Creature | SpellDescription$ Text.\nOracle:Text.";
const CHOOSE: &str = "Name:Test Reprise\nManaCost:0\nTypes:Instant\n\
    A:SP$ Untap | UntapUpTo$ True | UntapType$ Creature | Amount$ 2 | SpellDescription$ Text.\nOracle:Text.";
const SEVERAL: &str = "Name:Test Rouse\nManaCost:X\nTypes:Instant\n\
    A:SP$ Untap | ValidTgts$ Creature | TargetMin$ X | TargetMax$ X | SpellDescription$ Text.\n\
    SVar:X:Count$xPaid\nOracle:Text.";

fn setup(extra: &[&str]) -> Scenario {
    let mut all = vec![SEER, FISH, ONE, ALL];
    all.extend_from_slice(extra);
    let mut sc = Scenario::new(GameConfig::commander(2), forge_test_catalog(&all, &[]), 215);
    for p in [A, B] {
        sc.library(p, "Island", 12);
    }
    sc.turn(A, Step::PostcombatMain);
    sc
}
fn tapped(sc: &mut Scenario, p: PlayerId, card: &str) -> ObjectId {
    let id = sc.card(p, Battlefield, card);
    sc.tapped(id);
    id
}

#[test]
fn untap_step_trigger_waits_until_upkeep_and_survives_a_save() {
    let mut sc = setup(&[]);
    let seer = tapped(&mut sc, B, "Test Pale Seer");
    let mut s = Script::new(sc.build());
    for _ in 0..16 {
        if s.st.turn.active == B {
            break;
        }
        s.pass();
    }
    assert_eq!((s.st.turn.active, s.st.turn.step), (B, Step::Upkeep));
    assert_eq!(s.st.stack.len(), 1);
    assert_eq!(s.st.player(B).life, 40);
    assert_eq!(
        s.count(|e| matches!(e,Event::Triggered{source,..} if *source==seer)),
        1
    );
    assert_eq!(
        s.count(|e| matches!(e,Event::Untapped{object,..} if *object==seer)),
        1
    );
    let mut resumed = Script::new(load_json(&save_json(&s.st)).unwrap());
    for game in [&mut s, &mut resumed] {
        game.pass_all();
        assert_eq!(game.st.player(B).life, 43);
    }
    assert_eq!(s.st.state_hash(), resumed.st.state_hash());
}

#[test]
fn untapping_by_effect_and_remaining_untapped_are_distinct() {
    let mut sc = setup(&[]);
    let id = tapped(&mut sc, B, "Test Pale Seer");
    sc.cards(A, Hand, &["Test Stretch", "Test Stretch"]);
    let mut s = Script::new(sc.build());
    s.cast("Test Stretch").target_object(id).pay().pass_all();
    assert_eq!(s.st.stack.len(), 1);
    assert_eq!(s.st.stack[0].controller, B);
    s.pass_all();
    s.cast("Test Stretch").target_object(id).pay().pass_all();
    assert!(s.st.stack.is_empty());
    assert_eq!(s.st.player(B).life, 43);
    assert_eq!(s.count(|e| matches!(e, Event::Untapped { .. })), 1);
}

#[test]
fn removing_a_stun_counter_is_not_an_untap() {
    let mut sc = setup(&[]);
    let id = tapped(&mut sc, A, "Test Pale Seer");
    sc.counters(id, CounterKind::STUN, 1);
    sc.cards(A, Hand, &["Test Rehearsal", "Test Rehearsal"]);
    let mut s = Script::new(sc.build());
    s.cast("Test Rehearsal").pay().pass_all();
    assert!(s.st.object(id).tapped && s.st.stack.is_empty());
    assert_eq!(s.st.object(id).counters_of(CounterKind::STUN), 0);
    s.cast("Test Rehearsal").pay().pass_all();
    assert_eq!(s.st.stack.len(), 1);
    assert_eq!(
        s.count(|e| matches!(e,Event::Triggered{source,..} if *source==id)),
        1
    );
}

#[test]
fn match_each_changed_object_once_and_bind_the_correct_permanent() {
    let mut sc = setup(&[MARK]);
    sc.card(A, Battlefield, "Test Rhythm");
    let a = tapped(&mut sc, A, "Test Grouper");
    let b = tapped(&mut sc, B, "Test Grouper");
    let c = sc.card(A, Battlefield, "Test Grouper");
    sc.card(A, Hand, "Test Rehearsal");
    let mut s = Script::new(sc.build());
    s.cast("Test Rehearsal").pay().pass_all();
    assert_eq!(s.kind(), ChoiceKind::OrderTriggers);
    assert_eq!(s.options().len(), 2);
    s.respond(Response::Order(vec![1, 0])).pass_all().pass_all();
    for (id, n) in [(a, 1), (b, 1), (c, 0)] {
        assert_eq!(s.st.object(id).counters_of(CounterKind::PlusOne), n);
    }
}

#[test]
fn intervening_if_observes_the_whole_simultaneous_untap() {
    for method in ["Test Rehearsal", "Test Reprise", "Test Rouse", "untap step"] {
        let mut sc = setup(&[CLEAN, CHOOSE, SEVERAL]);
        let p = if method == "untap step" { B } else { A };
        let watcher = sc.card(p, Battlefield, "Test Empty Stage");
        let a = tapped(&mut sc, p, "Test Grouper");
        let b = tapped(&mut sc, p, "Test Grouper");
        sc.cards(A, Battlefield, &["Island"; 2]);
        if p == A {
            sc.card(A, Hand, method);
        }
        let mut s = Script::new(sc.build());
        if p == A {
            s.cast(method);
            if method == "Test Rouse" {
                s.x(2).respond(Response::Pick(vec![0, 1]));
            }
            s.pay().pass_all();
            if method == "Test Reprise" {
                assert_eq!(s.kind(), ChoiceKind::Untap);
                s.respond(Response::Pick(vec![0, 1]));
            }
        } else {
            for _ in 0..16 {
                if s.st.turn.active == B {
                    break;
                }
                s.pass();
            }
            assert_eq!(s.st.turn.step, Step::Upkeep);
        }
        assert_eq!(s.kind(), ChoiceKind::OrderTriggers, "{method}");
        assert_eq!(
            s.count(|e| matches!(e,Event::Triggered{source,..} if *source==watcher)),
            2
        );
        assert!(!s.st.object(a).tapped && !s.st.object(b).tapped);
        let events = &s.events;
        let first = events
            .iter()
            .position(|e| matches!(e,Event::Triggered{source,..} if *source==watcher))
            .unwrap();
        assert_eq!(
            events[..first]
                .iter()
                .filter(|e| matches!(e, Event::Untapped { .. }))
                .count(),
            2
        );
        s.respond(Response::Order(vec![0, 1])).pass_all().pass_all();
        assert_eq!(s.st.player(p).life, 42, "{method}");
    }
}

#[test]
fn another_players_step_orders_the_triggers_of_both_controllers() {
    const SHARE: &str = "Name:Test Early Dawn\nManaCost:3\nTypes:Enchantment\n\
        S:Mode$ UntapOtherPlayer | ValidCard$ Creature.YouCtrl | Description$ Text.\nOracle:Text.";
    let mut sc = setup(&[SHARE]);
    sc.card(A, Battlefield, "Test Early Dawn");
    for p in [A, B] {
        tapped(&mut sc, p, "Test Pale Seer");
    }
    let mut s = Script::new(sc.build());
    for _ in 0..16 {
        if s.st.turn.active == B {
            break;
        }
        s.pass();
    }
    assert_eq!(s.st.turn.step, Step::Upkeep);
    assert_eq!(
        s.st.stack.iter().map(|o| o.controller).collect::<Vec<_>>(),
        [B, A]
    );
    s.pass_all();
    assert_eq!((s.st.player(A).life, s.st.player(B).life), (43, 40));
    s.pass_all();
    assert_eq!(s.st.player(B).life, 43);
}

#[test]
fn first_untap_each_turn_counts_the_trigger_once() {
    let limited = SEER
        .replace("Test Pale Seer", "Test Gold Seer")
        .replace("Untaps |", "Untaps | ActivationLimit$ 1 |");
    let tap = ONE
        .replace("Test Stretch", "Test Fold")
        .replace("SP$ Untap", "SP$ Tap");
    let mut sc = setup(&[&limited, &tap]);
    let id = tapped(&mut sc, A, "Test Gold Seer");
    sc.cards(A, Hand, &["Test Stretch", "Test Fold", "Test Stretch"]);
    let mut s = Script::new(sc.build());
    s.cast("Test Stretch")
        .target_object(id)
        .pay()
        .pass_all()
        .pass_all();
    s.cast("Test Fold").target_object(id).pay().pass_all();
    assert!(s.st.object(id).tapped);
    s.cast("Test Stretch").target_object(id).pay().pass_all();
    assert!(s.st.stack.is_empty());
    assert_eq!(s.st.player(A).life, 43);
    assert_eq!(
        s.count(|e| matches!(e, Event::Untapped{object,..} if *object==id)),
        2
    );
    assert_eq!(
        s.count(|e| matches!(e, Event::Triggered{source,..} if *source==id)),
        1
    );
}

#[test]
fn never_discard_an_untap_qualifier_or_use_the_batch_trigger() {
    for extra in [
        "Phase$ Untap",
        "ValidCause$ Spell",
        "FirstTime$ True",
        "ActivationLimit$ 2",
    ] {
        let text = SEER.replace("Untaps |", &format!("Untaps | {extra} |"));
        assert!(!forge_test_blockers(&text).is_empty(), "{extra}");
    }
    assert!(!forge_test_blockers(&SEER.replace("Untaps", "UntapAll")).is_empty());
}
