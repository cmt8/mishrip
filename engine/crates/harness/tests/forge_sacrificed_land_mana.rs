//! D-1721. Reflect an actual land chosen to pay, including
//! its intrinsic abilities and replacements at the time it leaves.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId,
    mana::ManaType::{self, Blue, Colorless, Red},
    testing::Scenario,
    turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Tidal Engine";
const SOURCE:&str="Name:Test Tidal Engine
ManaCost:3
Types:Artifact
A:AB$ ManaReflected | Cost$ Sac<1/Land> | ColorOrType$ Type | Valid$ Defined.Sacrificed | ReflectProperty$ Produce | SpellDescription$ Text.
Oracle:Text.";
const COLORLESS: &str = "Name:Test Salt Lake
ManaCost:no cost
Types:Land
A:AB$ Mana | Cost$ T | Produced$ C | SpellDescription$ Text.
Oracle:Text.";
const DUAL: &str = "Name:Test Thunder River
ManaCost:no cost
Types:Land
A:AB$ Mana | Cost$ T | Produced$ U R | SpellDescription$ Text.
Oracle:Text.";
const PLAIN: &str = "Name:Test Silent Lake
ManaCost:no cost
Types:Land
Oracle:";
const CAP:&str="Name:Test Dusk
ManaCost:4
Types:Artifact
R:Event$ ProduceMana | ActiveZones$ Battlefield | ValidCard$ Land | ManaAmount$ GE2 | ReplaceWith$ Limit | Description$ Text.
SVar:Limit:DB$ ReplaceMana | ReplaceMana$ C
Oracle:Text.";
const POOL:&str="Name:Test Mirror Lake
ManaCost:no cost
Types:Land
A:AB$ ManaReflected | Cost$ T | ColorOrType$ Type | Valid$ Land.YouCtrl | ReflectProperty$ Produce | SpellDescription$ Text.
Oracle:Text.";
const BLUE: &str = "Name:Test Tidal Wave
ManaCost:U U
Types:Instant
A:SP$ GainLife | LifeAmount$ 1 | SpellDescription$ Text.
Oracle:Text.";
const MIX: &str = "Name:Test Sunset
ManaCost:U R
Types:Instant
A:SP$ GainLife | LifeAmount$ 2 | SpellDescription$ Text.
Oracle:Text.";
fn board(lands: &[&str]) -> (Scenario, Vec<ObjectId>) {
    assert!(
        forge_test_blockers(SOURCE).is_empty(),
        "{:?}",
        forge_test_blockers(SOURCE)
    );
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(&[SOURCE, COLORLESS, DUAL, PLAIN, POOL, BLUE, MIX, CAP], &[]),
        1721,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    sc.card(A, Battlefield, NAME);
    sc.card(B, Battlefield, "Forest");
    sc.cards(A, Hand, &["Test Tidal Wave", "Test Sunset"]);
    let lands = sc.cards(A, Battlefield, lands);
    (sc, lands)
}
fn game(lands: &[&str]) -> (Script, Vec<ObjectId>) {
    let (mut sc, ids) = board(lands);
    for &id in &ids {
        sc.tapped(id);
    }
    (Script::new(sc.build()), ids)
}
fn choose(s: &mut Script, id: ObjectId) {
    assert_eq!(s.kind(), ChoiceKind::Sacrifice);
    s.pick("pay land", |_, o| *o == OptionDesc::Card { card: id });
}
fn available(s: &Script) -> Vec<ManaType> {
    s.options()
        .iter()
        .filter_map(|o| match o {
            OptionDesc::TapForMana { source, mana, .. } if s.name(*source) == NAME => Some(*mana),
            _ => None,
        })
        .collect()
}
#[test]
fn legality_and_payment_follow_the_materials_type() {
    for names in [
        &["Island", "Test Thunder River"][..],
        &["Test Thunder River", "Island"],
    ] {
        let (mut s, ids) = game(names);
        let blue = ids[names.iter().position(|&n| n == "Island").unwrap()];
        let other = ids.iter().copied().find(|&id| id != blue).unwrap();
        let words = rules_text(s.st.card_def(s.find(A, Battlefield, NAME).unwrap())).join(" ");
        assert!(
            words.contains("Sacrifice a land")
                && words.contains("type the sacrificed land could produce"),
            "{words}"
        );
        assert_eq!(available(&s), vec![Blue, Red]);
        assert!(s.can_cast("Test Tidal Wave") && s.can_cast("Test Sunset"));
        s.cast("Test Sunset").tap(NAME, Blue);
        assert_eq!(s.options(), [OptionDesc::Card { card: blue }]);
        let mut loaded = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut loaded] {
            choose(g, blue);
            g.tap(NAME, Red);
            choose(g, other);
            g.pay().pass_all();
            assert_eq!(g.st.player(A).life, 22);
            assert_eq!(g.st.player(A).mana_pool.total(), 0);
            assert!(available(g).is_empty());
        }
        assert_eq!(s.st.state_hash(), loaded.st.state_hash());
    }
}
#[test]
fn tapping_first_keeps_a_completion_and_a_sacrifice_cannot_pay_twice() {
    let (s, _) = game(&["Island"]);
    assert!(!s.can_cast("Test Tidal Wave"));
    let (mut s, _) = game(&["Test Thunder River"]);
    assert!(!s.can_cast("Test Sunset"));
    s.tap(NAME, Red);
    assert_eq!(s.options().len(), 1);
    let (sc, ids) = board(&["Island"]);
    let mut s = Script::new(sc.build());
    s.cast("Test Tidal Wave");
    assert!(
        available(&s).is_empty(),
        "the Island must be tapped before it is sacrificed"
    );
    s.tap("Island", Blue).tap(NAME, Blue);
    choose(&mut s, ids[0]);
    s.pay().pass_all();
    assert_eq!(s.st.player(A).life, 21);
}
#[test]
fn no_output_is_a_legal_priority_activation_separate_from_colorless() {
    let (mut s, ids) = game(&["Test Silent Lake", "Test Salt Lake"]);
    assert_eq!(available(&s), vec![Colorless]);
    s.activate(NAME);
    assert_eq!(s.options(), [OptionDesc::Card { card: ids[0] }]);
    let mut s = Script::new(load_json(&save_json(&s.st)).unwrap());
    choose(&mut s, ids[0]);
    assert!(s.st.stack.is_empty());
    assert_eq!(s.st.player(A).mana_pool.total(), 0);
    assert!(s.find(A, Graveyard, "Test Silent Lake").is_some());
    s.tap(NAME, Colorless);
    choose(&mut s, ids[1]);
    assert_eq!(s.st.player(A).mana_pool.amounts[Colorless.index()], 1);
}
#[test]
fn reflected_types_recompute_after_sacrifice_and_closed_cycles_contribute_nothing() {
    let (mut s, ids) = game(&["Test Mirror Lake", "Test Mirror Lake", "Mountain"]);
    assert_eq!(available(&s), vec![Red]);
    s.tap(NAME, Red);
    assert_eq!(s.options().len(), 3);
    choose(&mut s, ids[2]);
    assert!(available(&s).is_empty());
    s.activate(NAME);
    assert_eq!(s.options().len(), 2);
}
#[test]
fn use_the_abilitys_replaced_output_before_the_land_leaves() {
    let (mut sc, ids) = board(&["Test Thunder River"]);
    sc.tapped(ids[0]);
    sc.card(B, Battlefield, "Test Dusk");
    let mut s = Script::new(sc.build());
    assert_eq!(available(&s), vec![Colorless]);
    s.tap(NAME, Colorless);
    choose(&mut s, ids[0]);
    assert_eq!(s.st.player(A).mana_pool.amounts[Colorless.index()], 1);
}
#[test]
fn block_other_filters_counts_and_unimplemented_cost_shapes() {
    for bad in [
        SOURCE.replace("Sac<1/Land>", "Sac<2/Land>"),
        SOURCE.replace("Sac<1/Land>", "Sac<1/Creature>"),
        SOURCE.replace("Sac<1/Land>", "T Sac<1/Land>"),
        SOURCE.replace("Type |", "Color |"),
        SOURCE.replace("Produce |", "Is |"),
        SOURCE.replace("Produce |", "Produce | Amount$ 2 |"),
        SOURCE.replace("Defined.Sacrificed", "Defined.Remembered"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
#[test]
fn a_reflecting_land_must_go_before_the_last_land_supplying_its_type() {
    let (mut s, ids) = game(&["Island", "Test Mirror Lake"]);
    s.cast("Test Tidal Wave").tap(NAME, Blue);
    assert_eq!(s.options(), [OptionDesc::Card { card: ids[1] }]);
    choose(&mut s, ids[1]);
    s.tap(NAME, Blue);
    choose(&mut s, ids[0]);
    s.pay().pass_all();
    assert_eq!(s.st.player(A).life, 21);
}
