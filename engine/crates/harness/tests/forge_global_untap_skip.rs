//! D-2809. CR 502, 503, 614.10, 616.1 and 702.26m.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, player_view,
    testing::Scenario,
    turn::{
        Step,
        TimeOfDay::{Day, Night},
    },
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const FOG: &str = "Test Late Winter";
const REFRESH: &str = "Test Mountain Dawn";
const CLOCK: &str = "Name:Test Late Winter\nManaCost:1 U\nTypes:Enchantment\n\
R:Event$ BeginPhase | ActiveZones$ Battlefield | Phase$ Untap | Skip$ True | Description$ Text.\n\
T:Mode$ Phase | Phase$ Upkeep | ValidPlayer$ You | TriggerZones$ Battlefield | Execute$ Toll | TriggerDescription$ Text.\n\
SVar:Toll:DB$ Sacrifice | UnlessPayer$ You | UnlessCost$ U\nOracle:Text.";
const SUN: &str = "Name:Test Mountain Dawn\nManaCost:0\nTypes:Instant\nA:SP$ UntapAll | ValidCards$ Permanent | SpellDescription$ Text.\nOracle:Text.";
const SKIP: &str = "Name:Test Hibernation\nManaCost:0\nTypes:Instant\nA:SP$ SkipPhase | Defined$ You | Step$ Untap | SpellDescription$ Text.\nOracle:Text.";
const WARMTH: &str = "Name:Test Mountain Heat\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Enchantment | SpellDescription$ Text.\nOracle:Text.";
const CAT: &str =
    "Name:Test Mountain Cat\nManaCost:1\nTypes:Creature Cat\nPT:1/1\nK:Phasing\nOracle:Phasing";
fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::free_for_all(2),
        forge_test_catalog(&[CLOCK, SUN, SKIP, WARMTH, CAT], &[]),
        2809,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 12);
    }
    sc.turn(B, Step::End);
    sc
}
fn next(s: &mut Script, player: PlayerId) {
    let turn = s.st.turn.turn_number;
    for _ in 0..48 {
        if s.st.turn.turn_number > turn {
            break;
        }
        s.pass();
    }
    assert_eq!(
        (s.st.turn.turn_number, s.st.turn.active),
        (turn + 1, player)
    );
}
#[test]
fn no_step_event_phasing_or_day_change_and_other_untaps_still_work() {
    for skip in [false, true] {
        let mut sc = scene();
        sc.st.time_of_day = Some(Day);
        if skip {
            sc.card(B, Battlefield, FOG);
        }
        let land = sc.card(A, Battlefield, "Island");
        sc.tapped(land);
        let cat = sc.card(A, Battlefield, "Test Mountain Cat");
        sc.card(A, Hand, REFRESH);
        let mut s = Script::new(sc.build());
        next(&mut s, A);
        assert_eq!(s.st.turn.step, Step::Upkeep);
        assert_eq!(
            s.count(|e| matches!(e, Event::StepBegan { step: Step::Untap })),
            usize::from(!skip)
        );
        assert_eq!(s.st.object(land).tapped, skip);
        assert_eq!(
            s.st.object(cat).zone,
            if skip { Battlefield } else { PhasedOut }
        );
        assert_eq!(s.st.time_of_day, Some(if skip { Day } else { Night }));
        s.cast(REFRESH).pass_all();
        assert!(!s.st.object(land).tapped);
    }
}
#[test]
fn upkeep_payment_affects_subsequent_turns_without_reviving_the_missed_step() {
    for pay in [false, true] {
        let mut sc = scene();
        let lock = sc.card(A, Battlefield, FOG);
        let a = sc.card(A, Battlefield, "Forest");
        let b = sc.card(B, Battlefield, "Mountain");
        sc.tapped(a);
        sc.tapped(b);
        let island = sc.card(A, Battlefield, "Island");
        let mut s = Script::new(sc.build());
        assert!(
            rules_text(s.st.card_def(lock))
                .join(" ")
                .contains("Players skip their untap steps")
        );
        next(&mut s, A);
        assert_eq!(s.st.turn.step, Step::Upkeep);
        assert_eq!(s.st.stack.len(), 1);
        s.pass_all();
        assert_eq!((s.who(), s.kind()), (A, ChoiceKind::PayUnlessCost));
        s.pick("upkeep", |_, o| {
            if pay {
                matches!(o, OptionDesc::Accept)
            } else {
                matches!(o, OptionDesc::Decline)
            }
        })
        .pay();
        assert_eq!(s.st.object(island).tapped, pay);
        assert_eq!(s.find(A, Battlefield, FOG).is_some(), pay);
        assert!(s.st.object(a).tapped);
        next(&mut s, B);
        assert_eq!(s.st.object(b).tapped, pay);
        assert!(s.st.stack.is_empty());
    }
}
#[test]
fn choose_which_skip_to_use_and_preserve_the_other_across_save() {
    for consume in [false, true] {
        let mut sc = scene();
        sc.card(B, Battlefield, FOG);
        let land = sc.card(A, Battlefield, "Forest");
        sc.tapped(land);
        sc.cards(A, Hand, &["Test Hibernation", "Test Mountain Heat"]);
        let mut s = Script::new(sc.build());
        s.pass().cast("Test Hibernation").pass_all();
        next(&mut s, A);
        assert_eq!((s.kind(), s.who()), (ChoiceKind::ChooseReplacement, A));
        assert!(player_view(&s.st, B).decision.is_none());
        assert_eq!(s.options().len(), 2);
        let mut restored = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut restored] {
            g.pick("skip", |_, o| {
                matches!(o, OptionDesc::Lasting { .. }) == consume
            });
            assert_eq!(g.st.turn.step, Step::Upkeep);
            assert!(g.st.object(land).tapped);
            g.cast("Test Mountain Heat").target(FOG).pass_all();
            next(g, B);
            next(g, A);
            assert_eq!(g.st.object(land).tapped, !consume);
        }
        assert_eq!(s.st.state_hash(), restored.st.state_hash());
    }
}
#[test]
fn reject_conditional_skips_or_other_zones() {
    assert!(forge_test_blockers(CLOCK).is_empty());
    for bad in [
        CLOCK.replace("Skip$ True", "Skip$ False"),
        CLOCK.replace("Skip$ True", "Skip$ True | ValidPlayer$ You"),
        CLOCK.replace("Skip$ True", "Skip$ True | Optional$ True"),
        CLOCK.replace("ActiveZones$ Battlefield", "ActiveZones$ Graveyard"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
