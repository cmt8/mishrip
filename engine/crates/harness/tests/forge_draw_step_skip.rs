//! D-445. Invented scripts. See docs/rules-notes/d445-draw-step.md.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, Event, GameConfig, PlayerId, Response, player_view,
    testing::Scenario,
    turn::Step,
    zones::Zone::{Battlefield, Hand},
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const SKIP: &str = "Name:Test Foggy Morning\nManaCost:1\nTypes:Enchantment\n\
 R:Event$ BeginPhase | ActiveZones$ Battlefield | ValidPlayer$ You | Phase$ Draw | Skip$ True | Description$ Text.\nOracle:Skip your draw step.";
const WATCH: &str = "Name:Test Morning Bell\nManaCost:1\nTypes:Artifact\n\
 T:Mode$ Phase | Phase$ Draw | ValidPlayer$ You | TriggerZones$ Battlefield | Execute$ Reward | TriggerDescription$ Text.\n\
 SVar:Reward:DB$ GainLife | LifeAmount$ 2\nOracle:At the beginning of your draw step, you gain 2 life.";
const READ: &str = "Name:Test Morning Reading\nManaCost:0\nTypes:Instant\nA:SP$ Draw | NumCards$ 1 | SpellDescription$ Text.\nOracle:Draw a card.";
const TAKE: &str = "Name:Test Morning Change\nManaCost:0\nTypes:Instant\nA:SP$ GainControl | ValidTgts$ Permanent | SpellDescription$ Text.\nOracle:Text.";
const REMOVE: &str = "Name:Test Morning Break\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Enchantment | SpellDescription$ Text.\nOracle:Text.";

fn setup(players: u8, turn: u32) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(players),
        forge_test_catalog(&[SKIP, WATCH, READ, TAKE, REMOVE], &[]),
        445,
    );
    for p in 0..players {
        sc.library(PlayerId(p), "Forest", 12);
    }
    sc.turn(A, Step::Upkeep);
    sc.st.turn.turn_number = turn;
    sc.card(A, Battlefield, "Test Morning Bell");
    sc.card(A, Hand, "Test Morning Reading");
    sc
}

fn skipped(s: &Script) {
    assert_eq!(s.kind(), ChoiceKind::Priority);
    assert_eq!(s.st.turn.step, Step::PrecombatMain);
    assert!(s.st.stack.is_empty());
    assert_eq!(
        s.count(|e| matches!(e, Event::StepBegan { step: Step::Draw })),
        0
    );
    assert_eq!(s.count(|e| matches!(e, Event::Triggered { .. })), 0);
}

#[test]
fn skip_the_step_on_opening_and_later_turns_but_never_skip_other_draws() {
    for (players, turn) in [(2, 1), (3, 1), (2, 3), (3, 4)] {
        let mut sc = setup(players, turn);
        let src = sc.card(A, Battlefield, "Test Foggy Morning");
        let mut s = Script::new(sc.build());
        assert_eq!(rules_text(s.st.card_def(src)), ["Skip your draw step."]);
        s.cast("Test Morning Reading").pay().pass_all();
        assert_eq!(s.st.player(A).drawn_this_turn, 1);
        s.pass_all();
        skipped(&s);
        assert_eq!(s.st.player(A).drawn_this_turn, 1);
        assert_eq!(
            s.count(|e| matches!(e,Event::Replaced{source} if *source==src)),
            usize::from((players, turn) != (2, 1))
        );
    }
}

// D-451. A two-player opener has no draw step to
// replace and no opportunity for an ability to trigger.
#[test]
fn no_opening_draw_step_or_choice_between_printed_skips_in_a_duel() {
    for competing in [false, true] {
        let mut sc = setup(2, 1);
        if competing {
            sc.cards(A, Battlefield, &["Test Foggy Morning"; 2]);
        }
        let mut s = Script::new(sc.build());
        s.cast("Test Morning Reading").pay().pass_all();
        let before = s.events.len();
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut saved] {
            g.pass_all();
            skipped(g);
            assert_eq!(g.st.player(A).drawn_this_turn, 1);
            assert_eq!(g.count(|e| matches!(e, Event::Replaced { .. })), 0);
        }
        assert_eq!(&s.events[before..], saved.events);
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
    }
}

#[test]
fn the_opening_draw_step_still_begins_in_multiplayer() {
    let mut s = Script::new(setup(3, 1).build());
    s.pass_all();
    assert_eq!(s.st.turn.step, Step::Draw);
    assert_eq!(s.st.player(A).drawn_this_turn, 1);
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all();
    assert_eq!(s.st.player(A).life, 42);
}

#[test]
fn only_the_current_controller_skips() {
    for take in [true, false] {
        let mut sc = setup(2, 3);
        let src = sc.card(B, Battlefield, "Test Foggy Morning");
        sc.card(A, Hand, "Test Morning Change");
        let mut s = Script::new(sc.build());
        if take {
            s.cast("Test Morning Change")
                .target_object(src)
                .pay()
                .pass_all();
        }
        s.pass_all();
        if take {
            skipped(&s);
            assert_eq!(s.st.player(A).drawn_this_turn, 0);
        } else {
            assert_eq!(s.st.turn.step, Step::Draw);
            assert_eq!(s.st.player(A).drawn_this_turn, 1);
            assert_eq!(s.st.stack.len(), 1);
            s.pass_all();
            assert_eq!(s.st.player(A).life, 42);
        }
    }
}

#[test]
fn removed_during_upkeep_cannot_skip_and_a_change_during_draw_is_too_late() {
    let mut sc = setup(2, 3);
    let ours = sc.card(A, Battlefield, "Test Foggy Morning");
    let theirs = sc.card(B, Battlefield, "Test Foggy Morning");
    sc.cards(A, Hand, &["Test Morning Break", "Test Morning Change"]);
    let mut s = Script::new(sc.build());
    s.cast("Test Morning Break")
        .target_object(ours)
        .pay()
        .pass_all()
        .pass_all();
    assert_eq!(s.st.turn.step, Step::Draw);
    s.cast("Test Morning Change")
        .target_object(theirs)
        .pay()
        .pass_all()
        .pass_all();
    assert_eq!(s.st.player(A).life, 42);
    s.cast("Test Morning Reading").pay().pass_all();
    assert_eq!(s.st.player(A).drawn_this_turn, 2);
    assert_eq!(s.count(|e| matches!(e, Event::Replaced { .. })), 0);
}

#[test]
fn competing_replacements_are_chosen_before_the_step_can_begin() {
    let mut sc = setup(3, 1);
    sc.cards(A, Battlefield, &["Test Foggy Morning"; 2]);
    let mut s = Script::new(sc.build());
    s.pass_all();
    assert_eq!((s.kind(), s.who()), (ChoiceKind::ChooseReplacement, A));
    assert_eq!(s.options().len(), 2);
    assert!(player_view(&s.st, B).decision.is_none());
    let before = s.events.len();
    let mut restored = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut restored] {
        g.respond(Response::Pick(vec![1]));
        skipped(g);
        assert_eq!(g.st.player(A).drawn_this_turn, 0);
    }
    assert_eq!(&s.events[before..], restored.events);
    assert_eq!(s.st.state_hash(), restored.st.state_hash());
}

#[test]
fn other_zones_conditions_and_recipients_do_not_compile() {
    for bad in [
        SKIP.replace("ValidPlayer$ You | ", ""),
        SKIP.replace("ValidPlayer$ You", "ValidPlayer$ Opponent"),
        SKIP.replace("Skip$ True", "Skip$ False"),
        SKIP.replace("Skip$ True", "Skip$ True | Optional$ True"),
        SKIP.replace("ActiveZones$ Battlefield", "ActiveZones$ Command"),
        SKIP.replace("Skip$ True", "Skip$ True | IsPresent$ Creature.YouCtrl"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "compiled {bad}");
    }
}
