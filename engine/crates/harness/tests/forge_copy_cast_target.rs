//! D-1400. See docs/rules-notes/d1400-copy-cast-target.md.
use card_model::{CounterKind, Supertype, describe::rules_text};
use engine_core::{
    GameConfig, ObjectId, PlayerId, layers::chars, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const WATCH:&str="Name:Test Amber Seal
ManaCost:2
Types:Enchantment
T:Mode$ SpellCast | ValidCard$ Card.YouCtrl | Execute$ Echo | ValidActivatingPlayer$ You | IsSingleTarget$ True | TriggerZones$ Battlefield | TargetsValid$ Creature.YouCtrl+inZoneBattlefield,Artifact.YouCtrl+inZoneBattlefield | TriggerDescription$ Text.
SVar:Echo:DB$ CopyPermanent | Defined$ TriggeredSpellAbilityTargets | Choices$ Card | NonLegendary$ True
Oracle:Text.";
const HERO: &str =
    "Name:Test Amber Archer\nManaCost:2\nTypes:Legendary Creature Elf\nPT:2/6\nOracle:";
const HORN: &str = "Name:Test Amber Horn\nManaCost:2\nTypes:Legendary Artifact\nOracle:";
const PAIR: &str = "Name:Test Pair\nManaCost:0\nTypes:Instant\nA:SP$ DealDamage | ValidTgts$ Any | NumDmg$ 1 | SubAbility$ More | SpellDescription$ Text.\nSVar:More:DB$ DealDamage | ValidTgts$ Any | NumDmg$ 1\nOracle:Text.";
const TOUCH: &str = "Name:Test Touch\nManaCost:0\nTypes:Instant\nA:SP$ Tap | ValidTgts$ Permanent | SpellDescription$ Text.\nOracle:Text.";
const LIFT: &str = "Name:Test Lift\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Battlefield | Destination$ Hand | ValidTgts$ Permanent | SpellDescription$ Text.\nOracle:Text.";
const SHIFT: &str = "Name:Test Shift\nManaCost:0\nTypes:Instant\nA:SP$ ChangeTargets | TargetType$ Spell.singleTarget | ValidTgts$ Card | SpellDescription$ Text.\nOracle:Text.";
const STOP: &str = "Name:Test Block\nManaCost:0\nTypes:Instant\nA:SP$ Counter | TargetType$ Spell | ValidTgts$ Card | SpellDescription$ Text.\nOracle:Text.";
fn setup() -> (Script, ObjectId, ObjectId, ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[WATCH, HERO, HORN, PAIR, TOUCH, LIFT, SHIFT, STOP], &[]),
        1400,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Island", 8);
    }
    sc.cards(
        A,
        Hand,
        &["Test Pair", "Test Touch", "Test Block", "Test Shift"],
    );
    sc.cards(B, Hand, &["Test Lift", "Test Touch"]);
    let source = sc.card(A, Battlefield, "Test Amber Seal");
    let hero = sc.card(A, Battlefield, "Test Amber Archer");
    sc.counters(hero, CounterKind::PlusOne, 2);
    let horn = sc.card(A, Battlefield, "Test Amber Horn");
    sc.card(B, Battlefield, "Test Elf");
    (Script::new(sc.build()), source, hero, horn)
}
fn token(s: &Script) -> ObjectId {
    let ids =
        s.st.zones
            .battlefield
            .iter()
            .copied()
            .filter(|&id| s.st.object(id).is_token)
            .collect::<Vec<_>>();
    assert_eq!(ids.len(), 1);
    let c = chars(&s.st, ids[0]);
    assert_eq!(c.controller, A);
    assert!(!c.supertypes.contains(&Supertype::Legendary));
    ids[0]
}
#[test]
fn cr_115_9c_twice_the_same_target_survives_countering() {
    let (mut s, source, hero, _) = setup();
    let text = rules_text(s.st.card_def(source)).join(" ");
    assert!(
        text.contains("targets only")
            && text.contains("of that permanent")
            && text.contains("legendary"),
        "{text}"
    );
    s.cast("Test Pair").target_object(hero).target_object(hero);
    assert_eq!(s.st.stack.len(), 2);
    let spell = s.st.stack[0].id;
    s.cast("Test Block")
        .target_object(spell)
        .pass_all()
        .pass_all();
    assert!(s.st.stack.is_empty());
    assert_eq!(chars(&s.st, token(&s)).power, Some(2));
    assert_eq!(chars(&s.st, hero).power, Some(4));
    assert!(
        chars(&s.st, hero)
            .supertypes
            .contains(&Supertype::Legendary)
    );
}
#[test]
fn cr_608_2h_shift_preserves_the_original_artifact() {
    let (mut s, _, hero, horn) = setup();
    s.cast("Test Touch").target_object(horn);
    let spell = s.st.stack[0].id;
    s.cast("Test Shift")
        .target_object(spell)
        .pass_all()
        .target_object(hero)
        .pass_all();
    assert!(chars(&s.st, token(&s)).is(card_model::CardType::Artifact));
    s.pass_all();
    assert!(s.st.object(hero).tapped);
    assert!(!s.st.object(horn).tapped);
}
#[test]
fn cr_608_2h_departed_model_supplies_last_values() {
    let (mut s, _, hero, _) = setup();
    s.cast("Test Touch")
        .target_object(hero)
        .pass()
        .cast("Test Lift")
        .target_object(hero)
        .pass_all();
    assert!(!s.st.zones.battlefield.contains(&hero));
    let mut loaded = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut loaded] {
        g.pass_all().pass_all();
        assert_eq!(chars(&g.st, token(g)).power, Some(2));
    }
    assert_eq!(s.st.state_hash(), loaded.st.state_hash());
}
#[test]
fn cr_601_2i_distinct_targets_other_casters_and_wrong_permanents_fail() {
    let (mut s, source, hero, _) = setup();
    s.cast("Test Pair").target_object(hero).target_player(B);
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all().cast("Test Touch").target_object(source);
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all().pass().cast("Test Touch").target_object(hero);
    assert_eq!(s.st.stack.len(), 1);
    let (mut s, ..) = setup();
    s.cast("Test Touch").target("Test Elf");
    assert_eq!(s.st.stack.len(), 1);
}
#[test]
fn require_one_battlefield_target() {
    for invalid in [
        WATCH.replace("IsSingleTarget$ True | ", ""),
        WATCH.replace("Creature.YouCtrl+inZoneBattlefield", "Player"),
        WATCH.replace("Choices$ Card", "Choices$ Creature"),
    ] {
        assert!(!forge_test_blockers(&invalid).is_empty(), "{invalid}");
    }
}
