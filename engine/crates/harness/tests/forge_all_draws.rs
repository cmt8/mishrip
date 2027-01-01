//! D-821. CR 121.6, 614.5, 616.1. Doubling every draw.
use engine_core::{ChoiceKind, GameConfig, PlayerId, testing::Scenario, turn::Step, zones::Zone};
use harness::{forge_test_blockers, forge_test_catalog, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);

const FAST: &str = "Name:Test Rally Horn\nManaCost:1\nTypes:Artifact\nK:Start your engines\n\
S:Mode$ Continuous | AffectedDefined$ Self | Condition$ MaxSpeed | AddReplacementEffect$ More | Description$ Text.\n\
SVar:More:Event$ Draw | Secondary$ True | ActiveZones$ Battlefield | ValidPlayer$ You | ReplaceWith$ Two | Description$ Text.\n\
SVar:Two:DB$ Draw | Defined$ You | NumCards$ 2\nOracle:Start your engines!\\nMax speed — If you would draw a card, draw two cards instead.";
const ALWAYS: &str = "Name:Test Second Opinion\nManaCost:1\nTypes:Artifact\n\
R:Event$ Draw | ActiveZones$ Battlefield | ValidPlayer$ You | ReplaceWith$ Two | Description$ Text.\n\
SVar:Two:DB$ Draw | Defined$ You | NumCards$ 2\nOracle:If you would draw a card, draw two cards instead.";
const SPELL: &str = "Name:Test Open Doors\nManaCost:0\nTypes:Instant\nA:SP$ Draw | Defined$ Player | NumCards$ 2 | SpellDescription$ Text.\nOracle:Each player draws two cards.";

fn scene(speed: u8) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[FAST, ALWAYS, SPELL], &[]),
        821,
    );
    for player in [A, B] {
        sc.library(player, "Forest", 12);
    }
    sc.card(A, Zone::Battlefield, "Test Rally Horn");
    sc.turn(A, Step::Upkeep);
    sc.st.turn.turn_number = 3;
    sc.st.players[0].speed = speed;
    sc
}

#[test]
fn max_speed_doubles_the_draw_step_and_both_draws_of_a_spell_for_you_only() {
    for speed in [3, 4] {
        let mut sc = scene(speed);
        sc.card(A, Zone::Hand, "Test Open Doors");
        let mut s = Script::new(sc.build());
        s.pass_all();
        let factor = if speed == 4 { 2 } else { 1 };
        assert_eq!(s.st.turn.step, Step::Draw);
        assert_eq!(s.st.player(A).drawn_this_turn, factor);
        s.cast("Test Open Doors").pay().pass_all();
        assert_eq!(s.st.player(A).drawn_this_turn, 3 * factor);
        assert_eq!(s.st.player(B).drawn_this_turn, 2);
    }
}

#[test]
fn two_effects_apply_once_to_each_branch_of_a_single_draw() {
    let mut sc = scene(4);
    sc.card(A, Zone::Battlefield, "Test Second Opinion");
    let mut s = Script::new(sc.build());
    s.pass_all();
    assert_eq!(s.kind(), ChoiceKind::ChooseReplacement);
    let mut replay = Script::new(harness::load_json(&harness::save_json(&s.st)).unwrap());
    let idx = s.events.len();
    for g in [&mut s, &mut replay] {
        g.respond(engine_core::Response::Pick(vec![0]));
        assert_eq!(g.st.player(A).drawn_this_turn, 4);
    }
    assert_eq!(&s.events[idx..], &replay.events);
    assert_eq!(s.st.state_hash(), replay.st.state_hash());
}
#[test]
fn reject_other_draw_counts_zones_or_players() {
    for bad in [
        FAST.replace("NumCards$ 2", "NumCards$ 3"),
        FAST.replace("ValidPlayer$ You", "ValidPlayer$ Opponent"),
        ALWAYS.replace("Battlefield", "Hand"),
        ALWAYS.replace("Event$ Draw", "Event$ DrawCards"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
