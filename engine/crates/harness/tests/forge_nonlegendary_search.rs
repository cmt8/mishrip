//! D-796. CR 205.4a–b, 701.23a–b,e, 701.24a (2026-11-06).
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, Primitive, Response, testing::Scenario,
    turn::Step, zones::Zone,
};
use harness::{forge_test_blockers, forge_test_catalog, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const SEARCH: &str = "Name:Test Curate\nManaCost:0\nTypes:Sorcery\n\
 A:SP$ ChangeZone | Origin$ Library | Destination$ Graveyard | ChangeType$ Card.!Legendary | SpellDescription$ Text.\nOracle:Text.";
const ORDINARY: &str = "Name:Test Cup\nManaCost:1\nTypes:Artifact\nOracle:";
const UNIQUE: &str = "Name:Test Crown\nManaCost:1\nTypes:Legendary Artifact\nOracle:";

#[test]
fn cr_701_23_the_search_excludes_the_legendary_card_but_can_find_nothing() {
    for find in [true, false] {
        let mut sc = Scenario::new(
            GameConfig::constructed_1v1(),
            forge_test_catalog(&[SEARCH, ORDINARY, UNIQUE], &[]),
            796,
        );
        sc.turn(A, Step::PrecombatMain);
        let spell = sc.card(A, Zone::Hand, "Test Curate");
        let cup = sc.card(A, Zone::Library, "Test Cup");
        sc.card(A, Zone::Library, "Test Crown");
        sc.card(A, Zone::Library, "Forest");
        sc.card(B, Zone::Library, "Island");
        let mut s = Script::new(sc.build());
        let text = rules_text(s.st.card_def(spell)).join(" ");
        assert!(text.contains("nonlegendary"), "{text}");
        s.cast("Test Curate").pass_all();
        assert_eq!(s.kind(), ChoiceKind::SearchLibrary);
        assert_eq!(s.decision().prim, Primitive::PickN { min: 0, max: 1 });
        assert_eq!(s.options().len(), 2);
        assert!(
            !s.has(|st, o| matches!(o,OptionDesc::Card {card} if st.name(*card)=="Test Crown"))
        );
        if find {
            s.pick(
                "cup",
                |_, o| matches!(o,OptionDesc::Card {card} if *card==cup),
            );
        } else {
            s.respond(Response::Pick(vec![]));
        }
        assert_eq!(s.find(A, Zone::Graveyard, "Test Cup").is_some(), find);
        assert_eq!(s.count(|e| matches!(e, Event::Shuffled { player: A })), 1);
        assert_eq!(s.count(|e| matches!(e, Event::Revealed { .. })), 0);
    }
}

#[test]
fn whole_alternative_and_unknown_negation_stay_blocked() {
    for filter in ["!Card.Legendary", "Card.!Imaginary"] {
        assert!(!forge_test_blockers(&SEARCH.replace("Card.!Legendary", filter)).is_empty());
    }
}
