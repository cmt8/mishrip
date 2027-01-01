//! D-462. Current names in filters, docs/rules-notes/d462-named-filters.md.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, Response, mana::ManaType,
    testing::Scenario, turn::Step, zones::Zone,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const OWL: &str = "Name:Test Snow Owl\nManaCost:1\nTypes:Creature Bird\nPT:2/1\nOracle:";
const FOX: &str = "Name:Test Sepia Fox\nManaCost:1\nTypes:Creature Fox\nPT:2/1\nOracle:";
const LAND: &str = "Name:Test Bell, East Gate\nManaCost:no cost\nTypes:Land\nA:AB$ Mana | Cost$ T | Produced$ W | SpellDescription$ Text.\nOracle:Text.";
const FLARE: &str = "Name:Test Dawn Flare\nManaCost:0\nTypes:Sorcery\n\
    A:SP$ Mana | Produced$ R | Amount$ 2 | SubAbility$ Extra | SpellDescription$ Text.\n\
    SVar:Extra:DB$ Mana | Produced$ R | Amount$ X\n\
    SVar:X:Count$ValidGraveyard Card.namedTest Dawn Flare\nOracle:Text.";
const FIND: &str = "Name:Test Find Bell\nManaCost:0\nTypes:Sorcery\n\
    A:SP$ ChangeZone | Hidden$ True | Origin$ Library | OriginAlternative$ Graveyard | Destination$ Hand | ChangeType$ Card.YouOwn+namedTest_Bell;_East_Gate | SpellDescription$ Text.\nOracle:Text.";
const MASK: &str = "Name:Test Autumn Mask\nManaCost:0\nTypes:Enchantment Aura\nK:Enchant:Creature\n\
    S:Mode$ Continuous | AffectedDefined$ Enchanted | Affected$ Creature | SetPower$ 2 | SetToughness$ 3 | AddType$ Creature & Fox | RemoveCreatureTypes$ True | RemoveCardTypes$ True | SetColor$ Green & White | RemoveAllAbilities$ True | SetName$ Test Sepia Fox | Description$ Text.\nOracle:Text.";
fn gain(filter: &str) -> String {
    format!(
        "Name:Test Past\nManaCost:0\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ X | SpellDescription$ Text.\nSVar:X:Count$Valid{filter}\nOracle:Text."
    )
}
fn scene(cards: &[&str]) -> Scenario {
    let mut pool = vec![OWL, FOX, LAND];
    pool.extend_from_slice(cards);
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(&pool, &[]),
        462,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 4);
    }
    sc
}
#[test]
fn graveyard_count_includes_opponents_but_excludes_the_resolving_spell() {
    let mut sc = scene(&[FLARE]);
    sc.cards(A, Zone::Hand, &["Test Dawn Flare"; 2]);
    sc.cards(A, Zone::Graveyard, &["Test Snow Owl", "Test Dawn Flare"]);
    sc.card(B, Zone::Graveyard, "Test Dawn Flare");
    sc.card(A, Zone::Exile, "Test Dawn Flare");
    let mut s = Script::new(sc.build());
    s.cast("Test Dawn Flare").pass_all();
    assert_eq!(s.st.player(A).mana_pool.amounts[ManaType::Red.index()], 4);
    s.cast("Test Dawn Flare").pass_all();
    assert_eq!(s.st.player(A).mana_pool.amounts[ManaType::Red.index()], 9);
}
#[test]
fn a_name_qualifies_each_alternative_and_respects_ownership() {
    for (filter, n) in [
        ("Card.YouOwn+namedTest Snow Owl", 1),
        ("Card.namedTest_Snow_Owl+YouOwn", 1),
        (
            "Card.YouOwn+namedTest Snow Owl,Card.YouOwn+namedTest Sepia Fox",
            2,
        ),
        ("Card.namedTest Snow", 0),
    ] {
        let mut sc = scene(&[&gain(&format!("Graveyard {filter}"))]);
        sc.card(A, Zone::Hand, "Test Past");
        sc.cards(
            A,
            Zone::Graveyard,
            &["Test Snow Owl", "Test Sepia Fox", "Forest"],
        );
        sc.card(B, Zone::Graveyard, "Test Snow Owl");
        let mut s = Script::new(sc.build());
        s.cast("Test Past").pass_all();
        assert_eq!(s.st.player(A).life, 20 + n, "{filter}");
    }
}
#[test]
fn search_unescapes_a_comma_and_retains_the_other_zone_filters() {
    let mut sc = scene(&[FIND]);
    let spell = sc.card(A, Zone::Hand, "Test Find Bell");
    let grave = sc.card(A, Zone::Graveyard, "Test Bell, East Gate");
    let library = sc.card(A, Zone::Library, "Test Bell, East Gate");
    sc.card(B, Zone::Graveyard, "Test Bell, East Gate");
    sc.card(A, Zone::Library, "Test Snow Owl");
    sc.card(A, Zone::Graveyard, "Forest");
    let mut s = Script::new(sc.build());
    let words = rules_text(s.st.card_def(spell)).join(" ");
    assert!(words.contains("named Test Bell, East Gate"), "{words}");
    s.cast("Test Find Bell")
        .pass_all()
        .respond(Response::Pick(vec![0, 1]));
    assert_eq!(s.kind(), ChoiceKind::SearchLibrary);
    assert_eq!(s.options().len(), 2);
    for id in [grave, library] {
        assert!(s.options().contains(&OptionDesc::Card { card: id }));
    }
    let mut s = Script::new(load_json(&save_json(&s.st)).unwrap());
    s.pick(
        "the library copy",
        |_, o| matches!(o,OptionDesc::Card{card} if *card==library),
    );
    assert!(s.find(A, Zone::Hand, "Test Bell, East Gate").is_some());
    assert!(s.find(A, Zone::Graveyard, "Test Bell, East Gate").is_some());
    assert_eq!(s.count(|e| matches!(e, Event::Shuffled { player: A })), 1);
}
#[test]
fn compare_the_name_after_continuous_effects() {
    let mut sc = scene(&[MASK, &gain(" Creature.YouCtrl+namedTest Sepia Fox")]);
    let owl = sc.card(A, Zone::Battlefield, "Test Snow Owl");
    sc.card(B, Zone::Battlefield, "Test Sepia Fox");
    sc.cards(A, Zone::Hand, &["Test Autumn Mask", "Test Past"]);
    let mut s = Script::new(sc.build());
    s.cast("Test Autumn Mask")
        .target_object(owl)
        .pay()
        .pass_all();
    s.cast("Test Past").pass_all();
    assert_eq!(s.st.player(A).life, 21);
}
#[test]
fn empty_chosen_and_compound_name_tests_do_not_become_wildcards() {
    for bad in [
        "named",
        "named___",
        "namedCARDNAME",
        "NamedCard",
        "namedTest Snow Owl+namedTest Sepia Fox",
        "namedTest Snow Owl+UnknownQualifier",
    ] {
        assert!(
            !forge_test_blockers(&gain(&format!("Graveyard Card.{bad}"))).is_empty(),
            "{bad}"
        );
    }
}

#[test]
fn search_uses_any_number_only_for_a_matching_bound() {
    const ALL: &str = "Name:Test Gather Owls\nManaCost:0\nTypes:Sorcery\n\
        A:SP$ ChangeZone | Origin$ Library | Destination$ Hand | ChangeType$ Card.namedTest Snow Owl | ChangeNum$ X | SpellDescription$ Text.\n\
        SVar:X:Count$ValidLibrary Card.YouOwn+namedTest Snow Owl\n\
        Oracle:Search your library for any number of cards named Test Snow Owl, reveal them, put them into your hand, then shuffle.";
    for same in [true, false] {
        let spell = if same {
            ALL.to_owned()
        } else {
            ALL.replace("YouOwn+namedTest Snow Owl", "YouOwn+namedTest Sepia Fox")
        };
        let mut sc = scene(&[&spell]);
        let id = sc.card(A, Zone::Hand, "Test Gather Owls");
        sc.cards(
            A,
            Zone::Library,
            &["Test Snow Owl", "Test Snow Owl", "Test Sepia Fox"],
        );
        sc.card(B, Zone::Library, "Test Snow Owl");
        let mut s = Script::new(sc.build());
        let text = rules_text(s.st.card_def(id)).join(" ");
        assert_eq!(
            text.contains("any number of cards named Test Snow Owl"),
            same,
            "{text}"
        );
        s.cast("Test Gather Owls").pass_all();
        assert_eq!(s.kind(), ChoiceKind::SearchLibrary);
        let max = if same { 2 } else { 1 };
        assert_eq!(
            s.decision().prim,
            engine_core::Primitive::PickN { min: 0, max }
        );
        s.respond(Response::Pick((0..max).collect()));
        assert_eq!(s.st.zones.hands[0].len(), max);
        assert_eq!(s.count(|e| matches!(e, Event::Shuffled { player: A })), 1);
    }
}
#[test]
fn other_matching_creatures_must_belong_to_the_specified_controller() {
    let flock = "Name:Test Gilded Finch\nManaCost:1\nTypes:Creature Bird\nPT:1/1\n\
        S:Mode$ Continuous | AffectedDefined$ Self | AddPower$ X | AddToughness$ X | Description$ Text.\n\
        SVar:X:Count$Valid Creature.namedTest Gilded Finch+YouCtrl+Other\nOracle:Text.";
    let mut sc = scene(&[flock]);
    let bird = sc.card(A, Zone::Battlefield, "Test Gilded Finch");
    sc.cards(
        A,
        Zone::Battlefield,
        &["Test Gilded Finch", "Test Snow Owl"],
    );
    sc.card(B, Zone::Battlefield, "Test Gilded Finch");
    let st = sc.build();
    let stats = engine_core::layers::chars(&st, bird);
    assert_eq!(stats.power, Some(2));
    assert_eq!(stats.toughness, Some(2));
}
