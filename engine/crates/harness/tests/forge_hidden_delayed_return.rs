//! D-447. Invented scripts. See docs/rules-notes/d447-hidden-delayed-return.md.
mod knowledge;
use card_model::{CardDefId, FaceDown, describe::rules_text};
use engine_core::{
    ChoiceKind, Event, GameConfig, PlayerId, Response,
    client::{EventView, HIDDEN, Seat},
    player_view, seat_view,
    testing::Scenario,
    turn::Step,
    zones::Zone::{Battlefield, Exile, Hand, Library},
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const VAULT: &str = "Test Midnight Vault";
const STORE: &str = "Name:Test Midnight Vault\nManaCost:1\nTypes:Artifact\n\
 A:AB$ ChangeZone | Cost$ PayLife<2> | Defined$ TopOfLibrary | Origin$ Library | Destination$ Exile | ExileFaceDown$ True | RememberChanged$ True | SubAbility$ Later | AILifeThreshold$ 1 | SpellDescription$ Text.\n\
 SVar:Later:DB$ DelayedTrigger | Mode$ Phase | Phase$ End of Turn | ValidPlayer$ You | Execute$ Collect | RememberObjects$ RememberedLKI | TriggerDescription$ Text. | SubAbility$ Finish\n\
 SVar:Collect:DB$ ChangeZone | Origin$ Exile | Destination$ Hand | Defined$ DelayTriggerRememberedLKI\n\
 SVar:Finish:DB$ Cleanup | ClearRemembered$ True\n\
 Oracle:Pay 2 life: Exile the top card of your library face down. Put that card into your hand at the beginning of your next end step.";
const RUIN: &str = "Name:Test Midnight Raid\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Artifact | SpellDescription$ Text.\nOracle:Text.";
const DENY: &str = "Name:Test Midnight Silence\nManaCost:0\nTypes:Instant\nA:SP$ Counter | ValidTgts$ Card,Emblem | TargetType$ Triggered | SpellDescription$ Text.\nOracle:Text.";
const TREAT: &str = "Name:Test Midnight Tea\nManaCost:0\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";

fn setup(step: Step) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[STORE, RUIN, DENY, TREAT], &[]),
        447,
    );
    sc.turn(A, step);
    sc.library(B, "Mountain", 8);
    sc.card(A, Battlefield, VAULT);
    sc
}

#[test]
fn even_the_owner_sees_no_face_before_the_return_to_hand() {
    let mut before = None;
    for name in ["Test Midnight Tea", "Island"] {
        let mut sc = setup(Step::PostcombatMain);
        let top = sc.card(A, Library, name);
        let start = sc.build();
        let actual = start.object(top).card;
        let mut s = Script::new(start.clone());
        let src = s.find(A, Battlefield, VAULT).unwrap();
        let text = rules_text(s.st.card_def(src)).join(" ");
        assert!(
            text.contains("Exile the top card of your library face down")
                && text.contains("at the beginning of your next end step"),
            "{text}"
        );
        s.activate(VAULT).pay();
        assert_eq!(s.st.player(A).life, 38);
        assert!(s.st.zones.exile.is_empty());
        s.pass_all();
        let id = s.st.zones.exile[0];
        assert_eq!(s.st.object(id).face_down, Some(FaceDown::Exiled));
        assert_eq!(s.st.delayed.len(), 1);
        assert_eq!(s.st.delayed[0].objects, [id]);
        assert!(engine_core::layers::chars(&s.st, id).name.is_empty());
        assert!(!s.can_cast(name));
        let mut observations = Vec::new();
        for seat in [Seat::Player(A), Seat::Player(B), Seat::Spectator] {
            let mut stream = EventView::new(&start, seat);
            let mut model = knowledge::Model::new(&start, seat);
            let mut seen = Vec::new();
            for e in &s.events {
                let part = stream.redact(std::slice::from_ref(e));
                model.check(e, &part);
                seen.extend(part);
            }
            let view = seat_view(&s.st, seat);
            model.check_view(&s.st, &view);
            assert_eq!(view.exile[0].card, CardDefId::FORETOLD);
            assert!(view.exile[0].underneath.is_none() && view.revealed.is_empty());
            assert!(seen.iter().any(|e|matches!(e,Event::MovedUnseen{old:HIDDEN,new,from:Library,to:Exile,..} if *new==id)));
            assert!(
                !seen
                    .iter()
                    .any(|e| matches!(e,Event::Identified{card,..} if *card==actual))
            );
            observations.push((view, seen));
        }
        if let Some(prior) = before {
            assert_eq!(prior, observations);
        }
        before = Some(observations);
        let mark = s.events.len();
        let mut restored = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut restored] {
            g.pass_all();
            assert_eq!(g.st.turn.step, Step::End);
            assert_eq!(g.st.stack.len(), 1);
            assert!(g.find(A, Hand, name).is_none());
            g.pass_all();
            assert!(g.st.zones.exile.is_empty());
            assert!(g.find(A, Hand, name).is_some());
            assert_eq!(g.st.player(A).drawn_this_turn, 0);
            assert_eq!(player_view(&g.st, A).hand[0].card, actual);
            assert!(player_view(&g.st, B).hand.is_empty());
        }
        assert_eq!(&s.events[mark..], restored.events);
        assert_eq!(s.st.state_hash(), restored.st.state_hash());
        for seat in [Seat::Player(A), Seat::Player(B), Seat::Spectator] {
            let seen = EventView::new(&start, seat).redact(&s.events);
            assert_eq!(
                seen.iter()
                    .filter(|e| matches!(e,Event::Identified{card,..} if *card==actual))
                    .count(),
                usize::from(seat == Seat::Player(A))
            );
        }
    }
}

#[test]
fn each_activation_has_a_separate_card_and_survives_removal() {
    let mut sc = setup(Step::PostcombatMain);
    sc.cards(A, Library, &["Island", "Test Midnight Tea"]);
    sc.card(A, Hand, "Test Midnight Raid");
    let mut s = Script::new(sc.build());
    s.activate(VAULT)
        .pay()
        .activate(VAULT)
        .pay()
        .pass_all()
        .pass_all();
    assert_eq!(s.st.player(A).life, 36);
    assert_eq!(s.st.delayed.len(), 2);
    assert_ne!(s.st.delayed[0].objects, s.st.delayed[1].objects);
    s.cast("Test Midnight Raid").target(VAULT).pay().pass_all();
    assert!(s.find(A, Battlefield, VAULT).is_none());
    s.pass_all();
    assert_eq!(s.kind(), ChoiceKind::OrderTriggers);
    s.respond(Response::Order(vec![1, 0]));
    assert_eq!(s.st.stack.len(), 2);
    s.pass_all();
    assert_eq!(s.st.zones.exile.len(), 1);
    assert_eq!(player_view(&s.st, A).hand.len(), 1);
    s.pass_all();
    assert!(s.find(A, Hand, "Island").is_some() && s.find(A, Hand, "Test Midnight Tea").is_some());
    assert!(s.st.delayed.is_empty());
}

#[test]
fn activation_in_an_end_step_waits_through_an_opponents_end_step() {
    let mut sc = setup(Step::End);
    sc.library(A, "Forest", 8);
    sc.card(A, Library, "Test Midnight Tea");
    let mut s = Script::new(sc.build());
    s.activate(VAULT).pay().pass_all();
    let mut opponents_end = false;
    for _ in 0..100 {
        assert_eq!(s.st.zones.exile.len(), 1);
        if s.st.turn.step == Step::End {
            if s.st.turn.active == B {
                opponents_end = true;
            }
            if s.st.turn.active == A && opponents_end {
                break;
            }
        }
        match s.kind() {
            ChoiceKind::Priority => s.pass(),
            ChoiceKind::DeclareAttackers | ChoiceKind::DeclareBlockers => {
                s.respond(Response::Pick(vec![]))
            }
            other => panic!("unexpected {other:?}"),
        };
    }
    assert!(opponents_end);
    assert_eq!((s.st.turn.active, s.st.turn.step), (A, Step::End));
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all();
    assert!(s.find(A, Hand, "Test Midnight Tea").is_some());
}

#[test]
fn an_empty_library_never_causes_a_draw_or_supplies_a_substitute() {
    let mut sc = setup(Step::PostcombatMain);
    let unrelated = sc.card(A, Exile, "Test Midnight Tea");
    let mut s = Script::new(sc.build());
    s.activate(VAULT).pay().pass_all().pass_all();
    assert_eq!(s.st.player(A).life, 38);
    assert_eq!(s.st.turn.step, Step::End);
    assert_eq!(s.st.zones.exile, [unrelated]);
    assert!(s.st.stack.is_empty() && !s.st.is_over());
    assert_eq!(
        s.count(|e| matches!(e, Event::Drew { .. } | Event::DrewFromEmptyLibrary { .. })),
        0
    );
}

#[test]
fn countering_the_delayed_trigger_leaves_the_card_face_down() {
    let mut sc = setup(Step::PostcombatMain);
    sc.card(A, Library, "Island");
    sc.card(A, Hand, "Test Midnight Silence");
    let mut s = Script::new(sc.build());
    s.activate(VAULT).pay().pass_all().pass_all();
    let trigger = s.st.stack[0].id;
    s.cast("Test Midnight Silence")
        .target_object(trigger)
        .pay()
        .pass_all();
    assert!(s.st.stack.is_empty() && s.st.delayed.is_empty());
    let view = player_view(&s.st, A);
    assert!(view.hand.is_empty());
    assert_eq!(view.exile[0].face_down, Some(FaceDown::Exiled));
    assert_eq!(view.exile[0].underneath, None);
}

#[test]
fn no_other_viewers_players_windows_or_recipients() {
    for bad in [
        STORE.replace("ValidPlayer$ You", "ValidPlayer$ Opponent"),
        STORE.replace("ValidPlayer$ You", "ValidPlayer$ You | ThisTurn$ True"),
        STORE.replace("RememberObjects$ RememberedLKI", "RememberObjects$ You"),
        STORE.replace("Origin$ Exile", "Origin$ Graveyard"),
        STORE.replace("Destination$ Hand", "Destination$ Battlefield"),
        STORE.replace("Phase$ End of Turn", "Phase$ Upkeep"),
        STORE.replace("ExileFaceDown$ True", "ExileFaceDown$ False"),
        STORE.replace(
            "ExileFaceDown$ True",
            "ExileFaceDown$ True | WithMayLook$ True",
        ),
        STORE.replace("RememberChanged$ True", "RememberChanged$ False"),
        STORE.replace("library face down", "library"),
        STORE.replace("Oracle:", "Oracle:You may look at that card. "),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "compiled {bad}");
    }
}

// D-2243. The delayed discard is mandatory even for an empty group.
const BELL_NAME: &str = "Test Midnight Bell";
const BELL: &str = "Name:Test Midnight Bell
ManaCost:1
Types:Artifact
A:AB$ ChangeZoneAll | Cost$ T Sac<1/CARDNAME> | Origin$ Hand | Destination$ Exile | ChangeType$ Card | ExileFaceDown$ True | RememberChanged$ True | SubAbility$ Refill
SVar:Refill:DB$ Draw | NumCards$ 2 | Defined$ Player | SubAbility$ Later
SVar:Later:DB$ DelayedTrigger | Mode$ Phase | Phase$ End of Turn | RememberObjects$ RememberedLKI | Execute$ Empty | SubAbility$ End
SVar:Empty:DB$ Discard | Mode$ Hand | Defined$ Player | SubAbility$ Restore
SVar:Restore:DB$ ChangeZone | Defined$ DelayTriggerRememberedLKI | Origin$ Exile | Destination$ Hand
SVar:End:DB$ Cleanup | ClearRemembered$ True
Oracle:Text.";

fn bell_scene(active: PlayerId) -> Scenario {
    assert_eq!(forge_test_blockers(BELL), Vec::<String>::new());
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[BELL, TREAT, DENY], &[]),
        2243,
    );
    sc.turn(active, Step::PostcombatMain);
    sc.card(A, Battlefield, BELL_NAME);
    sc.library(A, "Forest", 12);
    sc.library(B, "Mountain", 12);
    sc
}

fn finish_discard(s: &mut Script) {
    s.pass_all();
    for _ in 0..2 {
        if s.kind() != ChoiceKind::OrderGraveyard {
            break;
        }
        s.respond(Response::Order((0..s.options().len()).rev().collect()));
    }
    assert_eq!(s.kind(), ChoiceKind::Priority);
}

#[test]
fn face_down_hands_stay_private_then_return_after_the_simultaneous_discard() {
    let mut previous = None;
    for hidden in ["Island", "Test Midnight Tea"] {
        let mut sc = bell_scene(B);
        sc.cards(A, Hand, &["Plains", hidden]);
        sc.card(B, Hand, "Swamp");
        let start = sc.build();
        let mut s = Script::new(start.clone());
        let host = s.find(A, Battlefield, BELL_NAME).unwrap();
        let text = rules_text(s.st.card_def(host)).join(" ").to_lowercase();
        assert!(
            text.contains("hand face down")
                && text.contains("discard")
                && text.contains("end step"),
            "{text}"
        );
        s.pass().activate(BELL_NAME).pay().pass_all();
        assert!(s.find(A, Battlefield, BELL_NAME).is_none());
        assert_eq!(s.st.zones.exile.len(), 3);
        assert_eq!(s.st.delayed.len(), 1);
        assert_eq!(s.st.delayed[0].objects.len(), 3);
        assert_eq!(
            s.events
                .iter()
                .filter_map(|e| if let Event::Drew { player, .. } = e {
                    Some(*player)
                } else {
                    None
                })
                .collect::<Vec<_>>(),
            [B, B, A, A]
        );
        assert!(
            s.st.zones
                .exile
                .iter()
                .all(|&id| s.st.object(id).face_down == Some(FaceDown::Exiled))
        );
        assert!(!s.can_cast("Test Midnight Tea"));
        let mut observations = Vec::new();
        for seat in [Seat::Player(A), Seat::Player(B), Seat::Spectator] {
            let mut stream = EventView::new(&start, seat);
            let mut model = knowledge::Model::new(&start, seat);
            let mut seen = Vec::new();
            for event in &s.events {
                let part = stream.redact(std::slice::from_ref(event));
                model.check(event, &part);
                seen.extend(part);
            }
            let view = seat_view(&s.st, seat);
            model.check_view(&s.st, &view);
            assert!(
                view.exile
                    .iter()
                    .all(|x| x.card == CardDefId::FORETOLD && x.underneath.is_none())
            );
            assert!(view.revealed.is_empty());
            if seat != Seat::Player(A) {
                observations.push((view, seen));
            }
        }
        if let Some(prior) = previous {
            assert_eq!(prior, observations);
        }
        previous = Some(observations);
        s.pass_all();
        assert_eq!(s.st.turn.step, Step::End);
        assert_eq!(s.st.stack.len(), 1);
        let mark = s.events.len();
        let mut restored = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut restored] {
            finish_discard(g);
            assert!(g.st.zones.exile.is_empty());
            assert!(g.find(A, Hand, hidden).is_some() && g.find(A, Hand, "Plains").is_some());
            assert!(g.find(B, Hand, "Swamp").is_some());
            assert_eq!(g.st.zones.list(Hand, B).len(), 1);
            assert_eq!(g.st.zones.list(Hand, A).len(), 2);
            assert_eq!(g.st.player(A).drawn_this_turn, 2);
            assert_eq!(g.st.player(B).drawn_this_turn, 2);
        }
        assert_eq!(&s.events[mark..], restored.events);
        assert_eq!(s.st.state_hash(), restored.st.state_hash());
    }
}

#[test]
fn an_empty_set_of_exiled_hands_does_not_suppress_the_next_end_step_discard() {
    let mut s = Script::new(bell_scene(A).build());
    s.activate(BELL_NAME).pay().pass_all();
    assert!(s.st.zones.exile.is_empty());
    assert_eq!(s.st.delayed.len(), 1);
    assert!(s.st.delayed[0].objects.is_empty());
    s.pass_all();
    assert_eq!(s.st.stack.len(), 1);
    finish_discard(&mut s);
    assert!(s.st.zones.list(Hand, A).is_empty() && s.st.zones.list(Hand, B).is_empty());
}

#[test]
fn countering_the_group_trigger_preserves_the_new_hands_and_the_hidden_exile() {
    let mut sc = bell_scene(A);
    sc.card(B, Hand, "Plains");
    sc.card(A, Library, "Test Midnight Silence");
    let mut s = Script::new(sc.build());
    s.activate(BELL_NAME).pay().pass_all().pass_all();
    let id = s.st.stack[0].id;
    s.cast("Test Midnight Silence")
        .target_object(id)
        .pay()
        .pass_all();
    assert!(s.st.stack.is_empty());
    assert_eq!(s.st.zones.list(Hand, B).len(), 2);
    assert_eq!(s.st.zones.list(Hand, A).len(), 1);
    assert_eq!(s.st.zones.exile.len(), 1);
    assert_eq!(player_view(&s.st, B).exile[0].card, CardDefId::FORETOLD);
}

#[test]
fn face_down_hands_require_all_players_and_one_matching_cleanup() {
    for bad in [
        BELL.replace("ChangeType$ Card", "ChangeType$ Creature"),
        BELL.replace("ExileFaceDown$ True", "ExileFaceDown$ False"),
        BELL.replace("RememberChanged$ True", "RememberChanged$ False"),
        BELL.replace(
            "Defined$ Player | SubAbility$ Later",
            "Defined$ You | SubAbility$ Later",
        ),
        BELL.replace(
            "Defined$ Player | SubAbility$ Restore",
            "Defined$ You | SubAbility$ Restore",
        ),
        BELL.replace("Phase$ End of Turn", "Phase$ Upkeep"),
        BELL.replace("RememberObjects$ RememberedLKI", "RememberObjects$ Self"),
        BELL.replace("Destination$ Hand", "Destination$ Battlefield"),
        BELL.replace("ClearRemembered$ True", "ClearRemembered$ False"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

#[test]
fn two_hand_exiles_return_only_the_group_linked_to_each_discard() {
    for order in [vec![0, 1], vec![1, 0]] {
        let mut sc = bell_scene(A);
        sc.card(A, Battlefield, BELL_NAME);
        sc.card(A, Hand, "Plains");
        let mut s = Script::new(sc.build());
        for _ in 0..2 {
            s.activate(BELL_NAME).pay().pass_all();
        }
        assert_eq!(s.st.delayed[0].objects.len(), 1);
        assert_eq!(s.st.delayed[1].objects.len(), 4);
        s.pass_all();
        assert_eq!(s.kind(), ChoiceKind::OrderTriggers);
        s.respond(Response::Order(order));
        for _ in 0..2 {
            let mut expected: Vec<_> =
                s.st.stack
                    .last()
                    .unwrap()
                    .remembered
                    .iter()
                    .map(|id| s.st.object(*id).card_instance)
                    .collect();
            finish_discard(&mut s);
            let mut hands: Vec<_> = [A, B]
                .into_iter()
                .flat_map(|p| s.st.zones.list(Hand, p))
                .map(|id| s.st.object(*id).card_instance)
                .collect();
            hands.sort();
            expected.sort();
            assert_eq!(hands, expected);
        }
        assert!(s.st.zones.exile.is_empty() && s.st.stack.is_empty());
    }
}
