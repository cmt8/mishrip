//! D-1208. Invented whole-library exile instructions.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    Event, GameConfig, OptionDesc, PlayerId, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const WALKER: &str = "Name:Test Lake Cartographer\nManaCost:2 U\nTypes:Legendary Planeswalker Kiora\nLoyalty:4\n\
 A:AB$ ChangeZoneAll | Cost$ SubCounter<4/LOYALTY> | Planeswalker$ True | Ultimate$ True | Origin$ Library | Destination$ Exile | ValidTgts$ Player | SubAbility$ Fill\n\
 SVar:Fill:DB$ ChangeZoneAll | Origin$ Hand | Destination$ Library | Defined$ Targeted | ChangeType$ Card | Shuffle$ True\nOracle:Text.";
const LOOK: &str = "Name:Test Lake Echo\nManaCost:0\nTypes:Instant\n\
 A:SP$ Dig | ValidTgts$ Player | DigNum$ 1 | ChangeNum$ Any | DestinationZone$ Library | LibraryPosition2$ 0\nOracle:Look at the top card.";
const MASK: &str = "Name:Test Lake Veil\nManaCost:0\nTypes:Enchantment\nK:Flash\nS:Mode$ Continuous | Affected$ You | AddKeyword$ Hexproof\nOracle:Text.";
const RESTART: &str = "Name:Test Dust Page\nManaCost:0\nTypes:Sorcery\n\
 A:SP$ ChangeZoneAll | Origin$ Library | Destination$ Exile | ChangeType$ Card.YouOwn | SubAbility$ Restore\n\
 SVar:Restore:DB$ ChangeZoneAll | Origin$ Graveyard | Destination$ Library | ChangeType$ Card.YouOwn | Shuffle$ True\nOracle:Text.";
const WATCH: &str = "Name:Test Smooth Rock\nManaCost:0\nTypes:Artifact\n\
 T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ Empty\n\
 SVar:Empty:DB$ ChangeZoneAll | Origin$ Library | Destination$ Exile | ChangeType$ Card.YouOwn\nOracle:Text.";
fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[WALKER, MASK, RESTART, WATCH, LOOK], &[]),
        1208,
    );
    sc.turn(A, Step::PrecombatMain);
    sc.library(A, "Forest", 6);
    sc.library(B, "Mountain", 4);
    sc.library(C, "Island", 7);
    sc.card(A, Hand, "Plains");
    sc.card(C, Hand, "Swamp");
    sc
}

#[test]
fn cr_606_3_last_loyalty_pays_for_a_single_player_target_and_two_ordered_instructions() {
    let mut sc = scene();
    let source = sc.card(A, Battlefield, "Test Lake Cartographer");
    sc.counters(source, CounterKind::LOYALTY, 4);
    sc.cards(B, Hand, &["Plains", "Island", "Swamp"]);
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(source)).join(" ");
    assert!(
        text.contains("all cards from target player's library")
            && text.contains("that player shuffles their hand"),
        "{text}"
    );
    s.activate("Test Lake Cartographer").target_player(B).pay();
    assert!(s.find(A, Graveyard, "Test Lake Cartographer").is_some());
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.pass_all();
        assert!(g.st.stack.is_empty());
        assert_eq!(g.st.zones.exile.len(), 4);
        for &id in &g.st.zones.exile {
            let o = g.st.object(id);
            assert_eq!(o.owner, B);
            assert!(o.face_down.is_none());
            assert_eq!(g.name(id), "Mountain");
        }
        assert_eq!(g.st.zones.list(Library, B).len(), 3);
        assert!(g.st.zones.list(Hand, B).is_empty());
        for (p, n) in [(A, 6), (C, 7)] {
            assert_eq!(g.st.zones.list(Library, p).len(), n);
            assert_eq!(g.st.zones.list(Hand, p).len(), 1);
        }
        let steps = g
            .events
            .iter()
            .filter_map(|e| match e {
                Event::ZoneChange {
                    from: Library,
                    to: Exile,
                    ..
                } => Some(1),
                Event::ZoneChange {
                    from: Hand,
                    to: Library,
                    ..
                } => Some(2),
                Event::Shuffled { player: B } => Some(3),
                _ => None,
            })
            .collect::<Vec<_>>();
        assert_eq!(steps, [1, 1, 1, 1, 2, 2, 2, 3]);
        assert_eq!(g.count(|e| matches!(e, Event::Shuffled { .. })), 1);
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}

#[test]
fn cr_701_24d_an_empty_hand_still_shuffles_but_insufficient_loyalty_does_nothing() {
    for amount in [3, 5] {
        let mut sc = scene();
        let id = sc.card(A, Battlefield, "Test Lake Cartographer");
        sc.counters(id, CounterKind::LOYALTY, amount);
        let mut s = Script::new(sc.build());
        let offered =
            s.has(|_, o| matches!(o,OptionDesc::ActivateAbility{source,..} if *source==id));
        assert_eq!(offered, amount >= 4);
        if offered {
            s.activate("Test Lake Cartographer")
                .target_player(B)
                .pay()
                .pass_all();
            assert_eq!(s.count(|e| matches!(e, Event::Shuffled { player: B })), 1);
            assert!(s.st.zones.list(Library, B).is_empty());
            assert_eq!(s.st.object(id).counters_of(CounterKind::LOYALTY), 1);
        }
    }
}

#[test]
fn cr_608_2b_hexproof_before_resolution_prevents_both_instructions() {
    let mut sc = scene();
    let id = sc.card(A, Battlefield, "Test Lake Cartographer");
    sc.counters(id, CounterKind::LOYALTY, 6);
    sc.card(B, Hand, "Test Lake Veil");
    sc.card(B, Hand, "Forest");
    let mut s = Script::new(sc.build());
    s.activate("Test Lake Cartographer")
        .target_player(B)
        .pay()
        .pass()
        .cast("Test Lake Veil")
        .pass_all()
        .pass_all();
    assert!(s.st.stack.is_empty());
    assert!(s.st.zones.exile.is_empty());
    assert_eq!(s.count(|e| matches!(e, Event::Shuffled { .. })), 0);
    assert!(s.find(B, Hand, "Forest").is_some());
}

#[test]
fn cr_406_3_self_exile_has_no_search_or_implicit_shuffle() {
    for restore in [false, true] {
        let mut sc = scene();
        let card = if restore {
            "Test Dust Page"
        } else {
            "Test Smooth Rock"
        };
        sc.card(A, Hand, card);
        sc.cards(A, Graveyard, &["Island", "Mountain"]);
        sc.card(B, Graveyard, "Forest");
        let mut s = Script::new(sc.build());
        s.cast(card).pass_all();
        if !restore {
            s.pass_all();
        }
        assert_eq!(s.st.zones.exile.len(), 6);
        assert_eq!(
            s.st.zones.list(Library, A).len(),
            if restore { 2 } else { 0 }
        );
        assert_eq!(s.st.zones.list(Library, B).len(), 4);
        assert!(s.find(B, Graveyard, "Forest").is_some());
        assert_eq!(
            s.count(|e| matches!(e, Event::Shuffled { .. })),
            usize::from(restore)
        );
        assert_eq!(s.count(|e| matches!(e, Event::LookedAt { .. })), 0);
        if restore {
            assert!(s.find(A, Graveyard, card).is_some());
        }
    }
}

#[test]
fn reject_filtered_hidden_and_wrongly_bound_groups() {
    for bad in [
        WALKER.replace("ValidTgts$ Player", "ValidTgts$ Creature"),
        WALKER.replace("ValidTgts$ Player", "Defined$ You"),
        WALKER.replace("ValidTgts$ Player", "ValidTgts$ Player | ChangeType$ Land"),
        WALKER.replace(
            "Destination$ Exile",
            "Destination$ Exile | ExileFaceDown$ True",
        ),
        WALKER.replace("Shuffle$ True", "Shuffle$ False"),
        WALKER.replace("Destination$ Exile", "Destination$ Exile | TypeLimit$ 2"),
        WATCH.replace("Card.YouOwn", "Card.OppOwn"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
#[test]
fn cr_401_2_the_controller_alone_looks_and_can_leave_the_top_card_in_place() {
    for bottom in [false, true] {
        let mut sc = scene();
        let id = sc.card(A, Hand, "Test Lake Echo");
        let top = sc.card(B, Library, "Swamp");
        let mut s = Script::new(sc.build());
        let text = rules_text(s.st.card_def(id)).join(" ");
        assert!(
            text.contains("put that card on the bottom of that player's library"),
            "{text}"
        );
        s.cast("Test Lake Echo").target_player(B).pass_all();
        assert_eq!(s.who(), A);
        assert_eq!(s.options(), [OptionDesc::Card { card: top }]);
        assert_eq!(s.count(|e| matches!(e, Event::Revealed { .. })), 0);
        s.respond(engine_core::Response::Pick(if bottom {
            vec![0]
        } else {
            vec![]
        }));
        let lib = s.st.zones.list(Library, B);
        assert_eq!(lib[if bottom { 0 } else { 4 }], top);
        assert_eq!(s.count(|e| matches!(e, Event::Shuffled { .. })), 0);
    }
}
