//! D-1876. CR 107.3a, 202.3, 601.2b–h, 602.2b, 608.2b (2026-11-06).
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, Response, player_view, stack::Target,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const SOURCE: &str = "Test Hollow Warden";
const WARDEN: &str = "Name:Test Hollow Warden\nManaCost:2\nTypes:Creature Druid\nPT:1/2\n\
A:AB$ ChangeZone | Cost$ T Sac<1/Creature.Other+cmcEQX/one creature> | Origin$ Graveyard | Destination$ Battlefield | ValidTgts$ Creature.YouOwn | SorcerySpeed$ True | SpellDescription$ Text.\n\
SVar:X:Targeted$CardManaCost/Minus.1\nOracle:Text.";
const TURN: &str = "Name:Test Fresh Path\nManaCost:0\nTypes:Instant\nA:SP$ ChangeTargets | TargetType$ Spell,Activated,Triggered | Optional$ True | ValidTgts$ Card,Emblem | SpellDescription$ Text.\nOracle:Text.";
const EXILE: &str = "Name:Test Empty Pit\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Graveyard | Destination$ Exile | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const ZERO: &str = "Test Free Bear";
const ONE: &str = "Test Small Bear";
const TWO: &str = "Test Medium Bear";
const THREE: &str = "Test Large Bear";
fn setup(step: Step) -> Scenario {
    let creatures = [ZERO, ONE, TWO, THREE]
        .iter()
        .enumerate()
        .map(|(n, name)| format!("Name:{name}\nManaCost:{n}\nTypes:Creature Bear\nPT:1/1\nOracle:"))
        .collect::<Vec<_>>();
    let mut scripts = vec![WARDEN, TURN, EXILE];
    scripts.extend(creatures.iter().map(String::as_str));
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(&scripts, &[]),
        1876,
    );
    sc.turn(A, step);
    for p in [A, B] {
        sc.library(p, "Forest", 10);
    }
    sc.card(A, Battlefield, SOURCE);
    sc
}

#[test]
fn announce_only_payable_values_then_target_then_pay_one_creature_even_at_zero() {
    let mut sc = setup(Step::PrecombatMain);
    let costs = sc.cards(A, Battlefield, &[ZERO, TWO, TWO]);
    sc.card(B, Battlefield, ONE);
    let targets = sc.cards(A, Graveyard, &[ZERO, ONE, TWO, THREE]);
    sc.card(B, Graveyard, ONE);
    let mut s = Script::new(sc.build());
    let warden = s.find(A, Battlefield, SOURCE).unwrap();
    let text = rules_text(s.st.card_def(warden)).join(" ");
    assert!(
        text.contains("Sacrifice another creature with mana value X")
            && text.contains("with mana value X plus 1"),
        "{text}"
    );
    s.activate(SOURCE);
    assert_eq!(s.kind(), ChoiceKind::ChooseX);
    assert_eq!(
        s.options(),
        [
            OptionDesc::AnnounceX { value: 0 },
            OptionDesc::AnnounceX { value: 2 }
        ]
    );
    assert!(player_view(&s.st, B).decision.is_none());
    let hash = s.st.state_hash();
    assert!(engine_core::step(&mut s.st, Response::Number(1)).is_err());
    assert_eq!(s.st.state_hash(), hash);
    let save = save_json(&s.st);
    for (x, target, payments, leave, enter) in [
        (0, targets[1], &costs[..1], ZERO, ONE),
        (2, targets[3], &costs[1..], TWO, THREE),
    ] {
        let mut g = Script::new(load_json(&save).unwrap());
        g.x(x);
        assert_eq!(
            g.options(),
            [OptionDesc::Target {
                target: Target::Object(target)
            }]
        );
        g.target_object(target);
        assert_eq!(g.kind(), ChoiceKind::Sacrifice);
        assert_eq!(
            g.options(),
            payments
                .iter()
                .map(|&card| OptionDesc::Card { card })
                .collect::<Vec<_>>()
        );
        let pick = payments.len() - 1;
        g.respond(Response::Pick(vec![pick]));
        assert!(g.st.object(warden).tapped);
        assert_eq!(g.st.stack.last().unwrap().x, x);
        assert!(!g.st.zones.list(Battlefield, A).contains(&payments[pick]));
        assert!(g.find(A, Graveyard, leave).is_some());
        assert!(g.find(A, Graveyard, enter).is_some());
        g.pass_all();
        assert!(g.find(A, Graveyard, enter).is_none());
        assert!(g.find(A, Battlefield, enter).is_some());
        assert!(g.find(B, Graveyard, ONE).is_some());
    }
}

#[test]
fn neither_the_source_nor_an_opponents_cards_nor_a_zero_value_target_qualifies() {
    for (step, pay, target) in [
        (Step::PrecombatMain, ZERO, THREE),
        (Step::PrecombatMain, ZERO, ZERO),
        (Step::PrecombatMain, ONE, THREE),
        (Step::Upkeep, TWO, THREE),
    ] {
        let mut sc = setup(step);
        sc.card(A, Battlefield, pay);
        sc.card(B, Battlefield, TWO);
        sc.card(A, Graveyard, target);
        sc.cards(B, Graveyard, &[ONE, TWO, THREE]);
        let s = Script::new(sc.build());
        assert!(!s.has(
            |g, o| matches!(o,OptionDesc::ActivateAbility{source,..} if g.name(*source)==SOURCE)
        ));
    }
}

#[test]
fn changing_the_target_preserves_x_and_losing_it_never_refunds_payment() {
    for change in [true, false] {
        let mut sc = setup(Step::PrecombatMain);
        sc.card(A, Battlefield, ZERO);
        let gy = sc.cards(A, Graveyard, &[ONE, ONE, TWO]);
        sc.cards(A, Hand, &["Test Fresh Path", "Test Empty Pit"]);
        let mut s = Script::new(sc.build());
        s.activate(SOURCE)
            .x(0)
            .target_object(gy[0])
            .respond(Response::Pick(vec![0]));
        if change {
            let ability = s.st.stack.last().unwrap().id;
            s.cast("Test Fresh Path").target_object(ability).pass_all();
            assert!(
                s.options().iter().all(
                    |o| !matches!(o,OptionDesc::Target{target:Target::Object(id)} if *id==gy[2])
                )
            );
            s.target_object(gy[1]).pass_all();
            assert!(s.st.zones.list(Graveyard, A).contains(&gy[0]));
        } else {
            s.cast("Test Empty Pit")
                .target_object(gy[0])
                .pass_all()
                .pass_all();
            assert!(s.find(A, Exile, ONE).is_some());
        }
        assert!(s.find(A, Graveyard, ZERO).is_some());
        assert_eq!(s.find(A, Battlefield, ONE).is_some(), change);
    }
}

#[test]
fn different_costs_offsets_and_return_conditions_stay_blocked() {
    for bad in [
        WARDEN.replace("Minus.1", "Minus.2"),
        WARDEN.replace("Targeted$CardManaCost/Minus.1", "Count$xPaid"),
        WARDEN.replace("Creature.Other+cmcEQX", "Creature.cmcEQX"),
        WARDEN.replace("1/Creature", "2/Creature"),
        WARDEN.replace("Creature.YouOwn", "Creature"),
        WARDEN.replace("True", "False"),
        WARDEN.replace("Battlefield", "Battlefield | Tapped$ True"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
