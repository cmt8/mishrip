//! D-2003. CR 118.9, 601.2a, 702.138b.
use card_model::{AbilityDef, AltKind, CounterKind, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, Primitive, Response, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Last Swan";
const SWAN:&str="Name:Test Last Swan
ManaCost:1
Types:Creature Bird
PT:2/1
S:Mode$ AlternativeCost | EffectZone$ Graveyard | Cost$ G G ExileFromGrave<2/Card.Other/other cards> | ValidSA$ Spell.Self | Description$ Text.
Oracle:Text.";
const GRANT:&str="Name:Test Last Nest
ManaCost:2
Types:Enchantment
S:Mode$ Continuous | Affected$ Card.YouOwn+nonLand | AffectedZone$ Graveyard | AddKeyword$ Escape:CardManaCost ExileFromGrave<3/Card.Other/other> | Description$ Text.
Oracle:Text.";
fn setup(swan: &str, lands: usize, spare: usize) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[swan, GRANT], &[]),
        2003,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Island", 7);
    }
    sc.cards(A, Battlefield, &vec!["Forest"; lands]);
    sc.cards(A, Graveyard, &vec!["Island"; spare]);
    sc
}
#[test]
fn cr_601_2a_the_source_cannot_be_one_of_the_other_cards() {
    for (lands, others) in [(1, 3), (2, 1), (2, 2), (3, 5)] {
        let mut sc = setup(SWAN, lands, others);
        let id = sc.card(A, Graveyard, NAME);
        sc.card(B, Graveyard, NAME);
        sc.card(A, Hand, NAME);
        let mut s = Script::new(sc.build());
        let text = rules_text(s.st.card_def(id)).join(" ");
        assert!(
            text.contains("from your graveyard by paying {G}{G}")
                && text.contains("exiling two other cards")
                && !text.contains("Escape"),
            "{text}"
        );
        let cards: Vec<_> = s
            .options()
            .iter()
            .filter_map(|o| {
                if let OptionDesc::CastWith { card, .. } = o {
                    Some(*card)
                } else {
                    None
                }
            })
            .collect();
        if lands < 2 || others < 2 {
            assert!(cards.is_empty());
            continue;
        }
        assert_eq!(cards, [id]);
        s.cast_with(NAME).pay();
        assert_eq!(s.kind(), ChoiceKind::ExileFromGraveyard);
        assert_eq!(s.decision().prim, Primitive::PickN { min: 2, max: 2 });
        assert_eq!(s.options().len(), others);
        let mut g = Script::new(load_json(&save_json(&s.st)).unwrap());
        g.respond(Response::Pick(vec![0, 1])).pass_all();
        assert!(g.find(A, Battlefield, NAME).is_some());
        assert_eq!(g.st.zones.exile.len(), 2);
    }
}
#[test]
fn cr_702_138b_only_a_granted_escape_price_counts_as_escaping() {
    let swan = SWAN.replace(
        "Oracle:Text.",
        "K:etbCounter:P1P1:1:ValidCard$ Card.Self+escaped:Text.\nOracle:Text.",
    );
    for escape in [false, true] {
        let mut sc = setup(&swan, 2, 3);
        sc.card(A, Graveyard, NAME);
        sc.card(A, Battlefield, "Test Last Nest");
        let mut s = Script::new(sc.build());
        s.pick("price",|g,o|{
 let OptionDesc::CastWith{ability,..}=o else{return false;};
 matches!(g.st.catalog.ability(*ability),AbilityDef::AlternativeCost(alt) if matches!(alt.kind,AltKind::Escape{..})==escape)
 }).pay();
        let n = if escape { 3 } else { 2 };
        s.respond(Response::Pick((0..n).collect())).pass_all();
        assert_eq!(s.st.zones.exile.len(), n);
        let id = s.find(A, Battlefield, NAME).unwrap();
        assert_eq!(
            s.st.object(id).counters_of(CounterKind::PlusOne),
            u32::from(escape)
        );
    }
}
#[test]
fn reject_wrong_zones_filters_prices_and_extra_permissions() {
    for bad in [
        SWAN.replace("Graveyard |", "Exile |"),
        SWAN.replace("Card.Other", "Card.Red"),
        SWAN.replace("Spell.Self", "Spell"),
        SWAN.replace("2/Card", "0/Card"),
        SWAN.replace("G G", "X G"),
        SWAN.replace("G G", "CardManaCost"),
        SWAN.replace("Description$", "MayPlay$ True | Description$"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
