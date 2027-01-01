//! D-252b. Invented cards. See docs/rules-notes/d252b-mana-filters.md.
use ai::HeuristicAgent;
use engine_core::mana::ManaType::{Blue, Green, Red, White};
use engine_core::testing::Scenario;
use engine_core::zones::Zone::{Battlefield, Hand};
use engine_core::{Agent, ChoiceKind, GameConfig, OptionDesc, PlayerId, Primitive, Response};
use harness::script::Script;
use harness::{forge_test_blockers, forge_test_catalog};

const P: PlayerId = PlayerId(0);
const Q: PlayerId = PlayerId(1);
const NAME: &str = "Test Cloud Gateway";
const PRISM: &str = "Name:Test Copper Prism\nManaCost:0\nTypes:Artifact\n\
    A:AB$ Mana | Cost$ 1 | Produced$ Any | SpellDescription$ Text.\nOracle:Text.";
const WEAVER: &str = "Name:Test Copper Weaver\nManaCost:0\nTypes:Creature Human\nPT:1/1\n\
    A:AB$ Mana | Cost$ G | Produced$ Combo R W | SpellDescription$ Text.\nOracle:Text.";
const CUBE: &str = "Name:Test Copper Cube\nManaCost:0\nTypes:Artifact\n\
    A:AB$ Mana | Cost$ 1 | Produced$ R | SpellDescription$ Text.\n\
    A:AB$ GainLife | Cost$ R T | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";
const REDUCER: &str = "Name:Test Copper Steward\nManaCost:1\nTypes:Creature Human\nPT:2/2\n\
    S:Mode$ ReduceCost | Type$ Ability | ValidCard$ Artifact.YouCtrl | AffectedZone$ Battlefield | Amount$ 1 | Description$ Text.\nOracle:Text.";

fn setup(extra: &[&str], cost: &str) -> Scenario {
    let goal = format!("Name:{NAME}\nManaCost:{cost}\nTypes:Artifact\nOracle:");
    let mut all = vec![&goal[..], PRISM, WEAVER, CUBE, REDUCER];
    all.extend_from_slice(extra);
    let mut sc = Scenario::new(GameConfig::commander(2), forge_test_catalog(&all, &[]), 252);
    for seat in [P, Q] {
        sc.library(seat, "Forest", 20);
    }
    sc.card(P, Hand, NAME);
    sc
}

#[test]
fn cr_605_3c_repeat_same_filter_during_one_payment() {
    let lens = PRISM.replace("Prism", "Lens").replace("Cost$ 1", "Cost$ 2");
    for count in 0..=4 {
        let mut sc = setup(&[&lens], "U R");
        let lens = sc.card(P, Battlefield, "Test Copper Lens");
        for _ in 0..count {
            sc.card(P, Battlefield, "Forest");
        }
        let mut s = Script::new(sc.build());
        assert_eq!(s.can_cast(NAME), count == 4);
        if count != 4 {
            continue;
        }
        s.cast(NAME);
        for color in [Blue, Red] {
            s.tap("Forest", Green);
            assert!(!s.has(|_, o| matches!(o,OptionDesc::TapForMana{source,..} if *source==lens)));
            s.tap("Forest", Green).tap("Test Copper Lens", color);
            assert!(!s.st.object(lens).tapped);
        }
        s.pass_all();
        assert!(s.find(P, Battlefield, NAME).is_some());
        assert_eq!(s.st.player(P).mana_pool.total(), 0);
    }
}

#[test]
fn cr_302_6_tapped_sick_creature_filters_only_the_specified_color() {
    for second in ["Island", "Forest"] {
        let mut sc = setup(&[], "W R");
        let weaver = sc.card(P, Battlefield, "Test Copper Weaver");
        sc.tapped(weaver);
        sc.sick(weaver);
        sc.cards(P, Battlefield, &["Forest", second]);
        let mut s = Script::new(sc.build());
        assert_eq!(s.can_cast(NAME), second == "Forest");
        s.tap("Forest", Green).tap("Test Copper Weaver", White);
        assert_eq!(s.st.player(P).mana_pool.amounts[White.index()], 1);
        assert!(s.st.stack.is_empty());
        if second == "Forest" {
            s.cast(NAME).pay().pass_all();
            assert!(s.find(P, Battlefield, NAME).is_some());
        }
    }
}

#[test]
fn cr_601_2g_same_permanent_can_filter_before_outer_tap() {
    let mut sc = setup(&[], "U");
    let cube = sc.card(P, Battlefield, "Test Copper Cube");
    sc.card(P, Battlefield, "Forest");
    let mut s = Script::new(sc.build());
    s.activate("Test Copper Cube").pay().pass_all();
    assert!(s.st.object(cube).tapped);
    assert_eq!(s.st.player(P).life, 41);
}

#[test]
fn cr_601_2g_manual_repetition_is_legal_but_automatic_choices_make_progress() {
    for heuristic in [false, true] {
        let mut sc = setup(&[], "W W R");
        sc.card(P, Battlefield, "Test Copper Prism");
        sc.cards(P, Battlefield, &["Plains", "Forest", "Forest"]);
        let mut s = Script::new(sc.build());
        s.tap("Plains", White)
            .tap("Forest", Green)
            .tap("Forest", Green);
        s.cast(NAME);
        // A legal self-conversion. The suggested payment for the
        // generic mana must keep the white unit instead.
        s.tap("Test Copper Prism", White);
        assert!(matches!(s.options()[0], OptionDesc::Mana { mana: Green }));
        s.pick("manual", |_, o| {
            matches!(o, OptionDesc::Mana { mana: White })
        });
        s.st = harness::load_json(&harness::save_json(&s.st)).unwrap();
        let mut agent = HeuristicAgent::new(1, s.st.catalog.clone());
        for _ in 0..8 {
            if s.kind() != ChoiceKind::PayMana {
                break;
            }
            let r = if heuristic {
                agent.decide(&engine_core::player_view(&s.st, P), s.decision())
            } else {
                Response::Pick(vec![0])
            };
            s.respond(r);
        }
        assert_eq!(s.kind(), ChoiceKind::Priority);
        s.pass_all();
        assert!(s.find(P, Battlefield, NAME).is_some());
    }
}

#[test]
fn cr_601_2f_zero_cost_after_reduction_does_not_loop_or_bound_x_by_infinity() {
    for cost in ["U R", "X U"] {
        let mut sc = setup(&[], cost);
        sc.cards(
            P,
            Battlefield,
            &["Test Copper Steward", "Test Copper Prism"],
        );
        let mut s = Script::new(sc.build());
        if cost == "X U" {
            for _ in 0..3 {
                s.tap("Test Copper Prism", Green);
            }
        }
        s.cast(NAME);
        if cost == "X U" {
            assert_eq!(s.decision().prim, Primitive::PickNumber { min: 0, max: 3 });
            s.respond(Response::Number(3));
        }
        for _ in 0..5 {
            if s.kind() != ChoiceKind::PayMana {
                break;
            }
            s.respond(Response::Pick(vec![0]));
        }
        assert_eq!(s.kind(), ChoiceKind::Priority);
        s.pass_all();
        assert!(s.find(P, Battlefield, NAME).is_some());
    }
}

#[test]
fn filter_validation_checks_the_life_input_and_rejects_unsupported_combinations() {
    assert!(forge_test_blockers(&PRISM.replace("Cost$ 1", "Cost$ B PayLife<1>")).is_empty());
    for bad in [
        PRISM.replace("Cost$ 1", "Cost$ 0"),
        PRISM.replace("Cost$ 1", "Cost$ X"),
        PRISM.replace("Cost$ 1", "Cost$ B B PayLife<1>"),
        PRISM.replace("Produced$ Any", "Produced$ B | Amount$ 2"),
        PRISM.replace("Produced$ Any", "Produced$ B R"),
        PRISM.replace(
            "Produced$ Any",
            "Produced$ B | RestrictValid$ Spell.Creature",
        ),
        PRISM
            .replace("Produced$ Any", "Produced$ B | SubAbility$ Bonus")
            .replace(
                "Oracle:",
                "SVar:Bonus:DB$ GainLife | LifeAmount$ 1 | Defined$ You\nOracle:",
            ),
    ] {
        let errors = forge_test_blockers(&bad);
        assert!(
            errors.iter().any(|e| e == "Mana:cost" || e == "cost:X"),
            "{bad}: {errors:?}"
        );
    }
}

#[test]
fn cr_605_3a_tapping_a_creature_for_mana_does_not_consume_its_filter() {
    let dual = WEAVER.replace("Weaver", "Twin").replace(
        "A:AB$ Mana",
        "A:AB$ Mana | Cost$ T | Produced$ G | SpellDescription$ Text.\nA:AB$ Mana",
    );
    let risky = "Name:Test Copper Toll\nManaCost:no cost\nTypes:Land\n\
        A:AB$ Mana | Cost$ T PayLife<1> | Produced$ W | SpellDescription$ Text.\nOracle:Text.";
    let mut sc = setup(&[&dual, risky], "W");
    let source = sc.card(P, Battlefield, "Test Copper Twin");
    sc.card(P, Battlefield, "Test Copper Toll");
    let mut s = Script::new(sc.build());
    s.cast(NAME).tap("Test Copper Twin", Green);
    assert!(s.st.object(source).tapped);
    let mut agent = HeuristicAgent::new(1, s.st.catalog.clone());
    let response = agent.decide(&engine_core::player_view(&s.st, P), s.decision());
    s.respond(response).pass_all();
    assert!(s.find(P, Battlefield, NAME).is_some());
    assert_eq!(s.st.player(P).life, 40);
}
