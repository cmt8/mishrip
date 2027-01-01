//! D-533. See docs/rules-notes/d533-paired-sacrifice.md.
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, player_view, testing::Scenario, turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const RETURN: &str = "Name:Test Mire Beast\nManaCost:1\nTypes:Creature Beast\nPT:2/1\n\
A:AB$ ChangeZone | Cost$ Sac<1/Swamp> Sac<1/Forest> | Origin$ Graveyard | Destination$ Hand | ActivationZone$ Graveyard | SpellDescription$ Text.\nOracle:Text.";
const DUAL: &str = "Name:Test Dripping Mire\nManaCost:no cost\nTypes:Land Swamp Forest\nOracle:";
fn setup() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(&[RETURN, DUAL], &[]),
        533,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 15);
    }
    sc.turn(A, Step::PrecombatMain);
    sc.card(A, Graveyard, "Test Mire Beast");
    sc
}
#[test]
fn cr_118_10_one_permanent_cannot_pay_twice() {
    let mut sc = setup();
    sc.card(A, Battlefield, "Test Dripping Mire");
    sc.card(B, Battlefield, "Test Dripping Mire");
    let s = Script::new(sc.build());
    assert!(!s.has(|_, o| matches!(o, OptionDesc::ActivateAbility { .. })));
}
#[test]
fn cr_602_2b_leave_the_only_eligible_permanent_for_the_second_choice() {
    let mut sc = setup();
    let dual = sc.card(A, Battlefield, "Test Dripping Mire");
    let first = sc.card(A, Battlefield, "Swamp");
    let other = sc.card(A, Battlefield, "Swamp");
    let mut s = Script::new(sc.build());
    s.activate("Test Mire Beast");
    assert_eq!(s.kind(), ChoiceKind::Sacrifice);
    assert_eq!(s.options().len(), 2);
    assert!(!s.has(|_, o| matches!(o,OptionDesc::Card{card}if *card==dual)));
    assert!(player_view(&s.st, B).decision.is_none());
    let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut replay] {
        g.pick(
            "swamp",
            |_, o| matches!(o,OptionDesc::Card{card}if *card==first),
        );
        if g.kind() == ChoiceKind::Sacrifice {
            assert_eq!(g.options().len(), 1);
            g.pick(
                "dual",
                |_, o| matches!(o,OptionDesc::Card{card}if *card==dual),
            )
            .keep_graveyard_order();
        }
        assert!(g.find(A, Graveyard, "Test Dripping Mire").is_some());
        assert!(g.find(A, Graveyard, "Swamp").is_some());
        assert_eq!(g.find(A, Battlefield, "Swamp"), Some(other));
        assert!(g.find(A, Hand, "Test Mire Beast").is_none());
        g.pass_all();
        assert!(g.find(A, Hand, "Test Mire Beast").is_some());
    }
    assert_eq!(save_json(&s.st), save_json(&replay.st));
}
#[test]
fn reject_larger_sets_and_unsupported_combinations() {
    for script in [
        RETURN.replace("Sac<1/Swamp>", "Sac<2/Swamp>"),
        RETURN.replace("Sac<1/Forest>", "Sac<1/Forest> Sac<1/Island>"),
        RETURN.replace("Sac<1/Swamp>", "1 Sac<1/Swamp>"),
    ] {
        assert!(!forge_test_blockers(&script).is_empty(), "{script}");
    }
}
