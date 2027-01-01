//! D-2419. CR 120.3, 614.1c, 614.12, 702.54.
use card_model::{CounterKind::PlusOne, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const CUB: &str = "Test Glass Cub";
const GUIDE: &str = "Test Glass Guide";
const WOLF: &str = "Test Glass Wolf";
const MENTOR: &str = "Name:Test Glass Guide\nManaCost:0\nTypes:Creature Human\nPT:2/3\n\
 S:Mode$ Continuous | Affected$ Creature.Other+YouCtrl+Colorless | AddKeyword$ Bloodthirst:2 | Description$ Text.\nOracle:Text.";
const BEAR: &str =
    "Name:Test Glass Cub\nManaCost:0\nTypes:Creature Bear\nPT:2/2\nK:Bloodthirst:1\nOracle:Text.";
const HOUND: &str =
    "Name:Test Glass Wolf\nManaCost:0\nTypes:Creature Wolf\nPT:1/1\nK:Bloodthirst:X\nOracle:Text.";
const PING: &str = "Name:Test Glass Fire\nManaCost:0\nTypes:Instant\nA:SP$ DealDamage | ValidTgts$ Player | NumDmg$ 3 | SpellDescription$ Text.\nOracle:Text.";
const LOSS: &str = "Name:Test Glass Toll\nManaCost:0\nTypes:Instant\nA:SP$ LoseLife | Defined$ Opponent | LifeAmount$ 4 | SpellDescription$ Text.\nOracle:Text.";
const KILL: &str = "Name:Test Glass Shatter\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Permanent | SpellDescription$ Text.\nOracle:Text.";
fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[MENTOR, BEAR, HOUND, PING, LOSS, KILL], &[]),
        2419,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B, C] {
        sc.library(p, "Forest", 8);
    }
    sc
}
fn count(s: &Script, name: &str) -> u32 {
    s.st.object(s.find(A, Battlefield, name).unwrap())
        .counters_of(PlusOne)
}

#[test]
fn fixed_and_variable_instances_distinguish_damage_from_life_loss() {
    for damaged in [false, true] {
        let mut sc = scene();
        sc.cards(
            A,
            Hand,
            &[
                CUB,
                WOLF,
                "Test Glass Fire",
                "Test Glass Fire",
                "Test Glass Toll",
            ],
        );
        sc.card(B, Hand, "Test Glass Fire");
        let mut s = Script::new(sc.build());
        s.cast("Test Glass Toll").pass_all();
        s.cast("Test Glass Fire").target_player(A).pass_all();
        if damaged {
            s.cast("Test Glass Fire").target_player(B).pass_all();
            s.pass().cast("Test Glass Fire").target_player(C).pass_all();
        }
        s.cast(CUB).pass_all().cast(WOLF).pass_all();
        assert_eq!(count(&s, CUB), u32::from(damaged));
        assert_eq!(count(&s, WOLF), if damaged { 6 } else { 0 });
    }
}

#[test]
fn two_grants_and_the_printed_replacement_each_apply_once() {
    let mut sc = scene();
    let src = sc.card(A, Battlefield, GUIDE);
    sc.card(A, Battlefield, GUIDE);
    sc.cards(A, Hand, &[CUB, "Test Glass Fire"]);
    let mut s = Script::new(sc.build());
    let words = rules_text(s.st.card_def(src)).join(" ");
    assert!(words.to_lowercase().contains("bloodthirst 2"), "{words}");
    s.cast("Test Glass Fire")
        .target_player(B)
        .pass_all()
        .cast(CUB)
        .pass_all();
    assert_eq!(s.kind(), ChoiceKind::ChooseReplacement);
    assert_eq!(s.options().len(), 3);
    s.st = load_json(&save_json(&s.st)).unwrap();
    s.pick(
        "granted",
        |_, o| matches!(o,OptionDesc::Replacement{ability,..} if ability.granted),
    );
    s.pick(
        "printed",
        |_, o| matches!(o,OptionDesc::Replacement{ability,..} if !ability.granted),
    );
    assert_eq!(count(&s, CUB), 5);
}

#[test]
fn the_grant_is_checked_on_entry_and_excludes_the_source() {
    let mut sc = scene();
    sc.cards(A, Hand, &[GUIDE, CUB, "Test Glass Fire"]);
    sc.card(B, Hand, "Test Glass Shatter");
    let mut s = Script::new(sc.build());
    s.cast("Test Glass Fire")
        .target_player(C)
        .pass_all()
        .cast(GUIDE)
        .pass_all();
    assert_eq!(count(&s, GUIDE), 0);
    s.cast(CUB)
        .pass()
        .cast("Test Glass Shatter")
        .target(GUIDE)
        .pass_all()
        .pass_all();
    assert_eq!(count(&s, CUB), 1);
}

#[test]
fn the_opponents_history_resets_and_zero_fixed_replacements_need_no_choice() {
    let mut sc = scene();
    sc.turn(A, Step::PostcombatMain);
    sc.card(A, Battlefield, GUIDE);
    sc.cards(A, Hand, &[CUB, "Test Glass Fire"]);
    let mut s = Script::new(sc.build());
    s.cast("Test Glass Fire").target_player(B).pass_all();
    for _ in 0..100 {
        if s.st.turn.active == C {
            break;
        }
        s.pass();
    }
    assert_eq!(s.st.turn.active, C);
    for _ in 0..60 {
        if s.st.turn.active == A && s.st.turn.step == Step::PrecombatMain {
            break;
        }
        s.pass();
    }
    s.cast(CUB).pass_all();
    assert_eq!(s.kind(), ChoiceKind::Priority);
    assert_eq!(count(&s, CUB), 0);
}

#[test]
fn reject_undefined_or_invalid_bloodthirst_numbers() {
    for arg in ["", "0", "-1", "2:3", "Y", "4294967296"] {
        let bad = BEAR.replace("Bloodthirst:1", &format!("Bloodthirst:{arg}"));
        assert!(!forge_test_blockers(&bad).is_empty(), "{arg}");
    }
}
