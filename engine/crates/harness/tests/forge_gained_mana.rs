//! D-512. See docs/rules-notes/d512-gained-mana.md.
use engine_core::mana::ManaType::{Blue, Green};
use engine_core::testing::Scenario;
use engine_core::turn::Step;
use engine_core::zones::Zone::{Battlefield, Graveyard, Hand};
use engine_core::{GameConfig, OptionDesc, PlayerId, player_view};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const SOURCE: &str = "Name:Test Echo Warden\nManaCost:2 W\nTypes:Creature Angel\nPT:3/3\n\
A:AB$ GainLife | Cost$ U | LifeAmount$ 1 | SpellDescription$ Text.\n\
S:Mode$ Continuous | AffectedDefined$ Self | EffectZone$ Battlefield | GainsAbilitiesOf$ Creature.OppCtrl | GainsValidAbilities$ Activated | ManaConversion$ AnyType->AnyColor | Description$ Text.\nOracle:Text.";
const DONOR: &str = "Name:Test Wizard\nManaCost:2\nTypes:Creature Wizard\nPT:1/2\nA:AB$ GainLife | Cost$ U | LifeAmount$ 3 | SpellDescription$ Text.\nOracle:Text.";
const FILTER: &str = "Name:Test Wizard\nManaCost:2\nTypes:Creature Wizard\nPT:1/2\nA:AB$ Mana | Cost$ W T | Produced$ U U | SpellDescription$ Text.\nOracle:Text.";
const WORD: &str = "Name:Test Summer Word\nManaCost:U U\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";
const SECOND: &str = "Name:Test Echo Listener\nManaCost:2\nTypes:Creature Elf\nPT:2/2\n\
S:Mode$ Continuous | AffectedDefined$ Self | EffectZone$ Battlefield | GainsAbilitiesOf$ Angel.YouCtrl | GainsValidAbilities$ Activated | Description$ Text.\nOracle:Text.";
fn scene(source: &str, donor: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(&[source, donor, WORD, SECOND], &[]),
        512,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 9);
    }
    sc.card(A, Battlefield, "Test Echo Warden");
    sc.card(B, Battlefield, "Test Wizard");
    sc.card(A, Hand, "Test Summer Word");
    sc.turn(A, Step::PrecombatMain);
    sc
}
#[test]
fn cr_609_4b_retain_the_grant_through_save_and_reconstruction() {
    let mut sc = scene(SOURCE, DONOR);
    sc.cards(A, Battlefield, &["Forest", "Test Echo Listener"]);
    let mut s = Script::new(sc.build());
    let id = s.find(A, Battlefield, "Test Echo Warden").unwrap();
    let text = card_model::describe::rules_text(s.st.card_def(id)).join(" ");
    assert!(
        text.contains("any color to activate those abilities"),
        "{text}"
    );
    let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut replay] {
        let offered: Vec<_> = g
            .options()
            .iter()
            .filter_map(|o| match o {
                OptionDesc::ActivateAbility { source, ability } => Some((*source, *ability)),
                _ => None,
            })
            .collect();
        assert_eq!(offered.len(), 1);
        assert_eq!(offered[0].0, id);
        assert!(offered[0].1.gained_any_color);
        g.activate("Test Echo Warden");
        assert!(player_view(&g.st, B).decision.is_none());
        g.tap("Forest", Green).pass_all();
        assert_eq!(g.st.player(A).life, 23);
    }
    assert_eq!(save_json(&s.st), save_json(&replay.st));
}
#[test]
fn cr_113_7a_a_sacrifice_in_the_gained_cost_leaves_the_activation_on_the_stack() {
    let donor = DONOR.replace("Cost$ U", "Cost$ U Sac<1/CARDNAME/this creature>");
    let mut sc = scene(SOURCE, &donor);
    sc.card(A, Battlefield, "Forest");
    let mut s = Script::new(sc.build());
    s.activate("Test Echo Warden");
    let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut replay] {
        g.tap("Forest", Green);
        assert!(g.find(A, Graveyard, "Test Echo Warden").is_some());
        g.pass_all();
        assert_eq!(g.st.player(A).life, 23);
    }
    assert_eq!(save_json(&s.st), save_json(&replay.st));
}
#[test]
fn cr_611_3b_reserve_the_grant_until_payment() {
    let source = SOURCE.replace(
        "A:AB$ GainLife | Cost$ U | LifeAmount$ 1",
        "A:AB$ Mana | Cost$ Sac<1/CARDNAME/this creature> | Produced$ G",
    );
    let s = Script::new(scene(&source, DONOR).build());
    assert!(!s.has(|_, o| matches!(o, OptionDesc::ActivateAbility { .. })));
}
#[test]
fn cr_605_3_only_the_gained_mana_ability_can_spend_any_color() {
    for (donor, legal) in [
        (FILTER.to_string(), true),
        (FILTER.replace("Cost$ W", "Cost$ C"), false),
    ] {
        let mut sc = scene(SOURCE, &donor);
        sc.card(A, Battlefield, "Forest");
        let mut s = Script::new(sc.build());
        assert_eq!(s.can_cast("Test Summer Word"), legal);
        if legal {
            s.cast("Test Summer Word")
                .tap("Forest", Green)
                .tap("Test Echo Warden", Blue)
                .pay()
                .pass_all();
            assert_eq!(s.st.player(A).life, 21);
        }
    }
}
#[test]
fn reject_other_conversions() {
    for bad in [
        SOURCE.replace("AnyType->AnyColor", "AnyType->AnyType"),
        SOURCE.replace(
            "GainsValidAbilities$ Activated",
            "GainsValidAbilities$ Activated.!ManaAbility",
        ),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
