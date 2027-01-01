//! D-726. See docs/rules-notes/d726-all-permanents.md.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, Primitive,
    players::{CastTime, may_begin_to_cast},
    testing::Scenario,
    turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const WALKER: &str = "Name:Test Mist Sage\nManaCost:4\nTypes:Legendary Planeswalker Ajani\nLoyalty:3\n\
A:AB$ ChangeZoneAll | Cost$ SubCounter<X/LOYALTY> | UseAllOriginZones$ True | Planeswalker$ True | ChangeType$ Permanent.nonColorless+cmcLEX | Origin$ Battlefield | Destination$ Exile | SpellDescription$ Text.\n\
SVar:X:Count$xPaid\nOracle:[-X]: Exile each permanent with mana value X or less that's one or more colors.";
const RITE: &str = "Name:Test Tower Rite\nManaCost:0\nTypes:Legendary Sorcery\n\
A:SP$ ChangeZoneAll | UseAllOriginZones$ True | Origin$ Battlefield | Destination$ Exile | ChangeType$ Permanent.nonLand+nonLegendary | IsCurse$ True | SpellDescription$ Text.\nOracle:Exile all nonland permanents that aren't legendary.";
const QUICK: &str = "Name:Test Tower Call\nManaCost:0\nTypes:Legendary Instant\nA:SP$ GainLife | LifeAmount$ 4 | SpellDescription$ Text.\nOracle:You gain 4 life.";
const RED: &str =
    "Name:Test Mist Fox\nManaCost:R\nTypes:Creature Fox\nPT:1/1\nK:Shroud\nOracle:Shroud";
const HERO: &str =
    "Name:Test Mist Swift\nManaCost:G W\nTypes:Legendary Creature Bird\nPT:2/2\nOracle:";
const PLAIN: &str = "Name:Test Mist Bottle\nManaCost:1\nTypes:Artifact\nOracle:";
const RELIC: &str = "Name:Test Mist Vial\nManaCost:2\nTypes:Legendary Artifact\nOracle:";
const KILL: &str = "Name:Test Last Storm\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Destroy target creature.";
fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[WALKER, RITE, QUICK, RED, HERO, PLAIN, RELIC, KILL], &[]),
        726,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    sc
}
#[test]
fn use_paid_loyalty_even_when_the_walker_leaves_before_resolution() {
    for x in 0..=3 {
        let mut sc = scene();
        let pw = sc.card(A, Battlefield, "Test Mist Sage");
        sc.counters(pw, CounterKind::LOYALTY, 3);
        let plain = sc.card(A, Battlefield, "Test Mist Bottle");
        sc.card(A, Battlefield, "Test Mist Fox");
        sc.card(B, Battlefield, "Test Mist Swift");
        sc.card(B, Battlefield, "Test Mist Fox");
        let mut s = Script::new(sc.build());
        let words = rules_text(s.st.card_def(pw)).join(" ");
        assert!(
            words.contains("mana value") && words.contains("X") && words.contains("color"),
            "{words}"
        );
        s.pick(
            "loyalty",
            |_, o| matches!(o,OptionDesc::ActivateAbility{source,..} if *source==pw),
        );
        assert_eq!(s.kind(), ChoiceKind::ChooseX);
        assert!(matches!(
            s.decision().prim,
            Primitive::PickNumber { min: 0, max: 3 }
        ));
        let mut g = Script::new(load_json(&save_json(&s.st)).unwrap());
        g.x(x);
        assert_eq!(g.st.objects.contains_key(&pw), x < 3);
        g.pass_all();
        assert!(g.st.objects.contains_key(&plain));
        for p in [A, B] {
            assert_eq!(g.find(p, Exile, "Test Mist Fox").is_some(), x >= 1);
        }
        assert_eq!(g.find(B, Exile, "Test Mist Swift").is_some(), x >= 2);
    }
}
#[test]
fn legendary_spell_needs_its_own_controllers_legendary_creature_or_walker() {
    for enabler in [None, Some("Test Mist Swift"), Some("Test Mist Sage")] {
        let mut sc = scene();
        let a = sc.card(A, Hand, "Test Tower Rite");
        let b = sc.card(A, Hand, "Test Tower Call");
        sc.card(B, Battlefield, "Test Mist Swift");
        sc.card(A, Battlefield, "Test Mist Fox");
        sc.card(A, Battlefield, "Test Mist Vial");
        if let Some(name) = enabler {
            let id = sc.card(A, Battlefield, name);
            if name == "Test Mist Sage" {
                sc.counters(id, CounterKind::LOYALTY, 3);
            }
        }
        let s = Script::new(sc.build());
        for id in [a, b] {
            assert_eq!(
                s.has(|_, o| matches!(o,OptionDesc::CastSpell{card} if *card==id)),
                enabler.is_some()
            );
            assert_eq!(
                may_begin_to_cast(&s.st, A, id, 0, CastTime::Resolving),
                enabler.is_some()
            );
        }
    }
}
#[test]
fn losing_the_last_legend_does_not_stop_the_spell_already_on_the_stack() {
    let mut sc = scene();
    let hero = sc.card(A, Battlefield, "Test Mist Swift");
    let land = sc.card(A, Battlefield, "Forest");
    let relic = sc.card(B, Battlefield, "Test Mist Vial");
    sc.card(A, Battlefield, "Test Mist Fox");
    sc.card(B, Battlefield, "Test Mist Bottle");
    sc.card(A, Hand, "Test Tower Rite");
    sc.card(B, Hand, "Test Last Storm");
    let mut s = Script::new(sc.build());
    s.cast("Test Tower Rite")
        .pay()
        .pass()
        .cast("Test Last Storm")
        .target_object(hero)
        .pay()
        .pass_all();
    assert!(!s.st.objects.contains_key(&hero));
    s.pass_all();
    assert!(s.find(A, Exile, "Test Mist Fox").is_some());
    assert!(s.find(B, Exile, "Test Mist Bottle").is_some());
    assert!(s.st.objects.contains_key(&land) && s.st.objects.contains_key(&relic));
}
#[test]
fn explicit_all_origins_requires_the_same_scope() {
    for bad in [
        RITE.replace("UseAllOriginZones$ True", "UseAllOriginZones$ False"),
        RITE.replace("Origin$ Battlefield", "Defined$ You | Origin$ Battlefield"),
        RITE.replace(
            "Origin$ Battlefield",
            "ValidTgts$ Player | Origin$ Battlefield",
        ),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
