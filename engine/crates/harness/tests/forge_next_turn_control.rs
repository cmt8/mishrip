//! D-582. See docs/rules-notes/d582-next-turn-control.md.
use card_model::{EffectBoundary, describe::rules_text};
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, PlayerId, Response,
    client::{EventView, Seat},
    layers::controller_of,
    mana::ManaType::Red,
    testing::Scenario,
    turn::Step,
    zones::Zone::{Battlefield, Hand},
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const WATCH: &str = "Name:Test Borrowed Spark\nManaCost:2\nTypes:Enchantment\n\
 T:Mode$ TapsForMana | ValidCard$ Artifact | Activator$ Opponent | TriggerZones$ Battlefield | Execute$ Borrow | TriggerDescription$ Text.\n\
 SVar:Borrow:DB$ GainControl | Defined$ TriggeredCardLKICopy | LoseControl$ UntilTheEndOfYourNextTurn\n\
 Oracle:Whenever an opponent taps an artifact for mana, gain control of that artifact until the end of your next turn.";
const ROCK: &str = "Name:Test Spark Stone\nManaCost:1\nTypes:Artifact\nA:AB$ Mana | Cost$ T | Produced$ R | SpellDescription$ Text.\nOracle:Text.";
const EXTRA: &str = "Name:Test Spark Day\nManaCost:0\nTypes:Instant\nA:SP$ AddTurn | ValidTgts$ Player | NumTurns$ 1 | SpellDescription$ Text.\nOracle:Text.";
const PREVENT: &str = "Name:Test Spark Sunset\nManaCost:0\nTypes:Enchantment\n\
 R:Event$ BeginTurn | ActiveZones$ Battlefield | ValidPlayer$ Opponent | ExtraTurn$ True | Skip$ True | Description$ Text.\nOracle:Text.";
const REMOVE: &str = "Name:Test Spark Hush\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Permanent | SpellDescription$ Text.\nOracle:Text.";
const CLAIM: &str = "Name:Test Spark Claim\nManaCost:0\nTypes:Instant\nA:SP$ GainControl | ValidTgts$ Artifact | SpellDescription$ Text.\nOracle:Text.";
fn setup(player: PlayerId, skip: bool) -> (Script, ObjectId, ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[WATCH, ROCK, EXTRA, PREVENT, REMOVE, CLAIM], &[]),
        582,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B, C] {
        sc.library(p, "Forest", 12);
    }
    sc.cards(A, Hand, &["Test Spark Day", "Test Spark Hush"]);
    sc.card(B, Hand, "Test Spark Claim");
    if skip {
        sc.card(A, Battlefield, "Test Spark Sunset");
    }
    let rock = sc.card(A, Battlefield, "Test Spark Stone");
    let src = sc.card(player, Battlefield, "Test Borrowed Spark");
    (Script::new(sc.build()), rock, src)
}
fn reach(s: &mut Script, player: PlayerId, step: Step) {
    for _ in 0..140 {
        if s.kind() == ChoiceKind::Priority && (s.st.turn.active, s.st.turn.step) == (player, step)
        {
            return;
        }
        match s.kind() {
            ChoiceKind::Priority => s.pass(),
            ChoiceKind::DeclareAttackers | ChoiceKind::DeclareBlockers => {
                s.respond(Response::Pick(vec![]))
            }
            other => panic!("unexpected {other:?}"),
        };
    }
    panic!("never reached {player:?} {step:?}");
}

#[test]
fn ignore_a_tap_by_the_ability_controller() {
    let (mut s, rock, _) = setup(A, false);
    s.tap("Test Spark Stone", Red);
    assert!(s.st.stack.is_empty());
    assert_eq!(controller_of(&s.st, rock), A);
}

#[test]
fn the_source_can_leave_and_the_change_still_lasts_through_the_next_actual_turn() {
    for skip in [false, true] {
        let (mut s, rock, src) = setup(C, skip);
        let mut view = EventView::new(&s.st, Seat::Spectator);
        let text = rules_text(s.st.card_def(src)).join(" ");
        assert!(
            text.contains("an opponent taps an artifact for mana")
                && text.contains("gain control of")
                && text.contains("until the end of your next turn"),
            "{text}"
        );
        s.tap("Test Spark Stone", Red);
        assert_eq!(controller_of(&s.st, rock), A);
        s.cast("Test Spark Hush")
            .target_object(src)
            .pay()
            .pass_all()
            .pass_all();
        assert_eq!(controller_of(&s.st, rock), C);
        assert!(s.st.object(rock).tapped);
        assert_eq!(s.st.player(A).mana_pool.amounts[Red.index()], 1);
        assert!(view.redact(&s.events).iter().any(|e| matches!(
            e,
            Event::EffectEndsAt {
                controller: C,
                until: EffectBoundary::EndOfYourNextTurn,
                ..
            }
        )));
        s.cast("Test Spark Day").target_player(C).pay().pass_all();
        let mut loaded = Script::new(load_json(&save_json(&s.st)).unwrap());
        let n = s.events.len();
        for g in [&mut s, &mut loaded] {
            if skip {
                reach(g, B, Step::Upkeep);
                assert_eq!(controller_of(&g.st, rock), C);
            }
            reach(g, C, Step::Upkeep);
            assert_eq!(controller_of(&g.st, rock), C);
            assert!(!g.st.object(rock).tapped);
            reach(g, C, Step::End);
            assert_eq!(controller_of(&g.st, rock), C);
            reach(g, if skip { A } else { B }, Step::Upkeep);
            assert_eq!(controller_of(&g.st, rock), A);
        }
        assert_eq!(&s.events[n..], loaded.events);
        assert_eq!(s.st.state_hash(), loaded.st.state_hash());
    }
}

#[test]
fn ending_an_earlier_change_does_not_undo_the_newer_one() {
    let (mut s, rock, _) = setup(C, false);
    s.tap("Test Spark Stone", Red).pass_all();
    assert_eq!(controller_of(&s.st, rock), C);
    reach(&mut s, B, Step::Upkeep);
    s.cast("Test Spark Claim")
        .target_object(rock)
        .pay()
        .pass_all();
    assert_eq!(controller_of(&s.st, rock), B);
    reach(&mut s, A, Step::Upkeep);
    assert_eq!(controller_of(&s.st, rock), B);
}
#[test]
fn other_timing_and_combined_instructions_stay_blocked() {
    for bad in [
        WATCH.replace("UntilTheEndOfYourNextTurn", "UntilYourNextTurn"),
        WATCH.replace(
            "UntilTheEndOfYourNextTurn",
            "UntilTheEndOfYourNextTurn | AddKWs$ Haste",
        ),
        WATCH.replace("TriggeredCardLKICopy", "TriggeredActivator"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
