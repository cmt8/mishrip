//! D-1275. CR 402, 603.7, 701.20. Private and public random samples.
use card_model::{CardDefId, describe::rules_text};
use engine_core::{
    ChoiceKind, Event, GameConfig, PlayerId, Response,
    client::{EventView, Seat},
    testing::Scenario,
    turn::Step,
    zones::Zone,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const LENS: &str = "Name:Test Spyglass\nManaCost:1\nTypes:Artifact\n\
 A:AB$ RevealHand | Look$ True | Cost$ T Sac<1/CARDNAME> | ValidTgts$ Player | Random$ True | SubAbility$ Wait | SpellDescription$ Text.\n\
 SVar:Wait:DB$ DelayedTrigger | NextTurn$ True | Mode$ Phase | Phase$ Upkeep | ValidPlayer$ Player | Execute$ Benefit | TriggerDescription$ Text.\n\
 SVar:Benefit:DB$ Draw | Defined$ You\n\
 Oracle:Look at a card at random in target player's hand. Draw a card at the beginning of the next turn's upkeep.";
const BELL: &str = "Name:Test Public Bell\nManaCost:2\nTypes:Artifact\n\
 A:AB$ LoseLife | Cost$ T | ValidTgts$ Opponent | LifeAmount$ 2 | SubAbility$ Show | SpellDescription$ Text.\n\
 SVar:Show:DB$ Reveal | Random$ True | Defined$ Targeted\n\
 Oracle:Target opponent loses 2 life, then reveals a card at random from their hand.";

fn setup(seed: u64, hand: &[&str]) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::free_for_all(3),
        forge_test_catalog(&[LENS, BELL], &[]),
        seed,
    );
    sc.turn(A, Step::PostcombatMain);
    for p in [A, B, C] {
        sc.library(p, "Forest", 6);
    }
    sc.cards(B, Zone::Hand, hand);
    sc.cards(A, Zone::Battlefield, &["Test Spyglass", "Test Public Bell"]);
    sc
}
fn looks(events: &[Event]) -> Vec<Option<CardDefId>> {
    events
        .iter()
        .filter_map(|e| match e {
            Event::RandomHandLook {
                player: A,
                owner: B,
                card,
            } => Some(*card),
            _ => None,
        })
        .collect()
}

#[test]
fn only_the_observer_knows_which_card_was_seen() {
    let start = setup(10, &["Forest", "Island", "Plains"]).build();
    let mut s = Script::new(start.clone());
    let lens = s.find(A, Zone::Battlefield, "Test Spyglass").unwrap();
    let text = rules_text(s.st.card_def(lens)).join(" ");
    assert!(
        text.contains("Look at a card at random in target player's hand"),
        "{text}"
    );
    s.activate("Test Spyglass")
        .target_player(B)
        .pay()
        .pass_all();
    let seen = looks(&s.events);
    assert_eq!(seen.len(), 1);
    assert!(
        start.zones.hands[1]
            .iter()
            .any(|&id| Some(start.object(id).card) == seen[0])
    );
    assert_eq!(start.zones.hands, s.st.zones.hands);
    assert_eq!(
        s.count(|e| matches!(e, Event::Revealed { .. } | Event::LookedAt { .. })),
        0
    );
    assert!(s.find(A, Zone::Graveyard, "Test Spyglass").is_some());
    for seat in [
        Seat::Player(A),
        Seat::Everyone,
        Seat::Player(B),
        Seat::Player(C),
        Seat::Spectator,
    ] {
        let shown = EventView::new(&start, seat).redact(&s.events);
        let expected = if matches!(seat, Seat::Player(A) | Seat::Everyone) {
            seen[0]
        } else {
            None
        };
        assert_eq!(looks(&shown), [expected], "{seat:?}");
    }
}

#[test]
fn restore_before_sampling_preserves_the_result_and_rng() {
    let mut seen = Vec::new();
    for seed in 0..24 {
        let mut s = Script::new(setup(seed, &["Forest", "Island", "Plains"]).build());
        s.activate("Test Spyglass").target_player(B).pay();
        let saved = save_json(&s.st);
        let mut restored = Script::new(load_json(&saved).unwrap());
        s.pass_all();
        restored.pass_all();
        let sampled = looks(&s.events);
        assert_eq!(sampled, looks(&restored.events));
        assert_eq!(s.st.rng, restored.st.rng);
        if !seen.contains(&sampled[0]) {
            seen.push(sampled[0]);
        }
    }
    assert_eq!(seen.len(), 3);
}

#[test]
fn an_empty_hand_still_schedules_the_draw() {
    for hand in [&[][..], &["Island"][..]] {
        let mut s = Script::new(setup(1275, hand).build());
        let rng = s.st.rng.clone();
        s.activate("Test Spyglass")
            .target_player(B)
            .pay()
            .pass_all();
        assert_eq!(looks(&s.events).len(), hand.len());
        if hand.is_empty() {
            assert_eq!(s.st.rng, rng);
        }
        assert!(s.st.zones.hands[0].is_empty());
        assert_eq!(s.st.delayed.len(), 1);
        for _ in 0..60 {
            if s.st.turn.active == B && s.st.turn.step == Step::Upkeep && s.st.stack.is_empty() {
                break;
            }
            match s.kind() {
                ChoiceKind::Priority => {
                    s.pass();
                }
                ChoiceKind::DeclareAttackers | ChoiceKind::DeclareBlockers => {
                    s.respond(Response::Pick(vec![]));
                }
                kind => panic!("unexpected {kind:?}"),
            }
        }
        assert_eq!(s.st.turn.step, Step::Upkeep);
        assert_eq!(s.st.zones.hands[0].len(), 1);
        assert!(s.st.delayed.is_empty());
    }
}

#[test]
fn an_explicit_reveal_is_visible_to_all_then_ends() {
    let start = setup(51, &["Island", "Mountain"]).build();
    let mut s = Script::new(start.clone());
    s.activate("Test Public Bell")
        .target_player(B)
        .pay()
        .pass_all();
    assert_eq!(s.st.player(B).life, start.player(B).life - 2);
    assert_eq!(start.zones.hands, s.st.zones.hands);
    for seat in [
        Seat::Player(A),
        Seat::Player(B),
        Seat::Player(C),
        Seat::Spectator,
    ] {
        let shown = EventView::new(&start, seat).redact(&s.events);
        assert!(looks(&shown).is_empty());
        let id = shown
            .iter()
            .find_map(|e| match e {
                Event::Revealed { player: B, cards } if cards.len() == 1 => Some(cards[0]),
                _ => None,
            })
            .unwrap();
        assert!(start.zones.hands[1].contains(&id));
        assert!(
            shown
                .iter()
                .any(|e| matches!(e,Event::NoLongerRevealed{cards} if cards==&[id]))
        );
    }
}

#[test]
fn reject_changes_to_count_visibility_or_target() {
    for bad in [
        LENS.replace("Look$ True | ", ""),
        LENS.replace("RevealHand | Look$ True", "Reveal"),
        LENS.replace("Random$ True", "Random$ False"),
        LENS.replace("Random$ True", "Random$ True | NumCards$ 2"),
        LENS.replace("ValidTgts$ Player", "ValidTgts$ Creature"),
        BELL.replace("Random$ True", "Random$ True | RevealDefined$ Self"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
