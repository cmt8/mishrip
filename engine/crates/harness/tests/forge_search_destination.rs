mod knowledge;
use card_model::{CardDest, describe::rules_text};
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, Primitive, Response,
    client::{EventView, Seat},
    player_view, seat_view,
    testing::Scenario,
    turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const FIND: &str = "Name:Test Orchard Walk\nManaCost:0\nTypes:Instant\n\
A:SP$ ChangeZone | Origin$ Library | Destination$ Hand | DestinationAlternative$ Graveyard | ChangeType$ Creature | ChangeNum$ 1 | SpellDescription$ Text.\nOracle:Search your library for a creature card, reveal it, put it into your hand or graveyard, then shuffle.";
const FREE: &str = "Name:Test Orchard Cache\nManaCost:0\nTypes:Sorcery\n\
A:SP$ ChangeZone | Origin$ Library | Destination$ Hand | DestinationAlternative$ Graveyard | ChangeType$ Card | ChangeNum$ 1 | Mandatory$ True | SubAbility$ Lose | SpellDescription$ Text.\n\
SVar:Lose:DB$ LoseLife | Defined$ You | LifeAmount$ 1\nOracle:Search your library for a card, put it into your hand or graveyard, then shuffle. You lose 1 life.";
const FOX: &str = "Name:Test Orchard Fox\nManaCost:1\nTypes:Creature Fox\nPT:1/1\nOracle:";
const CATCH: &str = "Name:Test Orchard Watcher\nManaCost:0\nTypes:Creature Human\nPT:2/2\n\
S:Mode$ Continuous | Affected$ Opponent | ControlOpponentsSearchingLibrary$ You | Description$ Text.\n\
R:Event$ Moved | ValidCard$ Card.OppOwn | FoundSearchingLibrary$ True | Origin$ Library | ReplaceWith$ Catch | ActiveZones$ Battlefield | Description$ Text.\n\
SVar:Catch:DB$ ChangeZone | Hidden$ True | Origin$ All | Destination$ Exile | Defined$ ReplacedCard | SubAbility$ Offer\n\
SVar:Offer:DB$ Effect | Duration$ Permanent | StaticAbilities$ Open | RememberObjects$ ReplacedCard | ForgetOnMoved$ Exile\n\
SVar:Open:Mode$ Continuous | MayPlay$ True | Affected$ Card.IsRemembered | AffectedZone$ Exile | MayPlayIgnoreColor$ True | Description$ Text.\nOracle:Text.";
fn scene() -> (Scenario, ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(&[FIND, FREE, FOX, CATCH], &[]),
        1574,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    let fox = sc.card(A, Library, "Test Orchard Fox");
    (sc, fox)
}
#[test]
fn a_find_reveals_only_that_card_before_either_destination_then_shuffles() {
    for (dest, zone) in [(CardDest::Hand, Hand), (CardDest::Graveyard, Graveyard)] {
        let (mut sc, fox) = scene();
        let spell = sc.card(A, Hand, "Test Orchard Walk");
        sc.card(A, Library, "Test Orchard Fox");
        let start = sc.build();
        let mut s = Script::new(start.clone());
        let text = rules_text(s.st.card_def(spell)).join(" ");
        assert!(
            text.contains("creature card")
                && text.contains("reveal it")
                && text.contains("your hand or graveyard")
                && text.contains("shuffle"),
            "{text}"
        );
        s.cast("Test Orchard Walk").pass_all();
        assert_eq!(s.kind(), ChoiceKind::SearchLibrary);
        assert_eq!(s.decision().prim, Primitive::PickN { min: 0, max: 1 });
        assert!(player_view(&s.st, B).revealed.is_empty());
        s.pick("fox", |_, o| *o == OptionDesc::Card { card: fox });
        assert_eq!(s.kind(), ChoiceKind::ChooseTopDestination);
        for seat in [Seat::Player(A), Seat::Player(B), Seat::Spectator] {
            let v = seat_view(&s.st, seat);
            assert_eq!(v.revealed.len(), 1);
            assert_eq!(v.revealed[0].id, fox);
            let mut model = knowledge::Model::new(&start, seat);
            let mut stream = EventView::new(&start, seat);
            for e in &s.events {
                model.check(e, &stream.redact(std::slice::from_ref(e)));
            }
            model.check_view(&s.st, &v);
        }
        assert_eq!(s.count(|e| matches!(e, Event::Shuffled { .. })), 0);
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut saved] {
            g.pick(
                "where",
                |_, o| matches!(o,OptionDesc::LibraryCard{card,to,..} if *card==fox && *to==dest),
            );
            assert!(g.find(A, zone, "Test Orchard Fox").is_some());
            assert_eq!(g.count(|e| matches!(e, Event::Shuffled { player: A })), 1);
            assert!(player_view(&g.st, B).revealed.is_empty());
        }
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
    }
}
#[test]
fn the_unrestricted_find_is_mandatory_and_private_and_the_follow_up_still_happens() {
    let (mut sc, fox) = scene();
    sc.card(A, Hand, "Test Orchard Cache");
    let start = sc.build();
    let mut s = Script::new(start.clone());
    s.cast("Test Orchard Cache").pass_all();
    assert_eq!(s.decision().prim, Primitive::PickN { min: 1, max: 1 });
    s.pick("fox", |_, o| *o == OptionDesc::Card { card: fox });
    assert_eq!(s.kind(), ChoiceKind::ChooseTopDestination);
    assert_eq!(player_view(&s.st, A).revealed.len(), 1);
    for seat in [Seat::Player(B), Seat::Spectator] {
        let v = seat_view(&s.st, seat);
        assert!(v.revealed.is_empty() && v.decision.is_none());
    }
    s.pick("hand", |_, o| {
        matches!(
            o,
            OptionDesc::LibraryCard {
                to: CardDest::Hand,
                ..
            }
        )
    });
    assert_eq!(s.st.player(A).life, 19);
    assert!(s.find(A, Hand, "Test Orchard Fox").is_some());
    let mut client = EventView::new(&start, Seat::Player(B));
    let mut model = knowledge::Model::new(&start, Seat::Player(B));
    for e in &s.events {
        let seen = client.redact(std::slice::from_ref(e));
        model.check(e, &seen);
    }
    model.check_view(&s.st, &player_view(&s.st, B));
}
#[test]
fn a_miss_or_replacement_leaves_no_destination_choice() {
    for replaced in [true, false] {
        let (mut sc, fox) = scene();
        sc.card(A, Hand, "Test Orchard Walk");
        if replaced {
            sc.card(B, Battlefield, "Test Orchard Watcher");
        }
        let mut s = Script::new(sc.build());
        s.cast("Test Orchard Walk").pass_all();
        if replaced {
            assert_eq!(s.who(), B);
            s.pick("fox", |_, o| *o == OptionDesc::Card { card: fox });
            assert!(s.find(A, Exile, "Test Orchard Fox").is_some());
        } else {
            s.respond(Response::Pick(vec![]));
            assert!(s.find(A, Library, "Test Orchard Fox").is_some());
        }
        assert_eq!(s.kind(), ChoiceKind::Priority);
        assert_eq!(s.count(|e| matches!(e, Event::Shuffled { player: A })), 1);
    }
}
#[test]
fn unsupported_deciders_filters_and_alternatives_stay_blocked() {
    for bad in [
        FIND.replace("ChangeNum$ 1", "ChangeNum$ 2"),
        FIND.replace("ChangeType$ Creature", "ChangeType$ Card"),
        FIND.replace("ChangeNum$ 1", "ChangeNum$ 1 | NoReveal$ True"),
        FIND.replace(
            "ChangeNum$ 1",
            "ChangeNum$ 1 | AlternativeDecider$ Opponent",
        ),
        FIND.replace("Alternative$ Graveyard", "Alternative$ Exile"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
