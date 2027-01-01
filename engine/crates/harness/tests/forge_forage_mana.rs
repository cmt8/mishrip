//! D-1307. Reserve and pay for forage inside another payment.
use engine_core::{
    ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, Response,
    mana::ManaType::{Blue, Red},
    testing::Scenario,
    turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Cook";
const COOK: &str = "Name:Test Cook
ManaCost:1
Types:Creature Elf
PT:1/1
A:AB$ Mana | Cost$ T Forage | Produced$ Combo Any | Amount$ 2 | SpellDescription$ Text.
Oracle:Text.";
const BREAD: &str = "Name:Test Bread\nManaCost:0\nTypes:Artifact Food\nOracle:";
const MEAL: &str = "Name:Test Meal\nManaCost:0\nTypes:Artifact\nA:AB$ GainLife | Cost$ R U Forage | LifeAmount$ 5 | SpellDescription$ Text.\nOracle:Text.";
const WIND: &str = "Name:Test Wind\nManaCost:U R\nTypes:Creature Bird\nPT:2/2\nOracle:";
const TIDE: &str = "Name:Test Tide\nManaCost:U U R R\nTypes:Creature Fish\nPT:3/3\nOracle:";
const MIST: &str =
    "Name:Test Mist\nManaCost:1 U R\nTypes:Creature Elemental\nPT:2/3\nK:Delve\nOracle:Delve";
const TOMB: &str = "Name:Test Tomb\nManaCost:1\nTypes:Artifact\nA:AB$ ManaReflected | Cost$ T | Valid$ Defined.ValidGraveyard Creature.Legendary+YouOwn | ColorOrType$ Color | ReflectProperty$ Is | SpellDescription$ Text.\nOracle:Text.";
const SPARK: &str =
    "Name:Test Ember Donor\nManaCost:R\nTypes:Legendary Creature Elf\nPT:1/1\nOracle:";
const WAVES: &str = "Name:Test Waves\nManaCost:R U U\nTypes:Creature Fish\nPT:2/2\nOracle:";
const WATCH: &str = "Name:Test Hunger\nManaCost:0\nTypes:Artifact\nT:Mode$ Forage | ValidPlayer$ You | TriggerZones$ Battlefield | Execute$ Life | TriggerDescription$ Text.\nSVar:Life:DB$ GainLife | LifeAmount$ 1\nOracle:Text.";
fn scene(foods: usize, yard: usize) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(
            &[
                COOK, BREAD, MEAL, WIND, TIDE, MIST, WATCH, SPARK, TOMB, WAVES,
            ],
            &[],
        ),
        1307,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 10);
    }
    sc.card(A, Battlefield, NAME);
    sc.cards(A, Hand, &["Test Wind", "Test Tide", "Test Mist"]);
    sc.cards(A, Battlefield, &vec!["Test Bread"; foods]);
    sc.cards(A, Graveyard, &vec!["Forest"; yard]);
    sc
}
fn pay(s: &mut Script, food: bool) {
    if s.kind() == ChoiceKind::ChooseAdditionalCost {
        s.pick(
            "payment",
            |_, o| matches!(o,OptionDesc::PayCost{cost} if cost.sacrifice.is_some()==food),
        );
    }
    if food {
        assert_eq!(s.kind(), ChoiceKind::Sacrifice);
        s.respond(Response::Pick(vec![0]));
    } else {
        assert_eq!(s.kind(), ChoiceKind::ExileFromGraveyard);
        s.respond(Response::Pick(vec![0, 1, 2]));
    }
}
fn foraged(s: &Script) -> usize {
    s.count(|e| matches!(e, Event::Foraged { player: A }))
}
#[test]
fn each_route_emits_one_event_and_lets_the_controller_mix_colors() {
    for food in [true, false] {
        let mut sc = scene(1, 4);
        sc.card(A, Battlefield, "Test Hunger");
        sc.card(B, Battlefield, "Test Bread");
        let mut s = Script::new(sc.build());
        s.tap(NAME, Red);
        assert_eq!(s.kind(), ChoiceKind::ChooseAdditionalCost);
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut saved] {
            pay(g, food);
            assert_eq!(foraged(g), 1);
            g.pick("blue", |_, o| *o == OptionDesc::Mana { mana: Blue });
            for m in [Red, Blue] {
                assert_eq!(g.st.player(A).mana_pool.amounts[m.index()], 1);
            }
            assert_eq!(g.st.stack.len(), 1);
            g.pass_all();
            assert_eq!(g.st.player(A).life, 41);
            assert_eq!(g.st.zones.exile.len(), if food { 0 } else { 3 });
            assert_eq!(g.find(A, Battlefield, "Test Bread").is_some(), !food);
            assert!(g.find(B, Battlefield, "Test Bread").is_some());
        }
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
    }
}
#[test]
fn a_stack_trigger_waits_until_the_outer_spell_is_paid() {
    for food in [false, true] {
        let mut sc = scene(usize::from(food), if food { 0 } else { 3 });
        sc.card(A, Battlefield, "Test Hunger");
        let mut s = Script::new(sc.build());
        s.cast("Test Wind").tap(NAME, Red);
        pay(&mut s, food);
        s.pay();
        assert_eq!(s.st.stack.len(), 2);
        assert_eq!(foraged(&s), 1);
        s.pass_all().pass_all();
        assert_eq!(s.st.player(A).life, 41);
        assert!(s.find(A, Battlefield, "Test Wind").is_some());
    }
}
#[test]
fn reserve_a_food_or_three_cards_for_each_ability() {
    for (foods, yard, legal) in [
        (0, 2, false),
        (0, 3, false),
        (0, 5, false),
        (0, 6, true),
        (1, 1, false),
        (1, 2, true),
        (2, 0, true),
    ] {
        let mut sc = scene(foods, yard);
        sc.card(A, Battlefield, "Test Meal");
        let mut s = Script::new(sc.build());
        let offered=s.has(|s,o|matches!(o,OptionDesc::ActivateAbility{source,..} if s.name(*source)=="Test Meal"));
        assert_eq!(offered, legal, "food {foods}, yard {yard}");
        if legal {
            s.activate("Test Meal").tap(NAME, Blue);
            pay(&mut s, foods > 0);
            s.pay();
            pay(&mut s, foods > 1);
            assert_eq!(foraged(&s), 2);
            s.pass_all();
            assert_eq!(s.st.player(A).life, 45);
        }
    }
}
#[test]
fn separate_sources_share_the_graveyard_with_each_other_and_with_delve() {
    for n in 2..=6 {
        let mut sc = scene(0, n);
        sc.card(A, Battlefield, NAME);
        let s = Script::new(sc.build());
        assert_eq!(s.can_cast("Test Wind"), n >= 3, "{n}");
        assert_eq!(s.can_cast("Test Tide"), n >= 6, "{n}");
        assert_eq!(s.can_cast("Test Mist"), n >= 4, "{n}");
    }
}
#[test]
fn no_payment_from_an_opponents_resources() {
    let mut sc = scene(0, 2);
    sc.card(B, Battlefield, "Test Bread");
    sc.cards(B, Graveyard, &["Forest"; 4]);
    let s = Script::new(sc.build());
    assert!(!s.can_cast("Test Wind"));
    assert!(!s.has(|_, o| matches!(o, OptionDesc::TapForMana { .. })));
}
#[test]
fn reject_mismatched_mana_costs_and_extra_instructions() {
    for bad in [
        COOK.replace("T Forage", "Forage"),
        COOK.replace("T Forage", "T Forage Forage"),
        COOK.replace("T Forage", "T PayLife<1> Forage"),
        COOK.replace("Combo Any", "Any"),
        COOK.replace("Amount$ 2", "Amount$ 2 | RestrictValid$ Spell.Creature"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

#[test]
fn reserve_the_color_donor_needed_by_another_source() {
    let mut sc = scene(0, 0);
    let donor = sc.card(A, Graveyard, "Test Ember Donor");
    sc.cards(A, Graveyard, &["Forest"; 3]);
    sc.card(A, Battlefield, "Test Tomb");
    sc.card(A, Hand, "Test Waves");
    let mut s = Script::new(sc.build());
    s.cast("Test Waves").tap(NAME, Blue);
    for remaining in (1..=3).rev() {
        assert_eq!(s.kind(), ChoiceKind::ExileFromGraveyard);
        assert_eq!(s.options().len(), remaining);
        assert!(!s.options().contains(&OptionDesc::Card { card: donor }));
        s.respond(Response::Pick(vec![0]));
    }
    s.pay();
    assert!(s.find(A, Graveyard, "Test Ember Donor").is_some());
    s.pass_all();
    assert!(s.find(A, Battlefield, "Test Waves").is_some());
}
