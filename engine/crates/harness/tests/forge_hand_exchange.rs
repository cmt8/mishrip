//! D-701. See docs/rules-notes/d701-hand-exchange.md.
mod knowledge;
use card_model::{CardDefId, FaceDown, describe::rules_text};
use engine_core::{
    ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, Primitive, Response,
    client::{EventView, HIDDEN, Seat},
    seat_view,
    testing::Scenario,
    turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Midnight Shelf";
const SHELF: &str = "Name:Test Midnight Shelf\nManaCost:1\nTypes:Artifact\n\
A:AB$ ChangeZone | Cost$ T | Origin$ Hand | Destination$ Exile | ChangeType$ Card | ChangeNum$ HandSize | RememberChanged$ True | SubAbility$ Take | SpellDescription$ Text.\n\
SVar:Take:DB$ Dig | DigNum$ Amount | ChangeNum$ All | ChangeValid$ Card | DestinationZone$ Hand | SubAbility$ Stack\n\
SVar:Stack:DB$ ChangeZoneAll | Origin$ Exile | Destination$ Library | ChangeType$ Card.IsRemembered | SubAbility$ Forget\n\
SVar:Forget:DB$ Cleanup | ClearRemembered$ True\n\
SVar:HandSize:Count$ValidHand Card.YouOwn\n\
SVar:Amount:Remembered$Amount\n\
Oracle:{T}: Exile any number of cards from your hand face down. Take the top cards. Then look at the exiled cards and place them on top of your library in any order.";
fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[SHELF], &[]),
        701,
    );
    sc.turn(A, Step::PrecombatMain);
    sc.library(B, "Forest", 10);
    sc.card(A, Battlefield, NAME);
    sc
}
fn library(s: &Script) -> Vec<&str> {
    s.st.zones
        .list(Library, A)
        .iter()
        .rev()
        .map(|&id| s.st.card_def(id).name.as_str())
        .collect()
}
#[test]
fn cr_401_4_choice_and_order_are_private_even_in_the_event_stream() {
    let mut prior = None;
    for (first, order) in [
        ("Island", vec![0, 1]),
        ("Island", vec![1, 0]),
        ("Swamp", vec![1, 0]),
    ] {
        let mut sc = scene();
        let cards = sc.cards(A, Hand, &[first, "Plains", "Mountain"]);
        sc.cards(A, Library, &["Forest", "Swamp", "Island"]);
        let start = sc.build();
        let mut s = Script::new(start.clone());
        let src = s.find(A, Battlefield, NAME).unwrap();
        let words = rules_text(s.st.card_def(src)).join(" ");
        assert!(
            words.contains("from your hand face down")
                && words.contains("top of your library in any order"),
            "{words}"
        );
        s.activate(NAME).pay().pass_all();
        assert_eq!(s.kind(), ChoiceKind::ChooseCards);
        assert_eq!(
            s.next.as_ref().unwrap().prim,
            Primitive::PickN { min: 0, max: 3 }
        );
        assert_eq!(
            s.options(),
            cards
                .iter()
                .map(|&card| OptionDesc::Card { card })
                .collect::<Vec<_>>()
        );
        s.respond(Response::Pick(vec![0, 2]));
        assert_eq!(s.kind(), ChoiceKind::ScryOrder);
        assert_eq!(s.who(), A);
        assert!(s.find(A, Hand, "Plains").is_some());
        assert!(s.find(A, Hand, "Swamp").is_some() && s.find(A, Hand, "Island").is_some());
        assert!(s.st.objects.contains_key(&cards[1]));
        assert_eq!(s.st.zones.exile.len(), 2);
        assert_eq!(
            s.count(|e| matches!(e, Event::Drew { .. } | Event::Revealed { .. })),
            0
        );
        let midway = s.st.clone();
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut saved] {
            g.respond(Response::Order(order.clone()));
            assert!(g.st.zones.exile.is_empty());
            let expected = if order[0] == 0 {
                [first, "Mountain", "Forest"]
            } else {
                ["Mountain", first, "Forest"]
            };
            assert_eq!(library(g), expected);
        }
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
        let mut observations = Vec::new();
        for seat in [Seat::Player(A), Seat::Player(B), Seat::Spectator] {
            let mut stream = EventView::new(&start, seat);
            let mut model = knowledge::Model::new(&start, seat);
            let view = seat_view(&midway, seat);
            let mut seen = Vec::new();
            for e in &s.events {
                let part = stream.redact(std::slice::from_ref(e));
                model.check(e, &part);
                seen.extend(part);
            }
            for obj in &view.exile {
                assert_eq!(obj.card, CardDefId::FORETOLD);
                assert_eq!(obj.face_down, Some(FaceDown::Exiled));
                assert_eq!(
                    obj.underneath,
                    (seat == Seat::Player(A)).then_some(midway.object(obj.id).card)
                );
            }
            let after = seat_view(&s.st, seat);
            model.check_view(&s.st, &after);
            if seat != Seat::Player(A) {
                assert_eq!(
                    seen.iter()
                        .filter(|e| matches!(
                            e,
                            Event::MovedUnseen {
                                old: HIDDEN,
                                new: HIDDEN,
                                from: Exile,
                                to: Library,
                                ..
                            }
                        ))
                        .count(),
                    2
                );
                observations.push((view, after, seen));
            }
        }
        if let Some(old) = prior {
            assert_eq!(old, observations);
        }
        prior = Some(observations);
    }
}
#[test]
fn cr_121_5_short_library_supplies_only_the_available_cards() {
    for n in [0, 1] {
        let mut sc = scene();
        sc.cards(A, Hand, &["Swamp", "Plains"]);
        sc.library(A, "Forest", n);
        let mut s = Script::new(sc.build());
        s.activate(NAME)
            .pay()
            .pass_all()
            .respond(Response::Pick(vec![0, 1]))
            .respond(Response::Order(vec![1, 0]));
        assert_eq!(s.st.zones.list(Hand, A).len(), n);
        assert_eq!(library(&s), ["Plains", "Swamp"]);
        assert_eq!(
            s.count(|e| matches!(e, Event::Drew { .. } | Event::DrewFromEmptyLibrary { .. })),
            0
        );
        assert_eq!(s.kind(), ChoiceKind::Priority);
    }
}
#[test]
fn cr_608_2d_zero_is_legal_and_empty_hands_skip_the_choice() {
    for n in [0, 2] {
        let mut sc = scene();
        for _ in 0..n {
            sc.card(A, Hand, "Plains");
        }
        sc.card(A, Library, "Island");
        let mut s = Script::new(sc.build());
        s.activate(NAME).pay().pass_all();
        if n > 0 {
            s.respond(Response::Pick(vec![]));
        }
        assert_eq!(s.kind(), ChoiceKind::Priority);
        assert_eq!(s.st.zones.list(Hand, A).len(), n);
        assert_eq!(library(&s), ["Island"]);
        assert_eq!(s.count(|e| matches!(e, Event::LookedAt { .. })), 0);
    }
}
#[test]
fn a_mismatched_count_visibility_or_cleanup_stays_blocked() {
    for bad in [
        SHELF.replace("Remembered$Amount", "Number$3"),
        SHELF.replace("from your hand face down", "from your hand"),
        SHELF.replace("ChangeValid$ Card", "ChangeValid$ Creature"),
        SHELF.replace("ClearRemembered$ True", "ClearRemembered$ False"),
        SHELF.replace("Destination$ Library", "Destination$ Graveyard"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
