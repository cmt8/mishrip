//! D-1091. Compare current colors on the search instruction.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, Primitive, Response, player_view,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Painted Map";
const MAP:&str="Name:Test Painted Map
ManaCost:0
Types:Instant
A:SP$ RingTemptsYou | SubAbility$ Find | SpellDescription$ Text.
SVar:Find:DB$ ChangeZone | Origin$ Library | Destination$ Hand | ChangeType$ Card.SharesColorWith Valid Creature.Legendary+YouCtrl
Oracle:The Ring tempts you. Search your library, reveal the card and put it into your hand, then shuffle.";
const BLUE: &str = "Name:Test Harbor Owl\nManaCost:U\nTypes:Creature Bird\nPT:1/1\nOracle:Text.";
const RED: &str = "Name:Test Crimson Owl\nManaCost:R\nTypes:Creature Bird\nPT:1/1\nOracle:Text.";
const GREEN: &str =
    "Name:Test Jade Owl\nManaCost:G\nTypes:Legendary Creature Bird\nPT:1/1\nOracle:Text.";
const DUO: &str = "Name:Test Twin Nest\nManaCost:U B\nTypes:Enchantment\nOracle:Text.";
const POWER: &str = "Name:Test Hot Nest\nManaCost:R\nTypes:Legendary Artifact\nOracle:Text.";
const PALE: &str = "Name:Test Pale Owl\nManaCost:1\nTypes:Creature Bird\nPT:2/1\nOracle:Text.";
const SPARK: &str = "Name:Test Summer Spark\nManaCost:R\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";

fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(&[MAP, BLUE, RED, GREEN, DUO, POWER, PALE, SPARK], &[]),
        1091,
    );
    sc.turn(A, Step::PrecombatMain);
    sc.card(A, Hand, NAME);
    sc.cards(
        A,
        Library,
        &[
            "Test Harbor Owl",
            "Test Crimson Owl",
            "Test Jade Owl",
            "Test Twin Nest",
            "Test Summer Spark",
            "Test Pale Owl",
            "Island",
        ],
    );
    sc.card(B, Library, "Forest");
    sc
}

#[test]
fn a_new_bearer_and_another_legend_supply_their_colors_before_the_search() {
    let mut sc = scene();
    let bearer = sc.card(A, Battlefield, "Test Harbor Owl");
    sc.cards(
        A,
        Battlefield,
        &["Test Jade Owl", "Test Hot Nest", "Test Crimson Owl"],
    );
    let mut s = Script::new(sc.build());
    let words = rules_text(s.st.card_def(s.find(A, Hand, NAME).unwrap())).join(" ");
    assert!(
        words.contains("shares a color with a legendary creature you control"),
        "{words}"
    );
    s.cast(NAME).pay().pass_all();
    assert_eq!(s.kind(), ChoiceKind::ChooseRingBearer);
    s.pick("bearer", |_, o| *o == OptionDesc::Card { card: bearer });
    assert_eq!(s.kind(), ChoiceKind::SearchLibrary);
    assert_eq!(s.decision().prim, Primitive::PickN { min: 0, max: 1 });
    assert_eq!(s.options().len(), 3);
    assert!(s.options().iter().all(|o|matches!(o,OptionDesc::Card{card} if matches!(s.name(*card).as_str(),"Test Jade Owl"|"Test Harbor Owl"|"Test Twin Nest"))));
    assert!(player_view(&s.st, B).revealed.is_empty());
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.pick(
            "multicolor",
            |s, o| matches!(o,OptionDesc::Card{card} if s.name(*card)=="Test Twin Nest"),
        );
        assert!(g.find(A, Hand, "Test Twin Nest").is_some());
        assert_eq!(
            g.count(|e| matches!(e,Event::Revealed{cards,..} if cards.len()==1)),
            1
        );
        assert_eq!(g.count(|e| matches!(e, Event::Shuffled { .. })), 1);
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}

#[test]
fn replacing_the_bearer_replaces_the_color_set_and_a_search_can_miss() {
    let mut sc = scene();
    sc.card(A, Hand, NAME);
    let hosts = sc.cards(A, Battlefield, &["Test Harbor Owl", "Test Crimson Owl"]);
    let mut s = Script::new(sc.build());
    for (i, host) in hosts.iter().enumerate() {
        s.cast(NAME).pay().pass_all();
        s.pick("bearer", |_, o| *o == OptionDesc::Card { card: *host });
        assert_eq!(s.options().len(), 2);
        assert!(
            s.options()
                .iter()
                .all(|o| matches!(o,OptionDesc::Card{card} if if i==0 {
                    matches!(s.name(*card).as_str(),"Test Harbor Owl"|"Test Twin Nest")
                } else {
                    matches!(s.name(*card).as_str(),"Test Crimson Owl"|"Test Summer Spark")
                }))
        );
        s.respond(Response::Pick(vec![]));
    }
    assert_eq!(s.count(|e| matches!(e, Event::Revealed { .. })), 0);
    assert_eq!(s.count(|e| matches!(e, Event::Shuffled { .. })), 2);
}

#[test]
fn neither_a_colorless_bearer_nor_an_opponents_legend_produces_a_match() {
    for empty in [true, false] {
        let mut sc = scene();
        if !empty {
            sc.card(A, Battlefield, "Test Pale Owl");
        }
        sc.card(B, Battlefield, "Test Jade Owl");
        let mut s = Script::new(sc.build());
        s.cast(NAME).pay().pass_all();
        assert_eq!(s.kind(), ChoiceKind::SearchLibrary);
        assert!(s.options().is_empty());
        s.respond(Response::Pick(vec![]));
        assert_eq!(s.count(|e| matches!(e, Event::SearchedLibrary { .. })), 1);
        assert_eq!(s.count(|e| matches!(e, Event::Shuffled { .. })), 1);
    }
}

#[test]
fn reject_unsupported_search_zones_counts_and_unrelated_filters() {
    for card in [
        MAP.replace("Legendary+YouCtrl", "Legendary+OppCtrl"),
        MAP.replace("Origin$ Library", "Origin$ Hand"),
        MAP.replace("Destination$ Hand", "Destination$ Battlefield"),
        MAP.replace("ChangeType$", "ChangeNum$ 2 | ChangeType$"),
        MAP.replace("ChangeType$", "NoReveal$ True | ChangeType$"),
        MAP.replace("ChangeType$", "DifferentNames$ True | ChangeType$"),
    ] {
        assert!(!forge_test_blockers(&card).is_empty(), "{card}");
    }
}
