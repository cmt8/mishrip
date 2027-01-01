//! D-827. CR 119.9, 120.4, 702.15. Lifelink per source.
use engine_core::{
    ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, Response, testing::Scenario, turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_catalog, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const DRAIN: &str = "Name:Test Night Owl\nManaCost:1\nTypes:Creature Bird\nPT:2/3\nK:Lifelink\n\
A:AB$ DamageAll | Cost$ T | NumDmg$ 2 | ValidCards$ Creature.OppCtrl | ValidPlayers$ Player.Opponent | SpellDescription$ Text.\nOracle:Lifelink\\n{T}: This creature deals 2 damage to each opponent and each creature your opponents control.";
const WATCH: &str = "Name:Test Brass Rod\nManaCost:1\nTypes:Artifact\nT:Mode$ LifeGained | ValidPlayer$ You | TriggerZones$ Battlefield | Execute$ More | TriggerDescription$ Text.\nSVar:More:DB$ Draw | NumCards$ 1\nOracle:Whenever you gain life, draw a card.";
const DOUBLE: &str = "Name:Test Long Morning\nManaCost:1\nTypes:Artifact\nR:Event$ GainLife | ActiveZones$ Battlefield | ValidPlayer$ You | ReplaceWith$ Twice | Description$ Text.\n\
SVar:Twice:DB$ ReplaceEffect | VarName$ LifeGained | VarValue$ X\nSVar:X:ReplaceCount$LifeGained/Twice\nOracle:If you would gain life, you gain twice that much life instead.";
const SCREEN: &str = "Name:Test Folded Wing\nManaCost:0\nTypes:Instant\nA:SP$ PreventDamage | ValidTgts$ Any | Amount$ 1 | SpellDescription$ Text.\nOracle:Text.";
const STEAL: &str = "Name:Test Owl Keeper\nManaCost:0\nTypes:Instant\nA:SP$ GainControl | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Gain control of target creature.";
const BREAK: &str = "Name:Test Owl Storm\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Destroy target creature.";
fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[DRAIN, WATCH, DOUBLE, SCREEN, STEAL, BREAK], &[]),
        827,
    );
    for p in [A, B, C] {
        sc.library(p, "Forest", 12);
    }
    sc.turn(A, Step::PrecombatMain);
    sc
}
#[test]
fn a_replaced_gain_sums_actual_damage_to_players_and_permanents() {
    for doubled in [false, true] {
        let mut sc = scene();
        sc.cards(A, Battlefield, &["Test Night Owl", "Test Brass Rod"]);
        sc.card(B, Battlefield, "Test Night Owl");
        sc.card(A, Hand, "Test Folded Wing");
        if doubled {
            sc.card(A, Battlefield, "Test Long Morning");
        }
        let mut s = Script::new(sc.build());
        s.cast("Test Folded Wing")
            .target_player(C)
            .pay()
            .pass_all()
            .activate("Test Night Owl")
            .pay()
            .pass_all();
        let n = if doubled { 10 } else { 5 };
        assert_eq!(s.st.player(A).life, 40 + n);
        assert_eq!(
            s.count(|e| matches!(e,Event::LifeChanged{player:A,delta,..} if *delta==n)),
            1
        );
        assert_eq!(s.st.stack.len(), 1);
        s.pass_all();
        assert_eq!(s.st.zones.hands[0].len(), 1);
    }
}
#[test]
fn control_changes_then_last_known_information_identify_the_gainer() {
    for remove in [false, true] {
        let mut sc = scene();
        sc.card(A, Battlefield, "Test Night Owl");
        sc.card(B, Battlefield, "Test Brass Rod");
        sc.card(B, Hand, "Test Owl Keeper");
        sc.card(A, Hand, "Test Owl Storm");
        let mut s = Script::new(sc.build());
        s.activate("Test Night Owl")
            .pay()
            .pass()
            .cast("Test Owl Keeper")
            .target("Test Night Owl")
            .pay()
            .pass_all();
        if remove {
            s.cast("Test Owl Storm")
                .target("Test Night Owl")
                .pay()
                .pass_all();
        }
        let mut replay = Script::new(harness::load_json(&harness::save_json(&s.st)).unwrap());
        let idx = s.events.len();
        for g in [&mut s, &mut replay] {
            g.pass_all();
            assert_eq!(g.st.player(A).life, 40);
            // Opponents of the ability's controller take damage.
            // A transferred creature is now an opposing creature too.
            assert_eq!(g.st.player(B).life, if remove { 42 } else { 44 });
            assert_eq!(g.st.stack.len(), 1);
            assert_eq!(g.st.stack[0].controller, B);
        }
        assert_eq!(s.st.state_hash(), replay.st.state_hash());
        assert_eq!(&s.events[idx..], &replay.events);
    }
}
#[test]
fn two_identical_attackers_are_still_two_lifelink_sources() {
    let mut sc = scene();
    sc.turn(A, Step::BeginningOfCombat);
    sc.cards(
        A,
        Battlefield,
        &["Test Night Owl", "Test Night Owl", "Test Brass Rod"],
    );
    let mut s = Script::new(sc.build());
    s.pass_all();
    while s.kind() == ChoiceKind::DeclareAttackers {
        s.pick("attack", |_, o| {
            matches!(o, OptionDesc::Attack { defender: B, .. })
        });
    }
    for _ in 0..60 {
        if s.st.turn.step == Step::PostcombatMain {
            break;
        }
        match s.kind() {
            ChoiceKind::Priority => s.pass_all(),
            ChoiceKind::DeclareBlockers => s.respond(Response::Pick(vec![])),
            ChoiceKind::OrderTriggers => {
                s.respond(Response::Order((0..s.options().len()).collect()))
            }
            other => panic!("{other:?}"),
        };
    }
    assert_eq!(s.st.player(A).life, 44);
    assert_eq!(s.st.player(B).life, 36);
    assert_eq!(s.st.zones.hands[0].len(), 2);
}
