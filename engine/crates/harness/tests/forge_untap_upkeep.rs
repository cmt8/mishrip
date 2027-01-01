//! D-2279. See docs/rules-notes/d2279-untap-upkeep.md.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, PlayerId, Response, testing::Scenario, turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Dawn Fox";
const FOX:&str="Name:Test Dawn Fox
ManaCost:2
Types:Creature Fox
PT:1/2
T:Mode$ Untaps | Phase$ Untap | ValidCard$ Card.Self+ActivePlayerCtrl | TriggerZones$ Battlefield | Execute$ Add | TriggerDescription$ Text.
SVar:Add:DB$ AddPhase | ExtraPhase$ Upkeep
Oracle:Text.";
const OTHER: &str = "Name:Test Dawn Spring\nManaCost:3\nTypes:Artifact\nS:Mode$ UntapOtherPlayer | ValidCard$ Permanent.YouCtrl | Description$ Text.\nOracle:Text.";
const REFRESH: &str = "Name:Test Dawn Sky\nManaCost:0\nTypes:Instant\nA:SP$ UntapAll | ValidCards$ Permanent | SpellDescription$ Text.\nOracle:Text.";
const STOP: &str = "Name:Test Dawn Pause\nManaCost:2\nTypes:Enchantment\nR:Event$ BeginPhase | ActiveZones$ Battlefield | Phase$ Upkeep | Skip$ True | Description$ Text.\nOracle:Text.";
const END: &str = "Name:Test Dawn Break\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Permanent | SpellDescription$ Text.\nOracle:Text.";
const QUIET: &str = "Name:Test Dawn Hush\nManaCost:0\nTypes:Instant\nA:SP$ Counter | TargetType$ Triggered | ValidTgts$ Card,Emblem | SpellDescription$ Text.\nOracle:Text.";
fn setup() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[FOX, OTHER, REFRESH, STOP, END, QUIET], &[]),
        2279,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 12);
    }
    sc.turn(B, Step::End);
    sc.cards(
        A,
        Hand,
        &["Test Dawn Break", "Test Dawn Hush", "Test Dawn Sky"],
    );
    sc
}
fn tapped(sc: &mut Scenario, owner: PlayerId) -> ObjectId {
    let fox = sc.card(owner, Battlefield, NAME);
    sc.tapped(fox);
    fox
}

#[test]
fn wait_for_priority_and_queue_one_upkeep_for_each_trigger_that_resolves() {
    let mut sc = setup();
    let fox = tapped(&mut sc, A);
    tapped(&mut sc, A);
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(fox)).join(" ");
    assert!(
        text.contains("during your untap step")
            && text.contains("additional upkeep step after this step"),
        "{text}"
    );
    s.pass_all();
    assert_eq!(s.st.turn.step, Step::Upkeep);
    assert_eq!(s.kind(), ChoiceKind::OrderTriggers);
    s.respond(Response::Order(vec![0, 1]));
    assert_eq!(s.st.stack.len(), 2);
    s.cast("Test Dawn Break")
        .target_object(fox)
        .pass_all()
        .pass_all()
        .pass_all();
    let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut replay] {
        for step in [Step::Upkeep, Step::Upkeep, Step::Draw, Step::PrecombatMain] {
            g.pass_all();
            assert_eq!(g.st.turn.step, step);
            assert!(g.st.stack.is_empty());
        }
        assert_eq!(g.st.zones.list(Library, A).len(), 11);
    }
    assert_eq!(s.st.state_hash(), replay.st.state_hash());
}

#[test]
fn skip_the_ordinary_upkeep_and_resolve_after_drawing() {
    for remove in [true, false] {
        let mut sc = setup();
        tapped(&mut sc, A);
        let stop = sc.card(B, Battlefield, "Test Dawn Pause");
        let mut s = Script::new(sc.build());
        s.pass_all();
        assert_eq!(s.st.turn.step, Step::Draw);
        assert_eq!(s.st.stack.len(), 1);
        if remove {
            s.cast("Test Dawn Break").target_object(stop).pass_all();
        }
        s.pass_all().pass_all();
        if remove {
            assert_eq!(s.st.turn.step, Step::Upkeep);
            s.pass_all();
        }
        assert_eq!(s.st.turn.step, Step::PrecombatMain);
        assert_eq!(s.st.zones.list(Library, A).len(), 11);
    }
}

#[test]
fn counter_the_held_trigger_before_it_can_grant_an_upkeep() {
    let mut sc = setup();
    tapped(&mut sc, A);
    let mut s = Script::new(sc.build());
    s.pass_all();
    let trigger = s.st.stack[0].id;
    s.cast("Test Dawn Hush")
        .target_object(trigger)
        .pass_all()
        .pass_all();
    assert_eq!(s.st.turn.step, Step::Draw);
}

#[test]
fn another_players_step_a_stun_or_an_ordinary_effect_do_not_trigger() {
    let mut sc = setup();
    let other = tapped(&mut sc, B);
    sc.card(B, Battlefield, "Test Dawn Spring");
    let stunned = tapped(&mut sc, A);
    sc.counters(stunned, CounterKind::STUN, 1);
    sc.card(A, Battlefield, NAME);
    let mut s = Script::new(sc.build());
    s.pass_all();
    assert_eq!(s.st.turn.step, Step::Upkeep);
    assert!(!s.st.object(other).tapped);
    assert!(s.st.object(stunned).tapped);
    assert!(s.st.stack.is_empty());
    s.cast("Test Dawn Sky").pass_all();
    assert!(!s.st.object(stunned).tapped);
    assert!(s.st.stack.is_empty());
    s.pass_all();
    assert_eq!(s.st.turn.step, Step::Draw);
}

#[test]
fn reject_mismatched_steps_sources_and_quantity() {
    for bad in [
        FOX.replace("Phase$ Untap", "Phase$ Upkeep"),
        FOX.replace("Card.Self+ActivePlayerCtrl", "Card.Self"),
        FOX.replace("ExtraPhase$ Upkeep", "ExtraPhase$ Combat"),
        FOX.replace("ExtraPhase$ Upkeep", "ExtraPhase$ Upkeep | NumPhases$ 2"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
