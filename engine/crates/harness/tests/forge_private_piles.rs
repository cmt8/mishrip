//! D-1642. See docs/rules-notes/d1642-private-piles.md.
use ai::HeuristicAgent;
use card_model::describe::rules_text;
use engine_core::{
    Agent, ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, Response,
    client::{EventView, Seat},
    player_view, seat_view,
    testing::Scenario,
    turn::Step,
    zones::Zone::*,
};
use harness::{
    forge_test_blockers, forge_test_catalog, load_json, save_json,
    script::Script,
    text::{decision_prompt, option_line},
};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const NAME: &str = "Test Divided Moon";
const DIVIDE: &str = "Name:Test Divided Moon\nManaCost:0\nTypes:Instant\n\
 A:SP$ TwoPiles | Defined$ You | Separator$ Opponent | Chooser$ You | DefinedCards$ Top_4_OfLibrary | ChosenPile$ Prize | UnchosenPile$ Burial | FaceDown$ One | SubAbility$ Tempt | SpellDescription$ Text.\n\
 SVar:Prize:DB$ ChangeZone | Defined$ Remembered | Origin$ Library | Destination$ Hand\n\
 SVar:Burial:DB$ ChangeZone | Defined$ Remembered | Origin$ Library | Destination$ Graveyard\n\
 SVar:Tempt:DB$ RingTemptsYou\nOracle:Text.";
const CHOOSE: &str = "Name:Test Divided Moon\nManaCost:0\nTypes:Instant\n\
 A:SP$ PeekAndReveal | NoPeek$ True | PeekAmount$ 3 | NoReveal$ True | RememberPeeked$ True | SubAbility$ Divide\n\
 SVar:Divide:DB$ TwoPiles | Defined$ You | DefinedCards$ Remembered | Separator$ TargetedPlayer | Chooser$ You | ValidTgts$ Opponent | ChosenPile$ Prize | UnchosenPile$ Burial | Zone$ Library | FaceDown$ One\n\
 SVar:Prize:DB$ ChangeZone | Defined$ Remembered | Origin$ Library | Destination$ Hand\n\
 SVar:Burial:DB$ ChangeZone | Defined$ Remembered | Origin$ Library | Destination$ Graveyard\nOracle:Text.";
const GIVE: &str = "Name:Test Divided Moon\nManaCost:0\nTypes:Creature Bird\nPT:2/3\n\
 T:Mode$ ChangesZone | ValidCard$ Card.Self | Origin$ Any | Destination$ Battlefield | Execute$ Look | TriggerDescription$ Text.\n\
 SVar:Look:DB$ PeekAndReveal | Defined$ You | PeekAmount$ 3 | NoReveal$ True | RememberPeeked$ True | SubAbility$ Divide\n\
 SVar:Divide:DB$ TwoPiles | Defined$ You | Separator$ You | Chooser$ Opponent | DefinedCards$ Remembered | ChosenPile$ Prize | UnchosenPile$ Burial | Zone$ Library | FaceDown$ One\n\
 SVar:Prize:DB$ ChangeZone | Defined$ Remembered | Origin$ Library | Destination$ Hand\n\
 SVar:Burial:DB$ ChangeZoneAll | ChangeType$ Card.IsRemembered | Origin$ Library | Destination$ Graveyard\nOracle:Text.";
fn setup(card: &str, players: u8, names: &[&str]) -> (Script, Vec<ObjectId>) {
    let mut sc = Scenario::new(
        GameConfig::commander(players),
        forge_test_catalog(&[card], &[]),
        1642,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in 1..players {
        sc.library(PlayerId(p), "Plains", 8);
    }
    let ids = sc.cards(A, Library, names);
    let spell = sc.card(A, Hand, NAME);
    let s = Script::new(sc.build());
    let desc = rules_text(s.st.card_def(spell)).join(" ");
    assert!(
        desc.contains("face-down pile") && desc.contains("other into your graveyard"),
        "{desc}"
    );
    (s, ids)
}
fn seen(s: &Script, seat: Seat) -> Vec<ObjectId> {
    seat_view(&s.st, seat)
        .revealed
        .iter()
        .map(|v| v.id)
        .collect()
}

#[test]
fn only_the_separator_sees_both_piles_until_the_decision_is_final() {
    let mut streams = vec![];
    let mut views = vec![];
    for secret in ["Forest", "Mountain"] {
        let (mut s, ids) = setup(DIVIDE, 3, &["Swamp", "Island", secret, "Plains", secret]);
        let start = s.st.clone();
        s.cast(NAME).pass_all();
        assert_eq!((s.kind(), s.who()), (ChoiceKind::ChoosePlayer, A));
        assert_eq!(s.count(|e| matches!(e, Event::TargetsChosen { .. })), 0);
        for seat in [Seat::Player(A), Seat::Player(C), Seat::Spectator] {
            assert!(seen(&s, seat).is_empty());
        }
        s.pick("split", |_, o| *o == OptionDesc::Player { player: B });
        assert_eq!((s.kind(), s.who()), (ChoiceKind::MakeFaceUpPile, B));
        assert_eq!(seen(&s, Seat::Player(B)).len(), 4);
        for seat in [
            Seat::Player(A),
            Seat::Player(B),
            Seat::Player(C),
            Seat::Spectator,
        ] {
            let stream = EventView::new(&start, seat).redact(&s.events);
            let looked = stream
                .iter()
                .find_map(|e| match e {
                    Event::LookedAt { player: B, cards } => Some(cards),
                    _ => None,
                })
                .unwrap();
            if seat == Seat::Player(B) {
                assert_eq!(*looked, seen(&s, seat));
            } else {
                assert_eq!(*looked, [engine_core::client::HIDDEN; 4]);
            }
        }
        for seat in [Seat::Player(A), Seat::Player(C), Seat::Spectator] {
            assert!(seen(&s, seat).is_empty());
        }
        assert!(s.decision().validate(&Response::Pick(vec![1, 1])).is_err());
        let mut bot = HeuristicAgent::new(1642, s.st.catalog.clone());
        let answer = bot.decide(&player_view(&s.st, B), s.decision());
        assert!(s.decision().validate(&answer).is_ok());
        let face_up = vec![ids[1], ids[3]];
        let picks = s
            .options()
            .iter()
            .enumerate()
            .filter_map(|(i, o)| {
                matches!(o,OptionDesc::Card{card} if face_up.contains(card)).then_some(i)
            })
            .rev()
            .collect();
        s.respond(Response::Pick(picks));
        assert_eq!(s.st.zones.list(Library, A), &ids);
        assert_eq!(
            (s.kind(), s.who()),
            (ChoiceKind::ChoosePileForHand { recipient: A }, A)
        );
        assert_eq!(
            s.options(),
            [
                OptionDesc::Pile {
                    cards: face_up.clone()
                },
                OptionDesc::FaceDownPile { count: 2 }
            ]
        );
        for seat in [
            Seat::Player(A),
            Seat::Player(B),
            Seat::Player(C),
            Seat::Spectator,
        ] {
            assert_eq!(seen(&s, seat), face_up);
        }
        let v = player_view(&s.st, A);
        assert!(decision_prompt(&v, s.decision()).contains("P0"));
        assert_eq!(option_line(&v, &s.options()[1]), "Face-down pile (2 cards)");
        assert_eq!(
            s.count(|e| matches!(e,Event::Revealed{cards,..} if cards==&face_up)),
            1
        );
        assert!(s.decision().validate(&bot.decide(&v, s.decision())).is_ok());
        views.push(v);
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        let offset = s.events.len();
        for g in [&mut s, &mut saved] {
            g.respond(Response::Pick(vec![1]));
            assert_eq!(g.kind(), ChoiceKind::OrderGraveyard);
            // D-2547. The cards have left the library. Public arrivals
            // are visible in the graveyard, with no remaining library reveal.
            assert!(seen(g, Seat::Spectator).is_empty());
            assert_eq!(g.st.zones.list(Hand, A).len(), 2);
            assert_eq!(g.st.zones.list(Graveyard, A).len(), 2);
            assert!(g.options().iter().all(
                |o| matches!(o,OptionDesc::Card {card} if g.st.object(*card).zone==Graveyard)
            ));
            assert_eq!(g.count(|e| matches!(e, Event::Tempted { .. })), 0);
            g.respond(Response::Order(vec![1, 0]));
            assert_eq!(g.st.zones.list(Library, A), &ids[..1]);
            let names = |z| {
                g.st.zones
                    .list(z, A)
                    .iter()
                    .map(|id| g.name(*id))
                    .collect::<Vec<_>>()
            };
            assert_eq!(names(Hand), [secret, secret]);
            assert_eq!(names(Graveyard), ["Plains", "Island", NAME]);
            assert_eq!(
                g.count(|e| matches!(e, Event::Tempted { player: A, .. })),
                1
            );
            assert_eq!(g.count(|e| matches!(e, Event::Drew { .. })), 0);
            assert!(seen(g, Seat::Spectator).is_empty());
        }
        assert_eq!(&s.events[offset..], saved.events);
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
        streams.push(EventView::new(&start, Seat::Spectator).redact(&s.events));
    }
    assert_eq!(views[0], views[1]);
    assert_eq!(streams[0], streams[1]);
}

#[test]
fn choosing_the_face_up_pile_makes_the_other_pile_orderable_only_afterwards() {
    let (mut s, ids) = setup(CHOOSE, 3, &["Island", "Mountain", "Swamp"]);
    s.cast(NAME).target_player(C).pass_all();
    assert_eq!((s.kind(), s.who()), (ChoiceKind::MakeFaceUpPile, C));
    s.respond(Response::Pick(vec![0]));
    assert_eq!(seen(&s, Seat::Player(A)), [ids[0]]);
    s.respond(Response::Pick(vec![0]));
    assert_eq!(s.kind(), ChoiceKind::OrderGraveyard);
    assert_eq!(s.who(), A);
    for seat in [Seat::Player(A), Seat::Player(B), Seat::Spectator] {
        assert!(seen(&s, seat).is_empty());
    }
    assert!(s.find(A, Hand, "Island").is_some());
    assert_eq!(s.st.zones.list(Graveyard, A).len(), 2);
    s.respond(Response::Order(vec![0, 1]));
    assert!(s.find(A, Hand, "Island").is_some());
    for name in ["Mountain", "Swamp"] {
        assert!(s.find(A, Graveyard, name).is_some());
    }
}

#[test]
fn an_opponent_can_assign_a_hidden_pile_to_the_separator() {
    let (mut s, ids) = setup(GIVE, 3, &["Forest", "Mountain", "Swamp"]);
    s.cast(NAME).pass_all().pass_all();
    assert_eq!((s.kind(), s.who()), (ChoiceKind::MakeFaceUpPile, A));
    s.respond(Response::Pick(vec![1]));
    assert_eq!((s.kind(), s.who()), (ChoiceKind::ChoosePlayer, A));
    assert_eq!(seen(&s, Seat::Spectator), [ids[1]]);
    s.pick("choose", |_, o| *o == OptionDesc::Player { player: C });
    assert_eq!(
        (s.kind(), s.who()),
        (ChoiceKind::ChoosePileForHand { recipient: A }, C)
    );
    assert_eq!(seen(&s, Seat::Player(C)), [ids[1]]);
    let mut bot = HeuristicAgent::new(1642, s.st.catalog.clone());
    assert_eq!(
        bot.decide(&player_view(&s.st, C), s.decision()),
        Response::Pick(vec![0])
    );
    s.respond(Response::Pick(vec![1]));
    assert!(s.find(A, Graveyard, "Mountain").is_some());
    assert!(s.find(A, Hand, "Swamp").is_some());
    assert!(s.find(A, Hand, "Forest").is_some());
    assert!(s.st.zones.list(Hand, C).is_empty());
}

#[test]
fn empty_piles_and_short_or_empty_libraries_do_not_skip_later_instructions() {
    for (picks, take, keep) in [
        (vec![], 0, false),
        (vec![], 1, true),
        (vec![0], 0, true),
        (vec![0], 1, false),
    ] {
        let (mut s, _) = setup(DIVIDE, 2, &["Island"]);
        s.cast(NAME)
            .pass_all()
            .respond(Response::Pick(picks))
            .respond(Response::Pick(vec![take]));
        assert_eq!(s.find(A, Hand, "Island").is_some(), keep);
        assert_eq!(s.count(|e| matches!(e, Event::Tempted { .. })), 1);
    }
    let (mut s, _) = setup(DIVIDE, 2, &[]);
    s.cast(NAME).pass_all();
    assert_eq!(s.count(|e| matches!(e, Event::Tempted { .. })), 1);
    assert_eq!(s.count(|e| matches!(e, Event::Revealed { .. })), 0);
    assert!(s.st.in_game(A));
}

#[test]
fn an_entry_trigger_can_target_the_separator_before_the_look() {
    let trigger=CHOOSE.replace("Types:Instant\nA:SP$ PeekAndReveal","Types:Creature Bird\nPT:2/3\nT:Mode$ ChangesZone | ValidCard$ Card.Self | Origin$ Any | Destination$ Battlefield | Execute$ Select | TriggerDescription$ Text.\nSVar:Select:DB$ Pump | ValidTgts$ Opponent | SubAbility$ Peek\nSVar:Peek:DB$ PeekAndReveal | Defined$ You")
        .replace("TargetedPlayer | Chooser$ You | ValidTgts$ Opponent","Targeted | Chooser$ You");
    let (mut s, ids) = setup(&trigger, 3, &["Swamp", "Forest"]);
    s.cast(NAME).pass_all();
    assert!(matches!(s.kind(), ChoiceKind::ChooseTargets { .. }));
    s.target_player(B);
    assert!(seen(&s, Seat::Player(B)).is_empty());
    s.pass_all();
    assert_eq!((s.kind(), s.who()), (ChoiceKind::MakeFaceUpPile, B));
    assert!(seen(&s, Seat::Player(C)).is_empty());
    s.respond(Response::Pick(vec![0]));
    assert_eq!(seen(&s, Seat::Spectator), [ids[1]]);
    s.respond(Response::Pick(vec![0]));
    assert!(s.find(A, Hand, "Forest").is_some());
    assert!(s.find(A, Graveyard, "Swamp").is_some());
    assert!(
        !forge_test_blockers(&trigger.replace("DB$ PeekAndReveal", "AB$ PeekAndReveal")).is_empty()
    );
}

#[test]
fn different_roles_visibility_or_destinations_stay_blocked() {
    for bad in [
        DIVIDE.replace("Top_4", "Top_0"),
        DIVIDE.replace("FaceDown$ One", "FaceDown$ Two"),
        DIVIDE.replace("Destination$ Graveyard", "Destination$ Hand"),
        DIVIDE.replace("DB$ RingTemptsYou", "DB$ RingTemptsYou | Defined$ Player"),
        CHOOSE.replace("NoPeek$ True", "NoPeek$ False"),
        CHOOSE.replace("ValidTgts$ Opponent", "ValidTgts$ Player"),
        CHOOSE.replace("Chooser$ You", "Chooser$ Opponent"),
        GIVE.replace("NoReveal$ True", "NoReveal$ False"),
        GIVE.replace("Card.IsRemembered", "Card"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
