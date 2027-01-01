//! D-1000. See docs/rules-notes/d1000-return-now-or-later.md.
use card_model::{Keyword, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId,
    layers::{chars, controller_of},
    testing::Scenario,
    turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const KEEP: &str = "Name:Test Lantern Keep\nManaCost:0\nTypes:Artifact\n\
 A:AB$ ChangeZone | Cost$ T | Origin$ Battlefield | Destination$ Exile | ValidTgts$ Creature.YouCtrl | RememberChanged$ True | SubAbility$ Now | SpellDescription$ Text.\n\
 SVar:Now:DB$ ChangeZone | Origin$ All | Destination$ Battlefield | Defined$ Remembered | ForgetChanged$ True | Optional$ True | SubAbility$ Otherwise\n\
 SVar:Otherwise:DB$ DelayedTrigger | Mode$ Phase | Phase$ End Of Turn | ConditionDefined$ Remembered | ConditionPresent$ Card | RememberObjects$ Remembered | Execute$ Later | SubAbility$ Clear\n\
 SVar:Later:DB$ ChangeZone | Origin$ Exile | Destination$ Battlefield | Defined$ DelayTriggerRemembered | WithCountersType$ Flying,Vigilance\n\
 SVar:Clear:DB$ Cleanup | ClearRemembered$ True\nOracle:Exile target creature you control. You may return it now or at the next end step.";
const FOX: &str = "Name:Test Lantern Fox\nManaCost:1\nTypes:Creature Fox\nPT:1/1\nOracle:";
const LOAN: &str = "Name:Test Lantern Loan\nManaCost:0\nTypes:Instant\nA:SP$ GainControl | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const KILL: &str = "Name:Test Lantern Fall\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const MAKE: &str = "Name:Test Lantern Swarm\nManaCost:0\nTypes:Instant\nA:SP$ Token | TokenScript$ test_lantern | SpellDescription$ Text.\nOracle:Text.";
fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(
            &[KEEP, FOX, LOAN, KILL, MAKE],
            &[(
                "test_lantern",
                "Name:Test Lantern Bee\nManaCost:no cost\nTypes:Creature Insect\nPT:1/1\nOracle:",
            )],
        ),
        1000,
    );
    sc.turn(A, Step::PostcombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    sc.card(A, Battlefield, "Test Lantern Keep");
    sc
}
#[test]
fn one_decision_after_exile_with_distinct_timing_and_entry_conditions() {
    for delayed in [false, true] {
        let mut sc = scene();
        let old = sc.card(B, Battlefield, "Test Lantern Fox");
        sc.card(A, Hand, "Test Lantern Loan");
        let mut s = Script::new(sc.build());
        let keep = s.find(A, Battlefield, "Test Lantern Keep").unwrap();
        let text = rules_text(s.st.card_def(keep)).join(" ");
        assert!(
            text.contains("may")
                && text.contains("If you don't")
                && text.contains("next end step")
                && text.contains("flying counter"),
            "{text}"
        );
        s.cast("Test Lantern Loan").target_object(old).pass_all();
        s.activate("Test Lantern Keep")
            .target_object(old)
            .pass_all();
        assert!(s.find(B, Exile, "Test Lantern Fox").is_some());
        assert!(matches!(s.kind(), ChoiceKind::ChooseOne { .. }));
        assert!(
            matches!(&s.options()[0],OptionDesc::Instruction{text,..} if text.contains("owner's control now"))
        );
        assert!(
            matches!(&s.options()[1],OptionDesc::Instruction{text,..} if text.contains("end step") && text.contains("vigilance counter")),
            "{:?}",
            s.options()
        );
        let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut replay] {
            g.pick(
                "when to return",
                |_, o| matches!(o,OptionDesc::Instruction{index,..} if *index==u8::from(delayed)),
            );
            assert_eq!(g.st.delayed.len(), usize::from(delayed));
            if delayed {
                assert!(g.find(B, Exile, "Test Lantern Fox").is_some());
                g.pass_all();
                assert_eq!(g.st.turn.step, Step::End);
                assert_eq!(g.st.stack[0].controller, A);
                g.pass_all();
            }
            let fox = g.find(B, Battlefield, "Test Lantern Fox").unwrap();
            assert_ne!(old, fox);
            assert_eq!(controller_of(&g.st, fox), B);
            for k in [Keyword::Flying, Keyword::Vigilance] {
                assert_eq!(chars(&g.st, fox).keywords.contains(&k), delayed);
            }
        }
        assert_eq!(s.st.state_hash(), replay.st.state_hash());
    }
}
#[test]
fn an_exiled_token_never_offers_a_return() {
    let mut sc = scene();
    sc.card(A, Hand, "Test Lantern Swarm");
    let mut s = Script::new(sc.build());
    s.cast("Test Lantern Swarm").pass_all();
    let bee = s.find(A, Battlefield, "Test Lantern Bee").unwrap();
    s.activate("Test Lantern Keep")
        .target_object(bee)
        .pass_all();
    assert_eq!(s.kind(), ChoiceKind::Priority);
    assert!(s.st.delayed.is_empty());
    assert!(s.find(A, Battlefield, "Test Lantern Bee").is_none());
}
#[test]
fn an_illegal_target_does_not_set_up_a_later_return() {
    let mut sc = scene();
    let fox = sc.card(A, Battlefield, "Test Lantern Fox");
    sc.card(B, Hand, "Test Lantern Fall");
    let mut s = Script::new(sc.build());
    s.activate("Test Lantern Keep")
        .target_object(fox)
        .pass()
        .cast("Test Lantern Fall")
        .target_object(fox)
        .pass_all()
        .pass_all();
    assert_eq!(s.kind(), ChoiceKind::Priority);
    assert!(s.st.delayed.is_empty());
    assert!(s.find(A, Graveyard, "Test Lantern Fox").is_some());
}
#[test]
fn a_changed_guard_or_missing_forget_is_not_an_exclusive_choice() {
    for bad in [
        KEEP.replace("ForgetChanged$ True", "ForgetChanged$ False"),
        KEEP.replace("ConditionPresent$ Card", "ConditionPresent$ Creature"),
        KEEP.replace("Origin$ Exile", "Origin$ Hand"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
