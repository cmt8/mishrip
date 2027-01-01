//! D-1131. See docs/rules-notes/d1131-untap-group.md.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    Event, GameConfig, ObjectId, PlayerId, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Sundial";
const DIAL: &str = "Name:Test Sundial\nManaCost:2\nTypes:Artifact\n\
T:Mode$ UntapAll | TriggerZones$ Battlefield | ValidCards$ Permanent | ValidPlayer$ You | Phase$ Untap | PlayerTurn$ True | Execute$ Tick | TriggerDescription$ Text.\n\
SVar:Tick:DB$ PutCounter | CounterType$ TIME | CounterNum$ X\nSVar:X:TriggerCount$Amount\n\
A:AB$ MultiplyCounter | Cost$ T | CounterType$ TIME | SpellDescription$ Text.\n\
T:Mode$ Always | TriggerZones$ Battlefield | IsPresent$ Card.Self+counters_GE6_TIME | Execute$ Break | TriggerDescription$ Text.\n\
SVar:Break:DB$ Sacrifice | SubAbility$ Drain\nSVar:Drain:DB$ LoseLife | Defined$ Opponent | LifeAmount$ 4\nOracle:Text.";
const EXTRA: &str = "Name:Test Spring\nManaCost:3\nTypes:Artifact\nS:Mode$ UntapOtherPlayer | ValidCard$ Permanent.YouCtrl | Description$ Text.\nOracle:Text.";
const REFRESH: &str = "Name:Test Dawn\nManaCost:0\nTypes:Instant\nA:SP$ UntapAll | ValidCards$ Permanent | SpellDescription$ Text.\nOracle:Text.";
const BREAK: &str = "Name:Test Crack\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Permanent | SpellDescription$ Text.\nOracle:Text.";
fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[DIAL, EXTRA, REFRESH, BREAK], &[]),
        1131,
    );
    sc.turn(A, Step::PostcombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 10);
    }
    sc
}
fn tapped(sc: &mut Scenario, p: PlayerId, name: &str) -> ObjectId {
    let id = sc.card(p, Battlefield, name);
    sc.tapped(id);
    id
}
fn upkeep(sc: Scenario) -> Script {
    let mut g = Script::new(sc.build());
    for _ in 0..12 {
        if g.st.turn.active == B {
            break;
        }
        g.pass();
    }
    assert_eq!((g.st.turn.active, g.st.turn.step), (B, Step::Upkeep));
    g
}
#[test]
fn count_your_changes_only_and_keep_that_count_when_an_object_leaves() {
    let mut sc = scene();
    let dial = tapped(&mut sc, B, NAME);
    let forest = tapped(&mut sc, B, "Forest");
    tapped(&mut sc, B, "Island");
    sc.card(B, Battlefield, "Forest");
    let stun = tapped(&mut sc, B, "Island");
    sc.counters(stun, CounterKind::STUN, 1);
    sc.card(A, Battlefield, "Test Spring");
    let other = tapped(&mut sc, A, NAME);
    sc.card(B, Hand, "Test Crack");
    let mut g = upkeep(sc);
    let text = rules_text(g.st.card_def(dial)).join(" ");
    assert!(
        text.contains("one or more permanents during your untap step")
            && text.contains("that many time counters"),
        "{text}"
    );
    assert!(g.st.object(stun).tapped);
    assert!(!g.st.object(other).tapped);
    assert_eq!(g.count(|e| matches!(e, Event::Untapped { .. })), 4);
    assert_eq!(g.st.stack.len(), 1);
    assert_eq!(g.st.stack[0].controller, B);
    assert_eq!(g.st.stack[0].facts.amount, 3);
    g.cast("Test Crack").target_object(forest).pass_all();
    let mut saved = Script::new(load_json(&save_json(&g.st)).unwrap());
    let n = g.events.len();
    for s in [&mut g, &mut saved] {
        s.pass_all();
        assert_eq!(s.st.object(dial).counters_of(CounterKind::TIME), 3);
        assert_eq!(s.st.object(other).counters_of(CounterKind::TIME), 0);
        s.activate(NAME).pay().pass_all();
        assert_eq!(s.st.object(dial).counters_of(CounterKind::TIME), 6);
        assert_eq!(s.st.stack.len(), 1);
        s.pass_all();
        assert!(s.find(B, Graveyard, NAME).is_some());
        assert_eq!(s.st.player(A).life, 36);
    }
    assert_eq!(g.st.state_hash(), saved.st.state_hash());
    assert_eq!(&g.events[n..], saved.events);
}
#[test]
fn no_trigger_for_another_players_untaps_or_for_an_effect() {
    let mut sc = scene();
    sc.card(B, Battlefield, NAME);
    let stun = tapped(&mut sc, B, "Island");
    sc.counters(stun, CounterKind::STUN, 1);
    let spring = tapped(&mut sc, A, "Test Spring");
    sc.card(B, Hand, "Test Dawn");
    let mut g = upkeep(sc);
    assert!(!g.st.object(spring).tapped);
    assert!(g.st.object(stun).tapped);
    assert!(g.st.stack.is_empty());
    g.cast("Test Dawn").pass_all();
    assert!(!g.st.object(stun).tapped);
    assert!(g.st.stack.is_empty());
}
#[test]
fn unsupported_groups_and_phases_stay_blocked() {
    for bad in [
        DIAL.replace("Permanent |", "Creature |"),
        DIAL.replace("ValidPlayer$ You", "ValidPlayer$ Opponent"),
        DIAL.replace("Phase$ Untap", "Phase$ Upkeep"),
        DIAL.replace("PlayerTurn$ True |", ""),
        DIAL.replace("TriggerCount$Amount", "TriggerCount$Cards"),
        DIAL.replace("UntapAll |", "UntapAll | ValidCause$ Card.Self |"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
