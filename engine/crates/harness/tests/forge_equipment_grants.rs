//! D-2414. CR 301.5, 303.4, 604.2, 613.1f, 613.4c, 613.6–8.
use card_model::{Keyword as K, describe::rules_text};
use engine_core::{
    GameConfig, PlayerId, layers::chars, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const MARK: &str = "Test Pine Mark";
const AXE: &str = "Test Pine Axe";
const CUB: &str = "Test Pine Cub";
const STONE: &str = "Test Pine Stone";
const AURA: &str = "Name:Test Pine Mark\nManaCost:0\nTypes:Enchantment Aura Rune\nK:Enchant:Permanent\n\
 T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ Learn | TriggerDescription$ Text.\n\
 SVar:Learn:DB$ Draw | Defined$ You | NumCards$ 1\n\
 S:Mode$ Continuous | AffectedDefined$ Enchanted | Affected$ Creature | AddPower$ 1 | AddToughness$ 1 | AddKeyword$ Trample\n\
 S:Mode$ Continuous | AffectedDefined$ Enchanted | Affected$ Equipment | AddStaticAbility$ Bestow\n\
 SVar:Bestow:Mode$ Continuous | AffectedDefined$ Equipped | Affected$ Creature | AddPower$ 1 | AddToughness$ 1 | AddKeyword$ Trample\nOracle:Text.";
const GEAR: &str =
    "Name:Test Pine Axe\nManaCost:0\nTypes:Artifact Equipment\nK:Equip:0\nOracle:Equip {0}";
const BEAR: &str = "Name:Test Pine Cub\nManaCost:0\nTypes:Creature Bear\nPT:2/2\nOracle:";
const ROCK: &str = "Name:Test Pine Stone\nManaCost:0\nTypes:Artifact\nOracle:";
const AWAKEN: &str = "Name:Test Pine Wake\nManaCost:0\nTypes:Instant\nA:SP$ Animate | ValidTgts$ Artifact | Types$ Creature | Power$ 1 | Toughness$ 2 | SpellDescription$ Text.\nOracle:Text.";
const REMOVE: &str = "Name:Test Pine Loss\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Permanent | SpellDescription$ Text.\nOracle:Text.";
const ERASE: &str = "Name:Test Pine Silence\nManaCost:0\nTypes:Instant\nA:SP$ Animate | ValidTgts$ Permanent | RemoveAllAbilities$ True | SpellDescription$ Text.\nOracle:Text.";

fn scene(aura: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[aura, GEAR, BEAR, ROCK, AWAKEN, REMOVE, ERASE], &[]),
        2414,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B, C] {
        sc.library(p, "Island", 10);
    }
    sc
}

#[test]
fn an_unattached_equipment_draws_once_then_grants_its_new_ability_to_the_current_bearer() {
    let mut sc = scene(AURA);
    let gear = sc.card(A, Battlefield, AXE);
    let cub = sc.card(A, Battlefield, CUB);
    let aura = sc.card(A, Hand, MARK);
    let mut s = Script::new(sc.build());
    let words = rules_text(s.st.card_def(aura)).join(" ");
    assert!(
        words.contains("Enchanted permanent")
            && words.contains("Equipment")
            && words.contains("Equipped creature"),
        "{words}"
    );
    s.cast(MARK).target_object(gear).pass_all();
    assert_eq!(s.st.stack.len(), 1);
    assert!(!chars(&s.st, cub).has(K::Trample));
    s.pass_all();
    assert_eq!(s.st.zones.list(Hand, A).len(), 1);
    s.activate(AXE).target_object(cub).pass_all();
    let boosted = chars(&s.st, cub);
    assert_eq!((boosted.power, boosted.toughness), (Some(3), Some(3)));
    assert!(boosted.has(K::Trample));
    assert!(!chars(&s.st, gear).has(K::Trample));
    assert_eq!(s.st.zones.list(Hand, A).len(), 1);
}

#[test]
fn all_three_controllers_can_differ_and_moving_the_equipment_moves_the_bonus() {
    let mut sc = scene(AURA);
    let old = sc.card(B, Battlefield, CUB);
    let new = sc.card(A, Battlefield, CUB);
    let gear = sc.card(A, Battlefield, AXE);
    let aura = sc.card(C, Battlefield, MARK);
    sc.attach(gear, old);
    sc.attach(aura, gear);
    sc.card(A, Hand, "Test Pine Loss");
    let mut s = Script::new(sc.build());
    assert_eq!(chars(&s.st, old).power, Some(3));
    s.activate(AXE).target_object(new);
    s.st = load_json(&save_json(&s.st)).unwrap();
    s.pass_all();
    assert_eq!(chars(&s.st, old).power, Some(2));
    assert!(!chars(&s.st, old).has(K::Trample));
    assert!(chars(&s.st, new).has(K::Trample));
    assert_eq!(chars(&s.st, new).power, Some(3));
    s.cast("Test Pine Loss").target_object(aura).pass_all();
    assert_eq!(s.st.object(gear).attached_to, Some(new));
    assert!(!chars(&s.st, new).has(K::Trample));
    assert_eq!(chars(&s.st, new).power, Some(2));
}

#[test]
fn a_noncreature_permanent_can_gain_the_direct_bonus_later() {
    let mut sc = scene(AURA);
    let rock = sc.card(B, Battlefield, STONE);
    sc.cards(A, Hand, &[MARK, "Test Pine Wake"]);
    let mut s = Script::new(sc.build());
    s.cast(MARK).target_object(rock).pass_all().pass_all();
    assert_eq!(s.st.zones.list(Hand, A).len(), 2);
    assert!(!chars(&s.st, rock).has(K::Trample));
    s.cast("Test Pine Wake").target_object(rock).pass_all();
    let awake = chars(&s.st, rock);
    assert_eq!((awake.power, awake.toughness), (Some(2), Some(3)));
    assert!(awake.has(K::Trample));
}

#[test]
fn keyword_only_and_asymmetric_bonuses_start_in_the_appropriate_layers() {
    for (name, k, bonus) in [
        ("Lifelink", K::Lifelink, false),
        ("Flying", K::Flying, false),
        ("Deathtouch", K::Deathtouch, false),
        ("Haste", K::Haste, true),
    ] {
        let aura = AURA.replace(
            "AddPower$ 1 | AddToughness$ 1 | AddKeyword$ Trample",
            &format!(
                "{}AddKeyword$ {name}",
                if bonus { "AddPower$ 1 | " } else { "" }
            ),
        );
        let mut sc = scene(&aura);
        let gear = sc.card(A, Battlefield, AXE);
        let cub = sc.card(A, Battlefield, CUB);
        let seal = sc.card(A, Battlefield, MARK);
        sc.attach(gear, cub);
        sc.attach(seal, gear);
        let s = Script::new(sc.build());
        let host = chars(&s.st, cub);
        assert!(host.has(k), "{name}");
        assert_eq!(host.power, Some(2 + i32::from(bonus)));
        assert_eq!(host.toughness, Some(2));
    }
}

#[test]
fn removing_equipment_abilities_after_the_grant_ends_both_parts() {
    let mut sc = scene(AURA);
    let gear = sc.card(A, Battlefield, AXE);
    let cub = sc.card(A, Battlefield, CUB);
    let aura = sc.card(A, Battlefield, MARK);
    sc.attach(gear, cub);
    sc.attach(aura, gear);
    sc.card(A, Hand, "Test Pine Silence");
    let mut s = Script::new(sc.build());
    s.cast("Test Pine Silence").target_object(gear).pass_all();
    assert!(!chars(&s.st, cub).has(K::Trample));
    assert_eq!(chars(&s.st, cub).power, Some(2));
    assert_eq!(s.st.object(gear).attached_to, Some(cub));
}

#[test]
fn unrelated_recipients_and_earlier_layer_effects_are_rejected() {
    for bad in [
        AURA.replace("Affected$ Equipment", "Affected$ Artifact"),
        AURA.replace("Affected$ Equipment", "Affected$ Creature"),
        AURA.replace("Affected$ Equipment", "Affected$ Equipment,Artifact"),
        AURA.replace("AffectedDefined$ Equipped", "AffectedDefined$ Enchanted"),
        AURA.replace("AddKeyword$ Trample", "AddType$ Dragon"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

#[test]
fn an_earlier_ability_loss_allows_a_later_grant() {
    let mut sc = scene(AURA);
    let gear = sc.card(A, Battlefield, AXE);
    let cub = sc.card(A, Battlefield, CUB);
    sc.attach(gear, cub);
    sc.cards(A, Hand, &["Test Pine Silence", MARK]);
    let mut s = Script::new(sc.build());
    s.cast("Test Pine Silence").target_object(gear).pass_all();
    s.cast(MARK).target_object(gear).pass_all().pass_all();
    assert!(chars(&s.st, cub).has(K::Trample));
    assert_eq!(chars(&s.st, cub).power, Some(3));
}
