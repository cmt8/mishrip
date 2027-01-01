//! D-932. CR 401.4, 121.5 and 701.20.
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
const NAME: &str = "Test Ridge Lens";
const LENS: &str = "Name:Test Ridge Lens\nManaCost:1\nTypes:Artifact\n\
 A:AB$ Dig | Cost$ X T | DigNum$ X | ChangeNum$ 1 | ChangeValid$ Creature.Legendary | DestinationZone$ Hand | DestinationZone2$ Library | LibraryPosition$ -1 | RestRandomOrder$ True | SpellDescription$ Look at the top X cards of your library. You may reveal one legendary creature card and put it into your hand. Put the rest on the bottom in a random order.\n\
 SVar:X:Count$xPaid\nOracle:{X}, {T}: Look at the top X cards of your library. You may reveal one legendary creature card and put it into your hand. Put the rest on the bottom in a random order.";
const FOX: &str = "Name:Test Ridge Fox\nManaCost:0\nTypes:Legendary Creature Fox\nPT:1/3\nOracle:";
const RAT: &str = "Name:Test Ridge Rat\nManaCost:0\nTypes:Creature Rat\nPT:1/2\nOracle:";
const RELIC: &str = "Name:Test Ridge Gear\nManaCost:0\nTypes:Legendary Artifact\nOracle:";
fn scene(lens: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[lens, FOX, RAT, RELIC], &[]),
        932,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 9);
    }
    sc.turn(A, Step::PrecombatMain);
    sc.cards(A, Battlefield, &[NAME, "Forest", "Forest", "Forest"]);
    sc
}
#[test]
fn matches_and_misses_are_private_and_the_single_reveal_can_be_declined() {
    let mut views = Vec::new();
    let mut streams = Vec::new();
    for top in ["Test Ridge Fox", "Test Ridge Gear"] {
        let mut sc = scene(LENS);
        let looking = sc.cards(A, Library, &["Test Ridge Rat", "Test Ridge Gear", top]);
        let start = sc.build();
        let mut s = Script::new(start.clone());
        let text = rules_text(s.st.card_def(s.find(A, Battlefield, NAME).unwrap())).join(" ");
        assert!(
            text.contains("random order") && text.contains("legendary"),
            "{text}"
        );
        s.activate(NAME).x(3).pay().pass_all();
        assert_eq!(s.kind(), ChoiceKind::ChooseCards);
        views.push(player_view(&s.st, B));
        if top == "Test Ridge Fox" {
            assert_eq!(s.options(), [OptionDesc::Card { card: looking[2] }]);
        } else {
            assert!(s.options().is_empty());
        }
        let mut restored = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut restored] {
            g.respond(Response::Pick(vec![]));
            assert_eq!(g.st.zones.hands[A.index()].len(), 0);
            assert!(
                g.st.zones.list(Library, A)[..3]
                    .iter()
                    .all(|id| looking.contains(id))
            );
            assert_eq!(g.count(|e| matches!(e, Event::Revealed { .. })), 0);
        }
        assert_eq!(s.st.state_hash(), restored.st.state_hash());
        streams.push(EventView::new(&start, Seat::Spectator).redact(&s.events));
    }
    assert_eq!(views[0], views[1]);
    assert_eq!(streams[0], streams[1]);
}
#[test]
fn only_the_selected_card_is_shown_and_putting_it_in_hand_does_not_draw() {
    for explicit in [false, true] {
        let lens = if explicit {
            LENS.replace("ChangeNum$ 1", "ChangeNum$ 1 | Optional$ True")
        } else {
            LENS.to_owned()
        };
        let mut sc = scene(&lens);
        let looking = sc.cards(
            A,
            Library,
            &["Test Ridge Fox", "Test Ridge Rat", "Test Ridge Gear"],
        );
        let mut s = Script::new(sc.build());
        s.activate(NAME)
            .x(3)
            .pay()
            .pass_all()
            .respond(Response::Pick(vec![0]));
        assert!(s.find(A, Hand, "Test Ridge Fox").is_some());
        assert_eq!(s.count(|e| matches!(e, Event::Drew { .. })), 0);
        assert_eq!(
            s.count(
                |e| matches!(e,Event::Revealed{player:A,cards} if cards.as_slice()==[looking[0]])
            ),
            1
        );
        assert!(
            s.st.zones.list(Library, A)[..2]
                .iter()
                .all(|id| looking[1..].contains(id))
        );
    }
}
#[test]
fn unsupported_positions_and_uncertain_choices_stay_blocked() {
    for bad in [
        LENS.replace("LibraryPosition$ -1", "LibraryPosition$ 0"),
        LENS.replace("ChangeNum$ 1", "ChangeNum$ 2"),
        LENS.replace("ChangeNum$ 1", "NoReveal$ True | ChangeNum$ 1"),
        LENS.replace("ChangeNum$ 1", "Reveal$ True | ChangeNum$ 1"),
        LENS.replacen("You may reveal", "Reveal", 1),
        LENS.replace("You may reveal", "Reveal"),
        LENS.replace("random order", "any order"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

#[test]
fn the_remaining_cards_follow_their_own_ordering_and_no_filter_means_no_reveal() {
    for private in [false, true] {
        let mut lens = LENS
            .replace("RestRandomOrder$ True | ", "")
            .replace("a random order", "any order");
        if private {
            lens = lens
                .replace("ChangeValid$ Creature.Legendary", "NoReveal$ True")
                .replace(
                    "You may reveal one legendary creature card and put it",
                    "Put one",
                );
        }
        let mut sc = scene(&lens);
        let ids = sc.cards(
            A,
            Library,
            &["Test Ridge Fox", "Test Ridge Rat", "Test Ridge Gear"],
        );
        let mut s = Script::new(sc.build());
        s.activate(NAME).x(3).pay().pass_all();
        assert_eq!(s.options().len(), if private { 3 } else { 1 });
        s.pick("fox", |_, opt| *opt == OptionDesc::Card { card: ids[0] });
        assert_eq!(s.kind(), ChoiceKind::OrderBottom);
        s.respond(Response::Order(vec![1, 0]));
        assert!(s.find(A, Hand, "Test Ridge Fox").is_some());
        assert!(
            s.st.zones.list(Library, A)[..2]
                .iter()
                .all(|id| ids[1..].contains(id))
        );
        assert_eq!(
            s.count(|e| matches!(e, Event::Revealed { .. })),
            usize::from(!private)
        );
    }
}
