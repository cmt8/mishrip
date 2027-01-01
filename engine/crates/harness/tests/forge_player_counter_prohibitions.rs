//! D-818. CR 101.2, 107.14, 120.3, 122.1, 614.17 and 701.34a.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, testing::Scenario, turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const POISON: CounterKind = CounterKind::POISON;
const ENERGY: CounterKind = CounterKind::ENERGY;
const WALL: &str = "Name:Test Wall\nManaCost:1\nTypes:Creature Wall\nPT:0/4\n\
 S:Mode$ CantPutCounter | ValidPlayer$ You | CounterType$ POISON | Description$ Text.\nOracle:Text.";
const NO_COUNTERS: &str = "Name:Test Calm\nManaCost:2\nTypes:Enchantment\n\
 S:Mode$ CantPutCounter | ValidPlayer$ Player | Description$ Text.\nOracle:Text.";
const FANG: &str = "Name:Test Fang\nManaCost:2\nTypes:Creature Snake\nPT:2/2\nK:Infect\nK:Lifelink\n\
 A:AB$ DealDamage | Cost$ T | ValidTgts$ Player | NumDmg$ 3 | SpellDescription$ Text.\nOracle:Text.";
const TOXIN: &str = "Name:Test Sting\nManaCost:0\nTypes:Instant\nA:SP$ Poison | ValidTgts$ Player | Num$ 2 | SpellDescription$ Text.\nOracle:Text.";
const GROW: &str = "Name:Test Grow\nManaCost:0\nTypes:Instant\nA:SP$ Proliferate | SpellDescription$ Text.\nOracle:Text.";
const DOUBLE: &str = "Name:Test Spores\nManaCost:1\nTypes:Artifact\n\
 R:Event$ AddCounter | ActiveZones$ Battlefield | ValidPlayer$ Opponent | ValidCounterType$ POISON | ReplaceWith$ Twice | Description$ Text.\n\
 SVar:Twice:DB$ ReplaceCounter | ValidCounterType$ POISON | Amount$ ReplaceCount$CounterNum/Twice\nOracle:Text.";
const SPEND: &str = "Name:Test Lamp\nManaCost:1\nTypes:Artifact\n\
 A:AB$ GainLife | Cost$ PayEnergy<2> | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";
const TRADE: &str = "Name:Test Capture\nManaCost:0\nTypes:Instant\n\
 A:SP$ GainControl | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";

fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::free_for_all(2),
        forge_test_catalog(
            &[WALL, NO_COUNTERS, FANG, TOXIN, GROW, DOUBLE, SPEND, TRADE],
            &[],
        ),
        818,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 4);
    }
    sc.cards(
        A,
        Hand,
        &[
            "Test Sting",
            "Test Sting",
            "Test Sting",
            "Test Capture",
            "Test Grow",
        ],
    );
    sc
}

#[test]
fn cr_614_17_check_the_live_controller_before_doubling_poison() {
    let mut sc = scene();
    let wall = sc.card(B, Battlefield, "Test Wall");
    let spores = sc.card(A, Battlefield, "Test Spores");
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(wall)).join(" ");
    assert!(text.contains("You can't get poison counters"), "{text}");
    s.cast("Test Sting").target_player(B).pass_all();
    assert_eq!(
        s.count(|e| matches!(e,Event::Replaced{source} if *source==spores)),
        0
    );
    assert_eq!(s.count(|e| matches!(e, Event::PlayerCountersPut { .. })), 0);
    s.cast("Test Capture")
        .target_object(wall)
        .pass_all()
        .cast("Test Sting")
        .target_player(B)
        .pass_all()
        .cast("Test Sting")
        .target_player(A)
        .pass_all();
    assert_eq!(s.st.player(B).counters_of(POISON), 4);
    assert_eq!(s.st.player(A).counters_of(POISON), 0);
    assert_eq!(
        s.count(|e| matches!(e,Event::Replaced{source} if *source==spores)),
        1
    );
}

#[test]
fn cr_120_3b_damage_and_lifelink_still_happen_without_poison_or_life_loss() {
    let mut sc = scene();
    sc.card(B, Battlefield, "Test Wall");
    let snake = sc.card(A, Battlefield, "Test Fang");
    let mut s = Script::new(sc.build());
    s.activate("Test Fang").target_player(B).pass_all();
    assert_eq!(
        s.count(|e| matches!(e,Event::DamageDealt{source,amount:3,..} if *source==snake)),
        1
    );
    assert_eq!(s.st.player(A).life, 23);
    assert_eq!(s.st.player(B).life, 20);
    assert_eq!(s.st.player(B).counters_of(POISON), 0);
}

#[test]
fn cr_701_34a_proliferate_only_permitted_kinds_and_keep_existing_counters_payable() {
    for all in [true, false] {
        let mut sc = scene();
        sc.card(A, Battlefield, if all { "Test Calm" } else { "Test Wall" });
        sc.card(A, Battlefield, "Test Lamp");
        sc.st.players[A.index()].counters.insert(POISON, 4);
        sc.st.players[A.index()].counters.insert(ENERGY, 2);
        let mut s = Script::new(sc.build());
        s.cast("Test Grow").pass_all();
        assert_eq!(s.kind(), ChoiceKind::Proliferate);
        s = Script::new(load_json(&save_json(&s.st)).unwrap());
        s.pick("self", |_, o| *o == OptionDesc::Player { player: A });
        assert_eq!(s.st.player(A).counters_of(POISON), 4);
        assert_eq!(s.st.player(A).counters_of(ENERGY), if all { 2 } else { 3 });
        s.activate("Test Lamp").pay().pass_all();
        assert_eq!(s.st.player(A).counters_of(ENERGY), u32::from(!all));
        assert_eq!(s.st.player(A).life, 21);
        s.cast("Test Sting").target_player(B).pass_all();
        assert_eq!(s.st.player(B).counters_of(POISON), if all { 0 } else { 2 });
    }
}

#[test]
fn cr_614_17_a_rad_prohibition_still_allows_poison() {
    let wall = WALL.replace("CounterType$ POISON", "CounterType$ RAD");
    let cloud = "Name:Test Haze\nManaCost:0\nTypes:Instant\nA:SP$ Radiation | Defined$ Player | Num$ 2 | SpellDescription$ Text.\nOracle:Each player gets two rad counters.";
    let mut sc = Scenario::new(
        GameConfig::free_for_all(2),
        forge_test_catalog(&[&wall, cloud, TOXIN], &[]),
        678,
    );
    sc.turn(A, Step::PrecombatMain);
    sc.card(A, Battlefield, "Test Wall");
    sc.cards(A, Hand, &["Test Haze", "Test Sting"]);
    let mut s = Script::new(sc.build());
    s.cast("Test Haze").pass_all();
    assert_eq!(s.st.player(A).counters_of(CounterKind::RAD), 0);
    assert_eq!(s.st.player(B).counters_of(CounterKind::RAD), 2);
    s.cast("Test Sting").target_player(A).pass_all();
    assert_eq!(s.st.player(A).counters_of(POISON), 2);
}

#[test]
fn reject_unmodeled_counter_types_qualifiers_and_zones() {
    for extra in [
        "CounterType$ P1P1",
        "CounterType$ TICKET",
        "ValidCard$ Card",
        "EffectZone$ Command",
        "ValidPlayer$ TriggeredPlayer",
    ] {
        let card = if extra.starts_with("ValidPlayer") {
            NO_COUNTERS.replace("ValidPlayer$ Player", extra)
        } else {
            NO_COUNTERS.replace(
                "ValidPlayer$ Player",
                &format!("ValidPlayer$ Player | {extra}"),
            )
        };
        assert!(!forge_test_blockers(&card).is_empty(), "{extra}");
    }
}
