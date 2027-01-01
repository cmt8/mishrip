//! D-1115. A short self-reference in a cost identifies the source.
use card_model::{CounterKind::PlusOne, describe::rules_text};
use engine_core::{
    GameConfig, OptionDesc, PlayerId, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Moonlit Fox";
const FOX: &str = "Name:Test Moonlit Fox
ManaCost:1 G
Types:Creature Fox
PT:2/2
A:AB$ GainLife | Cost$ 1 T Sac<1/NICKNAME> | LifeAmount$ N | SpellDescription$ Text.
SVar:N:Sacrificed$CardPower
Oracle:Text.";
fn scene(card: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[card], &[]),
        1115,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    sc.turn(A, Step::PrecombatMain);
    sc.card(A, Battlefield, "Forest");
    sc
}
#[test]
fn only_the_activated_copy_is_sacrificed_and_its_modified_power_is_recorded() {
    let mut sc = scene(FOX);
    let source = sc.card(A, Battlefield, NAME);
    let other = sc.card(A, Battlefield, NAME);
    sc.counters(source, PlusOne, 3);
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(source)).join(" ");
    assert!(
        text.contains("Sacrifice this creature") && text.contains("power"),
        "{text}"
    );
    s.pick(
        "activate first",
        |_, o| matches!(o,OptionDesc::ActivateAbility{source:id,..} if *id==source),
    )
    .pay();
    assert_eq!(s.find(A, Battlefield, NAME), Some(other));
    assert!(s.find(A, Graveyard, NAME).is_some());
    assert_eq!(s.st.stack[0].sacrifices[0].power, Some(5));
    assert_eq!(s.st.player(A).life, 40);
    s.pass_all();
    assert_eq!(s.st.player(A).life, 45);
}
#[test]
fn tapped_or_summoning_sick_only_matters_with_the_tap_symbol() {
    for sick in [true, false] {
        for tap in [true, false] {
            let mut sc = scene(&FOX.replace("1 T Sac", if tap { "1 T Sac" } else { "1 Sac" }));
            let source = sc.card(A, Battlefield, NAME);
            if sick {
                sc.sick(source);
            } else {
                sc.tapped(source);
            }
            let mut s = Script::new(sc.build());
            assert_eq!(
                s.has(|_, o| matches!(o,OptionDesc::ActivateAbility{source:id,..} if *id==source)),
                !tap
            );
            if !tap {
                s.activate(NAME).pay().pass_all();
                assert_eq!(s.st.player(A).life, 42);
                assert!(s.find(A, Graveyard, NAME).is_some());
            }
        }
    }
}
#[test]
fn repeating_the_host_or_asking_for_two_is_not_a_single_sacrifice() {
    for cost in [
        "Sac<2/NICKNAME>",
        "Sac<1/NICKNAME> Sac<1/NICKNAME>",
        "Sac<1/CARDNAME> Sac<1/NICKNAME>",
        "Sac<1/NICKNAME.Other>",
    ] {
        assert!(
            !forge_test_blockers(&FOX.replace("Sac<1/NICKNAME>", cost)).is_empty(),
            "{cost}"
        );
    }
}
