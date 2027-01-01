//! D-356. CR 205.1a and 305.7. See docs/rules-notes/d356-land-card-type.md.
use card_model::{CardType, Color, CounterKind, Keyword, ManaType, Supertype};
use engine_core::{
    GameConfig, ObjectId, OptionDesc, PlayerId, layers::chars, testing::Scenario, turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const FIELD: &str = "Name:Test Distant Field\nManaCost:0\nTypes:Enchantment Aura\nK:Enchant:Creature,Land,Planeswalker:creature, land, or planeswalker\n\
 S:Mode$ Continuous | AffectedDefined$ Enchanted | AddType$ Land | RemoveCardTypes$ True | SetColor$ Colorless | RemoveAllAbilities$ True | AddAbility$ Tap | Description$ Text.\n\
 SVar:Tap:AB$ Mana | Cost$ T | Produced$ C | SpellDescription$ Text.\nOracle:Text.";
const GROVE: &str = "Name:Test Distant Grove\nManaCost:0\nTypes:Enchantment Aura\nK:Enchant:Permanent:permanent\n\
 S:Mode$ Continuous | AffectedDefined$ Enchanted | AddType$ Land & Forest | RemoveCardTypes$ True | RemoveLandTypes$ True | SetColor$ Colorless | Description$ Text.\nOracle:Text.";
const SHARK: &str = "Name:Test Winter Shark\nManaCost:U\nTypes:Legendary Snow Artifact Creature Shark\nPT:2/4\nK:Flying\nOracle:Flying";
const CLOAK: &str =
    "Name:Test Winter Cloak\nManaCost:0\nTypes:Artifact Equipment\nK:Equip:1\nOracle:Text.";
const GIFT: &str = "Name:Test Winter Gift\nManaCost:0\nTypes:Enchantment\n\
 S:Mode$ Continuous | Affected$ Land.YouCtrl | AddKeyword$ Vigilance | Description$ Text.\nOracle:Text.";
const BREAK: &str = "Name:Test Winter Break\nManaCost:0\nTypes:Instant\n\
 A:SP$ Destroy | ValidTgts$ Enchantment | SpellDescription$ Text.\nOracle:Text.";

fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[FIELD, GROVE, SHARK, CLOAK, GIFT, BREAK], &[]),
        356,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 10);
    }
    sc
}
fn mana(s: &Script, id: ObjectId) -> Vec<ManaType> {
    s.options()
        .iter()
        .filter_map(|o| match o {
            OptionDesc::TapForMana { source, mana, .. } if *source == id => Some(*mana),
            _ => None,
        })
        .collect()
}

#[test]
fn cr_205_1a_land_type_then_remove_abilities_then_grant_mana() {
    let mut sc = scene();
    let shark = sc.card(A, Battlefield, "Test Winter Shark");
    sc.counters(shark, CounterKind::PlusOne, 1);
    let cloak = sc.card(A, Battlefield, "Test Winter Cloak");
    sc.attach(cloak, shark);
    sc.cards(A, Hand, &["Test Distant Field", "Test Winter Break"]);
    let mut s = Script::new(sc.build());
    s.cast("Test Distant Field").target_object(shark).pay();
    let mut copy = Script::new(load_json(&save_json(&s.st)).unwrap());
    for game in [&mut s, &mut copy] {
        game.pass_all();
        let c = chars(&game.st, shark);
        assert_eq!(c.card_types, [CardType::Land]);
        assert!(c.colors.is_empty() && c.subtypes.is_empty());
        assert!(
            c.supertypes.contains(&Supertype::Legendary) && c.supertypes.contains(&Supertype::Snow)
        );
        assert!(!c.has(Keyword::Flying));
        assert_eq!(c.power, None);
        assert!(game.st.object(cloak).attached_to.is_none());
        assert_eq!(mana(game, shark), [ManaType::Colorless]);
        game.tap("Test Winter Shark", ManaType::Colorless);
        game.cast("Test Winter Break")
            .target("Test Distant Field")
            .pay()
            .pass_all();
        let c = chars(&game.st, shark);
        assert!(c.has(Keyword::Flying) && c.has_subtype("Shark"));
        assert_eq!(c.colors, [Color::Blue]);
        assert_eq!(c.power, Some(3));
        assert!(game.st.object(shark).tapped);
    }
    assert_eq!(s.st.state_hash(), copy.st.state_hash());
}

#[test]
fn cr_305_7_explicit_land_subtype_replaces_old_land_types_and_keeps_grants() {
    for original in ["Island", "Test Winter Shark"] {
        let mut sc = scene();
        let id = sc.card(A, Battlefield, original);
        sc.card(A, Battlefield, "Test Winter Gift");
        sc.card(A, Hand, "Test Distant Grove");
        let mut s = Script::new(sc.build());
        s.cast("Test Distant Grove")
            .target_object(id)
            .pay()
            .pass_all();
        let c = chars(&s.st, id);
        assert_eq!(c.card_types, [CardType::Land]);
        assert!(!c.has_subtype("Island") && c.has_subtype("Forest"));
        assert!(c.colors.is_empty() && c.has(Keyword::Vigilance) && !c.has(Keyword::Flying));
        assert_eq!(
            c.supertypes.contains(&Supertype::Basic),
            original == "Island"
        );
        assert_eq!(mana(&s, id), [ManaType::Green]);
    }
}

#[test]
fn cr_613_1f_unspecified_land_subtype_stays_but_its_mana_ability_is_lost() {
    let mut sc = scene();
    let id = sc.card(A, Battlefield, "Island");
    sc.card(A, Battlefield, "Test Winter Gift");
    sc.card(A, Hand, "Test Distant Field");
    let mut s = Script::new(sc.build());
    s.cast("Test Distant Field")
        .target_object(id)
        .pay()
        .pass_all();
    let c = chars(&s.st, id);
    assert!(c.has_subtype("Island") && !c.has(Keyword::Vigilance));
    assert_eq!(mana(&s, id), [ManaType::Colorless]);
}

#[test]
fn reject_mixed_replacement_flags_and_color_lists() {
    for bad in [
        GROVE.replace("Land & Forest", "Land & Creature & Forest"),
        GROVE.replace("RemoveLandTypes$ True", "RemoveLandTypes$ False"),
        GROVE.replace("RemoveLandTypes$ True | ", ""),
        GROVE.replace("SetColor$ Colorless", "SetColor$ Colorless,Blue"),
        FIELD.replace("AddType$ Land", "AddType$ Land & Artifact"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
