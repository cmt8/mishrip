//! D-2145. See docs/rules-notes/d2145-source-step-entry.md.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{GameConfig, PlayerId, testing::Scenario, turn::Step, zones::Zone::*};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Cloud Oracle";
const WALKER:&str="Name:Test Cloud Oracle
ManaCost:0
Types:Planeswalker
Loyalty:4
K:Flash
T:Mode$ Phase | Phase$ End of Turn | TriggerZones$ Battlefield | ValidPlayer$ You | IsPresent$ Card.Self+ThisTurnEntered | Execute$ Hide | TriggerDescription$ Text.
SVar:Hide:DB$ Phases | Defined$ Self
A:AB$ GainLife | Cost$ AddCounter<1/LOYALTY> | Planeswalker$ True | LifeAmount$ 2 | SpellDescription$ Text.
Oracle:Text.";
fn scene(walker: &str, active: PlayerId) -> Script {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(
            &[
                walker,
                "Name:Test Retreat\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | ValidTgts$ Permanent | Origin$ Battlefield | Destination$ Hand | SpellDescription$ Text.\nOracle:Text.",
            ],
            &[],
        ),
        2145,
    );
    sc.turn(active, Step::PostcombatMain);
    for p in [A, B] {
        sc.library(p, "Island", 12);
    }
    sc.cards(A, Hand, &[NAME, "Test Retreat"]);
    let mut s = Script::new(sc.build());
    if active == B {
        s.pass();
    }
    s.cast(NAME).pass_all();
    s
}
fn reach(s: &mut Script, player: PlayerId, step: Step) {
    for _ in 0..45 {
        if s.st.turn.active == player && s.st.turn.step == step {
            return;
        }
        s.pass();
    }
    panic!("did not reach {step:?}");
}
#[test]
fn phases_out_once_preserves_loyalty_and_does_not_reenter() {
    let mut s = scene(WALKER, A);
    let id = s.find(A, Battlefield, NAME).unwrap();
    let text = rules_text(s.st.card_def(id)).join(" ");
    assert!(
        text.contains("your end step")
            && text.contains("entered this turn")
            && text.contains("phases out"),
        "{text}"
    );
    s.activate(NAME).pass_all().pass_all();
    assert_eq!(s.st.stack.len(), 1);
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for game in [&mut s, &mut saved] {
        game.pass_all();
        assert_eq!(game.st.object(id).zone, PhasedOut);
        reach(game, B, Step::Upkeep);
        assert_eq!(game.st.object(id).zone, PhasedOut);
        reach(game, A, Step::Upkeep);
        assert_eq!(game.st.object(id).zone, Battlefield);
        assert_eq!(game.st.object(id).counters_of(CounterKind::LOYALTY), 5);
        reach(game, A, Step::End);
        assert!(game.st.stack.is_empty());
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
#[test]
fn unqualified_phase_triggers_still_watch_other_turns() {
    for restricted in [true, false] {
        let script = if restricted {
            WALKER.to_owned()
        } else {
            WALKER.replace("ValidPlayer$ You | ", "")
        };
        let mut s = scene(&script, B);
        let id = s.find(A, Battlefield, NAME).unwrap();
        s.pass_all();
        assert_eq!(s.st.turn.step, Step::End);
        assert_eq!(s.st.stack.len(), usize::from(!restricted));
        if !restricted {
            s.pass_all();
            assert_eq!(s.st.object(id).zone, PhasedOut);
        }
        reach(&mut s, A, Step::End);
        assert!(s.st.stack.is_empty());
        assert_eq!(s.st.object(id).zone, Battlefield);
    }
}
#[test]
fn departed_source_still_satisfies_its_entry_condition_on_resolution() {
    let gain = WALKER.replace(
        "DB$ Phases | Defined$ Self",
        "DB$ GainLife | Defined$ You | LifeAmount$ 3",
    );
    for (card, life) in [(WALKER, 40), (&gain, 43)] {
        let mut s = scene(card, A);
        let old = s.find(A, Battlefield, NAME).unwrap();
        s.pass_all();
        assert_eq!(s.st.stack.len(), 1);
        s.cast("Test Retreat")
            .target_object(old)
            .pass_all()
            .cast(NAME)
            .pass_all();
        let new = s.find(A, Battlefield, NAME).unwrap();
        assert_ne!(old, new);
        s.pass_all();
        assert_eq!(s.st.object(new).zone, Battlefield);
        assert_eq!(s.st.player(A).life, life);
    }
}
#[test]
fn unvalidated_self_conditions_stay_blocked() {
    for change in [
        "ThisTurnEntered+attacking",
        "ThisTurnEntered | PresentCompare$ EQ0",
        "ThisTurnEntered | PresentZone$ Hand",
    ] {
        assert!(!forge_test_blockers(&WALKER.replace("ThisTurnEntered", change)).is_empty());
    }
}
