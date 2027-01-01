//! D-2247. See docs/rules-notes/d2247-face-down-exile-piles.md.
use ai::HeuristicAgent;
use card_model::{FaceDown, describe::rules_text};
use engine_core::{
    Agent, ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, Response,
    client::{EventView, Seat},
    player_view, seat_view,
    testing::Scenario,
    turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const NAME: &str = "Test Snow Bargain";
const SPELL: &str = "Name:Test Snow Bargain\nManaCost:0\nTypes:Instant\n\
A:SP$ Dig | DigNum$ 2 | ChangeNum$ All | DestinationZone$ Exile | RememberChanged$ True | ExileFaceDown$ True | SubAbility$ More | SpellDescription$ Text.\n\
SVar:More:DB$ Dig | DigNum$ 3 | ChangeNum$ All | DestinationZone$ Exile | Imprint$ True | ExileFaceDown$ True | SubAbility$ Turn\n\
SVar:Turn:DB$ TwoPiles | Zone$ Exile | DefinedPiles$ Remembered,Imprinted | ChosenPile$ Show | SubAbility$ Other | KeepRemembered$ True\n\
SVar:Show:DB$ SetState | Defined$ Remembered | Mode$ TurnFaceUp\n\
SVar:Other:DB$ TwoPiles | Zone$ Exile | DefinedPiles$ Remembered,Imprinted | Chooser$ Opponent | ChosenPile$ Keep | UnchosenPile$ Drop | SubAbility$ Loss\n\
SVar:Keep:DB$ ChangeZone | Defined$ Remembered | Origin$ Exile | Destination$ Hand\n\
SVar:Drop:DB$ ChangeZone | Defined$ Remembered | Origin$ Exile | Destination$ Graveyard\n\
SVar:Loss:DB$ LoseLife | LifeAmount$ 4 | SubAbility$ Clear\n\
SVar:Clear:DB$ Cleanup | ClearImprinted$ True\nOracle:Text.";

fn setup(players: u8, cards: &[&str]) -> Script {
    let mut sc = Scenario::new(
        GameConfig::commander(players),
        forge_test_catalog(&[SPELL], &[]),
        2247,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in 1..players {
        sc.library(PlayerId(p), "Mountain", 6);
    }
    sc.cards(A, Library, cards);
    let source = sc.card(A, Hand, NAME);
    let s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(source)).join(" ");
    assert!(
        text.contains("face down") && text.contains("pile") && text.contains("4 life"),
        "{text}"
    );
    s
}
fn check_bot(s: &Script) {
    let mut agent = HeuristicAgent::new(2247, s.st.catalog.clone());
    let response = agent.decide(&player_view(&s.st, s.who()), s.decision());
    assert!(s.decision().validate(&response).is_ok(), "{response:?}");
}

#[test]
fn exile_both_groups_before_the_private_choice_and_reveal_only_a_complete_pile() {
    let mut streams = Vec::new();
    let mut views = Vec::new();
    for secret in ["Mountain", "Forest"] {
        let mut s = setup(3, &["Swamp", secret, secret, secret, "Plains", "Island"]);
        let start = s.st.clone();
        s.cast(NAME).pass_all();
        assert_eq!((s.kind(), s.who()), (ChoiceKind::MakeFaceUpPile, A));
        assert_eq!(s.st.zones.list(Library, A).len(), 1);
        let v = player_view(&s.st, A);
        assert_eq!(v.exile.len(), 5);
        assert!(
            v.exile
                .iter()
                .all(|o| o.underneath.is_some() && o.face_down == Some(FaceDown::Exiled))
        );
        for seat in [Seat::Player(B), Seat::Player(C), Seat::Spectator] {
            let view = seat_view(&s.st, seat);
            assert!(view.decision.is_none());
            assert!(view.exile.iter().all(|o| o.underneath.is_none()));
            assert!(view.revealed.is_empty());
        }
        let [
            OptionDesc::Pile { cards: first },
            OptionDesc::Pile { cards: second },
        ] = s.options()
        else {
            panic!("{:?}", s.options())
        };
        assert_eq!(first.len(), 2);
        assert_eq!(second.len(), 3);
        let visible_name = |id| {
            let card = v
                .exile
                .iter()
                .find(|o| o.id == id)
                .unwrap()
                .underneath
                .unwrap();
            s.st.catalog.get(card).name.as_str()
        };
        assert!(
            first
                .iter()
                .all(|&id| matches!(visible_name(id), "Plains" | "Island"))
        );
        assert!(second.iter().all(|&id| visible_name(id) == secret));
        assert!(harness::text::decision_prompt(&v, s.decision()).contains("one pile"));
        let first = first.clone();
        check_bot(&s);
        assert!(s.decision().validate(&Response::Pick(vec![0, 1])).is_err());
        s.respond(Response::Pick(vec![0]));
        assert_eq!((s.kind(), s.who()), (ChoiceKind::ChoosePlayer, A));
        assert_eq!(s.count(|e| matches!(e, Event::TargetsChosen { .. })), 0);
        let v = seat_view(&s.st, Seat::Spectator);
        assert_eq!(v.exile.iter().filter(|o| o.face_down.is_none()).count(), 2);
        assert!(v.exile.iter().all(|o| o.underneath.is_none()));
        s.pick("third player", |_, o| {
            *o == OptionDesc::Player { player: C }
        });
        assert_eq!(
            (s.kind(), s.who()),
            (ChoiceKind::ChoosePileForHand { recipient: A }, C)
        );
        assert_eq!(
            s.options(),
            [
                OptionDesc::Pile { cards: first },
                OptionDesc::FaceDownPile { count: 3 }
            ]
        );
        check_bot(&s);
        views.push(player_view(&s.st, C));
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        let offset = s.events.len();
        for g in [&mut s, &mut saved] {
            g.respond(Response::Pick(vec![1]));
            assert_eq!((g.kind(), g.who()), (ChoiceKind::OrderGraveyard, A));
            assert_eq!(g.st.player(A).life, 40);
            g.respond(Response::Order(vec![1, 0]))
                .keep_graveyard_order();
            assert_eq!(g.st.player(A).life, 36);
            assert_eq!(g.count(|e| matches!(e, Event::Drew { .. })), 0);
            assert!(g.st.zones.exile.is_empty());
            assert_eq!(g.st.zones.list(Hand, A).len(), 3);
            assert!(
                g.st.zones
                    .list(Hand, A)
                    .iter()
                    .all(|id| g.name(*id) == secret)
            );
            assert!(g.find(A, Graveyard, "Island").is_some());
            assert!(g.find(A, Graveyard, "Plains").is_some());
        }
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
        assert_eq!(&s.events[offset..], saved.events);
        streams.push(EventView::new(&start, Seat::Spectator).redact(&s.events));
    }
    assert_eq!(views[0], views[1]);
    assert_eq!(streams[0], streams[1]);
}

#[test]
fn a_short_library_still_allows_turning_up_and_choosing_the_empty_pile() {
    for size in 0..=4 {
        for pick in 0..=1 {
            let mut s = setup(2, &vec!["Forest"; size]);
            s.cast(NAME).pass_all();
            assert_eq!((s.kind(), s.who()), (ChoiceKind::MakeFaceUpPile, A));
            let mut s = Script::new(load_json(&save_json(&s.st)).unwrap());
            s.respond(Response::Pick(vec![1]));
            assert_eq!(
                (s.kind(), s.who()),
                (ChoiceKind::ChoosePileForHand { recipient: A }, B)
            );
            let visible = size.saturating_sub(2);
            let hidden = size.min(2);
            assert!(
                matches!(s.options(),[OptionDesc::Pile{cards},OptionDesc::FaceDownPile{count}] if cards.len()==visible&& *count==hidden)
            );
            s.respond(Response::Pick(vec![pick])).keep_graveyard_order();
            let draw = if pick == 0 { visible } else { hidden };
            assert_eq!(s.st.zones.list(Hand, A).len(), draw);
            assert_eq!(s.st.zones.list(Graveyard, A).len(), size - draw + 1);
            assert!(s.st.zones.exile.is_empty());
            assert_eq!(s.st.player(A).life, 36);
        }
    }
}

#[test]
fn pile_membership_timing_and_destinations_must_be_exact() {
    for bad in [
        SPELL.replace("DigNum$ 2", "DigNum$ 0"),
        SPELL.replace("DigNum$ 3", "DigNum$ X"),
        SPELL.replace("Imprint$ True", "RememberChanged$ True"),
        SPELL.replace("ExileFaceDown$ True", "ExileFaceDown$ False"),
        SPELL.replace("Remembered,Imprinted", "Imprinted,Remembered"),
        SPELL.replace("TurnFaceUp", "TurnFaceDown"),
        SPELL.replace("Chooser$ Opponent", "Chooser$ You"),
        SPELL.replace("Destination$ Hand", "Destination$ Library"),
        SPELL.replace("LifeAmount$ 4", "LifeAmount$ X"),
        SPELL.replace(
            "ClearImprinted$ True",
            "ClearImprinted$ True | FutureConstraint$ True",
        ),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
