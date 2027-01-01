//! D-1358. CR 111.11 uses the card's printed characteristics without an object.
use card_db::{Source, forge::Library, load_deck};
use card_model::{CardType, Color, Keyword, describe::rules_text};
use engine_core::{
    GameConfig, PlayerId, layers::chars, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{catalog, forge_test_catalog, load_json, save_json, script::Script};
use std::sync::Arc;

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const CALLER: &str = "Name:Test Trail Caller\nManaCost:0\nTypes:Creature Scout\nPT:2/1\n\
T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ Make | TriggerDescription$ Text.\n\
SVar:Make:DB$ CopyPermanent | DefinedName$ Test Chalk Shore | TokenTapped$ True\nOracle:Create a tapped Test Chalk Shore token.";
const LAND: &str = "Name:Test Chalk Shore\nManaCost:no cost\nTypes:Land\n\
A:AB$ Mana | Cost$ T | Produced$ C | SpellDescription$ Text.\n\
A:AB$ Animate | Cost$ 1 | Defined$ Self | Power$ 3 | Toughness$ 3 | Types$ Creature | AddAllCreatureTypes$ True | SpellDescription$ Text.\nOracle:Text.";
const BIRD: &str = "Name:Test Wing Scout\nManaCost:1 U\nTypes:Creature Bird\nPT:1/2\nK:Flying\n\
A:AB$ Token | Cost$ T | TokenAmount$ 1 | TokenScript$ test_seed | TokenOwner$ You | SpellDescription$ Text.\nOracle:Flying";
const SEED: &str = "Name:Test Seed\nManaCost:no cost\nTypes:Artifact\nOracle:";
const TWICE: &str = "Name:Test Second Ink\nManaCost:2\nTypes:Enchantment\nR:Event$ CreateToken | ActiveZones$ Battlefield | ValidToken$ Card.YouCtrl | ReplaceWith$ Twice | Description$ Text.\nSVar:Twice:DB$ ReplaceToken | Type$ Amount\nOracle:Text.";

fn library(cards: &[&str], with_seed: bool) -> Library {
    let scripts = cards
        .iter()
        .enumerate()
        .map(|(i, c)| (format!("test{i}"), c.to_string()))
        .collect::<Vec<_>>();
    let seeds = if with_seed {
        vec![("test_seed".to_string(), SEED.to_string())]
    } else {
        vec![]
    };
    Library::build(&scripts, &seeds, None)
}

fn scene(cat: Arc<card_model::CardCatalog>) -> Scenario {
    let mut sc = Scenario::new(GameConfig::constructed_1v1(), cat, 1358);
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    sc.card(A, Hand, "Test Trail Caller");
    sc.card(A, Battlefield, "Forest");
    sc
}

#[test]
fn game_catalog_loads_only_the_named_token_unless_the_deck_requests_the_card() {
    let lib = library(&[CALLER, LAND], false);
    assert!(lib.tokens.is_empty());
    let one = lib.catalog_for(&catalog(), ["Test Trail Caller"]).unwrap();
    assert_eq!(
        one,
        library(&[LAND, CALLER], false)
            .catalog_for(&catalog(), ["Test Trail Caller"])
            .unwrap()
    );
    assert!(one.find("Test Chalk Shore").is_none());
    let source = || Source {
        path: "test.ron",
        text: r#"DeckFile(name:"Test", cards:[(1,"Test Trail Caller"),(1,"Test Chalk Shore")])"#,
    };
    assert!(load_deck(source(), &one).is_err());
    let both = lib
        .catalog_for(&catalog(), ["Test Chalk Shore", "Test Trail Caller"])
        .unwrap();
    let deck = load_deck(source(), &both).unwrap();
    assert_eq!(deck.len(), 2);
    assert!(!both.get(deck[1]).token);
    assert_eq!(
        both.defs
            .iter()
            .filter(|d| d.token && d.name == "Test Chalk Shore")
            .count(),
        1
    );

    let sc = scene(Arc::new(one));
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(s.find(A, Hand, "Test Trail Caller").unwrap())).join(" ");
    assert!(text.contains("a tapped Test Chalk Shore token"), "{text}");
    s.cast("Test Trail Caller").pass_all();
    let mut copy = Script::new(load_json(&save_json(&s.st)).unwrap());
    for game in [&mut s, &mut copy] {
        game.pass_all();
        let token = game.find(A, Battlefield, "Test Chalk Shore").unwrap();
        assert!(game.st.object(token).is_token && game.st.object(token).tapped);
        assert!(chars(&game.st, token).is(CardType::Land));
        assert!(!chars(&game.st, token).is(CardType::Creature));
        game.activate("Test Chalk Shore").pay().pass_all();
        let c = chars(&game.st, token);
        assert!(c.is(CardType::Land) && c.is(CardType::Creature));
        assert_eq!((c.power, c.toughness), (Some(3), Some(3)));
        assert!(c.has_subtype("Elf"));
    }
    assert_eq!(s.st.state_hash(), copy.st.state_hash());
}

#[test]
fn printed_cost_color_abilities_and_nested_tokens_survive_creation_replacements() {
    let caller = CALLER
        .replace("Test Chalk Shore", "Test Wing Scout")
        .replace(" | TokenTapped$ True", "")
        .replace("tapped ", "");
    let lib = library(&[&caller, BIRD, TWICE], true);
    let cat = lib
        .catalog_for(&catalog(), ["Test Trail Caller", "Test Second Ink"])
        .unwrap();
    assert!(cat.find("test_seed").is_some());
    let mut sc = scene(Arc::new(cat));
    sc.card(A, Battlefield, "Test Second Ink");
    let mut s = Script::new(sc.build());
    s.cast("Test Trail Caller").pass_all().pass_all();
    let birds =
        s.st.zones
            .battlefield
            .iter()
            .copied()
            .filter(|&id| s.st.object(id).is_token)
            .collect::<Vec<_>>();
    assert_eq!(birds.len(), 2);
    for id in birds {
        let c = chars(&s.st, id);
        assert_eq!(c.name, "Test Wing Scout");
        assert_eq!(c.colors, [Color::Blue]);
        assert_eq!(c.mana_value(), 2);
        assert!(c.has(Keyword::Flying));
        assert!(!s.st.object(id).tapped);
    }
}

#[test]
fn unresolved_ambiguous_nonpermanent_and_conflicting_forms_are_blocked() {
    let bird = CALLER.replace("Test Chalk Shore", "Test Wing Scout");
    let spell = "Name:Test Chalk Shore\nManaCost:0\nTypes:Instant\nA:SP$ Draw | NumCards$ 1 | SpellDescription$ Text.\nOracle:Text.";
    for lib in [
        library(&[CALLER], false),
        library(&[CALLER, LAND, LAND], false),
        library(&[CALLER, spell], false),
        library(&[&bird, BIRD], false),
        library(
            &[
                &CALLER.replace("TokenTapped$ True", "NonLegendary$ True"),
                LAND,
            ],
            false,
        ),
        library(
            &[
                &CALLER.replace("TokenTapped$ True", "Controller$ Opponent"),
                LAND,
            ],
            false,
        ),
        library(
            &[
                &CALLER.replace("Test Chalk Shore", "Clue"),
                &LAND.replace("Test Chalk Shore", "Clue"),
            ],
            false,
        ),
        library(
            &[
                &CALLER.replace(
                    "CopyPermanent | DefinedName$ Test Chalk Shore",
                    "Token | TokenScript$ card/Test Chalk Shore",
                ),
                LAND,
            ],
            false,
        ),
    ] {
        assert!(
            lib.blocked.contains_key("Test Trail Caller"),
            "{:?}",
            lib.blocked
        );
    }
}

#[test]
fn activated_abilities_can_create_a_fixed_number_of_named_tokens() {
    let maker = "Name:Test Double Quill\nManaCost:1\nTypes:Artifact\nA:AB$ CopyPermanent | Cost$ T | DefinedName$ Test Chalk Shore | NumCopies$ 2 | SpellDescription$ Text.\nOracle:Create two Test Chalk Shore tokens.";
    let mut sc = scene(forge_test_catalog(&[maker, LAND, CALLER], &[]));
    sc.card(A, Battlefield, "Test Double Quill");
    let mut s = Script::new(sc.build());
    s.activate("Test Double Quill").pass_all();
    assert_eq!(
        s.st.zones
            .battlefield
            .iter()
            .filter(|&&id| s.st.object(id).is_token && !s.st.object(id).tapped)
            .count(),
        2
    );
}
