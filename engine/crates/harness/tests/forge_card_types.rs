//! D-155. Layer 4 type replacement, docs/rules-notes/d155-card-types.md.
use card_model::{CardType as T, CounterKind, Keyword, Supertype};
use engine_core::layers::chars;
use engine_core::testing::Scenario;
use engine_core::turn::Step;
use engine_core::zones::Zone;
use engine_core::{GameConfig, PlayerId};
use harness::script::Script;
use harness::{forge_test_blockers, forge_test_catalog};

const P: PlayerId = PlayerId(0);
const Q: PlayerId = PlayerId(1);
const CRAB: &str = "Name:Test Brass Crab\nManaCost:U\nTypes:Legendary Snow Artifact Creature Crab\nPT:2/2\nK:Flying\nOracle:Flying";
const WEB: &str = "Name:Test Silken Web\nManaCost:U\nTypes:Enchantment Aura\nK:Enchant:Creature\n\
    S:Mode$ Continuous | AffectedDefined$ Enchanted | AddPower$ 2 | Description$ Text.\nOracle:Text.";
const EQUIP: &str =
    "Name:Test Brass Plate\nManaCost:U\nTypes:Artifact Equipment\nK:Equip:1\nOracle:Text.";
const FROG: &str = "Name:Test Frog Veil\nManaCost:U\nTypes:Enchantment Aura\nK:Enchant:Creature\n\
    S:Mode$ Continuous | AffectedDefined$ Enchanted | Affected$ Creature | SetPower$ 1 | SetToughness$ 1 | AddType$ Creature & Frog | RemoveCreatureTypes$ True | RemoveCardTypes$ True | SetColor$ Green | RemoveAllAbilities$ True | Description$ Text.\nOracle:Text.";
const FISH: &str = "Name:Test River Guard\nManaCost:U\nTypes:Creature Fish\nPT:2/3\nOracle:";

fn scene(extra: &[&str]) -> Scenario {
    let mut all = vec![CRAB, WEB, EQUIP, FROG, FISH];
    all.extend_from_slice(extra);
    let mut sc = Scenario::new(GameConfig::commander(2), forge_test_catalog(&all, &[]), 155);
    for p in [P, Q] {
        sc.library(p, "Forest", 10);
    }
    sc.cards(P, Zone::Battlefield, &["Island"; 5]);
    sc.turn(P, Step::PrecombatMain);
    sc
}

fn animate(fields: &str) -> String {
    format!(
        "Name:Test Echo\nManaCost:U\nTypes:Instant\nA:SP$ Animate | ValidTgts$ Permanent | {fields} | SpellDescription$ Text.\nOracle:Text."
    )
}

#[test]
fn cr_205_1a_aura_sets_types_retains_supertypes_and_counters() {
    let mut sc = scene(&[]);
    let crab = sc.card(Q, Zone::Battlefield, "Test Brass Crab");
    sc.counters(crab, CounterKind::PlusOne, 1);
    sc.card(P, Zone::Hand, "Test Frog Veil");
    let mut s = Script::new(sc.build());
    s.cast("Test Frog Veil")
        .target_object(crab)
        .pay()
        .pass_all();
    let c = chars(&s.st, crab);
    assert_eq!(c.card_types, [T::Creature]);
    assert_eq!(c.subtypes, ["Frog"]);
    assert!(c.supertypes.contains(&Supertype::Legendary));
    assert!(c.supertypes.contains(&Supertype::Snow));
    assert_eq!(c.colors, [card_model::Color::Green]);
    assert!(!c.has(Keyword::Flying));
    assert_eq!((c.power, c.toughness), (Some(2), Some(2)));
    assert!(s.find(P, Zone::Battlefield, "Test Frog Veil").is_some());
}

#[test]
fn cr_613_6_lose_old_abilities_before_receiving_another() {
    let aura = FROG
        .replace("Test Frog Veil", "Test Glazed Veil")
        .replace("Creature & Frog", "Artifact & Creature & Insect")
        .replace(
            "RemoveAllAbilities$ True",
            "RemoveAllAbilities$ True | AddKeyword$ Indestructible",
        );
    let mut sc = scene(&[&aura]);
    let fish = sc.card(Q, Zone::Battlefield, "Test River Guard");
    sc.card(P, Zone::Hand, "Test Glazed Veil");
    let mut s = Script::new(sc.build());
    s.cast("Test Glazed Veil")
        .target_object(fish)
        .pay()
        .pass_all();
    let c = chars(&s.st, fish);
    assert!(c.is(T::Creature) && c.is(T::Artifact));
    assert_eq!(c.subtypes, ["Insect"]);
    assert!(c.has(Keyword::Indestructible));
}

#[test]
fn cr_205_1a_setting_card_types_removes_land_types_and_changeling() {
    let goblin = "Name:Test Faceless Tide\nManaCost:U\nTypes:Creature Shapeshifter\nPT:1/1\nK:Changeling\nOracle:Changeling";
    let spell = animate("Types$ Enchantment | RemoveCardTypes$ True");
    let mut sc = scene(&[&spell, goblin]);
    let land = sc.card(Q, Zone::Battlefield, "Forest");
    let all = sc.card(Q, Zone::Battlefield, "Test Faceless Tide");
    sc.cards(P, Zone::Hand, &["Test Echo"; 2]);
    let mut s = Script::new(sc.build());
    assert!(chars(&s.st, all).has_subtype("Crab"));
    assert!(chars(&s.st, land).has_subtype("Forest"));
    for id in [land, all] {
        s.cast("Test Echo").target_object(id).pay().pass_all();
        let c = chars(&s.st, id);
        assert_eq!(c.card_types, [T::Enchantment]);
        assert!(!c.has_subtype("Forest"));
        assert!(!c.has_subtype("Crab"));
        assert!(c.subtypes.is_empty());
        assert_eq!((c.power, c.toughness), (None, None));
    }
}

#[test]
fn cr_205_3m_kindred_still_supports_the_creature_type() {
    let ward = "Name:Test River Sign\nManaCost:U\nTypes:Kindred Artifact Fish\nOracle:";
    let awaken = "Name:Test River Wake\nManaCost:U\nTypes:Instant\n\
        A:SP$ Animate | ValidTgts$ Artifact | Types$ Creature | Power$ 1 | Toughness$ 1 | SpellDescription$ Text.\nOracle:Text.";
    let sleep = animate("RemoveTypes$ Creature");
    let mut sc = scene(&[&sleep, ward, awaken]);
    let id = sc.card(Q, Zone::Battlefield, "Test River Sign");
    sc.cards(P, Zone::Hand, &["Test Echo", "Test River Wake"]);
    let mut s = Script::new(sc.build());
    s.cast("Test River Wake").target_object(id).pay().pass_all();
    assert!(chars(&s.st, id).is(T::Creature));
    s.cast("Test Echo").target_object(id).pay().pass_all();
    let c = chars(&s.st, id);
    assert_eq!(c.power, None);
    assert!(c.is(T::Kindred) && c.is(T::Artifact) && c.has_subtype("Fish"));
}

#[test]
fn cr_613_8a_type_filter_waits_until_the_object_becomes_a_frog() {
    let guild = "Name:Test Frog Guild\nManaCost:U\nTypes:Enchantment\n\
        S:Mode$ Continuous | Affected$ Frog | AddType$ Artifact | Description$ Text.\nOracle:Text.";
    for first in [false, true] {
        let mut sc = scene(&[guild]);
        let fish = sc.card(P, Zone::Battlefield, "Test River Guard");
        if first {
            sc.card(P, Zone::Battlefield, "Test Frog Guild");
        }
        let veil = sc.card(P, Zone::Battlefield, "Test Frog Veil");
        sc.attach(veil, fish);
        if !first {
            sc.card(P, Zone::Battlefield, "Test Frog Guild");
        }
        let s = Script::new(sc.build());
        let c = chars(&s.st, fish);
        assert!(c.has_subtype("Frog") && c.is(T::Artifact));
        assert_eq!(c.power, Some(1));
    }
}

#[test]
fn cr_704_5m_creature_becomes_enchantment_loses_aura_and_equipment() {
    let spell = animate("Types$ Enchantment | RemoveCardTypes$ True");
    let mut sc = scene(&[&spell]);
    let fish = sc.card(Q, Zone::Battlefield, "Test River Guard");
    let web = sc.card(P, Zone::Battlefield, "Test Silken Web");
    let plate = sc.card(Q, Zone::Battlefield, "Test Brass Plate");
    sc.attach(web, fish);
    sc.attach(plate, fish);
    sc.card(P, Zone::Hand, "Test Echo");
    let mut s = Script::new(sc.build());
    assert_eq!(chars(&s.st, fish).power, Some(4));
    s.cast("Test Echo").target_object(fish).pay().pass_all();
    assert!(s.find(P, Zone::Graveyard, "Test Silken Web").is_some());
    assert_eq!(s.st.object(plate).attached_to, None);
    assert_eq!(chars(&s.st, fish).card_types, [T::Enchantment]);
}

#[test]
fn cr_704_5p_a_former_aura_detaches_and_stays_on_the_battlefield() {
    let spell = animate(
        "Types$ Creature,Frog | RemoveCardTypes$ True | RemoveCreatureTypes$ True | Power$ 1 | Toughness$ 1",
    );
    let mut sc = scene(&[&spell]);
    let fish = sc.card(Q, Zone::Battlefield, "Test River Guard");
    let web = sc.card(P, Zone::Battlefield, "Test Silken Web");
    sc.attach(web, fish);
    sc.card(P, Zone::Hand, "Test Echo");
    let mut s = Script::new(sc.build());
    s.cast("Test Echo").target_object(web).pay().pass_all();
    assert_eq!(s.st.object(web).attached_to, None);
    assert!(chars(&s.st, web).has_subtype("Frog"));
    assert!(!chars(&s.st, web).has_subtype("Aura"));
    assert_eq!(chars(&s.st, fish).power, Some(2));
}

#[test]
fn cr_704_5m_a_current_aura_losing_its_enchant_ability_goes_to_the_graveyard() {
    let spell = animate("RemoveAllAbilities$ True");
    let mut sc = scene(&[&spell]);
    let fish = sc.card(Q, Zone::Battlefield, "Test River Guard");
    let web = sc.card(P, Zone::Battlefield, "Test Silken Web");
    sc.attach(web, fish);
    sc.card(P, Zone::Hand, "Test Echo");
    let mut s = Script::new(sc.build());
    s.cast("Test Echo").target_object(web).pay().pass_all();
    assert!(s.find(P, Zone::Graveyard, "Test Silken Web").is_some());
}

#[test]
fn cr_704_5k_world_survives_card_type_setting_not_a_new_world() {
    let river = "Name:Test Wide River\nManaCost:U\nTypes:World Creature Fish\nPT:1/2\nOracle:";
    let sea = "Name:Test Wide Sea\nManaCost:U\nTypes:World Enchantment\nOracle:";
    let spell = animate("Types$ Artifact | RemoveCardTypes$ True");
    let mut sc = scene(&[&spell, river, sea]);
    let id = sc.card(Q, Zone::Battlefield, "Test Wide River");
    sc.cards(P, Zone::Hand, &["Test Echo", "Test Wide Sea"]);
    let mut s = Script::new(sc.build());
    let since = s.st.object(id).world_since;
    s.cast("Test Echo").target_object(id).pay().pass_all();
    assert_eq!(s.st.object(id).world_since, since);
    let c = chars(&s.st, id);
    assert_eq!(c.card_types, [T::Artifact]);
    assert!(c.supertypes.contains(&Supertype::World));
    s.cast("Test Wide Sea").pay().pass_all();
    assert!(s.find(Q, Zone::Graveyard, "Test Wide River").is_some());
}

#[test]
fn cr_205_1a_remove_the_named_type_only() {
    for (which, artifact) in [("Equipment", true), ("Artifact", false)] {
        let spell = animate(&format!("RemoveTypes$ {which}"));
        let mut sc = scene(&[&spell]);
        let fish = sc.card(Q, Zone::Battlefield, "Test River Guard");
        let equip = sc.card(P, Zone::Battlefield, "Test Brass Plate");
        sc.attach(equip, fish);
        sc.card(P, Zone::Hand, "Test Echo");
        let mut s = Script::new(sc.build());
        s.cast("Test Echo").target_object(equip).pay().pass_all();
        let c = chars(&s.st, equip);
        assert_eq!(c.is(T::Artifact), artifact);
        assert!(!c.has_subtype("Equipment"));
        assert_eq!(s.st.object(equip).attached_to, None);
    }
}

#[test]
fn cr_205_4_remove_snow_without_touching_card_types() {
    let spell = animate("RemoveTypes$ Snow");
    let mut sc = scene(&[&spell]);
    let crab = sc.card(Q, Zone::Battlefield, "Test Brass Crab");
    sc.card(P, Zone::Hand, "Test Echo");
    let mut s = Script::new(sc.build());
    s.cast("Test Echo").target_object(crab).pay().pass_all();
    let c = chars(&s.st, crab);
    assert!(c.is(T::Artifact) && c.has_subtype("Crab"));
    assert!(c.supertypes.contains(&Supertype::Legendary));
    assert!(!c.supertypes.contains(&Supertype::Snow));
}

#[test]
fn refuse_incomplete_or_unimplemented_removal_sets() {
    for fields in [
        "RemoveCardTypes$ True",
        "Types$ Frog | RemoveCardTypes$ True",
        "Types$ Creature | RemoveCardTypes$ False",
        "Types$ Artifact | RemoveCardTypes$ True | RemoveTypes$ Artifact",
        "Types$ Enchantment,Frog | RemoveCardTypes$ True",
        "Types$ Forest | RemoveCardTypes$ True",
        "Types$ Forest | RemoveLandTypes$ False",
        "Types$ Forest,Elf | RemoveLandTypes$ True",
        "Types$ Forest | RemoveLandTypes$ True | RemoveTypes$ Land",
        "Types$ Creature | RemoveSubTypes$ True",
        "RemoveTypes$ World",
        "RemoveTypes$ Unknown",
    ] {
        assert!(
            !forge_test_blockers(&animate(fields)).is_empty(),
            "{fields}"
        );
    }
}

use engine_core::{ObjectId, OptionDesc, mana::ManaType as M};

const GATE: &str = "Name:Test Quartz Arch\nManaCost:no cost\nTypes:Snow Artifact Land Forest Gate\nK:Indestructible\n\
    A:AB$ Mana | Cost$ T | Produced$ U | SpellDescription$ Text.\nOracle:Text.";
const MASK: &str = "Name:Test Landslide\nManaCost:R\nTypes:Enchantment\n\
    S:Mode$ Continuous | Affected$ Land.nonBasic | AddType$ Mountain | RemoveLandTypes$ True | Description$ Text.\nOracle:Text.";

fn mana(s: &Script, id: ObjectId) -> Vec<M> {
    s.options()
        .iter()
        .filter_map(|o| match o {
            OptionDesc::TapForMana { source, mana, .. } if *source == id => Some(*mana),
            _ => None,
        })
        .collect()
}

#[test]
fn cr_305_7_set_land_type_is_neither_replacing_card_types_nor_losing_all_abilities() {
    let other = "Name:Test Frost\nManaCost:W\nTypes:Enchantment\n\
    S:Mode$ Continuous | Affected$ Land | AddKeyword$ Hexproof | Description$ Text.\nOracle:Text.";
    let mut sc = scene(&[GATE, MASK, other]);
    sc.card(Q, Zone::Battlefield, "Test Frost");
    let gate = sc.card(P, Zone::Battlefield, "Test Quartz Arch");
    let basic = sc.card(P, Zone::Battlefield, "Forest");
    sc.card(Q, Zone::Battlefield, "Test Landslide");
    let mut s = Script::new(sc.build());
    let c = chars(&s.st, gate);
    assert!(c.is(T::Artifact) && c.is(T::Land) && c.supertypes.contains(&Supertype::Snow));
    assert!(!c.supertypes.contains(&Supertype::Basic));
    assert!(c.has_subtype("Mountain") && !c.has_subtype("Forest") && !c.has_subtype("Gate"));
    assert!(c.has(Keyword::Hexproof) && !c.has(Keyword::Indestructible));
    assert_eq!(mana(&s, gate), [M::Red]);
    assert_eq!(mana(&s, basic), [M::Green]);
    s.tap("Test Quartz Arch", M::Red);
    assert!(s.st.object(gate).tapped);
}

#[test]
fn cr_614_12_own_replacements_are_absent_when_lands_enter_as_mountains() {
    let pool = "Name:Test Pool\nManaCost:no cost\nTypes:Land Gate\nK:etbCounter:CHARGE:2\n\
        R:Event$ Moved | ValidCard$ Card.Self | Destination$ Battlefield | ReplaceWith$ DBTap | ReplacementResult$ Updated | Description$ Text.\n\
        SVar:DBTap:DB$ Tap | ETB$ True | Defined$ Self\nOracle:Text.";
    let mut sc = scene(&[MASK, pool]);
    sc.card(Q, Zone::Battlefield, "Test Landslide");
    sc.card(P, Zone::Hand, "Test Pool");
    let mut s = Script::new(sc.build());
    s.pick("play land", |_, o| matches!(o, OptionDesc::PlayLand { .. }));
    let id = s.find(P, Zone::Battlefield, "Test Pool").unwrap();
    assert!(!s.st.object(id).tapped && s.st.object(id).counters.is_empty());
    assert_eq!(mana(&s, id), [M::Red]);
}

#[test]
fn cr_613_8a_land_setting_disables_another_layer_four_ability_even_if_older() {
    let mire = "Name:Test Mire\nManaCost:no cost\nTypes:Land\n\
    S:Mode$ Continuous | Affected$ Land | AddType$ Swamp | Description$ Text.\nOracle:Text.";
    for first in [false, true] {
        let mut sc = scene(&[MASK, mire]);
        if first {
            sc.card(Q, Zone::Battlefield, "Test Landslide");
        }
        let id = sc.card(P, Zone::Battlefield, "Test Mire");
        let basic = sc.card(P, Zone::Battlefield, "Forest");
        if !first {
            sc.card(Q, Zone::Battlefield, "Test Landslide");
        }
        let s = Script::new(sc.build());
        assert_eq!(mana(&s, id), [M::Red]);
        assert_eq!(mana(&s, basic), [M::Green]);
    }
}

#[test]
fn cr_613_8a_apply_a_mountain_selector_after_a_later_set_to_mountain() {
    let rain = "Name:Test Rain\nManaCost:W\nTypes:Enchantment\n\
    S:Mode$ Continuous | Affected$ Mountain | AddType$ Plains | RemoveLandTypes$ True | Description$ Text.\nOracle:Text.";
    let peak = "Name:Test Mountain\nManaCost:no cost\nTypes:Land Mountain\nOracle:";
    let mut sc = scene(&[MASK, GATE, rain, peak]);
    sc.card(Q, Zone::Battlefield, "Test Rain");
    sc.card(Q, Zone::Battlefield, "Test Landslide");
    let id = sc.card(P, Zone::Battlefield, "Test Quartz Arch");
    let s = Script::new(sc.build());
    assert_eq!(mana(&s, id), [M::White]);
}

#[test]
fn cr_305_7_aura_sets_two_basic_land_types() {
    let aura = "Name:Test Highland\nManaCost:U\nTypes:Enchantment Aura\nK:Enchant:Land\n\
    S:Mode$ Continuous | AffectedDefined$ Enchanted | AddType$ Mountain & Plains | RemoveLandTypes$ True | Description$ Text.\nOracle:Text.";
    let mut sc = scene(&[GATE, aura]);
    let gate = sc.card(P, Zone::Battlefield, "Test Quartz Arch");
    sc.card(P, Zone::Hand, "Test Highland");
    let mut s = Script::new(sc.build());
    s.cast("Test Highland").target_object(gate).pay().pass_all();
    let choices = mana(&s, gate);
    assert!(
        choices.len() == 2 && choices.contains(&M::Red) && choices.contains(&M::White),
        "{choices:?}"
    );
    assert!(!chars(&s.st, gate).has_subtype("Gate"));
}

#[test]
fn cr_305_7_removing_land_types_alone_keeps_explicit_abilities() {
    for (fields, choices) in [
        ("RemoveLandTypes$ True", M::Blue),
        ("RemoveLandTypes$ True | Types$ Swamp", M::Black),
    ] {
        let spell = animate(fields);
        let mut sc = scene(&[GATE, &spell]);
        let gate = sc.card(P, Zone::Battlefield, "Test Quartz Arch");
        sc.card(P, Zone::Hand, "Test Echo");
        let mut s = Script::new(sc.build());
        s.cast("Test Echo").target_object(gate).pay().pass_all();
        assert_eq!(mana(&s, gate), [choices]);
        let c = chars(&s.st, gate);
        assert!(!c.has_subtype("Gate") && !c.has_subtype("Forest"));
        assert_eq!(c.has(Keyword::Indestructible), choices == M::Blue);
    }
}

// CR 611.2c, 613.7. A zero-cost ability can leave many resolved
// type-setting effects on the same permanent. The last timestamp wins,
// even as different layers of other resolutions take effect.
#[test]
fn repeated_resolved_type_changes_keep_timestamp_order() {
    let bell = "Name:Test Brass Bell\nManaCost:1\nTypes:Artifact\n\
        A:AB$ Animate | Cost$ 0 | Defined$ Self | Types$ Enchantment | RemoveCardTypes$ True | RemoveCreatureTypes$ True | Duration$ Permanent | SpellDescription$ Text.\nOracle:Text.";
    let spell = animate(
        "Power$ 3 | Toughness$ 5 | Types$ Creature,Fish | RemoveCardTypes$ True | RemoveCreatureTypes$ True | Duration$ Permanent",
    );
    let mut sc = scene(&[bell, &spell]);
    let id = sc.card(P, Zone::Battlefield, "Test Brass Bell");
    sc.cards(P, Zone::Hand, &["Test Echo"; 2]);
    let mut s = Script::new(sc.build());
    for _ in 0..2 {
        for _ in 0..12 {
            s.activate("Test Brass Bell").pay().pass_all();
        }
        let c = chars(&s.st, id);
        assert_eq!(c.card_types, [T::Enchantment]);
        assert_eq!((c.power, c.toughness), (None, None));
        s.cast("Test Echo").target_object(id).pay().pass_all();
        let c = chars(&s.st, id);
        assert_eq!(c.card_types, [T::Creature]);
        assert_eq!((c.power, c.toughness), (Some(3), Some(5)));
        assert!(c.has_subtype("Fish"));
    }
}
