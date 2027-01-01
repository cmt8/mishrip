//! D-324. CR 106.6, 601.2i, 400.7a, 701.43. See docs/rules-notes/d324-mana-haste.md.
use card_model::Keyword;
use engine_core::layers::chars;
use engine_core::mana::ManaType::Red;
use engine_core::testing::Scenario;
use engine_core::turn::Step;
use engine_core::zones::Zone::{Battlefield, Graveyard, Hand};
use engine_core::{ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, Response};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const LAND: &str = "Name:Test Red Field\nManaCost:no cost\nTypes:Land\n\
 A:AB$ Mana | Cost$ R T Exert<1/CARDNAME/this land> | Produced$ R R | AddsKeywords$ Haste | AddsKeywordsValid$ Spell.Creature | AddsKeywordsUntil$ UntilEOT | SpellDescription$ Text.\nOracle:Text.";
const FOX: &str = "Name:Test Red Fox\nManaCost:R\nTypes:Creature Fox\nPT:1/1\nA:AB$ Mana | Cost$ T | Produced$ G | SpellDescription$ Text.\nOracle:Text.";
const CAT: &str = "Name:Test Red Cat\nManaCost:R\nTypes:Creature Cat\nPT:1/1\nOracle:Text.";
const PAIR: &str = "Name:Test Red Pair\nManaCost:R R\nTypes:Creature Fox\nPT:2/2\nOracle:Text.";
const ROCK: &str = "Name:Test Red Stone\nManaCost:R\nTypes:Artifact\nOracle:Text.";
const COPY: &str = "Name:Test Red Echo\nManaCost:0\nTypes:Instant\n\
 A:SP$ CopySpellAbility | ValidTgts$ Creature.YouCtrl | TargetType$ Spell | SpellDescription$ Text.\nOracle:Copy target creature spell you control.";
fn setup(land: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[land, FOX, CAT, PAIR, ROCK, COPY], &[]),
        324,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 20);
    }
    sc.card(A, Battlefield, "Test Red Field");
    sc
}
fn upkeep(s: &mut Script, p: PlayerId) {
    for _ in 0..120 {
        if s.st.turn.active == p
            && s.st.turn.step == Step::Upkeep
            && s.kind() == ChoiceKind::Priority
        {
            return;
        }
        match s.kind() {
            ChoiceKind::Priority => s.pass_all(),
            ChoiceKind::DeclareAttackers | ChoiceKind::DeclareBlockers => {
                s.respond(Response::Pick(vec![]))
            }
            k => panic!("unexpected {k:?}"),
        };
    }
    panic!("missed upkeep");
}
#[test]
fn cr_701_43_exerted_for_two_mana_split_over_two_spells() {
    let mut sc = setup(LAND);
    sc.card(A, Battlefield, "Mountain");
    sc.cards(A, Hand, &["Test Red Fox", "Test Red Cat"]);
    let mut s = Script::new(sc.build());
    let field = s.find(A, Battlefield, "Test Red Field").unwrap();
    s.tap("Mountain", Red).tap("Test Red Field", Red).pay();
    assert_eq!(
        s.count(|e| matches!(e,Event::Exerted{object,..} if *object==field)),
        1
    );
    assert!(s.st.object(field).tapped);
    assert_eq!(s.st.player(A).mana_pool.amounts[Red.index()], 2);
    let mut s = Script::new(load_json(&save_json(&s.st)).unwrap());
    for name in ["Test Red Fox", "Test Red Cat"] {
        s.cast(name).pay();
        let spell = s.st.stack[0].id;
        assert!(chars(&s.st, spell).has(Keyword::Haste));
        s.pass_all();
        let id = s.find(A, Battlefield, name).unwrap();
        assert!(chars(&s.st, id).has(Keyword::Haste));
    }
    let fox = s.find(A, Battlefield, "Test Red Fox").unwrap();
    assert!(s.has(|_, o| matches!(o,OptionDesc::TapForMana{source,..} if *source==fox)));
    upkeep(&mut s, B);
    assert!(!chars(&s.st, fox).has(Keyword::Haste));
    upkeep(&mut s, A);
    assert!(s.st.object(field).tapped);
    upkeep(&mut s, B);
    upkeep(&mut s, A);
    assert!(!s.st.object(field).tapped);
}
#[test]
fn cr_106_6a_one_grant_per_unit_even_if_the_source_was_sacrificed() {
    let land = LAND.replace(
        "R T Exert<1/CARDNAME/this land>",
        "T Sac<1/CARDNAME/this land>",
    );
    let mut sc = setup(&land);
    sc.cards(A, Hand, &["Test Red Pair", "Test Red Echo"]);
    let mut s = Script::new(sc.build());
    s.cast("Test Red Pair").pay();
    assert!(s.find(A, Graveyard, "Test Red Field").is_some());
    let spell = s.st.stack[0].id;
    assert_eq!(
        s.count(|e| matches!(e, Event::ContinuousEffectBegan{affected,..} if affected==&[spell])),
        2
    );
    assert!(chars(&s.st, spell).has(Keyword::Haste));
    s.cast("Test Red Echo")
        .target("Test Red Pair")
        .pay()
        .pass_all();
    assert_eq!(s.st.stack.len(), 2);
    assert!(!chars(&s.st, s.st.stack[1].id).has(Keyword::Haste));
    s.pass_all().pass_all();
    let ids: Vec<_> =
        s.st.zones
            .battlefield
            .iter()
            .copied()
            .filter(|id| s.name(*id) == "Test Red Pair")
            .collect();
    assert_eq!(ids.len(), 2);
    for id in ids {
        assert_eq!(
            chars(&s.st, id).has(Keyword::Haste),
            !s.st.object(id).is_token
        );
    }
}
#[test]
fn cr_601_2h_plain_and_haste_mana_of_the_same_type() {
    let land = LAND
        .replace("R T Exert<1/CARDNAME/this land>", "T")
        .replace("Produced$ R R", "Produced$ R");
    for plain in [false, true] {
        let mut sc = setup(&land);
        sc.card(A, Battlefield, "Mountain");
        sc.cards(A, Hand, &["Test Red Fox", "Test Red Cat"]);
        let mut s = Script::new(sc.build());
        s.tap("Mountain", Red)
            .tap("Test Red Field", Red)
            .cast("Test Red Fox");
        assert_eq!(s.kind(), ChoiceKind::SpendMana { mana: Red });
        let units = s
            .options()
            .iter()
            .map(|o| u32::from(matches!(o, OptionDesc::PoolMana { ability: None, .. }) == plain))
            .collect();
        s.respond(Response::Allocate(units)).pass_all();
        s.cast("Test Red Cat").pay().pass_all();
        for (name, haste) in [("Test Red Fox", !plain), ("Test Red Cat", plain)] {
            let id = s.find(A, Battlefield, name).unwrap();
            assert_eq!(chars(&s.st, id).has(Keyword::Haste), haste);
        }
    }
}
#[test]
fn cr_611_2a_only_matching_creature_spells_and_no_assumed_end_of_turn() {
    let land = LAND
        .replace("R T Exert<1/CARDNAME/this land>", "T PayLife<3>")
        .replace(
            "Spell.Creature | AddsKeywordsUntil$ UntilEOT",
            "Spell.Fox+Creature",
        );
    for (name, haste) in [
        ("Test Red Fox", true),
        ("Test Red Cat", false),
        ("Test Red Stone", false),
    ] {
        let mut sc = setup(&land);
        sc.card(A, Hand, name);
        let mut s = Script::new(sc.build());
        s.cast(name).pay().pass_all();
        assert_eq!(s.st.player(A).life, 37);
        let id = s.find(A, Battlefield, name).unwrap();
        assert_eq!(chars(&s.st, id).has(Keyword::Haste), haste);
        upkeep(&mut s, B);
        assert_eq!(chars(&s.st, id).has(Keyword::Haste), haste);
    }
}
#[test]
fn cr_605_3a_exertion_cannot_fund_its_own_price() {
    let mut sc = setup(LAND);
    sc.card(A, Hand, "Test Red Pair");
    let s = Script::new(sc.build());
    assert!(!s.can_cast("Test Red Pair"));
    let mut sc = setup(LAND);
    sc.card(A, Battlefield, "Mountain");
    sc.card(A, Hand, "Test Red Pair");
    let mut s = Script::new(sc.build());
    s.cast("Test Red Pair").pay().pass_all();
    let id = s.find(A, Battlefield, "Test Red Pair").unwrap();
    assert!(chars(&s.st, id).has(Keyword::Haste));
}
#[test]
fn incomplete_keyword_fields_other_costs_and_unmodeled_filters_refused() {
    for text in [
        LAND.replace("Exert<1", "Exert<2"),
        LAND.replace("T Exert", "Exert"),
        LAND.replace("T Exert", "T PayLife<2> Exert"),
        LAND.replace("CARDNAME", "Land.YouCtrl"),
        LAND.replace("Haste", "Riot"),
        LAND.replace("Spell.Creature", "Creature"),
        LAND.replace("Spell.Creature", "Spell.Land+Creature"),
        LAND.replace("Spell.Creature", "Spell.Elf+Creature+Red"),
        LAND.replace("UntilEOT", "UntilYourNextTurn"),
        LAND.replace("AddsKeywords$ Haste | ", ""),
        LAND.replace("AddsKeywordsValid$ Spell.Creature | ", ""),
        LAND.replace("Mana | Cost", "GainLife | Cost"),
    ] {
        assert!(!forge_test_blockers(&text).is_empty(), "{text}");
    }
}
