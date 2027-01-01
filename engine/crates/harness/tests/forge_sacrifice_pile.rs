//! D-1289. See docs/rules-notes/d1289-sacrifice-pile.md.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    Agent, ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, Primitive, Response, client::Seat,
    player_view, seat_view, step, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const NAME: &str = "Test Keeper of Debts";
const WALKER: &str = "Name:Test Keeper of Debts\nManaCost:3 B\nTypes:Planeswalker Jace\nLoyalty:4\n\
A:AB$ TwoPiles | Cost$ SubCounter<4/LOYALTY> | Planeswalker$ True | Ultimate$ True | ValidTgts$ Player | Separator$ You | ChosenPile$ Chosen | ValidCards$ Permanent | Zone$ Battlefield | SpellDescription$ Text.\n\
SVar:Chosen:DB$ SacrificeAll | ValidCards$ Permanent.IsRemembered\nOracle:Text.";
const STONE: &str = "Name:Test Immovable Rock\nManaCost:1\nTypes:Artifact\n\
S:Mode$ CantSacrifice | ValidCard$ Card.Self | Secondary$ True | Description$ Text.\nOracle:Text.";
const FOX: &str = "Name:Test Silver Fern\nManaCost:2\nTypes:Creature Fox\nPT:2/2\nOracle:";
const EXILE: &str = "Name:Test Pale Gate\nManaCost:2\nTypes:Enchantment\n\
R:Event$ Moved | ActiveZones$ Battlefield | Origin$ Battlefield | Destination$ Graveyard | ValidLKI$ Creature | ReplaceWith$ Out | Description$ Text.\n\
SVar:Out:DB$ ChangeZone | Hidden$ True | Origin$ All | Destination$ Exile | Defined$ ReplacedCard\nOracle:Text.";
const TAKE: &str = "Name:Test Bad Loan\nManaCost:0\nTypes:Instant\nA:SP$ GainControl | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[WALKER, STONE, FOX, EXILE, TAKE], &[]),
        1289,
    );
    for p in [A, B, C] {
        sc.library(p, "Forest", 10);
    }
    sc.turn(A, Step::PrecombatMain);
    let id = sc.card(A, Battlefield, NAME);
    sc.counters(id, CounterKind::LOYALTY, 4);
    sc
}
fn divide(s: &mut Script, p: PlayerId) {
    let text = rules_text(s.st.card_def(s.find(A, Battlefield, NAME).unwrap())).join(" ");
    assert!(
        text.contains("all permanents target player controls")
            && text.contains("pile of their choice"),
        "{text}"
    );
    s.activate(NAME).target_player(p).pay();
    assert!(s.find(A, Graveyard, NAME).is_some());
    s.pass_all();
}
#[test]
fn divide_all_controlled_objects_and_sacrifice_the_eligible_ones_together() {
    let mut sc = scene();
    sc.card(C, Battlefield, "Test Pale Gate");
    let cards = sc.cards(
        B,
        Battlefield,
        &["Test Silver Fern", "Test Immovable Rock", "Island", "Swamp"],
    );
    let mut s = Script::new(sc.build());
    divide(&mut s, B);
    assert_eq!(s.who(), A);
    assert_eq!(s.kind(), ChoiceKind::SeparatePermanents { player: B });
    assert_eq!(s.decision().prim, Primitive::PickN { min: 0, max: 4 });
    assert_eq!(
        s.options(),
        cards
            .iter()
            .map(|&card| OptionDesc::Card { card })
            .collect::<Vec<_>>()
    );
    let hash = s.st.state_hash();
    assert!(step(&mut s.st, Response::Pick(vec![2, 2])).is_err());
    assert_eq!(s.st.state_hash(), hash);
    let mut before = Script::new(load_json(&save_json(&s.st)).unwrap());
    s.respond(Response::Pick(vec![2, 1, 0]));
    before.respond(Response::Pick(vec![0, 1, 2]));
    assert_eq!(s.st.state_hash(), before.st.state_hash());
    assert_eq!((s.who(), s.kind()), (B, ChoiceKind::SacrificePile));
    assert_eq!(
        s.options(),
        &[
            OptionDesc::Pile {
                cards: cards[..3].to_vec()
            },
            OptionDesc::Pile {
                cards: vec![cards[3]]
            }
        ]
    );
    for seat in [
        Seat::Player(A),
        Seat::Player(B),
        Seat::Player(C),
        Seat::Spectator,
        Seat::Everyone,
    ] {
        let v = seat_view(&s.st, seat);
        assert_eq!(v.public_choices, vec![(A, cards[..3].to_vec())]);
        assert!(v.revealed.is_empty());
    }
    let mut copy = Script::new(load_json(&save_json(&s.st)).unwrap());
    let mark = s.events.len();
    for g in [&mut s, &mut copy] {
        g.respond(Response::Pick(vec![0]));
        assert!(g.find(B, Exile, "Test Silver Fern").is_some());
        assert_eq!(
            g.find(B, Battlefield, "Test Immovable Rock"),
            Some(cards[1])
        );
        assert!(g.find(B, Graveyard, "Island").is_some());
        assert_eq!(g.find(B, Battlefield, "Swamp"), Some(cards[3]));
        assert!(seat_view(&g.st, Seat::Spectator).public_choices.is_empty());
    }
    assert_eq!(
        s.count(|e| matches!(e, Event::Sacrificed { player: B, .. })),
        2
    );
    assert_eq!(s.st.state_hash(), copy.st.state_hash());
    assert_eq!(&s.events[mark..], copy.events);
}
#[test]
fn either_pile_can_be_empty_and_the_only_target_can_be_self() {
    for all in [true, false] {
        let mut sc = scene();
        let land = sc.card(A, Battlefield, "Forest");
        let mut s = Script::new(sc.build());
        divide(&mut s, A);
        assert_eq!(s.options(), &[OptionDesc::Card { card: land }]);
        let mut bot = ai::HeuristicAgent::new(1, s.st.catalog.clone());
        assert_eq!(
            bot.decide(&player_view(&s.st, A), s.decision()),
            Response::Pick(vec![])
        );
        s.respond(Response::Pick(if all { vec![0] } else { vec![] }));
        let choice = bot.decide(&player_view(&s.st, A), s.decision());
        assert_eq!(choice, Response::Pick(vec![usize::from(all)]));
        s.respond(choice);
        assert_eq!(s.find(A, Battlefield, "Forest"), Some(land));
    }
    let mut s = Script::new(scene().build());
    divide(&mut s, B);
    assert_eq!(s.kind(), ChoiceKind::Priority);
    assert!(s.st.stack.is_empty());
}
#[test]
fn sacrifice_is_by_the_controller_and_the_graveyard_is_the_owners() {
    let mut sc = scene();
    let fox = sc.card(C, Battlefield, "Test Silver Fern");
    sc.card(B, Hand, "Test Bad Loan");
    let mut s = Script::new(sc.build());
    s.pass()
        .cast("Test Bad Loan")
        .target_object(fox)
        .pay()
        .pass_all();
    divide(&mut s, B);
    assert_eq!(s.options(), &[OptionDesc::Card { card: fox }]);
    s.respond(Response::Pick(vec![]))
        .respond(Response::Pick(vec![1]));
    let grave = s.find(C, Graveyard, "Test Silver Fern").unwrap();
    assert_ne!(grave, fox);
    assert_eq!(
        s.count(|e| matches!(e,Event::Sacrificed{player:B,object} if *object==grave)),
        1
    );
}
#[test]
fn other_players_filters_and_destinations_fail_closed() {
    for (old, new) in [
        ("Separator$ You", "Separator$ Targeted"),
        ("Zone$ Battlefield", "Zone$ Graveyard"),
        ("ValidTgts$ Player", "ValidTgts$ Opponent"),
        ("Permanent.IsRemembered", "Creature.IsRemembered"),
        ("DB$ SacrificeAll", "DB$ DestroyAll"),
    ] {
        let bad = WALKER.replace(old, new);
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
