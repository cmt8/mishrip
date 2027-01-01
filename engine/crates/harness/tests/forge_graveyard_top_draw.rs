//! D-2489. CR 115.3, 121.1, 401.4 and 608.2b-c.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, Primitive, Response, client::Seat,
    player_view, seat_view, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const CALL: &str = "Name:Test Gale Call\nManaCost:0\nTypes:Instant\n\
A:SP$ ChangeZone | Origin$ Graveyard | Destination$ Library | TargetMin$ 0 | TargetMax$ N | ValidTgts$ Creature.YouCtrl | SubAbility$ Study | SpellDescription$ Text.\n\
SVar:Study:DB$ Draw\nSVar:N:Count$ValidGraveyard Creature.YouOwn\nOracle:Text.";
const FOX: &str = "Name:Test Gale Fox\nManaCost:1\nTypes:Creature Fox\nPT:1/1\nOracle:";
const BAT: &str = "Name:Test Gale Bat\nManaCost:2\nTypes:Creature Bat\nPT:2/2\nOracle:";
const SWEEP: &str = "Name:Test Gale Wind\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Graveyard | Destination$ Exile | ValidTgts$ Card | SpellDescription$ Text.\nOracle:Text.";

fn scene(card: &str) -> Script {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[card, FOX, BAT, SWEEP], &[]),
        2489,
    );
    sc.turn(A, Step::PostcombatMain);
    for p in [A, B] {
        sc.library(p, "Island", 8);
    }
    sc.cards(A, Hand, &["Test Gale Call", "Test Gale Wind"]);
    sc.cards(
        A,
        Graveyard,
        &["Test Gale Fox", "Test Gale Bat", "Mountain"],
    );
    sc.card(B, Graveyard, "Test Gale Fox");
    let mut s = Script::new(sc.build());
    let words = rules_text(s.st.card_def(s.find(A, Hand, "Test Gale Call").unwrap())).join(" ");
    assert!(
        words.contains("any number of target creature cards from your graveyard")
            && words.contains("in any order"),
        "{words}"
    );
    s.cast("Test Gale Call");
    assert_eq!(s.decision().prim, Primitive::PickN { min: 0, max: 2 });
    s
}

#[test]
fn order_is_private_and_the_top_card_is_drawn_after_the_order_is_chosen() {
    for text in [CALL.to_string(), CALL.replace("YouCtrl", "YouOwn")] {
        let mut s = scene(&text);
        assert!(s.decision().validate(&Response::Pick(vec![0, 0])).is_err());
        s.respond(Response::Pick(vec![0, 1])).pass_all();
        assert_eq!((s.kind(), s.who()), (ChoiceKind::OrderAtDepth, A));
        assert!(player_view(&s.st, B).decision.is_none());
        assert!(seat_view(&s.st, Seat::Spectator).decision.is_none());
        let fox = s.find(A, Library, "Test Gale Fox").unwrap();
        let bat = s.find(A, Library, "Test Gale Bat").unwrap();
        assert_eq!(
            s.options(),
            [fox, bat].map(|card| OptionDesc::Card { card })
        );
        let mut copy = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut copy] {
            g.respond(Response::Order(vec![1, 0]));
            assert!(g.find(A, Hand, "Test Gale Bat").is_some());
            assert_eq!(g.st.zones.libraries[A.index()].last(), Some(&fox));
            assert_eq!(g.st.player(A).drawn_this_turn, 1);
            assert!(g.find(B, Graveyard, "Test Gale Fox").is_some());
            assert_eq!(g.count(|e| matches!(e, Event::Shuffled { .. })), 0);
        }
        assert_eq!(s.st.state_hash(), copy.st.state_hash());
    }
}

#[test]
fn no_chosen_target_is_different_from_losing_every_target() {
    for n in 0..=2 {
        let mut s = scene(CALL);
        let card = s.find(A, Graveyard, "Test Gale Fox").unwrap();
        s.respond(Response::Pick((0..n).collect()));
        if n > 0 {
            s.cast("Test Gale Wind").target_object(card).pass_all();
        }
        s.pass_all();
        assert_eq!(s.st.player(A).drawn_this_turn, u32::from(n != 1));
        assert_eq!(s.find(A, Hand, "Island").is_some(), n == 0);
        assert_eq!(s.find(A, Hand, "Test Gale Bat").is_some(), n == 2);
        assert_eq!(
            s.count(|e| matches!(e, Event::Fizzled { .. })),
            usize::from(n == 1)
        );
    }
}

#[test]
fn another_graveyard_and_different_limits_are_not_equivalent() {
    for bad in [
        CALL.replace("Creature.YouOwn", "Card.YouOwn"),
        CALL.replace("Creature.YouCtrl", "Creature.OppCtrl"),
        CALL.replace(
            "Destination$ Library",
            "Destination$ Library | LibraryPosition$ -1",
        ),
        CALL.replace("TargetMin$ 0", "TargetMin$ 1"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

#[test]
fn delayed_draw_waits_for_the_next_players_upkeep() {
    let delayed=CALL.replace("SVar:Study:DB$ Draw","SVar:Study:DB$ DelayedTrigger | NextTurn$ True | Mode$ Phase | Phase$ Upkeep | ValidPlayer$ Player | Execute$ Benefit | TriggerDescription$ Text.\nSVar:Benefit:DB$ Draw | Defined$ You");
    let mut s = scene(&delayed);
    s.respond(Response::Pick(vec![0])).pass_all();
    assert_eq!(s.st.delayed.len(), 1);
    assert_eq!(s.st.player(A).drawn_this_turn, 0);
    for _ in 0..40 {
        if s.st.turn.active == B && s.st.turn.step == Step::Upkeep && !s.st.stack.is_empty() {
            break;
        }
        s.pass();
    }
    assert_eq!((s.st.turn.active, s.st.turn.step), (B, Step::Upkeep));
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all();
    assert!(s.find(A, Hand, "Test Gale Fox").is_some());
    assert_eq!(s.st.player(A).drawn_this_turn, 1);
}
