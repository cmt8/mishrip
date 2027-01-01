//! D-1676. See docs/rules-notes/d1676-counters-from-one.md.
use card_model::{CounterKind as C, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, Primitive, Response, stack::Target,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const P: PlayerId = PlayerId(0);
const Q: PlayerId = PlayerId(1);
const NAME: &str = "Test Flood Gauge";
const GAUGE: &str = "Name:Test Flood Gauge\nManaCost:4\nTypes:Artifact\n\
 A:AB$ Charm | Cost$ 1 T SubCounter<X/Any/Creature.YouCtrl;Artifact.YouCtrl/object> | Choices$ Growth,Supply | SorcerySpeed$ True | AdditionalDescription$ . Activate only as a sorcery.\n\
 SVar:Growth:DB$ PutCounter | ValidTgts$ Creature | CounterType$ P1P1 | CounterNum$ X | SpellDescription$ Text.\n\
 SVar:Supply:DB$ PutCounter | ValidTgts$ Artifact | CounterType$ CHARGE | CounterNum$ X | SpellDescription$ Text.\n\
 SVar:X:Count$xPaid\nOracle:Text.";
const FISH: &str = "Name:Test Tin Fish\nManaCost:1\nTypes:Artifact Creature Fish\nPT:2/2\nOracle:";
const CELL: &str = "Name:Test Dry Cell\nManaCost:1\nTypes:Artifact\nA:AB$ Mana | Cost$ T SubCounter<1/CHARGE> | Produced$ U | SpellDescription$ Text.\nOracle:Text.";
const ALTAR: &str = "Name:Test Sand Mill\nManaCost:2\nTypes:Artifact\nA:AB$ Mana | Cost$ Sac<1/Creature> | Produced$ C | SpellDescription$ Text.\nOracle:Text.";

fn setup() -> (Scenario, ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[GAUGE, FISH, CELL, ALTAR], &[]),
        1676,
    );
    for p in [P, Q] {
        sc.library(p, "Forest", 10);
    }
    sc.turn(P, Step::PrecombatMain);
    let src = sc.card(P, Battlefield, NAME);
    (sc, src)
}

fn choose_x(s: &mut Script, mode: u8, max: u32) {
    s.activate(NAME).mode(mode);
    assert_eq!(s.kind(), ChoiceKind::ChooseX);
    assert_eq!(s.decision().prim, Primitive::PickNumber { min: 0, max });
}

#[test]
fn cr_601_2h_cannot_pool_payments_across_permanents() {
    let (mut sc, src) = setup();
    let mine = sc.card(P, Battlefield, "Test Tin Fish");
    let enemy = sc.card(Q, Battlefield, "Test Tin Fish");
    let land = sc.card(P, Battlefield, "Forest");
    sc.counters(src, C::CHARGE, 2);
    sc.counters(mine, C::CHARGE, 2);
    sc.counters(mine, C::PlusOne, 1);
    sc.counters(enemy, C::PlusOne, 7);
    sc.counters(land, C::CHARGE, 12);
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(src)).join(" ");
    assert!(
        text.contains("Remove X counters from a creature or artifact you control")
            && text.contains("only as a sorcery"),
        "{text}"
    );
    choose_x(&mut s, 0, 3);
    let before = save_json(&s.st);
    assert!(engine_core::step(&mut s.st, Response::Number(4)).is_err());
    assert_eq!(before, save_json(&s.st));
    s.x(3).target_object(enemy).pay();
    assert_eq!(s.st.object(src).counters_of(C::CHARGE), 2);
    assert_eq!(s.st.object(mine).counters_of(C::CHARGE), 0);
    assert_eq!(s.st.object(mine).counters_of(C::PlusOne), 0);
    assert_eq!(s.st.object(enemy).counters_of(C::PlusOne), 7);
    s.pass_all();
    assert_eq!(s.st.object(enemy).counters_of(C::PlusOne), 10);
}

#[test]
fn cr_122_choose_a_permanent_then_a_mixture_only_there() {
    let (mut sc, src) = setup();
    let fish = sc.card(P, Battlefield, "Test Tin Fish");
    sc.card(P, Battlefield, "Forest");
    sc.counters(src, C::CHARGE, 3);
    sc.counters(src, C::SHIELD, 1);
    sc.counters(fish, C::CHARGE, 2);
    let mut s = Script::new(sc.build());
    choose_x(&mut s, 1, 4);
    s.x(2).target_object(src).pay();
    assert_eq!(s.kind(), ChoiceKind::ChooseCards);
    assert_eq!(s.options().len(), 2);
    s.pick(
        "use the source",
        |_, o| matches!(o,OptionDesc::Card{card} if *card==src),
    );
    assert_eq!(s.kind(), ChoiceKind::RemoveCounters);
    assert_eq!(s.options().len(), 2);
    assert!(
        s.options()
            .iter()
            .all(|o| matches!(o,OptionDesc::CounterShare {from:Target::Object(id),..} if *id==src))
    );
    let mut s = Script::new(load_json(&save_json(&s.st)).unwrap());
    s.respond(Response::Allocate(vec![1, 1]));
    assert!(s.st.object(src).tapped);
    assert_eq!(s.st.object(src).counters_of(C::SHIELD), 0);
    assert_eq!(s.st.object(src).counters_of(C::CHARGE), 2);
    assert_eq!(s.st.object(fish).counters_of(C::CHARGE), 2);
    s.pass_all();
    assert_eq!(s.st.object(src).counters_of(C::CHARGE), 4);
}

#[test]
fn cr_601_2g_excess_counters_can_fund_mana_even_at_large_values() {
    for n in [1, 3, u32::MAX] {
        let (mut sc, src) = setup();
        let cell = sc.card(P, Battlefield, "Test Dry Cell");
        sc.counters(cell, C::CHARGE, n);
        let mut s = Script::new(sc.build());
        choose_x(&mut s, 1, n - 1);
        s.x(n - 1).target_object(src).pay().pass_all();
        assert_eq!(s.st.object(cell).counters_of(C::CHARGE), 0);
        assert_eq!(s.st.object(src).counters_of(C::CHARGE), n - 1);
    }
}

#[test]
fn cr_601_2g_count_spare_counters_with_more_than_one_kind() {
    let (mut sc, src) = setup();
    let cell = sc.card(P, Battlefield, "Test Dry Cell");
    sc.counters(cell, C::CHARGE, 1);
    sc.counters(cell, C::SHIELD, u32::MAX);
    let mut s = Script::new(sc.build());
    choose_x(&mut s, 1, u32::MAX);
    s.x(u32::MAX).target_object(src).pay().pass_all();
    assert_eq!(s.st.object(cell).counters_of(C::SHIELD), 0);
    assert_eq!(s.st.object(src).counters_of(C::CHARGE), u32::MAX);
}

#[test]
fn cr_601_2g_preserve_a_holder_and_lose_a_sacrificed_target() {
    let (mut sc, _) = setup();
    sc.card(P, Battlefield, "Test Sand Mill");
    let keep = sc.card(P, Battlefield, "Test Tin Fish");
    let target = sc.card(P, Battlefield, "Test Tin Fish");
    sc.counters(keep, C::CHARGE, 4);
    sc.counters(target, C::CHARGE, 3);
    let mut s = Script::new(sc.build());
    choose_x(&mut s, 0, 4);
    s.x(4).target_object(target).pay();
    assert_eq!(s.kind(), ChoiceKind::Sacrifice);
    assert_eq!(s.options(), [OptionDesc::Card { card: target }]);
    s.respond(Response::Pick(vec![0])).pass_all();
    assert_eq!(s.st.object(keep).counters_of(C::CHARGE), 0);
    assert_eq!(s.st.object(keep).counters_of(C::PlusOne), 0);
    assert!(s.find(P, Graveyard, "Test Tin Fish").is_some());
}

#[test]
fn cr_107_3a_zero_with_no_counters_still_pays_the_fixed_cost() {
    let (mut sc, src) = setup();
    sc.card(P, Battlefield, "Forest");
    let mut s = Script::new(sc.build());
    choose_x(&mut s, 1, 0);
    s.x(0).target_object(src).pay().pass_all();
    assert!(s.st.object(src).tapped);
    assert_eq!(s.st.object(src).counters_of(C::CHARGE), 0);
}

#[test]
fn refuse_unsupported_filters_and_cost_combinations() {
    for bad in [
        GAUGE.replace("Creature.YouCtrl", "Creature.OppCtrl"),
        GAUGE.replace("Creature.YouCtrl", "Creature.YouCtrl+tapped"),
        GAUGE.replace("Count$xPaid", "Number$2"),
        GAUGE.replace("X/Any/", "X/CHARGE/"),
        GAUGE.replace("1 T SubCounter", "1 T Sac<1/CARDNAME> SubCounter"),
        GAUGE.replace("/object>", "/object/extra>"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
