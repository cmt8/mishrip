//! D-2350. Extra draws from separate beginning-of-step triggers.
use engine_core::{
    ChoiceKind, Event, GameConfig, PlayerId, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const SOURCE: &str = "Test Shared Shelves";
const SHELVES:&str="Name:Test Shared Shelves
ManaCost:0
Types:Enchantment
T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ Extra | TriggerDescription$ Text.
SVar:Extra:DB$ Draw | Defined$ You | NumCards$ 2
T:Mode$ Phase | Phase$ Draw | ValidPlayer$ Player.Other | TriggerZones$ Battlefield | Execute$ Share | TriggerDescription$ Text.
SVar:Share:DB$ Draw | Defined$ TriggeredPlayer
T:Mode$ Phase | Phase$ Draw | ValidPlayer$ You | TriggerZones$ Battlefield | Execute$ Extra | TriggerDescription$ Text.
Oracle:Text.";
const SKIP: &str = "Name:Test Late Start\nManaCost:1\nTypes:Enchantment\nR:Event$ BeginPhase | ActiveZones$ Battlefield | ValidPlayer$ You | Phase$ Draw | Skip$ True | Description$ Text.\nOracle:Skip your draw step.";
const RECALL: &str = "Name:Test Recall Shelves\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | ValidTgts$ Permanent | Origin$ Battlefield | Destination$ Hand | SpellDescription$ Text.\nOracle:Text.";
fn scene(p: PlayerId, step: Step) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[SHELVES, SKIP, RECALL], &[]),
        2350,
    );
    sc.turn(p, step);
    for owner in [A, B, C] {
        sc.library(owner, "Forest", 12);
    }
    sc
}
#[test]
fn entry_trigger_draws_two_immediately_on_resolution() {
    let mut sc = scene(A, Step::PrecombatMain);
    sc.card(A, Hand, SOURCE);
    let mut s = Script::new(sc.build());
    s.cast(SOURCE).pay().pass_all();
    assert_eq!(s.st.player(A).drawn_this_turn, 0);
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all();
    assert_eq!(s.st.player(A).drawn_this_turn, 2);
}
#[test]
fn ordinary_draw_precedes_the_trigger_and_the_active_player_is_remembered() {
    for active in [A, B, C] {
        let mut sc = scene(active, Step::Upkeep);
        let source = sc.card(A, Battlefield, SOURCE);
        sc.card(active, Hand, "Test Recall Shelves");
        let mut s = Script::new(sc.build());
        s.pass_all();
        assert_eq!(s.st.turn.step, Step::Draw);
        assert_eq!(s.st.player(active).drawn_this_turn, 1);
        assert_eq!(s.st.stack.len(), 1);
        s.cast("Test Recall Shelves")
            .target_object(source)
            .pass_all();
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut saved] {
            g.pass_all();
            for seat in [A, B, C] {
                let n = match seat {
                    p if p != active => 0,
                    A => 3,
                    _ => 2,
                };
                assert_eq!(g.st.player(seat).drawn_this_turn, n);
            }
        }
    }
}
#[test]
fn a_skipped_step_creates_no_trigger_or_extra_draw() {
    let mut sc = scene(B, Step::Upkeep);
    sc.card(A, Battlefield, SOURCE);
    sc.card(B, Battlefield, "Test Late Start");
    let mut s = Script::new(sc.build());
    s.pass_all();
    assert_eq!(
        (s.st.turn.step, s.kind()),
        (Step::PrecombatMain, ChoiceKind::Priority)
    );
    assert!(s.st.stack.is_empty());
    assert_eq!(s.count(|e| matches!(e, Event::Drew { .. })), 0);
}
#[test]
fn additional_qualifiers_cannot_be_dropped() {
    assert!(
        !forge_test_blockers(&SHELVES.replace("Player.Other", "Player.Other+!IsRemembered"))
            .is_empty()
    );
}
