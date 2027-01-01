//! D-715. See docs/rules-notes/d715-object-count.md.
use card_model::{CounterKind, CounterName};
use engine_core::{GameConfig, PlayerId, testing::Scenario, turn::Step, zones::Zone::*};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Wind Quest";
const QUEST: &str = "Name:Test Wind Quest\nManaCost:2\nTypes:Enchantment\n\
T:Mode$ Phase | Phase$ End of Turn | ValidPlayer$ You | TriggerZones$ Battlefield | IsPresent$ Card.Self+counters_GE2_QUEST | PresentCompare$ EQ1 | Execute$ Back | TriggerDescription$ Text.\n\
SVar:Back:DB$ ChangeZone | ValidTgts$ Creature.YouCtrl | TargetMin$ 0 | TargetMax$ 1 | Origin$ Battlefield | Destination$ Exile | RememberChanged$ True | SubAbility$ Return\n\
SVar:Return:DB$ ChangeZone | Defined$ Remembered | Origin$ All | Destination$ Battlefield | SubAbility$ Forget\n\
SVar:Forget:DB$ Cleanup | ClearRemembered$ True\nOracle:At the beginning of your end step, if this enchantment has two or more quest counters on it, exile up to one target creature you control, then return it to the battlefield under its owner's control.";
const BEAR: &str = "Name:Test Wind Bear\nManaCost:G\nTypes:Creature Bear\nPT:1/2\nOracle:";
const CUT: &str = "Name:Test Lift Quest\nManaCost:0\nTypes:Instant\nA:SP$ RemoveCounter | ValidTgts$ Permanent | CounterType$ QUEST | CounterNum$ All | SpellDescription$ Text.\nOracle:Text.";
const STOP: &str = "Name:Test End Quest\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Enchantment | SpellDescription$ Text.\nOracle:Destroy target enchantment.";
#[test]
fn cr_603_4_one_source_with_several_counters_and_a_second_check_on_resolution() {
    for (n, response, blink) in [
        (1, None, false),
        (2, None, true),
        (3, Some("Test Lift Quest"), false),
        (4, Some("Test End Quest"), true),
    ] {
        let mut sc = Scenario::new(
            GameConfig::commander(2),
            forge_test_catalog(&[QUEST, BEAR, CUT, STOP], &[]),
            715,
        );
        sc.turn(A, Step::PostcombatMain);
        for p in [A, B] {
            sc.library(p, "Forest", 3);
        }
        let src = sc.card(A, Battlefield, NAME);
        let quest = CounterKind::Named(CounterName::new("quest").unwrap());
        sc.counters(src, quest, n);
        let bear = sc.card(A, Battlefield, "Test Wind Bear");
        if let Some(reply) = response {
            sc.card(B, Hand, reply);
        }
        let mut s = Script::new(sc.build());
        s.pass_all();
        if n < 2 {
            assert!(s.st.stack.is_empty());
            continue;
        }
        s.target_object(bear);
        if let Some(reply) = response {
            s.pass().cast(reply).target_object(src).pass_all();
        }
        let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut replay] {
            g.pass_all();
            assert_eq!(
                g.find(A, Battlefield, "Test Wind Bear").unwrap() != bear,
                blink
            );
        }
        assert_eq!(s.st.state_hash(), replay.st.state_hash());
    }
}
#[test]
fn reject_a_different_count_or_union_with_other_objects() {
    for bad in [
        QUEST.replace("PresentCompare$ EQ1", "PresentCompare$ EQ2"),
        QUEST.replace("GE2_QUEST", "GE2_QUEST,Creature.YouCtrl"),
        QUEST.replace(
            "PresentCompare$ EQ1",
            "PresentCompare$ EQ1 | PresentZone$ Graveyard",
        ),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
