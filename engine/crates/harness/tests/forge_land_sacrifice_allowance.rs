//! D-519. See docs/rules-notes/d519-land-sacrifice-allowance.md.
use engine_core::testing::Scenario;
use engine_core::turn::Step;
use engine_core::zones::Zone::{Battlefield, Graveyard, Hand};
use engine_core::{ChoiceKind, GameConfig, OptionDesc, PlayerId, Response, player_view};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const SHIP: &str = "Name:Test Comet\nManaCost:1\nTypes:Artifact Spacecraft\nPT:3/4\nK:Station:4\n\
S:Mode$ Continuous | AffectedDefined$ Self | Affected$ Card.counters_GE4_CHARGE | AddType$ Creature | AddKeyword$ Flying | AddStaticAbility$ Salvage | Description$ STATION 4+ Flying,,,Text.\n\
SVar:Salvage:Mode$ Continuous | Affected$ Permanent.nonLand+YouOwn | Condition$ PlayerTurn | MayPlay$ True | MayPlayLimit$ 1 | RaiseCost$ Sac<1/Land> | EffectZone$ Battlefield | AffectedZone$ Graveyard | Description$ Text.\n\
Oracle:Station (Tap another creature you control: Put charge counters equal to its power on this Spacecraft. Station only as a sorcery.)";
const BIRD: &str = "Name:Test Bird\nManaCost:G\nTypes:Creature Bird\nPT:2/1\nOracle:";
const SEED: &str = "Name:Test Seed\nManaCost:0\nTypes:Artifact\nK:AlternateAdditionalCost:Sac<1/Artifact>:PayLife<5>\nOracle:Text.";
const BRIDGE: &str = "Name:Test Bridge\nManaCost:no cost\nTypes:Artifact Land\nOracle:";
const BURST: &str = "Name:Test Burst\nManaCost:no cost\nTypes:Land\n\
A:AB$ Mana | Cost$ T Sac<1/CARDNAME/this land> | Produced$ G | SpellDescription$ Text.\nOracle:Text.";
const ROCK: &str = "Name:Test Crank\nManaCost:0\nTypes:Artifact\n\
A:AB$ Mana | Cost$ T Sac<1/Creature> | Produced$ G | SpellDescription$ Text.\nOracle:Text.";
fn setup(n: u32) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(&[SHIP, BIRD, SEED, BRIDGE, BURST, ROCK], &[]),
        519,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 16);
    }
    sc.turn(A, Step::PrecombatMain);
    let source = sc.card(A, Battlefield, "Test Comet");
    sc.counters(source, card_model::CounterKind::CHARGE, n);
    sc
}
fn can(s: &Script) -> bool {
    s.has(|_, o| matches!(o, OptionDesc::ZoneCast { .. }))
}
fn cast(s: &mut Script) {
    s.pick("allowance", |_, o| matches!(o, OptionDesc::ZoneCast { .. }));
}
#[test]
fn cr_601_2g_tap_a_land_for_mana_and_then_sacrifice_it() {
    for n in [3, 4] {
        let mut sc = setup(n);
        sc.cards(A, Battlefield, &["Forest", "Forest"]);
        sc.cards(A, Graveyard, &["Test Bird"; 2]);
        sc.card(A, Hand, "Test Bird");
        let mut s = Script::new(sc.build());
        assert_eq!(can(&s), n >= 4);
        if n == 4 {
            cast(&mut s);
            s.pay();
            assert_eq!(s.kind(), ChoiceKind::Sacrifice);
            assert!(player_view(&s.st, B).decision.is_none());
            let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
            for g in [&mut s, &mut replay] {
                g.pick(
                    "used",
                    |s, o| matches!(o,OptionDesc::Card{card}if s.st.object(*card).tapped),
                )
                .pass_all();
                assert!(!can(g));
                assert!(g.find(A, Graveyard, "Forest").is_some());
                assert!(g.find(A, Battlefield, "Test Bird").is_some());
                assert!(g.can_cast("Test Bird"));
            }
            assert_eq!(save_json(&s.st), save_json(&replay.st));
        }
    }
}
#[test]
fn cr_118_10_a_mana_sacrifice_cannot_pay_for_the_spell_too() {
    for spare in [false, true] {
        let mut sc = setup(4);
        sc.card(A, Battlefield, "Test Burst");
        sc.card(A, Graveyard, "Test Bird");
        sc.card(B, Battlefield, "Forest");
        if spare {
            sc.card(A, Battlefield, "Island");
        }
        let mut s = Script::new(sc.build());
        assert_eq!(can(&s), spare);
        if spare {
            cast(&mut s);
            s.pay().respond(Response::Pick(vec![0])).pass_all();
            assert!(s.find(A, Graveyard, "Test Burst").is_some());
            assert!(s.find(A, Graveyard, "Island").is_some());
        }
    }
}
#[test]
fn cr_601_2h_disjoint_choices_for_a_separate_sacrifice() {
    let mut sc = setup(4);
    sc.cards(A, Battlefield, &["Test Bridge", "Forest"]);
    sc.card(A, Graveyard, "Test Seed");
    sc.life(A, 2);
    let mut s = Script::new(sc.build());
    cast(&mut s);
    if s.kind() == ChoiceKind::ChooseAdditionalCost {
        s.respond(Response::Pick(vec![0]));
    }
    assert_eq!(s.kind(), ChoiceKind::Sacrifice);
    s.pick(
        "land",
        |s, o| matches!(o,OptionDesc::Card{card}if s.name(*card)=="Test Bridge"),
    );
    assert_eq!(s.options().len(), 1);
    s.respond(Response::Pick(vec![0])).pass_all();
    assert!(s.find(A, Graveyard, "Test Comet").is_some());
    assert!(s.find(A, Graveyard, "Test Bridge").is_some());
}
#[test]
fn cr_601_2f_losing_the_grant_while_paying_keeps_the_land_cost() {
    let mut sc = setup(4);
    sc.cards(A, Battlefield, &["Test Crank", "Island"]);
    sc.card(A, Graveyard, "Test Bird");
    let mut s = Script::new(sc.build());
    cast(&mut s);
    s.pay();
    if s.kind() == ChoiceKind::Sacrifice && s.find(A, Battlefield, "Test Comet").is_some() {
        s.respond(Response::Pick(vec![0]));
    }
    assert_eq!(s.kind(), ChoiceKind::Sacrifice);
    assert!(s.find(A, Graveyard, "Test Comet").is_some());
    s.respond(Response::Pick(vec![0])).pass_all();
    assert!(s.find(A, Graveyard, "Island").is_some());
    assert!(s.find(A, Battlefield, "Test Bird").is_some());
}
#[test]
fn reject_unmodeled_raise_costs() {
    for bad in [
        SHIP.replace("Sac<1/Land>", "Sac<2/Land>"),
        SHIP.replace("Sac<1/Land>", "Sac<1/Creature>"),
        SHIP.replace("Limit$ 1", "Limit$ 2"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
