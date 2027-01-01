//! D-1043. A self-only subtype definition applies before other type changes.
use card_model::{BasicLandType, LAND_TYPES, Supertype, describe::rules_text};
use engine_core::{
    GameConfig, OptionDesc, PlayerId, layers::chars, mana::ManaType as M, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const COAST: &str = "Name:Test Wandering Coast\nManaCost:no cost\nTypes:Land Cave\n\
 S:Mode$ Continuous | Affected$ Card.Self | CharacteristicDefining$ True | AddType$ AllNonBasicLandType | Description$ Text.\n\
 A:AB$ Mana | Cost$ T | Produced$ C | SpellDescription$ Text.\nOracle:Text.";
const PLANT: &str = "Name:Test Dynamo\nManaCost:no cost\nTypes:Land Urza's Power-Plant\n\
 A:AB$ Mana | Cost$ T | Produced$ C | Amount$ X | SpellDescription$ Text.\n\
 SVar:X:Count$UrzaLands.4.1\nOracle:Text.";
const PRICE: &str = "Name:Test Old Device\nManaCost:4\nTypes:Artifact\nOracle:";
const COPY: &str = "Name:Test Echomap\nManaCost:0\nTypes:Instant\nA:SP$ CopyPermanent | ValidTgts$ Land | SpellDescription$ Text.\nOracle:Text.";
const MIST: &str = "Name:Test Island Fog\nManaCost:0\nTypes:Enchantment Aura\nK:Enchant:Land\n\
 S:Mode$ Continuous | AffectedDefined$ Enchanted | AddType$ Island | RemoveLandTypes$ True | Description$ Text.\nOracle:Text.";
const WATER: &str = "Name:Test River Mouth\nManaCost:0\nTypes:Enchantment Aura\nK:Enchant:Land\n\
 S:Mode$ Continuous | AffectedDefined$ Enchanted | AddType$ Island | Description$ Text.\nOracle:Text.";
fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(&[COAST, PLANT, PRICE, MIST, COPY, WATER], &[]),
        1043,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 6);
    }
    sc.turn(A, Step::PrecombatMain);
    sc
}
#[test]
fn every_nonbasic_land_type_everywhere_without_extra_mana_or_a_supertype() {
    let mut sc = scene();
    let ids = [Hand, Library, Graveyard, Exile, Battlefield]
        .map(|zone| sc.card(A, zone, "Test Wandering Coast"));
    let s = Script::new(sc.build());
    assert!(
        rules_text(s.st.card_def(ids[0]))
            .join(" ")
            .contains("every nonbasic land type")
    );
    for id in ids {
        let c = chars(&s.st, id);
        assert!(!c.supertypes.contains(&Supertype::Basic));
        assert_eq!(c.subtypes.len(), 12);
        assert!(c.land_types.is_empty());
        for name in LAND_TYPES {
            assert_eq!(
                c.has_subtype(name),
                !matches!(name, "Plains" | "Island" | "Swamp" | "Mountain" | "Forest"),
                "{name}"
            );
        }
    }
    let options: Vec<_> = s
        .options()
        .iter()
        .filter_map(|o| match o {
            OptionDesc::TapForMana { source, mana, .. } if *source == ids[4] => Some(*mana),
            _ => None,
        })
        .collect();
    assert_eq!(options, [M::Colorless]);
}
#[test]
fn one_land_can_complete_both_pairs_and_only_its_current_types_count() {
    for (aura, expected) in [
        (None, 4),
        (Some("Test River Mouth"), 4),
        (Some("Test Island Fog"), 1),
    ] {
        let mut sc = scene();
        sc.card(A, Battlefield, "Test Dynamo");
        sc.card(A, Hand, "Test Old Device");
        let id = sc.card(A, Battlefield, "Test Wandering Coast");
        sc.tapped(id);
        if let Some(name) = aura {
            let enchant = sc.card(B, Battlefield, name);
            sc.attach(enchant, id);
        }
        let mut s = Script::new(sc.build());
        let c = chars(&s.st, id);
        assert_eq!(
            c.land_types.contains(&BasicLandType::Island),
            aura.is_some()
        );
        assert_eq!(c.has_subtype("Urza's"), expected == 4);
        assert_eq!(s.can_cast("Test Old Device"), expected == 4);
        s.tap("Test Dynamo", M::Colorless);
        assert_eq!(
            s.st.player(A).mana_pool.amounts[M::Colorless.index()],
            expected
        );
    }
}
#[test]
fn the_copy_keeps_the_definition_and_ignores_a_later_type_change() {
    let mut sc = scene();
    let id = sc.card(B, Battlefield, "Test Wandering Coast");
    let mist = sc.card(A, Battlefield, "Test Island Fog");
    sc.attach(mist, id);
    sc.card(A, Hand, "Test Echomap");
    let mut s = Script::new(sc.build());
    s.cast("Test Echomap").target_object(id).pass_all();
    s.st = load_json(&save_json(&s.st)).unwrap();
    let copy = s.find(A, Battlefield, "Test Wandering Coast").unwrap();
    assert!(chars(&s.st, id).has_subtype("Island") && !chars(&s.st, id).has_subtype("Gate"));
    let c = chars(&s.st, copy);
    assert!(c.has_subtype("Gate") && c.has_subtype("Locus") && !c.has_subtype("Island"));
    assert_eq!(c.subtypes.len(), 12);
}
#[test]
fn only_unconditional_printed_definitions_on_lands() {
    for (old, new) in [
        ("Card.Self", "Land"),
        ("Types:Land Cave", "Types:Artifact"),
        ("Card.Self", "Card.Self | EffectZone$ Battlefield"),
        ("Card.Self", "Card.Self | Conditions$ Threshold"),
        ("AllNonBasicLandType", "AllNonBasicLandType & Island"),
    ] {
        let bad = COAST.replace(old, new);
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
