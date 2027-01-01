//! D-753. See docs/rules-notes/d753-dig-battlefield.md.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, Response,
    client::{EventView, Seat},
    player_view,
    testing::Scenario,
    turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const GO: &str = "Test Mist Window";
const WINDOW: &str = "Name:Test Mist Window\nManaCost:0\nTypes:Instant\nA:SP$ Dig | DigNum$ 3 | ChangeNum$ 1 | Optional$ True | ChangeValid$ Creature.Knight+cmcLE2 | DestinationZone$ Battlefield | DestinationZone2$ Library | LibraryPosition$ -1 | RestRandomOrder$ True | SpellDescription$ Text.\nOracle:Look at the top three cards of your library. You may put a Knight creature card with mana value 2 or less from among them onto the battlefield. Put the rest on the bottom of your library in a random order.";
const KNIGHT: &str = "Name:Test Mist Scout\nManaCost:2\nTypes:Creature Knight\nPT:2/2\nOracle:";
const HEAVY: &str = "Name:Test Mist Officer\nManaCost:3\nTypes:Creature Knight\nPT:3/3\nOracle:";
const DOG: &str = "Name:Test Mist Dog\nManaCost:2\nTypes:Creature Dog\nPT:2/2\nOracle:";
const FRIEND: &str = "Name:Test Mist Friend\nManaCost:1\nTypes:Creature Knight\nPT:1/1\nT:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Knight.Other+YouCtrl | TriggerZones$ Battlefield | Execute$ Grow | TriggerDescription$ Text.\nSVar:Grow:DB$ GainLife | LifeAmount$ 1\nOracle:Whenever another Knight you control enters, you gain 1 life.";
fn setup(text: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[text, KNIGHT, HEAVY, DOG, FRIEND], &[]),
        753,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 9);
    }
    sc.card(A, Hand, GO);
    sc
}
#[test]
fn matching_and_empty_private_looks_have_identical_waiting_views_and_decline_streams() {
    let mut views = Vec::new();
    let mut streams = Vec::new();
    for top in ["Test Mist Scout", "Test Mist Dog"] {
        let mut sc = setup(WINDOW);
        let looking = sc.cards(A, Library, &["Test Mist Officer", "Test Mist Dog", top]);
        let start = sc.build();
        let mut s = Script::new(start.clone());
        s.cast(GO).pay().pass_all();
        assert_eq!(s.kind(), ChoiceKind::ChooseCards);
        views.push(player_view(&s.st, B));
        if top == "Test Mist Scout" {
            assert_eq!(s.options(), [OptionDesc::Card { card: looking[2] }]);
            let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
            saved.respond(Response::Pick(vec![0]));
            assert!(saved.find(A, Battlefield, top).is_some());
            assert_eq!(saved.st.zones.list(Library, A).len(), 11);
        } else {
            assert!(s.options().is_empty());
        }
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        let mark = s.events.len();
        for g in [&mut s, &mut saved] {
            g.respond(Response::Pick(vec![]));
            assert!(g.st.zones.battlefield.is_empty());
            assert_eq!(g.st.zones.list(Library, A).len(), 12);
            assert!(
                g.st.zones.list(Library, A)[..3]
                    .iter()
                    .all(|id| looking.contains(id))
            );
        }
        assert_eq!(&s.events[mark..], saved.events);
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
        streams.push(EventView::new(&start, Seat::Spectator).redact(&s.events));
    }
    assert_eq!(views[0], views[1]);
    assert_eq!(streams[0], streams[1]);
}
#[test]
fn reveal_all_and_put_each_eligible_permanent_onto_the_battlefield_at_once() {
    let text = WINDOW
        .replace(
            "ChangeNum$ 1 | Optional$ True",
            "ChangeNum$ All | Reveal$ True",
        )
        .replace("Look at the top", "Reveal the top")
        .replace(
            "You may put a Knight creature card",
            "Put all Knight creature cards",
        );
    let mut sc = setup(&text);
    let looking = sc.cards(
        A,
        Library,
        &["Test Mist Friend", "Test Mist Officer", "Test Mist Scout"],
    );
    let mut s = Script::new(sc.build());
    let words = rules_text(s.st.card_def(s.find(A, Hand, GO).unwrap())).join(" ");
    assert!(
        words.contains("onto the battlefield") && words.contains("random order"),
        "{words}"
    );
    s.cast(GO).pay().pass_all();
    assert!(s.find(A, Battlefield, "Test Mist Scout").is_some());
    assert!(s.find(A, Battlefield, "Test Mist Friend").is_some());
    assert_eq!(s.st.zones.list(Library, A)[0], looking[1]);
    assert!(
        s.events
            .iter()
            .any(|e| matches!(e,Event::Revealed{cards,..} if cards.len()==3))
    );
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all();
    assert_eq!(s.st.player(A).life, 41);
}
#[test]
fn reject_a_nondefault_position_or_a_private_look_that_reveals_the_cards() {
    for text in [
        WINDOW.replace("Position$ -1", "Position$ 2"),
        WINDOW.replace("Optional$ True", "Optional$ True | Reveal$ True"),
        WINDOW.replace("Order$ True", "Order$ True | FaceDown$ True"),
    ] {
        assert!(!forge_test_blockers(&text).is_empty());
    }
}
