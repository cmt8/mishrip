//! D-323. Invented games. See docs/rules-notes/d323-multikicker.md.
use card_model::{CounterKind, OptionalCostKind::Multikicker};
use engine_core::{
    ChoiceKind, GameConfig, PlayerId, Primitive, Response, player_view,
    testing::Scenario,
    zones::Zone::{Battlefield, Hand},
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const JAR: &str = "Name:Test Prism Jar\nManaCost:0\nTypes:Artifact\nK:Multikicker:2\n\
    K:etbCounter:CHARGE:N:no Condition:Text.\nSVar:N:Count$TimesKicked\n\
    A:AB$ Mana | Cost$ T | Produced$ C | Amount$ X | SpellDescription$ Text.\n\
    SVar:X:Count$CardCounters.CHARGE\nOracle:Text.";
const BODY: &str = "Name:Test Prism Fox\nManaCost:U\nTypes:Creature Fox\nPT:1/1\nK:Multikicker:U\n\
    K:etbCounter:P1P1:N:no Condition:Text.\nSVar:N:Count$TimesKicked\n\
    T:Mode$ ChangesZone | ValidCard$ Card.Self | Origin$ Any | Destination$ Battlefield | Execute$ Entry | TriggerDescription$ Text.\n\
    SVar:Entry:DB$ GainLife | LifeAmount$ Gain\nSVar:Gain:Count$TimesKicked/Times.2\nOracle:Text.";
const KILL: &str = "Name:Test Prism Fog\nManaCost:0\nTypes:Instant\n\
    A:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const MIRROR: &str = "Name:Test Prism Mirror\nManaCost:0\nTypes:Instant\n\
    A:SP$ CopySpellAbility | ValidTgts$ Creature.YouCtrl | TargetType$ Spell | SpellDescription$ Text.\nOracle:Copy target creature spell you control.";
const CLONE: &str = "Name:Test Prism Clone\nManaCost:0\nTypes:Instant\n\
    A:SP$ CopyPermanent | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const DISCOUNT: &str = "Name:Test Prism Deal\nManaCost:0\nTypes:Enchantment\n\
    S:Mode$ ReduceCost | Type$ Spell | ValidCard$ Artifact | Activator$ You | Amount$ 1\nOracle:Text.";
const SPELL: &str = "Name:Test Prism Echo\nManaCost:X U\nTypes:Instant\nK:Multikicker:1\n\
    A:SP$ GainLife | LifeAmount$ X | SubAbility$ More | SpellDescription$ Text.\nSVar:X:Count$xPaid\n\
    SVar:More:DB$ GainLife | LifeAmount$ N\nSVar:N:Count$TimesKicked/Times.2\nOracle:Text.";

fn setup(lands: usize) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[JAR, BODY, KILL, MIRROR, CLONE, DISCOUNT, SPELL], &[]),
        323,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 10);
    }
    for _ in 0..lands {
        sc.card(A, Battlefield, "Island");
    }
    sc
}
fn kick(s: &mut Script, n: u32, max: u32) {
    assert_eq!(s.kind(), ChoiceKind::PayOptionalCost(Multikicker(0)));
    assert_eq!(
        s.next.as_ref().unwrap().prim,
        Primitive::PickNumber { min: 0, max }
    );
    s.st = load_json(&save_json(&s.st)).unwrap();
    s.respond(Response::Number(n)).pay();
}

#[test]
fn cr_702_33c_announced_count_controls_entry_and_mana() {
    for n in 0..=3 {
        let mut sc = setup(7);
        sc.card(A, Hand, "Test Prism Jar");
        let mut s = Script::new(sc.build());
        s.cast("Test Prism Jar");
        kick(&mut s, n, 3);
        let v = player_view(&s.st, B);
        assert_eq!(v.stack[0].optional, (n != 0).then_some(Multikicker(n)));
        s.pass_all();
        let id = s.find(A, Battlefield, "Test Prism Jar").unwrap();
        assert_eq!(s.st.object(id).counters_of(CounterKind::CHARGE), n);
        if n > 0 {
            s.tap("Test Prism Jar", card_model::ManaType::Colorless);
            assert_eq!(s.st.player(A).mana_pool.total(), n);
        }
    }
}

#[test]
fn cr_601_2f_reduce_the_combined_cost_once() {
    let mut sc = setup(3);
    sc.card(A, Battlefield, "Test Prism Deal");
    sc.card(A, Hand, "Test Prism Jar");
    let mut s = Script::new(sc.build());
    s.cast("Test Prism Jar");
    kick(&mut s, 2, 2);
    s.pass_all();
    let id = s.find(A, Battlefield, "Test Prism Jar").unwrap();
    assert_eq!(s.st.object(id).spent_to_cast.total(), 3);
    assert_eq!(s.st.object(id).counters_of(CounterKind::CHARGE), 2);
}

#[test]
fn cr_601_2b_x_and_repetitions_are_separate_announcements() {
    let mut sc = setup(6);
    sc.card(A, Hand, "Test Prism Echo");
    let mut s = Script::new(sc.build());
    s.cast("Test Prism Echo");
    kick(&mut s, 2, 5);
    assert_eq!(s.kind(), ChoiceKind::ChooseX);
    assert_eq!(
        s.next.as_ref().unwrap().prim,
        Primitive::PickNumber { min: 0, max: 3 }
    );
    s.x(3).pay().pass_all();
    assert_eq!(s.st.player(A).life, 47);
}

#[test]
fn cr_608_2h_entry_trigger_keeps_the_number_when_the_source_leaves() {
    let mut sc = setup(4);
    sc.card(A, Hand, "Test Prism Fox");
    sc.card(B, Hand, "Test Prism Fog");
    let mut s = Script::new(sc.build());
    s.cast("Test Prism Fox");
    kick(&mut s, 3, 3);
    s.pass_all()
        .pass()
        .cast("Test Prism Fog")
        .target("Test Prism Fox")
        .pay()
        .pass_all();
    assert!(s.find(A, Battlefield, "Test Prism Fox").is_none());
    s.pass_all();
    assert_eq!(s.st.player(A).life, 46);
}

#[test]
fn cr_707_10_only_the_spell_copy_inherits_the_payment_choice() {
    let mut sc = setup(3);
    sc.cards(
        A,
        Hand,
        &["Test Prism Fox", "Test Prism Mirror", "Test Prism Clone"],
    );
    let mut s = Script::new(sc.build());
    s.cast("Test Prism Fox");
    kick(&mut s, 2, 2);
    s.cast("Test Prism Mirror")
        .target("Test Prism Fox")
        .pay()
        .pass_all();
    for _ in 0..4 {
        s.pass_all();
    }
    assert_eq!(s.st.player(A).life, 48);
    let ids: Vec<_> =
        s.st.zones
            .battlefield
            .iter()
            .copied()
            .filter(|&id| s.name(id) == "Test Prism Fox")
            .collect();
    assert_eq!(ids.len(), 2);
    for &id in &ids {
        let fox = s.st.object(id);
        assert_eq!(fox.counters_of(CounterKind::PlusOne), 2);
        assert_eq!(fox.spent_to_cast.total(), if fox.is_token { 0 } else { 3 });
    }
    s.cast("Test Prism Clone")
        .target_object(ids[0])
        .pay()
        .pass_all()
        .pass_all();
    let copy =
        s.st.zones
            .battlefield
            .iter()
            .copied()
            .find(|id| !ids.contains(id) && s.name(*id) == "Test Prism Fox")
            .unwrap();
    assert_eq!(s.st.object(copy).counters_of(CounterKind::PlusOne), 0);
    assert_eq!(s.st.player(A).life, 48);
}

#[test]
fn only_positive_fixed_mana_and_the_linked_ability() {
    for bad in [
        JAR.replace("Multikicker:2", "Multikicker:0"),
        JAR.replace("Multikicker:2", "Multikicker:X"),
        JAR.replace("Multikicker:2", "Multikicker:1 Discard<1/Card>"),
        JAR.replace("Multikicker:2", "Multikicker:RG"),
        JAR.replace("Multikicker:2", "Multikicker:2\nK:Kicker:1"),
        JAR.replace("Multikicker:2", "Kicker:2"),
        BODY.replace("Card.Self", "Creature"),
        SPELL.replace("K:Multikicker:1\n", ""),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
