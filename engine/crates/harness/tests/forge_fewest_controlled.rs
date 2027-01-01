//! D-515. See docs/rules-notes/d515-fewest-controlled.md.
use engine_core::testing::Scenario;
use engine_core::turn::Step;
use engine_core::zones::Zone::{Battlefield, Hand};
use engine_core::{GameConfig, PlayerId, player_view};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const LESS: &str = "Name:Test Rocky Ascent\nManaCost:1 G\nTypes:Instant\n\
S:Mode$ ReduceCost | ValidCard$ Card.Self | Type$ Spell | Amount$ 1 | EffectZone$ All | CheckSVar$ X | SVarCompare$ EQ0 | Description$ Text.\n\
SVar:X:PlayerCountOpponents$LowestValid Land.Basic+YouCtrl\n\
A:SP$ GainLife | LifeAmount$ 2 | SpellDescription$ Text.\nOracle:Text.";
const COUNT: &str = "Name:Test Shared Climb\nManaCost:1\nTypes:Instant\n\
A:SP$ GainLife | LifeAmount$ X | SpellDescription$ Text.\n\
SVar:X:PlayerCountOpponents$LowestValid Land.Basic+YouCtrl\nOracle:Text.";
const ROCK: &str = "Name:Test Rock Land\nManaCost:no cost\nTypes:Land\nOracle:";
fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[LESS, COUNT, ROCK], &[]),
        515,
    );
    for p in [A, B, C] {
        sc.library(p, "Forest", 8);
    }
    sc.card(A, Battlefield, "Forest");
    sc.cards(A, Hand, &["Test Rocky Ascent", "Test Shared Climb"]);
    sc.cards(B, Battlefield, &["Forest"; 3]);
    sc.card(C, Battlefield, "Test Rock Land");
    sc.turn(A, Step::PrecombatMain);
    sc
}
#[test]
fn cr_601_2f_an_opponent_with_none_is_enough() {
    for has_basic in [false, true] {
        let mut sc = scene();
        if has_basic {
            sc.card(C, Battlefield, "Island");
        }
        let mut s = Script::new(sc.build());
        assert_eq!(s.can_cast("Test Rocky Ascent"), !has_basic);
        if !has_basic {
            let id = s.find(A, Hand, "Test Rocky Ascent").unwrap();
            let text = card_model::describe::rules_text(s.st.card_def(id)).join(" ");
            assert!(
                text.contains("an opponent controls no basic lands"),
                "{text}"
            );
            s.cast("Test Rocky Ascent");
            assert!(player_view(&s.st, B).decision.is_none());
            let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
            for g in [&mut s, &mut replay] {
                g.pay().pass_all();
                assert_eq!(g.st.player(A).life, 42);
            }
            assert_eq!(save_json(&s.st), save_json(&replay.st));
        }
    }
}
#[test]
fn cr_608_2h_count_opponents_separately_and_exclude_yourself() {
    let mut sc = scene();
    sc.cards(C, Battlefield, &["Island", "Mountain"]);
    let mut s = Script::new(sc.build());
    s.cast("Test Shared Climb").pay().pass_all();
    assert_eq!(s.st.player(A).life, 42);
}
#[test]
fn require_relative_control() {
    for bad in ["Land.Basic", "Land.Basic+OppCtrl", "Land.Unknown+YouCtrl"] {
        assert!(!forge_test_blockers(&LESS.replace("Land.Basic+YouCtrl", bad)).is_empty());
    }
}
