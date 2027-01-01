//! D-535. See docs/rules-notes/d535-last-counter-mana.md.
use card_model::CounterKind;
use engine_core::{
    Event, GameConfig, OptionDesc, PlayerId, mana::ManaType::Green, testing::Scenario, turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const WELL: &str = "Name:Test Spare Well\nManaCost:no cost\nTypes:Land\n\
A:AB$ Mana | Cost$ T SubCounter<1/CHARGE> | Produced$ Any | SubAbility$ Fall | SpellDescription$ Text.\n\
SVar:Fall:DB$ Sacrifice | SacValid$ Self | ConditionPresent$ Card.Self+counters_EQ0_CHARGE\nOracle:Text.";
const SPELL: &str = "Name:Test Greater Wells\nManaCost:G\nTypes:Instant\n\
A:SP$ GainLife | Cost$ G Sac<1/Land> | LifeAmount$ 3 | SpellDescription$ Text.\nOracle:Text.";
fn setup(n: u32) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(&[WELL, SPELL], &[]),
        535,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 16);
    }
    sc.turn(A, Step::PrecombatMain);
    let well = sc.card(A, Battlefield, "Test Spare Well");
    sc.counters(well, CounterKind::CHARGE, n);
    sc.card(A, Hand, "Test Greater Wells");
    sc
}
#[test]
fn cr_608_2c_sacrifice_follows_mana_production() {
    let mut s = Script::new(setup(1).build());
    let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut replay] {
        g.tap("Test Spare Well", Green);
        let cost = g
            .events
            .iter()
            .position(|e| matches!(e, Event::CountersRemoved { .. }))
            .unwrap();
        let added = g
            .events
            .iter()
            .position(|e| matches!(e, Event::ManaAdded { mana: Green, .. }))
            .unwrap();
        let sac = g
            .events
            .iter()
            .position(|e| matches!(e, Event::Sacrificed { .. }))
            .unwrap();
        assert!(cost < added && added < sac);
        assert!(g.find(A, Graveyard, "Test Spare Well").is_some());
        assert_eq!(g.st.player(A).mana_pool.amounts[Green.index()], 1);
    }
    assert_eq!(save_json(&s.st), save_json(&replay.st));
}
#[test]
fn cr_601_2g_the_outer_payment_must_still_have_a_land() {
    for n in 0..3 {
        let mut s = Script::new(setup(n).build());
        assert_eq!(s.can_cast("Test Greater Wells"), n == 2);
        if n == 2 {
            s.cast("Test Greater Wells")
                .tap("Test Spare Well", Green)
                .pay();
            s.pick("land", |_, o| matches!(o, OptionDesc::Card { .. }))
                .pass_all();
            assert_eq!(s.st.player(A).life, 23);
        }
    }
    let mut sc = setup(1);
    sc.card(A, Battlefield, "Forest");
    let mut s = Script::new(sc.build());
    s.cast("Test Greater Wells")
        .tap("Test Spare Well", Green)
        .pay();
    s.pick(
        "other land",
        |g, o| matches!(o,OptionDesc::Card{card}if g.name(*card)=="Forest"),
    )
    .pass_all();
    assert_eq!(s.st.player(A).life, 23);
}
#[test]
fn reject_different_counters_and_unsupported_conditions() {
    for text in [
        WELL.replace("EQ0_CHARGE", "EQ0_TIME"),
        WELL.replace("EQ0_CHARGE", "LE1_CHARGE"),
        WELL.replace("SacValid$ Self", "SacValid$ Land"),
        WELL.replace("Cost$ T Sub", "Cost$ Sub"),
    ] {
        assert!(!forge_test_blockers(&text).is_empty(), "{text}");
    }
}

#[test]
fn cr_101_2_a_prohibition_stops_the_effect_after_payment() {
    let safe = WELL.replace(
        "A:AB$ Mana",
        "S:Mode$ CantSacrifice | ValidCard$ Card.Self | Description$ Text.\nA:AB$ Mana",
    );
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(&[&safe], &[]),
        535,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 16);
    }
    sc.turn(A, Step::PrecombatMain);
    let well = sc.card(A, Battlefield, "Test Spare Well");
    sc.counters(well, CounterKind::CHARGE, 1);
    let mut s = Script::new(sc.build());
    s.tap("Test Spare Well", Green);
    assert_eq!(s.st.object(well).counters_of(CounterKind::CHARGE), 0);
    assert!(s.st.object(well).tapped);
    assert_eq!(s.st.player(A).mana_pool.amounts[Green.index()], 1);
    assert_eq!(s.count(|e| matches!(e, Event::Sacrificed { .. })), 0);
}
