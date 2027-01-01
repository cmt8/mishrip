//! D-765. See docs/rules-notes/d765-repeat-reveal.md.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, Event, GameConfig, OptionDesc, PlayerId,
    client::{EventView, Seat},
    player_view,
    testing::Scenario,
    turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Ember Toll";
const TOLL: &str = "Name:Test Ember Toll\nManaCost:0\nTypes:Instant\n\
A:SP$ Repeat | RepeatSubAbility$ Take | RepeatOptional$ True | SpellDescription$ Text.\n\
SVar:Take:DB$ Dig | DigNum$ 1 | Reveal$ True | ChangeNum$ All | ChangeValid$ Card | DestinationZone$ Hand | RememberChanged$ True | SubAbility$ Hurt\n\
SVar:Hurt:DB$ LoseLife | LifeAmount$ Price | SubAbility$ Done\nSVar:Done:DB$ Cleanup | ClearRemembered$ True\nSVar:Price:Remembered$CardManaCost\nOracle:Reveal the top card of your library. Put it in your hand and lose life equal to its mana value. You may repeat.";
const FOX: &str = "Name:Test Ember Fox\nManaCost:1 W\nTypes:Creature Fox\nPT:1/1\nOracle:";
const WOLF: &str = "Name:Test Ember Wolf\nManaCost:4 W\nTypes:Creature Wolf\nPT:1/1\nOracle:";
fn setup(cards: &[&str], life: i32) -> Script {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[TOLL, FOX, WOLF], &[]),
        765,
    );
    sc.turn(A, Step::PrecombatMain);
    sc.life(A, life);
    sc.library(B, "Forest", 10);
    sc.cards(A, Library, cards);
    sc.card(A, Hand, NAME);
    Script::new(sc.build())
}
#[test]
fn take_the_first_card_then_lose_life_for_only_this_pass_before_each_decision() {
    let mut s = setup(
        &["Forest", "Test Ember Wolf", "Forest", "Test Ember Fox"],
        40,
    );
    let top = *s.st.zones.list(Library, A).last().unwrap();
    let text = rules_text(s.st.card_def(s.find(A, Hand, NAME).unwrap())).join(" ");
    assert!(
        text.contains("repeat") && text.contains("mana value"),
        "{text}"
    );
    let start = s.st.clone();
    s.cast(NAME).pass_all();
    assert_eq!(s.kind(), ChoiceKind::MayAbility);
    assert_eq!(s.st.player(A).life, 38);
    assert_eq!(s.st.zones.list(Hand, A).len(), 1);
    let public = EventView::new(&start, Seat::Spectator).redact(&s.events);
    assert!(
        public
            .iter()
            .any(|e| matches!(e,Event::Revealed{player:A,cards} if cards==&[top]))
    );
    let mark = s.events.len();
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        for life in [38, 33] {
            g.pick("repeat", |_, o| *o == OptionDesc::Accept);
            assert_eq!(g.kind(), ChoiceKind::MayAbility);
            assert_eq!(g.st.player(A).life, life);
        }
        g.pick("stop", |_, o| *o == OptionDesc::Decline);
        assert_eq!(g.kind(), ChoiceKind::Priority);
        assert!(g.st.stack.is_empty());
        assert_eq!(g.st.zones.list(Hand, A).len(), 3);
        assert_eq!(g.st.zones.list(Library, A).len(), 1);
        assert_eq!(g.st.player(A).drawn_this_turn, 0);
    }
    assert_eq!(&s.events[mark..], saved.events);
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
    assert_eq!(player_view(&s.st, B), player_view(&saved.st, B));
}
#[test]
fn a_player_may_continue_below_one_life_until_resolution_ends() {
    let mut s = setup(&["Forest", "Test Ember Fox", "Test Ember Wolf"], 3);
    s.cast(NAME).pass_all();
    assert_eq!(s.st.player(A).life, -2);
    assert!(s.st.result.is_none());
    s.pick("repeat", |_, o| *o == OptionDesc::Accept);
    assert_eq!(s.st.player(A).life, -4);
    assert!(s.st.result.is_none());
    s.pick("stop", |_, o| *o == OptionDesc::Decline);
    assert_eq!(s.st.result.as_ref().unwrap().winner, Some(B));
    let end = s
        .events
        .iter()
        .position(|e| matches!(e, Event::Resolved { .. }))
        .unwrap();
    let lost = s
        .events
        .iter()
        .position(|e| matches!(e, Event::PlayerLost { .. }))
        .unwrap();
    assert!(end < lost);
}
#[test]
fn no_card_left_cannot_deck_the_player_or_start_a_no_op_loop() {
    for n in 0..=1 {
        let mut s = setup(&vec!["Test Ember Fox"; n], 40);
        s.cast(NAME).pass_all();
        assert_eq!(s.st.zones.list(Hand, A).len(), n);
        assert_eq!(s.st.player(A).life, 40 - 2 * n as i32);
        assert_eq!(s.st.player(A).drawn_this_turn, 0);
        assert!(s.st.stack.is_empty());
        assert!(s.st.result.is_none());
    }
}
#[test]
fn reject_partial_lookalikes() {
    for text in [
        TOLL.replace("Reveal$ True", "Reveal$ False"),
        TOLL.replace("DigNum$ 1", "DigNum$ 2"),
        TOLL.replace("RepeatOptional$ True", "RepeatOptional$ False"),
        TOLL.replace("CardManaCost", "CardPower"),
        TOLL.replace("ClearRemembered$ True", "ClearRemembered$ False"),
    ] {
        assert!(!forge_test_blockers(&text).is_empty(), "{text}");
    }
}
