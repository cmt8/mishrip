//! D-2337. See docs/rules-notes/d2337-reveal-to-hand.md.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, Response, client::Seat, seat_view,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Trial Scout";
const SCOUT:&str="Name:Trial Scout
ManaCost:GWP
Types:Planeswalker Nissa
Loyalty:5
K:Compleated
A:AB$ Dig | Cost$ AddCounter<1/LOYALTY> | Planeswalker$ True | DigNum$ 1 | Reveal$ True | ChangeNum$ All | ChangeValid$ Creature,Planeswalker | DestinationZone$ Hand | DestinationZone2$ Library | LibraryPosition2$ 0 | RememberChanged$ True | SubAbility$ Miss | SpellDescription$ Text.
SVar:Miss:DB$ Dig | DigNum$ 1 | DestinationZone$ Library | Optional$ True | LibraryPosition$ -1 | LibraryPosition2$ 0 | ConditionDefined$ Remembered | ConditionNotPresent$ Card | SubAbility$ Clear
SVar:Clear:DB$ Cleanup | ClearRemembered$ True
Oracle:Compleated. Reveal the top card. Take it if it matches. Otherwise, you may put it away.";
const CAT: &str = "Name:Trial Cat\nManaCost:1\nTypes:Creature Cat\nPT:1/1\nOracle:Text.";
const BREAK: &str = "Name:Trial Cancel\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Permanent | SpellDescription$ Text.\nOracle:Text.";
fn activate(top: Option<&str>) -> Script {
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(&[SCOUT, CAT, BREAK], &[]),
        2337,
    );
    sc.turn(A, Step::PrecombatMain);
    sc.library(B, "Forest", 5);
    sc.card(A, Hand, NAME);
    sc.card(B, Hand, "Trial Cancel");
    if let Some(name) = top {
        sc.library(A, "Forest", 5);
        sc.card(A, Library, name);
    }
    let mut s = Script::new(sc.build());
    s.cast(NAME).pass_all();
    let id = s.find(A, Battlefield, NAME).unwrap();
    assert_eq!(s.st.object(id).counters_of(CounterKind::LOYALTY), 3);
    let text = rules_text(s.st.card_def(id)).join(" ");
    assert!(
        text.contains("creature or planeswalker card") && text.contains("into your hand"),
        "{text}"
    );
    s.activate(NAME);
    assert_eq!(s.st.object(id).counters_of(CounterKind::LOYALTY), 4);
    assert_eq!(reveals(&s), 0);
    s
}
fn reveals(s: &Script) -> usize {
    s.count(|e| matches!(e,Event::Revealed{player:A,cards} if cards.len()==1))
}
#[test]
fn take_either_type_exactly_once_without_drawing() {
    for card in [NAME, "Trial Cat"] {
        let mut s = activate(Some(card));
        s.pass_all();
        assert_eq!(reveals(&s), 1);
        assert_eq!(s.st.player(A).drawn_this_turn, 0);
        assert!(s.find(A, Hand, card).is_some());
        assert_eq!(s.st.zones.list(Library, A).len(), 5);
        assert!(seat_view(&s.st, Seat::Spectator).revealed.is_empty());
    }
}
#[test]
fn miss_stays_public_through_the_decision_even_if_the_walker_left() {
    let mut s = activate(Some("Island"));
    let top = s.find(A, Library, "Island").unwrap();
    s.pass()
        .cast("Trial Cancel")
        .target(NAME)
        .pass_all()
        .pass_all();
    assert!(s.find(A, Graveyard, NAME).is_some());
    assert_eq!(reveals(&s), 1);
    assert_eq!((s.who(), s.kind()), (A, ChoiceKind::ChooseCards));
    assert_eq!(s.options(), [OptionDesc::Card { card: top }]);
    assert_eq!(seat_view(&s.st, Seat::Spectator).revealed.len(), 1);
    for bottom in [false, true] {
        let mut game = Script::new(load_json(&save_json(&s.st)).unwrap());
        game.respond(Response::Pick(if bottom { vec![0] } else { vec![] }));
        assert_eq!(
            game.st.zones.list(Library, A)[if bottom { 0 } else { 5 }],
            top
        );
        assert!(seat_view(&game.st, Seat::Spectator).revealed.is_empty());
    }
}
#[test]
fn empty_library_produces_no_reveal_choice_or_failed_draw() {
    let mut s = activate(None);
    s.pass_all();
    assert_eq!(reveals(&s), 0);
    assert_eq!(s.kind(), ChoiceKind::Priority);
    assert!(s.st.in_game(A));
}
#[test]
fn reject_unrelated_conditions_destinations_or_private_looks() {
    for bad in [
        SCOUT.replace("NotPresent$ Card", "NotPresent$ Creature"),
        SCOUT.replace("Defined$ Remembered", "Defined$ Self"),
        SCOUT.replace("DigNum$ 1", "DigNum$ 2"),
        SCOUT.replace("Reveal$ True", "Reveal$ False"),
        SCOUT.replace("Position$ -1", "Position$ 0"),
        SCOUT.replace("Creature,Planeswalker", "Creature,Card.nonLand"),
        SCOUT.replace("Reveal the top", "Look at the top"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
