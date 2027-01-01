//! D-1458. A legal activation doesn't imply the planar die exists.
use card_model::describe::rules_text;
use engine_core::{
    Event, GameConfig, OptionDesc, PlayerId, mana::ManaType::Colorless, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Silent Stone";
const STONE: &str = "Name:Test Silent Stone\nManaCost:3\nTypes:Artifact\n\
A:AB$ Mana | Cost$ T | Produced$ C | SpellDescription$ Text.\n\
A:AB$ RollPlanarDice | Cost$ T | SorcerySpeed$ True | SpellDescription$ Text.\nOracle:{T}: Add {C}.\\n{T}: Roll the planar die. Activate only as a sorcery.";
const POKE: &str = "Name:Test Silent Charm\nManaCost:0\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";
fn scene(config: GameConfig, step: Step) -> Script {
    let mut sc = Scenario::new(config, forge_test_catalog(&[STONE, POKE], &[]), 1458);
    sc.turn(A, step);
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    let id = sc.card(A, Battlefield, NAME);
    sc.card(B, Hand, "Test Silent Charm");
    let s = Script::new(sc.build());
    let words = rules_text(s.st.card_def(id)).join(" ");
    assert!(
        words.contains("planar die") && words.contains("sorcery"),
        "{words}"
    );
    s
}
#[test]
fn timing_and_stack_are_distinct_from_the_mana_ability() {
    for config in [GameConfig::commander(2), GameConfig::constructed_1v1()] {
        let mut s = scene(config.clone(), Step::BeginningOfCombat);
        let id = s.find(A, Battlefield, NAME).unwrap();
        assert!(!s.has(|_, o| matches!(o,OptionDesc::ActivateAbility{source,..} if *source==id)));
        s.tap(NAME, Colorless);
        assert_eq!(s.st.player(A).mana_pool.amounts[Colorless.index()], 1);
        assert!(s.st.stack.is_empty());
        let mut s = scene(config, Step::PrecombatMain);
        let id = s.find(A, Battlefield, NAME).unwrap();
        let rng = s.st.rng.clone();
        s.activate(NAME);
        assert!(s.st.object(id).tapped);
        assert_eq!(s.st.stack.len(), 1);
        s.pass().cast("Test Silent Charm").pay().pass_all();
        let mut g = Script::new(load_json(&save_json(&s.st)).unwrap());
        for t in [&mut s, &mut g] {
            t.pass_all();
            assert!(t.st.stack.is_empty());
            assert_eq!(t.st.rng, rng);
            assert_eq!(t.st.player(A).mana_pool.amounts[Colorless.index()], 0);
            assert_eq!(t.count(|e| matches!(e, Event::DiceRolled { .. })), 0);
        }
        assert_eq!(s.st.state_hash(), g.st.state_hash());
    }
}
#[test]
fn unrelated_rolls_and_results_stay_blocked() {
    for bad in [
        STONE.replace("SorcerySpeed$ True", "SorcerySpeed$ False"),
        STONE.replace("RollPlanarDice", "RollPlanarDice | Number$ 2"),
        STONE.replace("RollPlanarDice", "RollPlanarDice | ResultSVar$ Face"),
        STONE.replace("RollPlanarDice", "RollPlanarDice | SubAbility$ Reward"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
