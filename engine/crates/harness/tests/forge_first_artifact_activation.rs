//! D-1333. First artifact activation, including prior and nested mana abilities.
use engine_core::mana::ManaType::{Blue, Green};
use engine_core::testing::Scenario;
use engine_core::turn::Step;
use engine_core::zones::Zone::{Battlefield, Hand};
use engine_core::{GameConfig, ObjectId, OptionDesc, PlayerId};
use harness::script::Script;
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const MAKER: &str = "Name:Test Lensmaker\nManaCost:0\nTypes:Enchantment\n\
 S:Mode$ ReduceCost | ValidCard$ Artifact.inZoneBattlefield | ValidSpell$ Activated.YouCtrl | Type$ Ability | Amount$ 2 | CheckSVar$ Used | SVarCompare$ LE1 | AffectedZone$ Battlefield | Description$ Text.\n\
 SVar:Used:Count$ThisTurnActivated_Activated.Artifact+YouCtrl+inZoneBattlefield\nOracle:Text.";
const VIAL: &str = "Name:Test Skylight\nManaCost:1\nTypes:Artifact\nA:AB$ GainLife | Cost$ 2 | LifeAmount$ 3 | SpellDescription$ Text.\nOracle:Text.";
const ROCK: &str = "Name:Test Crank\nManaCost:1\nTypes:Artifact\nA:AB$ Mana | Cost$ 1 T | Produced$ U | SpellDescription$ Text.\nOracle:Text.";
const FREE: &str = "Name:Test Pallet\nManaCost:1\nTypes:Artifact\nA:AB$ Mana | Cost$ T | Produced$ G | SpellDescription$ Text.\nOracle:Text.";
const GOAL: &str = "Name:Test Scenery\nManaCost:U U\nTypes:Artifact\nOracle:";
const FILTER: &str = "Name:Test Vane\nManaCost:1\nTypes:Artifact\nA:AB$ Mana | Cost$ 1 | Produced$ Any | SpellDescription$ Text.\nOracle:Text.";

fn setup(extra: &[&str], copies: usize) -> Scenario {
    let mut cards = vec![MAKER, VIAL, ROCK, FREE, GOAL, FILTER];
    cards.extend_from_slice(extra);
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&cards, &[]),
        1333,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 13);
    }
    for _ in 0..copies {
        sc.card(A, Battlefield, "Test Lensmaker");
    }
    sc.turn(A, Step::PrecombatMain);
    sc
}
fn offered(s: &Script, id: ObjectId) -> bool {
    s.has(|_, o| matches!(o,OptionDesc::ActivateAbility{source,..}if *source==id))
}

#[test]
fn first_nonmana_activation_is_free_only_once_and_resets_for_every_player() {
    let mut sc = setup(&[], 1);
    let vial = sc.card(A, Battlefield, "Test Skylight");
    let mut s = Script::new(sc.build());
    s.activate("Test Skylight").pay().pass_all();
    assert_eq!(s.st.player(A).life, 43);
    let mut s = Script::new(load_json(&save_json(&s.st)).unwrap());
    assert!(!offered(&s, vial));
    assert!(s.st.player(A).activated_artifact_this_turn);
    assert!(!s.st.player(B).activated_artifact_this_turn);
    while s.st.turn.active == A {
        s.pass();
    }
    assert!(!s.st.player(A).activated_artifact_this_turn);
    s.pass();
    assert!(offered(&s, vial));
}

#[test]
fn free_mana_ability_counts_before_the_reducer_exists() {
    let mut sc = setup(&[], 0);
    sc.card(A, Hand, "Test Lensmaker");
    sc.card(A, Battlefield, "Test Pallet");
    let vial = sc.card(A, Battlefield, "Test Skylight");
    let mut s = Script::new(sc.build());
    s.tap("Test Pallet", Green)
        .cast("Test Lensmaker")
        .pay()
        .pass_all();
    assert!(s.st.player(A).activated_artifact_this_turn);
    assert!(!offered(&s, vial));
}

#[test]
fn two_mana_abilities_cannot_both_receive_the_first_discount() {
    for forest in [false, true] {
        let mut sc = setup(&[], 1);
        sc.card(A, Hand, "Test Scenery");
        sc.cards(A, Battlefield, &["Test Crank"; 2]);
        if forest {
            sc.card(A, Battlefield, "Forest");
        }
        let mut s = Script::new(sc.build());
        assert_eq!(s.can_cast("Test Scenery"), forest);
        if forest {
            s.cast("Test Scenery").tap("Test Crank", Blue);
            let mut s = Script::new(load_json(&save_json(&s.st)).unwrap());
            s.tap("Forest", Green)
                .tap("Test Crank", Blue)
                .pay()
                .pass_all();
            assert!(s.find(A, Battlefield, "Test Scenery").is_some());
        }
    }
}

#[test]
fn repeatable_filter_pays_normal_price_for_subsequent_uses() {
    for forest in [false, true] {
        let mut sc = setup(&[], 1);
        sc.card(A, Hand, "Test Scenery");
        sc.card(A, Battlefield, "Test Vane");
        if forest {
            sc.card(A, Battlefield, "Forest");
        }
        let mut s = Script::new(sc.build());
        assert_eq!(s.can_cast("Test Scenery"), forest);
        if forest {
            s.cast("Test Scenery")
                .tap("Test Vane", Blue)
                .tap("Forest", Green)
                .tap("Test Vane", Blue);
            s.pay().pass_all();
            assert!(s.find(A, Battlefield, "Test Scenery").is_some());
        }
    }
}

#[test]
fn another_artifact_cannot_fund_the_discounted_first_activation() {
    let lens = ROCK
        .replace("Test Crank", "Test Lens")
        .replace("1 T", "3 T");
    let scene = GOAL.replace("Test Scenery", "Test Sky").replace("U U", "U");
    for forest in [false, true] {
        let mut sc = setup(&[&lens, &scene], 1);
        sc.card(A, Hand, "Test Sky");
        sc.cards(
            A,
            Battlefield,
            &["Test Lens", if forest { "Forest" } else { "Test Pallet" }],
        );
        let mut s = Script::new(sc.build());
        assert_eq!(s.can_cast("Test Sky"), forest);
        if forest {
            s.cast("Test Sky").pay().pass_all();
            assert!(s.find(A, Battlefield, "Test Sky").is_some());
        }
    }
}

#[test]
fn the_outer_activation_locks_before_mana_and_price_reductions_stack() {
    let vial = VIAL
        .replace("Test Skylight", "Test Window")
        .replace("Cost$ 2", "Cost$ 4 U");
    for (makers, forests, ok) in [(1, 2, false), (1, 3, true), (2, 0, false), (2, 1, true)] {
        let mut sc = setup(&[&vial], makers);
        sc.cards(A, Battlefield, &vec!["Forest"; forests]);
        sc.card(A, Battlefield, "Test Crank");
        let id = sc.card(A, Battlefield, "Test Window");
        let mut s = Script::new(sc.build());
        assert_eq!(offered(&s, id), ok, "{makers} {forests}");
        if ok {
            s.activate("Test Window").pay().pass_all();
            assert_eq!(s.st.player(A).life, 43);
            assert!(
                s.st.object(s.find(A, Battlefield, "Test Crank").unwrap())
                    .tapped
            );
        }
    }
}

#[test]
fn reject_other_counts_zones_or_players() {
    for (field, other) in [
        ("LE1", "LE2"),
        ("Activated.YouCtrl", "Activated.OppCtrl"),
        ("Artifact.inZoneBattlefield", "Artifact.inZoneHand"),
        ("AffectedZone$ Battlefield", "AffectedZone$ All"),
        ("Activated.Artifact+YouCtrl", "Activated.Creature+YouCtrl"),
    ] {
        assert!(
            !forge_test_blockers(&MAKER.replace(field, other)).is_empty(),
            "{field}"
        );
    }
}

#[test]
fn cycling_an_artifact_in_hand_does_not_use_the_discount() {
    let wheel = "Name:Test Hand Bell\nManaCost:1\nTypes:Artifact\nK:Cycling:1\nOracle:Text.";
    for forests in 0..=1 {
        let mut sc = setup(&[wheel], 1);
        sc.cards(A, Battlefield, &vec!["Forest"; forests]);
        let id = sc.card(A, Hand, "Test Hand Bell");
        let vial = sc.card(A, Battlefield, "Test Skylight");
        let mut s = Script::new(sc.build());
        assert_eq!(offered(&s, id), forests == 1);
        if forests == 1 {
            s.activate("Test Hand Bell").pay().pass_all();
            assert!(!s.st.player(A).activated_artifact_this_turn);
            assert!(offered(&s, vial));
        }
    }
}

#[test]
fn a_free_nonmana_activation_consumes_the_discount_too() {
    let free = VIAL
        .replace("Test Skylight", "Test Eraser")
        .replace("Cost$ 2", "Cost$ T");
    let mut sc = setup(&[&free], 1);
    sc.card(A, Battlefield, "Test Eraser");
    let vial = sc.card(A, Battlefield, "Test Skylight");
    let mut s = Script::new(sc.build());
    s.activate("Test Eraser").pass_all();
    assert!(!offered(&s, vial));
    assert_eq!(s.st.player(A).life, 43);
}

#[test]
fn a_free_rock_is_not_offered_if_it_would_use_up_the_needed_reduction() {
    let goal = "Name:Test Panorama\nManaCost:U G\nTypes:Enchantment\nOracle:";
    let mut sc = setup(&[goal], 1);
    sc.card(A, Hand, "Test Panorama");
    let rock = sc.card(A, Battlefield, "Test Pallet");
    sc.card(A, Battlefield, "Test Crank");
    let mut s = Script::new(sc.build());
    s.cast("Test Panorama");
    assert!(!s.has(|_, o| matches!(o,OptionDesc::TapForMana{source,..}if *source==rock)));
    s.tap("Test Crank", Blue)
        .tap("Test Pallet", Green)
        .pay()
        .pass_all();
    assert!(s.find(A, Battlefield, "Test Panorama").is_some());
}

#[test]
fn enough_artifact_taps_can_fund_the_regular_price_instead() {
    let lens = ROCK
        .replace("Test Crank", "Test Lens")
        .replace("1 T", "3 T");
    let scene = GOAL.replace("Test Scenery", "Test Sky").replace("U U", "U");
    for rocks in 2..=3 {
        let mut sc = setup(&[&lens, &scene], 1);
        sc.card(A, Hand, "Test Sky");
        sc.card(A, Battlefield, "Test Lens");
        sc.cards(A, Battlefield, &vec!["Test Pallet"; rocks]);
        let mut s = Script::new(sc.build());
        assert_eq!(s.can_cast("Test Sky"), rocks == 3);
        if rocks == 3 {
            s.cast("Test Sky").pay().pass_all();
            assert!(s.find(A, Battlefield, "Test Sky").is_some());
        }
    }
}
