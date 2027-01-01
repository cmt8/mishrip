//! D-1807. See docs/rules-notes/d1807-one-color-output.md.
use card_model::describe::rules_text;
use engine_core::{
    GameConfig, OptionDesc, PlayerId,
    mana::ManaType::{Green, White},
    player_view,
    testing::Scenario,
    turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Spring Host";
const HOST: &str = "Name:Test Spring Host\nManaCost:2\nTypes:Creature Elf\nPT:2/2\n\
A:AB$ Mana | Cost$ T | Produced$ Combo G W | Each$ X | SpellDescription$ Text.\n\
SVar:X:Count$Valid Creature.Other+YouCtrl\nOracle:Text.";
const MIXED: &str = "Name:Test Spring Banner\nManaCost:G W\nTypes:Artifact\nOracle:";
const GREEN: &str = "Name:Test Summer Banner\nManaCost:G G\nTypes:Artifact\nOracle:";
const WHITE: &str = "Name:Test Winter Banner\nManaCost:W W\nTypes:Artifact\nOracle:";
const PET: &str = "Name:Test Golden Moth\nManaCost:1\nTypes:Creature Insect\nPT:1/1\nOracle:";
const BIG: &str = "Name:Test Autumn Banner\nManaCost:1 G G\nTypes:Artifact\nOracle:";

fn scene(host: &str, count: u32) -> Script {
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(&[host, MIXED, GREEN, WHITE, BIG, PET], &[]),
        1807,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 10);
    }
    sc.card(A, Battlefield, NAME);
    sc.card(B, Battlefield, "Test Golden Moth");
    for _ in 0..count {
        sc.card(A, Battlefield, "Test Golden Moth");
    }
    sc.cards(
        A,
        Hand,
        &[
            "Test Spring Banner",
            "Test Summer Banner",
            "Test Winter Banner",
            "Test Autumn Banner",
        ],
    );
    Script::new(sc.build())
}

#[test]
fn count_only_other_creatures_you_control_and_choose_a_single_color() {
    for (chosen, other) in [(Green, White), (White, Green)] {
        let mut s = scene(HOST, 2);
        let source = s.find(A, Battlefield, NAME).unwrap();
        let text = rules_text(s.st.card_def(source)).join(" ");
        assert!(
            text.contains("{G} or {W}") && text.contains("other creatures you control"),
            "{text}"
        );
        assert!(s.can_cast("Test Summer Banner") && s.can_cast("Test Winter Banner"));
        assert!(!s.can_cast("Test Spring Banner") && !s.can_cast("Test Autumn Banner"));
        s.tap(NAME, chosen);
        let pool = &s.st.player(A).mana_pool.amounts;
        assert_eq!(pool[chosen.index()], 2);
        assert_eq!(pool[other.index()], 0);
        assert!(s.st.stack.is_empty());
    }
}

#[test]
fn the_planner_preserves_the_color_choice_and_resumes_mid_payment() {
    let mut s = scene(HOST, 2);
    s.cast("Test Summer Banner");
    assert!(player_view(&s.st, B).decision.is_none());
    assert!(!s.has(|_, o| matches!(o, OptionDesc::TapForMana { mana: White, .. })));
    let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut replay] {
        g.tap(NAME, Green).pass_all();
        assert!(g.find(A, Battlefield, "Test Summer Banner").is_some());
        assert_eq!(g.st.player(A).mana_pool.amounts[Green.index()], 0);
    }
    assert_eq!(save_json(&s.st), save_json(&replay.st));
}

#[test]
fn each_and_amount_mean_different_things() {
    let mut s = scene(&HOST.replace("Each$ X", "Amount$ X"), 2);
    s.cast("Test Spring Banner").pay().pass_all();
    assert!(s.find(A, Battlefield, "Test Spring Banner").is_some());
    let fixed = scene(&HOST.replace("Each$ X", "Amount$ 1 | Each$ 2"), 0);
    assert!(fixed.can_cast("Test Winter Banner"));
    assert!(!fixed.can_cast("Test Spring Banner"));
    let one = scene(HOST, 1);
    assert!(!one.can_cast("Test Summer Banner"));
}

#[test]
fn unknown_amounts_and_independent_choices_stay_blocked() {
    for script in [
        HOST.replace("Each$ X", "Amount$ 2 | Each$ X"),
        HOST.replace("Each$ X", "Each$ 0"),
        HOST.replace("Each$ X", "Each$ Missing"),
        HOST.replace("Combo G W", "G W"),
        HOST.replace("Combo G W", "Combo G G"),
        HOST.replace("Combo G W", "Combo C G"),
        HOST.replace("Creature.Other+YouCtrl", "Creature.YouCtrl+tapped"),
    ] {
        assert!(!forge_test_blockers(&script).is_empty(), "{script}");
    }
}
