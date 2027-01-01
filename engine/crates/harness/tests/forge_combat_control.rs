//! D-2605. See docs/rules-notes/d2605-combat-control.md.
mod knowledge;
use card_model::{OptionalCostKind::Waterbend, describe::rules_text};
use engine_core::{
    ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, Response,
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
const TIDE:&str="Name:Test Lead Tide
ManaCost:0
Types:Sorcery
S:Mode$ OptionalCost | EffectZone$ All | ValidCard$ Card.Self | ValidSA$ Spell | Cost$ Waterbend<2>
A:SP$ ControlPlayer | ValidTgts$ Opponent | Condition$ OptionalCost | ConditionOptionalPaid$ False | Combat$ True | SubAbility$ Longer | SpellDescription$ Text.
SVar:Longer:DB$ ControlPlayer | Defined$ Targeted | Condition$ OptionalCost | ConditionOptionalPaid$ True | SubAbility$ Leave
SVar:Leave:DB$ ChangeZone | Defined$ Self | Origin$ Stack | Destination$ Exile
Oracle:Text.";
const FLOOD:&str="Name:Test Frost Shower
ManaCost:0
Types:Sorcery
S:Mode$ OptionalCost | EffectZone$ All | ValidCard$ Card.Self | ValidSA$ Spell | Cost$ Waterbend<2>
A:SP$ PumpAll | ValidCards$ Creature | NumAtt$ -1 | NumDef$ -1 | IsCurse$ True | SubAbility$ Watch | SpellDescription$ Text.
SVar:Watch:DB$ Effect | Triggers$ Fall | Condition$ OptionalCost | ConditionOptionalPaid$ True
SVar:Fall:Mode$ ChangesZone | Origin$ Battlefield | Destination$ Graveyard | ValidCard$ Creature | Execute$ Reward
SVar:Reward:DB$ GainLife | LifeAmount$ 2
Oracle:Text.";
const TURN: &str = "Name:Test Turn Lead
ManaCost:0
Types:Instant
A:SP$ ControlPlayer | ValidTgts$ Player | SpellDescription$ Text.
Oracle:Text.";
const COMBAT: &str = "Name:Test Combat Lead
ManaCost:0
Types:Instant
A:SP$ ControlPlayer | ValidTgts$ Player | Combat$ True | SpellDescription$ Text.
Oracle:Text.";
const COPY: &str = "Name:Test Tide Echo
ManaCost:0
Types:Instant
A:SP$ CopySpellAbility | ValidTgts$ Instant,Sorcery | TargetType$ Spell | SpellDescription$ Text.
Oracle:Text.";
const FOX: &str = "Name:Test Small Fox
ManaCost:1
Types:Creature Fox
PT:2/1
Oracle:Text.";
const DRAW: &str = "Name:Test Ice Page
ManaCost:0
Types:Instant
A:SP$ Draw | NumCards$ 1 | SpellDescription$ Text.
Oracle:Text.";
const EXIT: &str = "Name:Test Exit
ManaCost:0
Types:Instant
A:SP$ LosesGame | Defined$ You | SpellDescription$ Text.
Oracle:Text.";
const PAIR:&str="Name:Test March Twice
ManaCost:0
Types:Instant
A:SP$ AddPhase | ExtraPhase$ Combat | FollowedBy$ Main2 | ConditionPhases$ Main1,Main2 | SpellDescription$ Text.
Oracle:Text.";

fn setup(extra: &[&str]) -> Scenario {
    let mut scripts = vec![TIDE, FLOOD, TURN, COMBAT, COPY, FOX, DRAW, EXIT, PAIR];
    scripts.extend_from_slice(extra);
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&scripts, &[]),
        2605,
    );
    for p in [A, B, C] {
        sc.library(p, "Forest", 15);
    }
    sc.turn(A, Step::PrecombatMain);
    sc.cards(A, Battlefield, &["Island", "Island"]);
    sc
}

fn until(s: &mut Script, p: PlayerId, step: Step) {
    for _ in 0..220 {
        if (s.st.turn.active, s.st.turn.step, s.kind()) == (p, step, ChoiceKind::Priority) {
            return;
        }
        match s.kind() {
            ChoiceKind::Priority => {
                s.pass();
            }
            ChoiceKind::DeclareAttackers | ChoiceKind::DeclareBlockers => {
                s.respond(Response::Pick(vec![]));
            }
            _ => panic!("unexpected {:?}", s.decision()),
        }
    }
    panic!("missed {p:?} {step:?}")
}

fn choose(s: &mut Script, paid: bool) {
    assert_eq!(s.kind(), ChoiceKind::PayOptionalCost(Waterbend));
    s.pick("extra", |_, o| {
        if paid {
            matches!(o,OptionDesc::PayCost{cost} if cost.waterbend)
        } else {
            matches!(o, OptionDesc::Decline)
        }
    });
}

#[test]
fn control_includes_declaration_and_last_priority_with_visibility_confined_to_combat() {
    let mut sc = setup(&[]);
    let source = sc.card(A, Hand, "Test Lead Tide");
    sc.card(B, Battlefield, "Test Small Fox");
    let hand = sc.cards(B, Hand, &["Test Ice Page", "Test Ice Page"]);
    let initial = sc.build();
    fn check_wire(st: &engine_core::GameState, present: bool) {
        for seat in [Seat::Player(A), Seat::Player(B), Seat::Spectator] {
            let view = seat_view(st, seat);
            let encoded = serde_json::to_value(&view).unwrap();
            assert_eq!(encoded.get("combat_control").is_some(), present);
            let decoded: engine_core::PlayerView = serde_json::from_value(encoded).unwrap();
            assert_eq!(decoded.combat_control, st.turn.combat_control);
            assert_eq!(decoded, view);
        }
    }
    check_wire(&initial, false);
    let text = rules_text(initial.card_def(source)).join(" ");
    assert!(
        text.contains("next combat phase") && text.contains("if the waterbend cost was paid"),
        "{text}"
    );
    let mut s = Script::new(initial.clone());
    s.cast("Test Lead Tide");
    choose(&mut s, false);
    s.target_player(B).pay().pass_all();
    assert!(s.find(A, Exile, "Test Lead Tide").is_some());
    assert!(s.st.turn.next_control.is_empty());
    assert_eq!(s.st.turn.combat_control.pending[0].player, B);
    check_wire(&s.st, true);
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        until(g, B, Step::PrecombatMain);
        assert_eq!(g.who(), B);
        assert!(player_view(&g.st, A).players[1].hand.is_none());
        g.pass_all();
        assert_eq!(
            (g.st.turn.step, g.who(), g.st.turn.deciding_for),
            (Step::BeginningOfCombat, A, Some(B))
        );
        check_wire(&g.st, true);
        let view = player_view(&g.st, A);
        assert_eq!(view.turn_controller, Some(A));
        assert_eq!(view.acting_hand()[0].id, hand[0]);
        assert_eq!(player_view(&g.st, B).hand[0].id, hand[0]);
        for seat in [Seat::Player(B), Seat::Player(C), Seat::Spectator] {
            let view = seat_view(&g.st, seat);
            assert!(view.decision.is_none() && view.players[1].hand.is_none());
        }
        g.cast("Test Ice Page").pay().pass_all().pass_all();
        assert_eq!((g.kind(), g.who()), (ChoiceKind::DeclareAttackers, A));
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
    let mut restored = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut restored] {
        g.respond(Response::Pick(vec![]));
        until(g, B, Step::EndOfCombat);
        assert_eq!(g.who(), A);
        g.pass_all();
        assert_eq!((g.st.turn.step, g.who()), (Step::PostcombatMain, B));
        assert_eq!(g.st.turn.controller, None);
        assert!(g.st.turn.combat_control.is_empty());
        assert!(player_view(&g.st, A).players[1].hand.is_none());
        g.cast("Test Ice Page").pay().pass_all();
    }
    assert_eq!(s.st.state_hash(), restored.st.state_hash());
    for seat in [
        Seat::Player(A),
        Seat::Player(B),
        Seat::Player(C),
        Seat::Spectator,
    ] {
        let mut stream = EventView::new(&initial, seat);
        let mut model = knowledge::Model::new(&initial, seat);
        for event in &s.events {
            model.check(event, &stream.redact(std::slice::from_ref(event)));
        }
        model.check_view(&s.st, &seat_view(&s.st, seat));
        let mut batch = EventView::new(&initial, seat);
        let events = batch.redact(&s.events);
        assert_eq!(batch, stream);
        let visible = events
            .iter()
            .filter_map(|e| match e {
                Event::Drew { player: B, card } => Some(*card != HIDDEN),
                _ => None,
            })
            .collect::<Vec<_>>();
        assert_eq!(
            visible,
            match seat {
                Seat::Player(A) => [false, true, false],
                Seat::Player(B) => [true; 3],
                _ => [false; 3],
            }
        );
    }
}

#[test]
fn copies_use_the_same_optional_payment_and_have_separate_resolutions() {
    for paid in [false, true] {
        let mut sc = setup(&[]);
        sc.cards(A, Hand, &["Test Lead Tide", "Test Tide Echo"]);
        let mut s = Script::new(sc.build());
        s.cast("Test Lead Tide");
        choose(&mut s, paid);
        s.target_player(B)
            .pay()
            .cast("Test Tide Echo")
            .target("Test Lead Tide")
            .pay()
            .pass_all();
        assert_eq!(s.st.stack.len(), 2);
        for n in 1..=2 {
            s.pass_all();
            assert_eq!(s.st.stack.len(), 2 - n);
            assert_eq!(
                s.count(|e| matches!(e, Event::CombatControlScheduled { player: B, .. })),
                if paid { 0 } else { n }
            );
            assert_eq!(
                s.count(|e| matches!(e, Event::TurnControlScheduled { player: B, .. })),
                if paid { n } else { 0 }
            );
        }
        assert!(s.find(A, Exile, "Test Lead Tide").is_some());
        until(&mut s, B, Step::Upkeep);
        assert_eq!(s.st.turn.controller, paid.then_some(A));
        until(&mut s, B, Step::BeginningOfCombat);
        assert_eq!(s.st.turn.controller, Some(A));
        until(&mut s, B, Step::PostcombatMain);
        assert_eq!(s.st.turn.controller, paid.then_some(A));
    }
}

#[test]
fn one_payment_test_also_gates_an_independent_instruction_before_state_based_actions() {
    for paid in [false, true] {
        let mut sc = setup(&[]);
        sc.card(A, Hand, "Test Frost Shower");
        sc.card(B, Battlefield, "Test Small Fox");
        sc.card(C, Battlefield, "Test Small Fox");
        let mut s = Script::new(sc.build());
        s.cast("Test Frost Shower");
        choose(&mut s, paid);
        s.pay().pass_all();
        while s.kind() == ChoiceKind::OrderTriggers {
            let n = s.options().len();
            s.respond(Response::Order((0..n).collect()));
        }
        assert!(s.find(B, Graveyard, "Test Small Fox").is_some());
        assert_eq!(s.st.stack.len(), if paid { 2 } else { 0 });
        if paid {
            s.pass_all().pass_all();
        }
        assert_eq!(s.st.player(A).life, if paid { 44 } else { 40 });
    }
}

fn overlap(whole_turn_last: bool, depart: PlayerId) -> Script {
    let mut sc = setup(&[]);
    sc.card(A, Hand, "Test Combat Lead");
    sc.card(C, Hand, "Test Turn Lead");
    sc.card(depart, Hand, "Test Exit");
    let mut s = Script::new(sc.build());
    if whole_turn_last {
        s.cast("Test Combat Lead").target_player(B).pay().pass_all();
    }
    s.pass()
        .pass()
        .cast("Test Turn Lead")
        .target_player(B)
        .pay()
        .pass_all();
    if !whole_turn_last {
        s.cast("Test Combat Lead").target_player(B).pay().pass_all();
    }
    until(&mut s, B, Step::PrecombatMain);
    assert_eq!(s.st.turn.controller, Some(C));
    s.pass_all();
    assert_eq!(s.st.turn.step, Step::BeginningOfCombat);
    s
}

#[test]
fn later_controller_wins_only_the_period_of_overlap() {
    for last in [false, true] {
        let mut s = overlap(last, A);
        let (actor, other) = if last { (C, A) } else { (A, C) };
        assert_eq!(s.who(), actor);
        assert!(player_view(&s.st, actor).players[1].hand.is_some());
        assert!(player_view(&s.st, other).players[1].hand.is_none());
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut saved] {
            until(g, B, Step::PostcombatMain);
            assert_eq!(g.who(), C);
            assert!(g.st.turn.combat_control.is_empty());
        }
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
    }
}
#[test]
fn departure_ends_current_or_suspended_control() {
    for who in [A, C] {
        let mut s = overlap(false, who);
        s.pass();
        if who == A {
            s.pass();
        }
        assert_eq!((s.who(), s.st.turn.deciding_for), (who, None));
        s.cast("Test Exit").pay().pass_all();
        assert!(!s.st.in_game(who));
        assert_eq!(s.st.turn.controller, Some(if who == A { C } else { A }));
        until(&mut s, B, Step::PostcombatMain);
        assert_eq!(s.st.turn.controller, (who == A).then_some(C));
    }
}

#[test]
fn an_illegal_only_target_prevents_self_exile_too() {
    let mut sc = setup(&[]);
    sc.card(A, Hand, "Test Lead Tide");
    sc.card(B, Hand, "Test Exit");
    let mut s = Script::new(sc.build());
    s.cast("Test Lead Tide");
    choose(&mut s, false);
    s.target_player(B)
        .pay()
        .pass()
        .cast("Test Exit")
        .pay()
        .pass_all()
        .pass_all();
    assert!(s.find(A, Graveyard, "Test Lead Tide").is_some());
    assert!(s.st.turn.combat_control.is_empty() && s.st.turn.next_control.is_empty());
}

#[test]
fn the_first_extra_combat_consumes_the_instruction() {
    let mut sc = setup(&[]);
    sc.card(A, Hand, "Test Combat Lead");
    sc.card(B, Hand, "Test March Twice");
    let mut s = Script::new(sc.build());
    s.cast("Test Combat Lead").target_player(B).pay().pass_all();
    until(&mut s, B, Step::PrecombatMain);
    s.cast("Test March Twice").pay().pass_all().pass_all();
    assert_eq!((s.st.turn.step, s.who()), (Step::BeginningOfCombat, A));
    until(&mut s, B, Step::PostcombatMain);
    s.pass_all();
    assert_eq!((s.st.turn.step, s.who()), (Step::BeginningOfCombat, B));
}

#[test]
fn skipping_the_phase_preserves_control_until_the_next_actual_combat() {
    let clock="Name:Test Cold Clock
ManaCost:3
Types:Creature Construct
PT:2/3
T:Mode$ Phase | Phase$ Upkeep | ValidPlayer$ Opponent | Execute$ Pick | TriggerZones$ Battlefield | TriggerDescription$ Text.
SVar:Pick:DB$ GenericChoice | Defined$ TriggeredPlayer | Choices$ Read,Work,Muster | ShowChoice$ ExceptSelf
SVar:Read:DB$ SkipPhase | Defined$ TriggeredPlayer | Step$ Draw | Duration$ EndOfTurn | SpellDescription$ Text.
SVar:Work:DB$ SkipPhase | Defined$ TriggeredPlayer | Phase$ Main | Duration$ EndOfTurn | SpellDescription$ Text.
SVar:Muster:DB$ SkipPhase | Defined$ TriggeredPlayer | Phase$ BeginCombat | Duration$ EndOfTurn | SpellDescription$ Text.
Oracle:Text.";
    let bounce="Name:Test Wind
ManaCost:0
Types:Instant
A:SP$ ChangeZone | Origin$ Battlefield | Destination$ Hand | ValidTgts$ Creature | SpellDescription$ Text.
Oracle:Text.";
    let mut sc = setup(&[clock, bounce]);
    let dial = sc.card(A, Battlefield, "Test Cold Clock");
    sc.card(A, Hand, "Test Combat Lead");
    sc.card(B, Hand, "Test Wind");
    let mut s = Script::new(sc.build());
    s.cast("Test Combat Lead").target_player(B).pay().pass_all();
    until(&mut s, B, Step::Upkeep);
    s.pass_all().pick("skip combat", |_, o| {
        matches!(o, OptionDesc::Instruction { index: 2, .. })
    });
    s.cast("Test Wind").target_object(dial).pay().pass_all();
    until(&mut s, B, Step::PostcombatMain);
    assert_eq!(s.who(), B);
    assert_eq!(s.st.turn.combat_control.pending.len(), 1);
    until(&mut s, B, Step::BeginningOfCombat);
    assert_eq!(s.who(), A);
}

#[test]
fn reject_unlinked_payments_and_unknown_scopes() {
    for bad in [
        TIDE.replace("Waterbend<2>", "Blight<2>"),
        TIDE.replace(
            "ConditionOptionalPaid$ False",
            "ConditionOptionalPaid$ Always",
        ),
        TIDE.replace("Combat$ True", "Combat$ Next"),
        TIDE.replace("Condition$ OptionalCost", "Condition$ Unknown"),
        TIDE.replace(
            "Condition$ OptionalCost",
            "Condition$ OptionalCost | ConditionPresent$ Creature",
        ),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

#[test]
fn ending_the_turn_during_combat_returns_cleanup_choices_to_the_player() {
    let stop = "Name:Test Snow Stop
ManaCost:0
Types:Instant
A:SP$ EndTurn | SpellDescription$ Text.
Oracle:Text.";
    let mut sc = setup(&[stop]);
    sc.card(A, Hand, "Test Combat Lead");
    sc.card(B, Hand, "Test Snow Stop");
    sc.cards(B, Hand, &["Island"; 7]);
    let mut s = Script::new(sc.build());
    s.cast("Test Combat Lead").target_player(B).pay().pass_all();
    until(&mut s, B, Step::BeginningOfCombat);
    assert_eq!(s.who(), A);
    s.cast("Test Snow Stop").pay().pass_all();
    assert_eq!(
        (s.kind(), s.st.turn.step, s.who()),
        (ChoiceKind::Discard, Step::Cleanup, B)
    );
    assert!(s.st.turn.combat_control.is_empty());
    assert!(player_view(&s.st, A).players[1].hand.is_none());
}
