//! D-189. Invented cards. Rules in docs/rules-notes/d189-extra-turns.md.
use engine_core::client::{EventView, Seat};
use engine_core::events::LossReason;
use engine_core::testing::Scenario;
use engine_core::turn::Step;
use engine_core::zones::Zone;
use engine_core::{ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, seat_view};
use harness::script::Script;
use harness::{forge_test_blockers, forge_test_catalog};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const TURN: &str = "Name:Test Again\nManaCost:0\nTypes:Instant\nA:SP$ AddTurn | NumTurns$ 1 | SpellDescription$ Text.\nOracle:Text.";
const TARGET: &str = "Name:Test Invitation\nManaCost:0\nTypes:Instant\nA:SP$ AddTurn | NumTurns$ 1 | ValidTgts$ Player | SpellDescription$ Text.\nOracle:Text.";
const PAIR: &str = "Name:Test Pair\nManaCost:0\nTypes:Instant\nA:SP$ AddTurn | NumTurns$ 2 | ValidTgts$ Player | SpellDescription$ Text.\nOracle:Text.";
const EACH: &str = "Name:Test Reunion\nManaCost:0\nTypes:Instant\nA:SP$ AddTurn | Defined$ Player | NumTurns$ 1 | SpellDescription$ Text.\nOracle:Text.";
const SHORT: &str = "Name:Test Short Day\nManaCost:0\nTypes:Instant\nA:SP$ AddTurn | SkipUntap$ True | NumTurns$ 1 | SpellDescription$ Text.\nOracle:Text.";
const SKIP: &str = "Name:Test Slumber\nManaCost:0\nTypes:Instant\nA:SP$ SkipPhase | Defined$ You | Step$ Untap | SpellDescription$ Text.\nOracle:Text.";
const LIMIT: &str = "Name:Test Borrowed Time\nManaCost:0\nTypes:Instant\n\
    A:SP$ AddTurn | NumTurns$ 1 | ExtraTurnDelayedTrigger$ End | ExtraTurnDelayedTriggerExecute$ Loss | SpellDescription$ Text.\n\
    SVar:End:ThisTurn$ True | Mode$ Phase | Phase$ End of Turn | TriggerDescription$ Text.\n\
    SVar:Loss:DB$ LosesGame | Defined$ You\nOracle:Text.";
const STOP: &str = "Name:Test Stop\nManaCost:0\nTypes:Instant\nA:SP$ Counter | TargetType$ Activated,Triggered | ValidTgts$ Card,Emblem | SpellDescription$ Text.\nOracle:Text.";

fn setup(players: u8, active: PlayerId, extra: &[&str]) -> Scenario {
    let mut cards = vec![TURN, TARGET, PAIR, EACH, SHORT, SKIP, LIMIT, STOP];
    cards.extend_from_slice(extra);
    let mut sc = Scenario::new(
        GameConfig::commander(players),
        forge_test_catalog(&cards, &[]),
        189,
    );
    for p in 0..players {
        sc.library(PlayerId(p), "Forest", 20);
    }
    sc.turn(active, Step::PrecombatMain);
    sc
}

fn until(s: &mut Script, done: impl Fn(&Script) -> bool) {
    for _ in 0..160 {
        if done(s) {
            return;
        }
        assert_eq!(s.kind(), ChoiceKind::Priority, "{:?}", s.decision());
        s.pass();
    }
    panic!("never reached the expected step")
}

fn next(s: &mut Script, player: PlayerId) {
    let old = s.st.turn.turn_number;
    until(s, |s| s.st.turn.turn_number > old);
    assert_eq!(s.st.turn.turn_number, old + 1);
    assert_eq!(s.st.turn.active, player);
    assert_eq!(s.st.turn.step, Step::Upkeep);
}

#[test]
fn cr_500_7_the_latest_grant_goes_first_and_a_nested_grant_interrupts_a_pair() {
    let mut sc = setup(3, A, &[]);
    sc.cards(A, Zone::Hand, &["Test Pair", "Test Invitation"]);
    sc.card(B, Zone::Hand, "Test Invitation");
    let st = sc.build();
    let mut view = EventView::new(&st, Seat::Spectator);
    let mut s = Script::new(st);
    s.cast("Test Pair").target_player(B).pay().pass_all();
    s.cast("Test Invitation").target_player(C).pay().pass_all();
    assert!(view.redact(&s.events).contains(&Event::ExtraTurnsGranted {
        player: B,
        count: 2,
        skip_untap: false,
        lose_at_end: false,
    }));
    let public = seat_view(&s.st, Seat::Spectator);
    assert_eq!(public.resume_after, None);
    assert_eq!(
        public
            .extra_turns
            .iter()
            .map(|t| (t.player, t.count))
            .collect::<Vec<_>>(),
        [(C, 1), (B, 2)]
    );
    next(&mut s, C);
    next(&mut s, B);
    assert_eq!(s.st.turn.resume_after, Some(A));
    until(&mut s, |g| {
        g.who() == B && g.st.turn.step == Step::PrecombatMain
    });
    s.cast("Test Invitation").target_player(A).pay().pass_all();
    let mut restored = Script::new(harness::load_json(&harness::save_json(&s.st)).unwrap());
    for p in [A, B, B, C] {
        next(&mut s, p);
        next(&mut restored, p);
        assert_eq!(s.st.state_hash(), restored.st.state_hash());
    }
    assert_eq!(s.st.turn.resume_after, None);
    assert!(s.st.turn.extra_turns.is_empty());
}

#[test]
fn cr_500_7_insert_in_apnap_order_then_take_in_reverse() {
    let mut sc = setup(3, B, &[]);
    sc.card(B, Zone::Hand, "Test Reunion");
    let mut s = Script::new(sc.build());
    s.cast("Test Reunion").pay().pass_all();
    let granted = s
        .events
        .iter()
        .filter_map(|e| match e {
            Event::ExtraTurnsGranted { player, .. } => Some(*player),
            _ => None,
        })
        .collect::<Vec<_>>();
    assert_eq!(granted, [B, C, A]);
    for p in [A, C, B, C, A] {
        next(&mut s, p)
    }
}

#[test]
fn cr_800_4k_a_player_who_leaves_does_not_start_either_extra_turn() {
    let burn = "Name:Test Send Away\nManaCost:0\nTypes:Instant\nA:SP$ LoseLife | ValidTgts$ Opponent | LifeAmount$ 40 | SpellDescription$ Text.\nOracle:Text.";
    let mut sc = setup(3, A, &[burn]);
    sc.cards(A, Zone::Hand, &["Test Pair", "Test Send Away"]);
    let mut s = Script::new(sc.build());
    s.cast("Test Pair").target_player(B).pay().pass_all();
    s.cast("Test Send Away").target_player(B).pay().pass_all();
    assert!(!s.st.in_game(B));
    assert!(seat_view(&s.st, Seat::Spectator).extra_turns.is_empty());
    next(&mut s, C);
    assert_eq!(s.st.turn.resume_after, None);
    assert_eq!(
        s.count(|e| matches!(e, Event::TurnBegan { active: B, .. })),
        0
    );
}

#[test]
fn cr_800_4m_do_not_expire_a_departed_players_goad_before_their_seat() {
    let body = "Name:Test Wanderer\nManaCost:1\nTypes:Creature Elf\nPT:2/2\nOracle:";
    let mut sc = setup(3, A, &[body]);
    sc.card(A, Zone::Hand, "Test Again");
    sc.life(B, 0);
    let creature = sc.card(C, Zone::Battlefield, "Test Wanderer");
    let mut st = sc.build();
    st.objects.get_mut(&creature).unwrap().goaded = vec![B];
    let mut s = Script::new(st);
    s.cast("Test Again").pay().pass_all();
    next(&mut s, A);
    assert_eq!(s.st.object(creature).goaded, [B]);
    next(&mut s, C);
    assert!(s.st.object(creature).goaded.is_empty());
}

#[test]
fn cr_614_10a_competing_untap_skips_are_specific_to_the_turn_or_wait() {
    for spend_next in [false, true] {
        let mut sc = setup(2, A, &[]);
        sc.cards(A, Zone::Hand, &["Test Slumber", "Test Short Day"]);
        let land = sc.card(A, Zone::Battlefield, "Island");
        sc.tapped(land);
        let mut s = Script::new(sc.build());
        s.cast("Test Slumber").pay().pass_all();
        s.cast("Test Short Day").pay().pass_all();
        until(&mut s, |s| s.kind() == ChoiceKind::ChooseReplacement);
        assert_eq!(s.options().len(), 2);
        let id =
            s.st.lasting
                .iter()
                .find(|e| e.until_end_of_turn != spend_next)
                .unwrap()
                .id;
        s.pick(
            "chosen skip",
            |_, o| matches!(o,OptionDesc::Lasting{id:i,..} if *i==id),
        );
        assert_eq!(s.st.turn.step, Step::Upkeep);
        assert!(s.st.object(land).tapped);
        next(&mut s, B);
        next(&mut s, A);
        assert_eq!(s.st.object(land).tapped, !spend_next);
        assert!(s.st.lasting.is_empty());
    }
}

#[test]
fn cr_603_7d_end_step_loss_waits_for_its_turn_and_can_be_countered() {
    let mut sc = setup(3, A, &[]);
    sc.cards(
        A,
        Zone::Hand,
        &["Test Borrowed Time", "Test Invitation", "Test Stop"],
    );
    let mut s = Script::new(sc.build());
    s.cast("Test Borrowed Time").pay().pass_all();
    s.cast("Test Invitation").target_player(C).pay().pass_all();
    let mut s = Script::new(harness::load_json(&harness::save_json(&s.st)).unwrap());
    assert!(seat_view(&s.st, Seat::Spectator).extra_turns[1].lose_at_end);
    next(&mut s, C);
    assert!(s.st.delayed.is_empty());
    next(&mut s, A);
    assert_eq!(s.st.delayed.len(), 1);
    until(&mut s, |g| g.st.turn.step == Step::End);
    let top = s.st.stack.last().unwrap().id;
    s.cast("Test Stop").target_object(top).pay().pass_all();
    assert!(s.st.stack.is_empty() && s.st.delayed.is_empty());
    next(&mut s, B);
    assert!(s.st.in_game(A));
}

#[test]
fn cr_104_3e_resolution_removes_the_active_player_and_resumes_ordinary_order() {
    for seats in [2, 3] {
        let mut sc = setup(seats, A, &[]);
        sc.card(A, Zone::Hand, "Test Borrowed Time");
        let mut s = Script::new(sc.build());
        s.cast("Test Borrowed Time").pay().pass_all();
        next(&mut s, A);
        until(&mut s, |g| g.st.turn.step == Step::End);
        assert!(s.st.in_game(A));
        s.pass_all();
        assert!(s.events.contains(&Event::PlayerLost {
            player: A,
            reason: LossReason::Effect
        }));
        assert!(!s.st.in_game(A));
        if seats == 2 {
            assert!(s.st.result.is_some());
        } else {
            assert!(s.st.result.is_none());
            next(&mut s, B);
            assert_eq!(s.st.turn.resume_after, None);
        }
    }
}

#[test]
fn invalid_or_unimplemented_turn_modifiers_remain_blocked() {
    let explicit = LIMIT.replace("End of Turn", "End of Turn | Execute$ Loss");
    assert!(forge_test_blockers(&explicit).is_empty());
    for card in [
        LIMIT.replace("End of Turn", "End of Turn | Execute$ Other"),
        TURN.replace("NumTurns$ 1", "NumTurns$ Missing"),
        TARGET.replace("ValidTgts$ Player", "ValidTgts$ Creature"),
        TARGET.replace("ValidTgts$ Player", "ValidTgts$ Player | TargetMax$ 2"),
        SHORT.replace("True", "False"),
        SHORT.replace("NumTurns$ 1", "NumTurns$ 2"),
        SHORT.replace("NumTurns$ 1", "NumTurns$ 1 | ValidTgts$ Player"),
        TURN.replace("NumTurns$ 1", "NumTurns$ 1 | NoSchemes$ True"),
        LIMIT.replace("ThisTurn$ True", "ThisTurn$ False"),
        LIMIT.replace("End of Turn", "Upkeep"),
        LIMIT.replace("Defined$ You", "Defined$ Opponent"),
        LIMIT.replace("Defined$ You", "Defined$ You | Optional$ True"),
        LIMIT.replace("LosesGame", "WinsGame"),
    ] {
        assert!(!forge_test_blockers(&card).is_empty(), "{card}");
    }
}

// D-2206. CR 500.7 and 508.1c. A pending extra turn does not
// restrict this combat, and an ordinary turn immediately restores it.
#[test]
fn restrictions_apply_during_extra_turns_only() {
    let bird = "Name:Test Bronze Ibis\nManaCost:1\nTypes:Creature Bird\nPT:1/2\n\
    S:Mode$ CantAttack | ValidCard$ Card.Self | Condition$ ExtraTurn | Description$ Text.\nOracle:Text.";
    let mut sc = setup(2, A, &[bird]);
    let ours = sc.card(A, Zone::Battlefield, "Test Bronze Ibis");
    let theirs = sc.card(B, Zone::Battlefield, "Test Bronze Ibis");
    sc.cards(A, Zone::Hand, &["Test Again", "Test Invitation"]);
    let mut s = Script::new(sc.build());
    assert!(
        card_model::describe::rules_text(s.st.card_def(ours))
            .join(" ")
            .contains("during extra turns")
    );
    s.cast("Test Again").pay().pass_all();
    let combat = |g: &mut Script, attacker, can_attack| {
        until(g, |g| g.st.turn.step == Step::BeginningOfCombat);
        g.pass_all();
        assert_eq!(
            g.has(|_, o| matches!(o,OptionDesc::Attack { attacker:id,.. } if *id==attacker)),
            can_attack
        );
        if g.kind() == ChoiceKind::DeclareAttackers {
            g.respond(engine_core::Response::Pick(vec![]));
        }
    };
    combat(&mut s, ours, true);
    next(&mut s, A);
    s.cast("Test Invitation").target_player(B).pay().pass_all();
    let mut restored = Script::new(harness::load_json(&harness::save_json(&s.st)).unwrap());
    for g in [&mut s, &mut restored] {
        combat(g, ours, false);
        next(g, B);
        combat(g, theirs, false);
        next(g, B);
        combat(g, theirs, true);
    }
    assert_eq!(s.st.state_hash(), restored.st.state_hash());
    assert!(!forge_test_blockers(&bird.replace("ExtraTurn", "PreviousExtraTurn")).is_empty());
}
