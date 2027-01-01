//! D-1728. Use an independently verified printed order, with
//! symbol identity, multiplicity and face boundaries unchanged.
use card_db::{
    forge::{Library, printed_mismatch},
    scryfall::{ScryfallCard, ScryfallData},
};
use card_model::{CardCatalog, CardDef};
use serde_json::json;

const NAME: &str = "Test Midnight Road";
fn raw(cost: &str) -> String {
    format!(
        "Name:{NAME}\nManaCost:{cost}\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 2 | SpellDescription$ Text.\nOracle:Text."
    )
}
fn print(cost: &str) -> ScryfallCard {
    serde_json::from_value(json!({"name":NAME,"mana_cost":cost,"type_line":"Instant"})).unwrap()
}
fn build(raw: &str, card: Option<ScryfallCard>) -> Library {
    let data = card.map(|c| {
        let mut d = ScryfallData::default();
        d.cards.insert(c.name.clone(), c);
        d.index_faces();
        d
    });
    Library::build(&[("test".into(), raw.into())], &[], data.as_ref())
}
fn mana(d: &CardDef) -> String {
    d.mana_cost.as_ref().unwrap().to_text()
}
#[test]
fn only_a_verifying_source_changes_the_order_saved_in_the_catalog() {
    for (cost, expected) in [
        ("2 B U U", "{2}{U}{U}{B}"),
        ("2 X R", "{X}{2}{R}"),
        ("2 UP U", "{2}{U}{U/P}"),
        ("C WU C", "{W/U}{C}{C}"),
        ("R 2W W", "{2/W}{W}{R}"),
        ("CW G", "{G}{C/W}"),
    ] {
        let raw = raw(cost);
        let unverified = build(&raw, None);
        assert!(
            unverified.compiles(NAME),
            "{cost}: {:?}",
            unverified.blocked
        );
        let printed = print(expected);
        assert_eq!(
            printed_mismatch(&unverified.cards[NAME].def, &printed),
            ["printed:mana cost"]
        );
        let lib = build(&raw, Some(printed.clone()));
        assert!(lib.compiles(NAME), "{cost}: {:?}", lib.blocked);
        assert!(printed_mismatch(&lib.cards[NAME].def, &printed).is_empty());
        let catalog = lib.catalog_for(&CardCatalog::default(), [NAME]).unwrap();
        let loaded: CardCatalog =
            serde_json::from_slice(&serde_json::to_vec(&catalog).unwrap()).unwrap();
        assert_eq!(mana(loaded.get(loaded.find(NAME).unwrap())), expected);
    }
}
#[test]
fn equal_mana_value_does_not_allow_different_or_merged_symbols() {
    for (cost, wrong) in [
        ("2 B U U", "{2}{U}{B}{B}"),
        ("X R", "{R}"),
        ("WU B", "{B}{U/W}"),
        ("R UP", "{U}{R}"),
        ("2W R", "{R}{2}"),
        ("C W", "{1}{W}"),
        ("2 B", "{1}{1}{B}"),
        ("B 1", "{01}{B}"),
        ("no cost", "{0}"),
        ("0", ""),
    ] {
        let lib = build(&raw(cost), Some(print(wrong)));
        assert!(!lib.compiles(NAME), "{cost} {wrong}");
    }
    let mut wrong = print("{U}{B}");
    wrong.type_line = "Sorcery".into();
    let lib = build(&raw("B U"), Some(wrong));
    assert!(lib.blocked[NAME].contains("printed:type line"));
}
#[test]
fn split_cost_joins_only_the_separately_verified_halves() {
    let raw = raw("B U").replace("Oracle:Text.", "AlternateMode:Split\nOracle:Text.")
        + "\n\nALTERNATE\n\nName:Test Morning Road\nManaCost:W R\nTypes:Sorcery\nA:SP$ GainLife | LifeAmount$ 3 | SpellDescription$ Text.\nOracle:Text.";
    let key = "Test Midnight Road // Test Morning Road";
    let printed = |left: &str, right: &str| {
        serde_json::from_value(json!({
            "name":key,"layout":"split","card_faces":[
                {"name":NAME,"mana_cost":left,"type_line":"Instant"},
                {"name":"Test Morning Road","mana_cost":right,"type_line":"Sorcery"}
            ]
        }))
        .unwrap()
    };
    let good = build(&raw, Some(printed("{U}{B}", "{R}{W}")));
    assert!(good.compiles(key), "{:?}", good.blocked);
    let def = &good.cards[key].def;
    assert_eq!(mana(&def.faces[0]), "{U}{B}");
    assert_eq!(mana(&def.faces[1]), "{R}{W}");
    assert_eq!(mana(def), "{U}{B}{R}{W}");
    let bad = build(&raw, Some(printed("{U}{R}", "{B}{W}")));
    assert!(bad.blocked[key].contains("printed:mana cost"));
}
#[test]
fn modal_faces_preserve_the_front_and_back_boundary() {
    let raw = raw("B U").replace("Oracle:Text.", "AlternateMode:Modal\nOracle:Text.")
        + "\n\nALTERNATE\n\nName:Test Dusk Road\nManaCost:W R\nTypes:Sorcery\nA:SP$ GainLife | LifeAmount$ 3 | SpellDescription$ Text.\nOracle:Text.";
    let printed = |left: &str, right: &str| {
        serde_json::from_value(json!({
            "name":"Test Midnight Road // Test Dusk Road","layout":"modal_dfc","card_faces":[
                {"name":NAME,"mana_cost":left,"type_line":"Instant"},
                {"name":"Test Dusk Road","mana_cost":right,"type_line":"Sorcery"}
            ]
        }))
        .unwrap()
    };
    let good = build(&raw, Some(printed("{U}{B}", "{R}{W}")));
    assert!(good.compiles(NAME), "{:?}", good.blocked);
    let def = &good.cards[NAME].def;
    assert_eq!(mana(def), "{U}{B}");
    assert_eq!(mana(&def.faces[0]), "{R}{W}");
    let bad = build(&raw, Some(printed("{U}{R}", "{B}{W}")));
    assert!(bad.blocked[NAME].contains("printed:mana cost"));
}

#[test]
fn an_interchangeable_printing_still_has_to_match_independently() {
    let raw = raw("B U").replace(
        "ManaCost:",
        "Variant:UniversesWithin:FlavorName:Test Midnight Path\nManaCost:",
    );
    let mut card = print("{U}{B}");
    card.name = "Test Midnight Path".into();
    let good = build(&raw, Some(card.clone()));
    assert!(good.compiles("Test Midnight Path"), "{:?}", good.blocked);
    assert_eq!(mana(&good.cards[NAME].def), "{U}{B}");
    card.mana_cost = Some("{U}{W}".into());
    let bad = build(&raw, Some(card));
    assert!(bad.blocked[NAME].contains("printed:mana cost"));
}
