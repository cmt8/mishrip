//! D-903. CR 603.10c, 701.3d and 702.26j.
use card_model::describe::rules_text;
use engine_core::{Event, GameConfig, PlayerId, testing::Scenario, turn::Step, zones::Zone::*};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const TOOL: &str = "Name:Test Reed Bands\nManaCost:1\nTypes:Artifact Equipment\nK:Equip:0\n\
 T:Mode$ Unattached | ValidAttachment$ Card.Self | ValidObject$ Permanent | Execute$ Drop | TriggerDescription$ Text.\n\
 SVar:Drop:DB$ SacrificeAll | Defined$ TriggeredObjectLKICopy | Controller$ You\n\
 Oracle:Equip {0}\\nWhenever Test Reed Bands becomes unattached from a permanent, sacrifice that permanent.";
const OLD: &str = "Name:Test Reed Swift\nManaCost:1\nTypes:Creature Bird\nPT:1/1\nOracle:";
const NEW: &str = "Name:Test Stone Swift\nManaCost:2\nTypes:Creature Bird\nPT:2/2\nOracle:";
const BREAK: &str = "Name:Test Reed Break\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Permanent | SpellDescription$ Text.\nOracle:Text.";
const TAKE: &str = "Name:Test Reed Loan\nManaCost:0\nTypes:Instant\nA:SP$ GainControl | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const SWEEP: &str = "Name:Test Reed Wind\nManaCost:0\nTypes:Sorcery\nA:SP$ DestroyAll | ValidCards$ Permanent | SpellDescription$ Text.\nOracle:Text.";
const PHASE: &str = "Name:Test Reed Mist\nManaCost:0\nTypes:Instant\nA:SP$ Phases | ValidTgts$ Permanent | TgtPrompt$ Text | SpellDescription$ Text.\nOracle:Text.";
fn setup() -> Scenario {
    let destroy = TOOL
        .replace("Test Reed Bands", "Test Stone Bands")
        .replace("SacrificeAll", "Destroy")
        .replace(" | Controller$ You", "")
        .replace("sacrifice that", "destroy that");
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[TOOL, &destroy, OLD, NEW, BREAK, TAKE, SWEEP, PHASE], &[]),
        903,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    sc.cards(
        A,
        Hand,
        &["Test Reed Break", "Test Reed Wind", "Test Reed Mist"],
    );
    sc.card(B, Hand, "Test Reed Loan");
    sc
}
#[test]
fn changing_hosts_sacrifices_only_the_previous_permanent() {
    let mut sc = setup();
    let old = sc.card(A, Battlefield, "Test Reed Swift");
    let new = sc.card(A, Battlefield, "Test Stone Swift");
    let equip = sc.card(A, Battlefield, "Test Reed Bands");
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(equip)).join(" ");
    assert!(
        text.contains("becomes unattached from a permanent"),
        "{text}"
    );
    for _ in 0..2 {
        s.activate("Test Reed Bands").target_object(old).pass_all();
        assert_eq!(s.st.object(equip).attached_to, Some(old));
        assert!(s.st.stack.is_empty());
    }
    s.activate("Test Reed Bands").target_object(new).pass_all();
    assert_eq!(s.st.stack.len(), 1);
    assert_eq!(s.st.object(equip).attached_to, Some(new));
    assert!(s.st.objects.contains_key(&old));
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    let mark = s.events.len();
    for g in [&mut s, &mut saved] {
        g.pass_all();
        assert!(!g.st.objects.contains_key(&old));
        assert_eq!(g.st.object(equip).attached_to, Some(new));
        assert!(g.find(A, Graveyard, "Test Reed Swift").is_some());
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
    assert_eq!(&s.events[mark..], saved.events);
}
#[test]
fn either_permanent_leaving_or_both_at_once_trigger_once() {
    for leaving in ["gear", "host", "both"] {
        let mut sc = setup();
        let old = sc.card(A, Battlefield, "Test Reed Swift");
        let equip = sc.card(A, Battlefield, "Test Reed Bands");
        sc.attach(equip, old);
        let mut s = Script::new(sc.build());
        if leaving == "both" {
            s.cast("Test Reed Wind").pass_all().keep_graveyard_order();
        } else {
            s.cast("Test Reed Break")
                .target_object(if leaving == "gear" { equip } else { old })
                .pass_all();
        }
        assert_eq!(s.st.stack.len(), 1);
        assert_eq!(s.st.stack[0].controller, A);
        s.pass_all();
        assert!(s.st.stack.is_empty());
        assert!(s.find(A, Graveyard, "Test Reed Swift").is_some());
        assert_eq!(
            s.events
                .iter()
                .filter(|e| matches!(e, Event::Sacrificed { .. }))
                .count(),
            usize::from(leaving == "gear")
        );
    }
}
#[test]
fn sacrifice_requires_present_control_while_destruction_does_not() {
    for (tool, remains) in [("Test Reed Bands", true), ("Test Stone Bands", false)] {
        let mut sc = setup();
        let old = sc.card(A, Battlefield, "Test Reed Swift");
        let equip = sc.card(A, Battlefield, tool);
        sc.attach(equip, old);
        let mut s = Script::new(sc.build());
        s.cast("Test Reed Break").target_object(equip).pass_all();
        s.pass()
            .cast("Test Reed Loan")
            .target_object(old)
            .pass_all()
            .pass_all();
        assert_eq!(s.st.objects.contains_key(&old), remains);
        assert!(s.st.stack.is_empty());
    }
}
#[test]
fn phasing_and_a_host_departing_while_the_gear_is_phased_out_do_not_trigger() {
    for target_gear in [false, true] {
        let mut sc = setup();
        let old = sc.card(A, Battlefield, "Test Reed Swift");
        let equip = sc.card(A, Battlefield, "Test Reed Bands");
        sc.attach(equip, old);
        let mut s = Script::new(sc.build());
        s.cast("Test Reed Mist")
            .target_object(if target_gear { equip } else { old })
            .pass_all();
        assert!(s.st.stack.is_empty());
        assert_eq!(s.st.object(equip).zone, PhasedOut);
        if target_gear {
            s.cast("Test Reed Break").target_object(old).pass_all();
            assert!(s.st.stack.is_empty());
        }
        assert!(
            !s.events
                .iter()
                .any(|e| matches!(e,Event::Triggered{source,..} if *source==equip))
        );
    }
}
#[test]
fn unsupported_attachment_or_object_predicates_stay_blocked() {
    for bad in [
        TOOL.replace("Card.Self", "Card"),
        TOOL.replace("ValidObject$ Permanent", "ValidObject$ Creature"),
        TOOL.replace("TriggeredObjectLKICopy", "Equipped"),
        TOOL.replace("Controller$ You", "Controller$ Opponent"),
        TOOL.replace("Execute$ Drop", "Execute$ Drop | TriggerZones$ Graveyard"),
        TOOL.replace("Controller$ You", "Controller$ You | SubAbility$ More"),
        TOOL.replace("Artifact Equipment", "Artifact"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

#[test]
fn the_old_hosts_additional_trigger_ability_applies_before_reattachment() {
    let watcher = "Name:Test Cliff Swift\nManaCost:3\nTypes:Creature Bird\nPT:3/3\n\
 S:Mode$ Panharmonicon | ValidCard$ Card.Self+equipped,Equipment.Attached | Description$ Text.\n\
 Oracle:As long as Test Cliff Swift is equipped, if an ability of Test Cliff Swift or an Equipment attached to it triggers, that ability triggers an additional time.";
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[TOOL, watcher, NEW], &[]),
        903,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 6);
    }
    let old = sc.card(A, Battlefield, "Test Cliff Swift");
    let new = sc.card(A, Battlefield, "Test Stone Swift");
    let gear = sc.card(A, Battlefield, "Test Reed Bands");
    sc.attach(gear, old);
    let mut s = Script::new(sc.build());
    s.activate("Test Reed Bands").target_object(new).pass_all();
    assert_eq!(
        s.events
            .iter()
            .filter(|e| matches!(e,Event::Triggered{source,..} if *source==gear))
            .count(),
        2
    );
    if s.kind() == engine_core::ChoiceKind::OrderTriggers {
        s.respond(engine_core::Response::Order(vec![0, 1]));
    }
    assert_eq!(s.st.stack.len(), 2);
    s.pass_all().pass_all();
    assert!(s.st.objects.contains_key(&new));
    assert_eq!(
        s.events
            .iter()
            .filter(|e| matches!(e, Event::Sacrificed { .. }))
            .count(),
        1
    );
}

#[test]
fn illegal_equipment_falls_off_and_the_trigger_does_not_target() {
    let shield = OLD.replace(
        "Oracle:",
        "K:Protection:Artifact:artifacts\nOracle:Protection from artifacts",
    );
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[TOOL, &shield], &[]),
        903,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 6);
    }
    let old = sc.card(A, Battlefield, "Test Reed Swift");
    let gear = sc.card(A, Battlefield, "Test Reed Bands");
    sc.attach(gear, old);
    let mut s = Script::new(sc.build());
    assert_eq!(s.st.object(gear).attached_to, None);
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all();
    assert!(s.find(A, Graveyard, "Test Reed Swift").is_some());
}
