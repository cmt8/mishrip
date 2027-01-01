//! D-2377. See docs/rules-notes/d2377-recover-all-milled.md.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, GameConfig, PlayerId, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const BOOK:&str="Name:Test Summer Book
ManaCost:0
Types:Sorcery
A:SP$ Mill | NumCards$ 4 | RememberMilled$ True | SubAbility$ Retrieve | SpellDescription$ Text.
SVar:Retrieve:DB$ ChangeZoneAll | ChangeType$ Instant.IsRemembered,Sorcery.IsRemembered | Origin$ Graveyard,Exile | Destination$ Hand | SubAbility$ Finish
SVar:Finish:DB$ Cleanup | ClearRemembered$ True
Oracle:Text.";
const SCOUT: &str = "Name:Test Summer Scout
ManaCost:0
Types:Creature Elf
PT:2/2
AlternateMode:Adventure
Oracle:

ALTERNATE

Name:Test Summer Trip
ManaCost:0
Types:Sorcery Adventure
A:SP$ GainLife | LifeAmount$ 1 | SpellDescription$ Text.
Oracle:Text.";
const GUST: &str = "Name:Test Summer Gust
ManaCost:2
Types:Instant
A:SP$ GainLife | LifeAmount$ 1 | SpellDescription$ Text.
Oracle:Text.";
const OUT:&str="Name:Test Summer Flight
ManaCost:0
Types:Instant
R:Event$ Moved | Destination$ Graveyard | ValidCard$ Card.Self | ReplaceWith$ Away | Description$ Text.
SVar:Away:DB$ ChangeZone | Hidden$ True | Origin$ All | Destination$ Exile | Defined$ ReplacedCard
A:SP$ GainLife | LifeAmount$ 2 | SpellDescription$ Text.
Oracle:Text.";
const DOUBLE:&str="Name:Test Summer Clock
ManaCost:0
Types:Artifact
R:Event$ Mill | ActiveZones$ Battlefield | ValidPlayer$ Player.Opponent | ReplaceWith$ Double | Description$ Text.
SVar:Double:DB$ ReplaceEffect | VarName$ Number | VarValue$ Twice
SVar:Twice:ReplaceCount$Number/Twice
Oracle:Text.";
fn setup(source: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[source, SCOUT, GUST, OUT, DOUBLE], &[]),
        2377,
    );
    sc.turn(A, Step::PrecombatMain);
    sc
}
#[test]
fn all_matches_from_the_same_mill_including_a_redirected_card() {
    let mut sc = setup(BOOK);
    sc.library(B, "Forest", 5);
    sc.cards(
        A,
        Library,
        &[
            "Test Summer Gust",
            "Test Summer Book",
            "Test Summer Flight",
            "Test Summer Scout",
        ],
    );
    let old = sc.card(A, Graveyard, "Test Summer Gust");
    let away = sc.card(A, Exile, "Test Summer Book");
    let spell = sc.card(A, Hand, "Test Summer Book");
    let mut s = Script::new(sc.build());
    let words = rules_text(s.st.card_def(spell)).join(" ");
    assert!(
        words.contains("put all") && words.contains("milled cards"),
        "{words}"
    );
    s.cast("Test Summer Book").pass_all();
    assert_eq!(s.kind(), ChoiceKind::OrderGraveyard);
    assert_eq!(s.options().len(), 3);
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.keep_graveyard_order();
        assert_eq!(g.kind(), ChoiceKind::Priority);
        for card in ["Test Summer Gust", "Test Summer Book", "Test Summer Flight"] {
            assert!(g.find(A, Hand, card).is_some(), "{card}");
        }
        assert_eq!(g.st.zones.list(Hand, A).len(), 3);
        assert!(g.find(A, Graveyard, "Test Summer Scout").is_some());
        assert_eq!(g.st.object(old).zone, Graveyard);
        assert_eq!(g.st.object(away).zone, Exile);
    }
    assert_eq!(save_json(&s.st), save_json(&saved.st));
}
#[test]
fn target_puts_all_of_their_cards_into_their_own_hand_after_a_larger_mill() {
    let targeted = BOOK.replace("NumCards$ 4", "ValidTgts$ Player | NumCards$ 2");
    let mut sc = setup(&targeted);
    sc.card(A, Hand, "Test Summer Book");
    sc.card(A, Battlefield, "Test Summer Clock");
    sc.library(A, "Forest", 5);
    sc.library(B, "Test Summer Gust", 5);
    let mut s = Script::new(sc.build());
    s.cast("Test Summer Book").target_player(B).pass_all();
    assert_eq!((s.who(), s.kind()), (B, ChoiceKind::OrderGraveyard));
    s.keep_graveyard_order();
    assert_eq!(s.st.zones.list(Hand, B).len(), 4);
    assert_eq!(s.st.zones.list(Library, B).len(), 1);
    assert!(s.st.zones.list(Hand, A).is_empty());
}
#[test]
fn a_short_library_and_an_adventure_predicate() {
    let pick = BOOK.replace(
        "Instant.IsRemembered,Sorcery.IsRemembered",
        "Card.IsRemembered+AdventureCard",
    );
    for present in [false, true] {
        let mut sc = setup(&pick);
        sc.card(A, Hand, "Test Summer Book");
        sc.library(B, "Forest", 5);
        sc.card(A, Library, "Test Summer Gust");
        if present {
            sc.card(A, Library, "Test Summer Scout");
        }
        let mut s = Script::new(sc.build());
        s.cast("Test Summer Book").pass_all().keep_graveyard_order();
        assert_eq!(s.kind(), ChoiceKind::Priority);
        assert_eq!(s.find(A, Hand, "Test Summer Scout").is_some(), present);
        assert!(s.find(A, Graveyard, "Test Summer Gust").is_some());
        assert!(s.st.zones.list(Library, A).is_empty());
    }
}
#[test]
fn an_entry_trigger_recovers_its_own_subtype() {
    let elf=BOOK.replace("Types:Sorcery\nA:SP$ Mill","Types:Creature Elf\nPT:2/2\nT:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ Search | TriggerDescription$ Text.\nSVar:Search:DB$ Mill")
      .replace("Instant.IsRemembered,Sorcery.IsRemembered","Elf.IsRemembered");
    let mut sc = setup(&elf);
    sc.card(A, Hand, "Test Summer Book");
    sc.library(B, "Forest", 5);
    sc.cards(
        A,
        Library,
        &["Test Summer Scout", "Test Summer Flight", "Forest"],
    );
    let mut s = Script::new(sc.build());
    s.cast("Test Summer Book")
        .pass_all()
        .pass_all()
        .keep_graveyard_order();
    assert!(s.find(A, Hand, "Test Summer Scout").is_some());
    assert!(s.find(A, Exile, "Test Summer Flight").is_some());
    assert!(s.find(A, Graveyard, "Forest").is_some());
}
#[test]
fn refuse_unlinked_alternatives_or_additional_choices() {
    for (from, to) in [
        ("Sorcery.IsRemembered", "Sorcery"),
        ("RememberMilled$ True | ", ""),
        ("ClearRemembered$ True", "ClearRemembered$ False"),
        ("Destination$ Hand", "Destination$ Hand | Optional$ True"),
        ("Destination$ Hand", "Destination$ Hand | ChangeNum$ 1"),
    ] {
        let bad = BOOK.replace(from, to);
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
#[test]
fn the_recovered_adventurer_is_discounted_only_as_a_permanent_spell() {
    use engine_core::OptionDesc;
    let scout = SCOUT.replace("ManaCost:0", "ManaCost:1");
    let book = BOOK.replace(
        "Instant.IsRemembered,Sorcery.IsRemembered",
        "Card.IsRemembered+AdventureCard",
    );
    let source="Name:Test Summer Guide
ManaCost:1
Types:Creature Elf
PT:1/1
S:Mode$ ReduceCost | ValidCard$ Permanent.AdventureCard | Type$ Spell | Activator$ You | Amount$ 1 | Description$ Text.
Oracle:Text.";
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[&book, &scout, source], &[]),
        2377,
    );
    sc.turn(A, Step::PrecombatMain);
    sc.card(A, Hand, "Test Summer Book");
    let grant = sc.card(A, Battlefield, "Test Summer Guide");
    sc.library(B, "Forest", 5);
    sc.card(A, Library, "Test Summer Scout");
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(grant)).join(" ");
    assert!(
        text.contains("Permanent spells you cast that have an Adventure"),
        "{text}"
    );
    s.cast("Test Summer Book").pass_all();
    assert!(!s.has(|_, o| matches!(o, OptionDesc::CastFace { .. })));
    s.cast("Test Summer Scout").pass_all();
    assert!(s.find(A, Battlefield, "Test Summer Scout").is_some());
}
