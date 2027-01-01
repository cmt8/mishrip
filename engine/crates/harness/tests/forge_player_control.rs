//! D-671. See docs/rules-notes/d671-player-control.md.
mod knowledge;
use engine_core::{
    ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, Primitive, Response,
    client::{EventView, HIDDEN, Seat},
    player_view, seat_view,
    testing::Scenario,
    turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const TAKE: &str = "Name:Test Steer
ManaCost:0
Types:Instant
A:SP$ ControlPlayer | ValidTgts$ Player | SpellDescription$ Text.
Oracle:Text.";
const WATCH: &str = "Name:Test Watch
ManaCost:2
Types:Artifact
A:AB$ ControlPlayer | ValidTgts$ Player | Cost$ T Sac<1/CARDNAME> | SpellDescription$ Text.
Oracle:Text.";
const LOAN:&str="Name:Test Borrower
ManaCost:0
Types:Creature Drake
PT:1/2
T:Mode$ SpellCast | ValidCard$ Card.Self | Execute$ Take | TriggerDescription$ Text.
SVar:Take:DB$ ControlPlayer | ValidTgts$ Opponent | SubAbility$ Delay
SVar:Delay:DB$ DelayedTrigger | Mode$ Phase | Phase$ Cleanup | Static$ True | Execute$ Give | RememberObjects$ Targeted | DelayedTriggerDefinedPlayer$ Targeted
SVar:Give:DB$ AddTurn | Defined$ DelayTriggerRemembered | NumTurns$ 1
Oracle:Text.";
const TURN: &str = "Name:Test Sunrise
ManaCost:0
Types:Instant
A:SP$ AddTurn | NumTurns$ 1 | ValidTgts$ Player | SpellDescription$ Text.
Oracle:Text.";
const SKIP:&str="Name:Test Stillness
ManaCost:1
Types:Artifact
R:Event$ BeginTurn | ActiveZones$ Battlefield | ValidPlayer$ Opponent | ExtraTurn$ True | Skip$ True | Description$ Text.
Oracle:Text.";
const FOOD: &str = "Name:Test Fruit
ManaCost:G
Types:Instant
A:SP$ GainLife | LifeAmount$ 4 | SpellDescription$ Text.
Oracle:Text.";
const SCRY: &str = "Name:Test Vision
ManaCost:0
Types:Instant
A:SP$ Scry | ScryNum$ 2 | SpellDescription$ Text.
Oracle:Text.";
const LOSE: &str = "Name:Test Depart
ManaCost:0
Types:Instant
A:SP$ LosesGame | Defined$ You | SpellDescription$ Text.
Oracle:Text.";
fn setup() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(
            &[TAKE, WATCH, LOAN, TURN, SKIP, FOOD, SCRY, LOSE, GLANCE],
            &[],
        ),
        671,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B, C] {
        sc.library(p, "Forest", 12);
    }
    sc
}
fn next(s: &mut Script, p: PlayerId) {
    let number = s.st.turn.turn_number;
    for _ in 0..160 {
        if s.st.turn.turn_number != number {
            assert_eq!(s.st.turn.active, p);
            return;
        }
        match s.kind() {
            ChoiceKind::DeclareAttackers | ChoiceKind::DeclareBlockers => {
                s.respond(Response::Pick(vec![]));
            }
            ChoiceKind::Priority => {
                s.pass();
            }
            _ => panic!("unexpected {:?}", s.decision()),
        }
    }
    panic!("turn did not end");
}
#[test]
fn cr_724_3_ability_source_can_leave_and_the_active_player_spends_only_their_own_mana() {
    let mut sc = setup();
    let source = sc.card(A, Battlefield, "Test Watch");
    let mine = sc.card(A, Battlefield, "Forest");
    let theirs = sc.card(B, Battlefield, "Forest");
    let own_hand = sc.card(A, Hand, "Test Vision");
    let target = sc.card(B, Hand, "Test Fruit");
    let mut s = Script::new(sc.build());
    s.activate("Test Watch").target_player(B).pay().pass_all();
    assert!(!s.st.objects.contains_key(&source));
    assert_eq!(s.st.turn.next_control[0].player, B);
    assert!(player_view(&s.st, A).players[1].hand.is_none());
    next(&mut s, B);
    assert_eq!(s.who(), A);
    assert_eq!(s.st.turn.deciding_for, Some(B));
    assert_eq!(s.st.turn.active, B);
    let view = player_view(&s.st, A);
    assert_eq!(view.turn_controller, Some(A));
    assert_eq!(view.hand[0].id, own_hand);
    assert_eq!(view.acting_hand()[0].id, target);
    assert_eq!(view.players[1].hand.as_ref().unwrap()[0].id, target);
    assert_eq!(view.decision.as_ref(), s.next.as_ref());
    assert!(
        !s.options()
            .contains(&OptionDesc::CastSpell { card: own_hand })
    );
    assert_eq!(player_view(&s.st, B).hand[0].id, target);
    for seat in [Seat::Player(B), Seat::Player(C), Seat::Spectator] {
        let v = seat_view(&s.st, seat);
        assert!(v.decision.is_none());
        assert!(v.players.iter().all(|p| p.hand.is_none()));
        assert_eq!(v.waiting, Some((A, ChoiceKind::Priority)));
    }
    let mut loaded = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut loaded] {
        g.cast("Test Fruit").pay();
        assert!(g.st.object(theirs).tapped);
        assert!(!g.st.object(mine).tapped);
        assert_eq!(g.st.stack.last().unwrap().controller, B);
        g.pass_all();
        assert_eq!(g.st.player(B).life, 44);
        assert_eq!(g.st.player(A).life, 40);
        g.pass();
        assert_eq!(g.who(), C);
        assert_eq!(g.st.turn.deciding_for, None);
        assert_eq!(
            player_view(&g.st, A).players[1]
                .hand
                .as_ref()
                .unwrap()
                .len(),
            0
        );
        g.pass();
        assert_eq!(g.who(), A);
        assert_eq!(g.st.turn.deciding_for, None);
        assert!(
            g.options()
                .contains(&OptionDesc::CastSpell { card: own_hand })
        );
        next(g, C);
        assert_eq!(g.st.turn.controller, None);
        assert!(player_view(&g.st, A).players[1].hand.is_none());
    }
    assert_eq!(s.st.state_hash(), loaded.st.state_hash());
    assert_eq!(s.st.log_hash, loaded.st.log_hash);
}
#[test]
fn cr_724_4_private_looks_go_to_both_seats_but_the_choice_only_to_the_controller() {
    let mut sc = setup();
    sc.card(A, Hand, "Test Steer");
    let secret = sc.card(B, Hand, "Test Vision");
    let library = sc.cards(B, Library, &["Plains", "Swamp"]);
    let st = sc.build();
    let initial = st.clone();
    let mut watchers = [
        Seat::Player(A),
        Seat::Player(B),
        Seat::Player(C),
        Seat::Spectator,
    ]
    .map(|seat| EventView::new(&st, seat));
    let mut s = Script::new(st);
    s.cast("Test Steer").target_player(B).pay().pass_all();
    next(&mut s, B);
    let mut resumed = EventView::new(&s.st, Seat::Player(A));
    let start = s.events.len();
    s.cast("Test Vision").pay().pass_all();
    assert_eq!(s.who(), A);
    assert!(matches!(s.decision().prim, Primitive::PickN { .. }));
    for (i, watch) in watchers.iter_mut().enumerate() {
        let v = seat_view(&s.st, watch.seat());
        let mut model = knowledge::Model::new(&initial, watch.seat());
        let mut stream = EventView::new(&initial, watch.seat());
        for event in &s.events {
            model.check(event, &stream.redact(std::slice::from_ref(event)));
        }
        model.check_view(&s.st, &v);
        assert_eq!(v.decision.is_some(), i == 0);
        assert_eq!(v.revealed.len(), if i < 2 { 2 } else { 0 });
        let first = watch.redact(&s.events[..start]);
        if i == 0 {
            assert!(
                first
                    .iter()
                    .any(|e| matches!(e,Event::Identified{object,..} if *object==secret))
            );
        }
        let seen = watch.redact(&s.events[start..]);
        if i == 0 {
            assert_eq!(seen, resumed.redact(&s.events[start..]));
        }
        assert!(seen.contains(&Event::LookedAtLibrary {
            player: B,
            count: 2
        }));
        assert!(v.revealed.iter().all(|card| library.contains(&card.id)));
    }
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.respond(Response::Pick(vec![]));
        assert_eq!((g.kind(), g.who()), (ChoiceKind::ScryOrder, A));
        g.respond(Response::Order(vec![1, 0]));
        next(g, C);
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
#[test]
fn cr_724_1a_control_is_overwritten_but_extra_turns_accumulate() {
    let mut sc = setup();
    sc.cards(A, Hand, &["Test Borrower", "Test Borrower", "Test Steer"]);
    sc.card(C, Hand, "Test Steer");
    let mut s = Script::new(sc.build());
    for _ in 0..2 {
        s.cast("Test Borrower")
            .pay()
            .target_player(B)
            .pass_all()
            .pass_all();
    }
    s.pass()
        .pass()
        .cast("Test Steer")
        .target_player(B)
        .pay()
        .pass_all();
    assert_eq!(s.st.turn.next_control.len(), 1);
    assert_eq!(s.st.turn.next_control[0].extra, 2);
    next(&mut s, B);
    assert_eq!(s.st.turn.controller, Some(C));
    assert_eq!(s.who(), C);
    for _ in 0..2 {
        next(&mut s, B);
        assert_eq!(s.who(), B);
        assert_eq!(s.st.turn.controller, None);
    }
    next(&mut s, C);
}
#[test]
fn cr_724_1b_skipping_an_extra_turn_does_not_consume_control() {
    for skip in [false, true] {
        let mut sc = setup();
        if skip {
            sc.card(A, Battlefield, "Test Stillness");
        }
        sc.cards(A, Hand, &["Test Steer", "Test Sunrise"]);
        let mut s = Script::new(sc.build());
        s.cast("Test Steer").target_player(C).pay().pass_all();
        s.cast("Test Sunrise").target_player(C).pay().pass_all();
        if skip {
            next(&mut s, B);
            assert_eq!(s.st.turn.next_control.len(), 1);
            assert_eq!(s.who(), B);
        }
        next(&mut s, C);
        assert_eq!(s.who(), A);
        assert_eq!(s.st.turn.controller, Some(A));
        assert!(s.st.turn.next_control.is_empty());
        next(&mut s, if skip { A } else { B });
        assert_eq!(s.st.turn.controller, None);
    }
}
#[test]
fn cr_724_9_and_800_4b_self_control_and_departure_do_not_steal_a_decision() {
    for leave in [false, true] {
        let mut sc = setup();
        sc.card(A, Hand, "Test Steer");
        sc.card(
            if leave { A } else { B },
            Hand,
            if leave { "Test Depart" } else { "Test Steer" },
        );
        let mut s = Script::new(sc.build());
        s.cast("Test Steer").target_player(B).pay().pass_all();
        if leave {
            s.cast("Test Depart").pay().pass_all();
        } else {
            s.pass()
                .cast("Test Steer")
                .target_player(B)
                .pay()
                .pass_all();
        }
        next(&mut s, B);
        assert_eq!(s.who(), B);
        assert_eq!(s.st.turn.controller, None);
    }
}
#[test]
fn unsupported_controllers_combat_windows_or_bonus_turns_fail_closed() {
    for bad in [
        TAKE.replace(
            "ValidTgts$ Player",
            "ValidTgts$ Player | Controller$ Opponent",
        ),
        TAKE.replace("ValidTgts$ Player", "ValidTgts$ Player | Combat$ Second"),
        LOAN.replace("NumTurns$ 1", "NumTurns$ 2"),
        LOAN.replace("Phase$ Cleanup", "Phase$ Upkeep"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
const GLANCE:&str="Name:Test Sight
ManaCost:0
Types:Instant
A:SP$ Discard | ValidTgts$ Player | Mode$ LookYouChoose | DiscardValid$ Card.nonLand | NumCards$ 1 | SpellDescription$ Text.
Oracle:Look at target player's hand and choose a nonland card from it. That player discards that card.";
#[test]
fn cr_724_4_a_private_look_is_redacted_per_seat_and_ends_before_the_next_turn() {
    let mut sc = setup();
    sc.card(A, Hand, "Test Steer");
    sc.card(B, Hand, "Test Sight");
    let hand = sc.cards(C, Hand, &["Forest", "Island"]);
    let st = sc.build();
    let mut views =
        [Seat::Player(A), Seat::Player(B), Seat::Spectator].map(|seat| EventView::new(&st, seat));
    let mut s = Script::new(st);
    s.cast("Test Steer").target_player(B).pay().pass_all();
    next(&mut s, B);
    s.cast("Test Sight").target_player(C).pay().pass_all();
    assert_eq!(s.kind(), ChoiceKind::DiscardFor { player: C });
    assert_eq!(s.who(), A);
    for (i, view) in views.iter_mut().enumerate() {
        let events = view.redact(&s.events);
        let seen = events
            .iter()
            .find_map(|e| {
                if let Event::LookedAt { player: B, cards } = e {
                    Some(cards)
                } else {
                    None
                }
            })
            .unwrap();
        if i < 2 {
            assert_eq!(seen, &hand);
        } else {
            assert_eq!(seen, &[HIDDEN, HIDDEN]);
        }
    }
    let start = s.events.len();
    s.respond(Response::Pick(vec![]));
    next(&mut s, C);
    views[0].redact(&s.events[start..]);
    assert_eq!(views[0], EventView::new(&s.st, Seat::Player(A)));
}
