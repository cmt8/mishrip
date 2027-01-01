//! D-242. A bounded player policy for repeated nonmana activations.

use ai::{REPEAT_ACTIVATIONS, RandomAgent};
use engine_core::{
    Agent, GameConfig, OptionDesc, PlayerId, Response, player_view, testing::Scenario, turn::Step,
    zones::Zone,
};
use harness::{forge_test_catalog, script::Script};

#[test]
fn multiple_free_activations_keep_separate_budgets_and_refresh_each_turn() {
    let card = "Name:Test Balloon\nManaCost:1\nTypes:Creature Construct\nPT:1/1\n\
        A:AB$ Pump | Cost$ 0 | Defined$ Self | KW$ Flying | Duration$ Permanent | SpellDescription$ Text.\n\
        A:AB$ Debuff | Cost$ 0 | Defined$ Self | Keywords$ Flying | Duration$ Permanent | SpellDescription$ Text.\nOracle:Text.";
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[card], &[]),
        242,
    );
    let p = PlayerId(0);
    for owner in [p, PlayerId(1)] {
        sc.library(owner, "Forest", 10);
    }
    for _ in 0..2 {
        sc.card(p, Zone::Battlefield, "Test Balloon");
    }
    sc.turn(p, Step::PrecombatMain);
    let s = Script::new(sc.build());
    let mut view = player_view(&s.st, p);
    let mut agent = RandomAgent::new(242);
    let d = s.decision();
    let slots: Vec<_> = d
        .options
        .iter()
        .enumerate()
        .filter_map(|(i, o)| matches!(o, OptionDesc::ActivateAbility { .. }).then_some(i))
        .collect();
    assert_eq!(slots.len(), 4);
    for _ in 0..2 {
        let mut counts = vec![0; d.options.len()];
        for _ in 0..250 {
            let Response::Pick(choice) = agent.decide(&view, d) else {
                panic!("expected a priority action")
            };
            assert_eq!(choice.len(), 1);
            counts[choice[0]] += 1;
        }
        for &i in &slots {
            assert_eq!(counts[i], REPEAT_ACTIVATIONS);
        }
        view.turn_number += 1;
    }
}
