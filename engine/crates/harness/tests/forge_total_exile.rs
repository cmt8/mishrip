//! D-1066. Exile until a total, then cast any number. CR 202.3, 608.2g.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, Response, testing::Scenario, turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const LESSON: &str = "Name:Test Open Lecture\nManaCost:0\nTypes:Sorcery Lesson\n\
A:SP$ DigUntil | Defined$ You | Valid$ Card | FoundDestination$ Exile | RevealedDestination$ Exile | MinTotalCMC$ 5 | RememberRevealed$ True | SubAbility$ Cast | SpellDescription$ Text.\n\
SVar:Cast:DB$ Play | Valid$ Card.IsRemembered | ValidSA$ Spell | ValidZone$ Exile | WithoutManaCost$ True | Amount$ All | Controller$ You | Optional$ True | SubAbility$ Clear\n\
SVar:Clear:DB$ Cleanup | ClearRemembered$ True\nK:Paradigm\n\
Oracle:Exile cards from the top of your library until you exile cards with total mana value 5 or greater. You may cast any number of spells from among them without paying their mana costs.\\nParadigm";
const GREEN: &str = "Name:Test Green Light\nManaCost:1 G\nTypes:Sorcery\nA:SP$ GainLife | LifeAmount$ 2 | SpellDescription$ Text.\nOracle:Text.";
const RED: &str = "Name:Test Red Light\nManaCost:3 R\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 4 | SpellDescription$ Text.\nOracle:Text.";
const X: &str = "Name:Test Grey Light\nManaCost:X\nTypes:Sorcery\nA:SP$ GainLife | LifeAmount$ X | SpellDescription$ Text.\nSVar:X:Count$xPaid\nOracle:Text.";
const SPLIT: &str = "Name:Test West Path\nManaCost:1\nTypes:Instant\n\
A:SP$ GainLife | LifeAmount$ 1 | SpellDescription$ Text.\nAlternateMode:Split\nOracle:Text.\n\nALTERNATE\n\n\
Name:Test East Path\nManaCost:4\nTypes:Sorcery\nA:SP$ GainLife | LifeAmount$ 7 | SpellDescription$ Text.\nOracle:Text.";
fn scene(deck: &[&str]) -> Script {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[LESSON, GREEN, RED, X, SPLIT], &[]),
        1066,
    );
    sc.turn(A, Step::PostcombatMain);
    sc.library(B, "Island", 10);
    sc.cards(A, Library, deck);
    sc.card(A, Exile, "Test Red Light");
    let spell = sc.card(A, Hand, "Test Open Lecture");
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(spell)).join(" ");
    assert!(
        text.contains("total mana value 5")
            && text.contains("without paying")
            && text.contains("Paradigm"),
        "{text}"
    );
    s.cast("Test Open Lecture").pass_all();
    s
}
fn take(s: &mut Script, name: &str) {
    assert!(matches!(s.kind(), ChoiceKind::PlayNow { free: true, .. }));
    s.pick(
        "cast",
        |s, o| matches!(o,OptionDesc::Card{card} if s.name(*card)==name),
    );
}
#[test]
fn count_the_entire_prefix_and_resolve_the_last_cast_first() {
    let mut s = scene(&[
        "Island",
        "Test Red Light",
        "Forest",
        "Test Grey Light",
        "Test Green Light",
    ]);
    assert_eq!(s.st.zones.list(Library, A).len(), 1);
    assert_eq!(s.st.zones.exile.len(), 5);
    assert_eq!(s.options().len(), 3, "exclude lands and previous exiles");
    take(&mut s, "Test Red Light");
    assert_eq!(s.st.player(A).life, 40);
    assert_eq!(s.options().len(), 2);
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    let mark = s.events.len();
    for g in [&mut s, &mut saved] {
        take(g, "Test Green Light");
        assert_eq!(g.options().len(), 1);
        g.respond(Response::Pick(vec![]));
        assert_eq!(g.st.stack.len(), 2);
        assert!(g.find(A, Exile, "Test Open Lecture").is_some());
        assert!(g.find(A, Exile, "Test Grey Light").is_some());
        assert!(g.find(A, Exile, "Forest").is_some());
        g.pass_all();
        assert_eq!(g.st.player(A).life, 42);
        g.pass_all();
        assert_eq!(g.st.player(A).life, 46);
        assert_eq!(g.kind(), ChoiceKind::Priority);
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
    assert_eq!(&s.events[mark..], saved.events);
}
#[test]
fn a_split_card_counts_both_halves_before_offering_either_spell() {
    let mut s = scene(&[
        "Island",
        "Test Green Light",
        "Test West Path // Test East Path",
    ]);
    assert_eq!(s.st.zones.list(Library, A).len(), 2);
    assert_eq!(s.options().len(), 2);
    s.cast_face("Test East Path").pass_all();
    assert_eq!(s.st.player(A).life, 47);
}
#[test]
fn exhausting_the_library_still_offers_the_cards_and_declining_leaves_them() {
    for take_one in [false, true] {
        let mut s = scene(&["Test Green Light", "Mountain"]);
        assert!(s.st.zones.list(Library, A).is_empty());
        if take_one {
            take(&mut s, "Test Green Light");
            s.pass_all();
            assert_eq!(s.st.player(A).life, 42);
        } else {
            s.respond(Response::Pick(vec![]));
            assert!(s.find(A, Exile, "Test Green Light").is_some());
        }
        assert_eq!(s.kind(), ChoiceKind::Priority);
        assert!(s.st.in_game(A));
    }
    let s = scene(&["Island", "Forest"]);
    assert_eq!(s.kind(), ChoiceKind::Priority);
}
#[test]
fn reject_a_mismatched_or_unbounded_permission() {
    for bad in [
        LESSON.replace("MinTotalCMC$ 5", "MinTotalCMC$ 0"),
        LESSON.replace("FoundDestination$ Exile", "FoundDestination$ Hand"),
        LESSON.replace("ValidZone$ Exile", "ValidZone$ Graveyard"),
        LESSON.replace("Amount$ All", "Amount$ 1"),
        LESSON.replace("Optional$ True", "Optional$ False"),
        LESSON.replace("ClearRemembered$ True", "ClearRemembered$ False"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
