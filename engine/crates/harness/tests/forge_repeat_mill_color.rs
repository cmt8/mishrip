//! D-1391. See docs/rules-notes/d1391-repeat-mill-color.md.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, Response, stack::Target, testing::Scenario,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const NAME: &str = "Test Lost Book";
const BOOK: &str = "Name:Test Lost Book\nManaCost:3\nTypes:Artifact\n\
 T:Mode$ Drawn | ValidCard$ Card.YouOwn | TriggerZones$ Battlefield | Execute$ Begin | TriggerDescription$ Text.\n\
 SVar:Begin:DB$ Repeat | ValidTgts$ Opponent | RepeatSubAbility$ Reset | MaxRepeat$ Bound | RepeatCheckSVar$ Pair | RepeatSVarCompare$ GE2 | SubAbility$ Clean\n\
 SVar:Reset:DB$ Cleanup | ClearRemembered$ True | SubAbility$ Sink\n\
 SVar:Sink:DB$ Mill | NumCards$ 2 | Defined$ Targeted | RememberMilled$ True\n\
 SVar:Bound:TargetedPlayer$CardsInLibrary\n\
 SVar:Pair:Remembered$Valid Card.nonLand+SharesColorWithOther Remembered\n\
 SVar:Clean:DB$ Cleanup | ClearRemembered$ True\nOracle:Text.";
const READ: &str = "Name:Test Stolen Page\nManaCost:0\nTypes:Instant\nA:SP$ Draw | NumCards$ 1 | SpellDescription$ Text.\nOracle:Text.";
const LOST: &str = "Name:Test Lost Bird\nManaCost:R\nTypes:Creature Bird\nPT:1/1\n\
 R:Event$ Moved | Destination$ Graveyard | ValidCard$ Card.Self | ReplaceWith$ Elsewhere | Description$ Text.\n\
 SVar:Elsewhere:DB$ ChangeZone | Hidden$ True | Origin$ All | Destination$ Exile | Defined$ ReplacedCard\nOracle:If this creature would be put into a graveyard from anywhere, exile it instead.";
const MORE: &str = "Name:Test Deep Blue\nManaCost:2\nTypes:Enchantment\nR:Event$ Mill | ActiveZones$ Battlefield | ValidPlayer$ Player.Opponent | ReplaceWith$ Extra | Description$ Text.\nSVar:Extra:DB$ ReplaceEffect | VarName$ Number | VarValue$ X\nSVar:X:ReplaceCount$Number/Twice\nOracle:Text.";
const RED: &str = "Name:Test Ember\nManaCost:R\nTypes:Creature Bird\nPT:1/1\nOracle:";
const BLUE: &str = "Name:Test Wave\nManaCost:U\nTypes:Creature Bird\nPT:1/1\nOracle:";
const BOTH: &str = "Name:Test Steam\nManaCost:U R\nTypes:Creature Bird\nPT:1/2\nOracle:";
const LAND: &str = "Name:Test Summit\nManaCost:no cost\nColors:red\nTypes:Land\nOracle:";
const ROCK: &str = "Name:Test Rock\nManaCost:1\nTypes:Artifact\nOracle:";
const VEIL: &str = "Name:Test Rain Shield\nManaCost:0\nTypes:Enchantment\nK:Flash\nS:Mode$ Continuous | Affected$ You | AddKeyword$ Hexproof | Description$ Text.\nOracle:Text.";
const BACK: &str = "Name:Test Dust\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Battlefield | Destination$ Hand | ValidTgts$ Artifact | SpellDescription$ Text.\nOracle:Text.";
const R: &str = "Test Ember";
const U: &str = "Test Wave";
const RU: &str = "Test Steam";
const L: &str = "Test Summit";
const Z: &str = "Test Rock";
fn activate() -> String {
    BOOK.replace("T:Mode$ Drawn | ValidCard$ Card.YouOwn | TriggerZones$ Battlefield | Execute$ Begin | TriggerDescription$ Text.\nSVar:Begin:DB$ Repeat | ValidTgts$ Opponent","A:AB$ Repeat | Cost$ T | ValidTgts$ Player | SpellDescription$ Text.")
        .replace("Card.nonLand+","Card.")
}
fn scene(cards: &[&str], double: bool, all: bool) -> Script {
    let active = activate();
    let book = if all { &active } else { BOOK };
    let mut sc = Scenario::new(
        GameConfig::free_for_all(3),
        forge_test_catalog(
            &[
                book, READ, RED, BLUE, BOTH, LAND, ROCK, LOST, MORE, VEIL, BACK,
            ],
            &[],
        ),
        1391,
    );
    let source = sc.card(A, Battlefield, NAME);
    if double {
        sc.card(A, Battlefield, "Test Deep Blue");
    }
    sc.library(A, "Forest", 3);
    sc.library(C, "Forest", 3);
    sc.cards(A, Hand, &["Test Stolen Page", "Test Dust"]);
    sc.card(B, Hand, "Test Rain Shield");
    for name in cards.iter().rev() {
        sc.card(B, Library, name);
    }
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(source)).join(" ");
    assert!(
        text.contains("repeat this process") && text.contains("two nonland cards") != all,
        "{text}"
    );
    if all {
        s.activate(NAME);
    } else {
        s.cast("Test Stolen Page").pay().pass_all();
    }
    for player in [A, B, C] {
        assert_eq!(
            s.has(|_, o| *o
                == OptionDesc::Target {
                    target: Target::Player(player)
                }),
            all || player != A
        );
    }
    s.target_player(B).pay();
    s
}
fn finish(s: &mut Script) {
    while s.kind() == ChoiceKind::OrderGraveyard {
        assert_eq!(s.who(), B);
        s.respond(Response::Order((0..s.options().len()).rev().collect()));
    }
    assert_eq!(s.kind(), ChoiceKind::Priority);
    assert!(s.st.stack.is_empty());
}
#[test]
fn repeat_on_overlapping_colors_and_stop_at_the_first_mismatch() {
    let mut s = scene(&[RU, R, U, RU, U, R, R, R], false, false);
    s.pass_all();
    assert_eq!(s.kind(), ChoiceKind::OrderGraveyard);
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        finish(g);
        assert_eq!(g.st.zones.list(Graveyard, B).len(), 6);
        assert_eq!(g.st.zones.list(Library, B).len(), 2);
        assert_eq!(g.st.zones.list(Library, C).len(), 3);
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
#[test]
fn colorless_does_not_match_and_a_colored_land_needs_the_unrestricted_version() {
    for all in [true, false] {
        for (first, second, n) in [
            (Z, Z, 2),
            (RU, Z, 2),
            (U, R, 2),
            (L, R, if all { 3 } else { 2 }),
        ] {
            let mut s = scene(&[first, second, R], false, all);
            s.pass_all();
            finish(&mut s);
            assert_eq!(
                s.st.zones.list(Graveyard, B).len(),
                n,
                "{first}, {second}, {all}"
            );
        }
    }
}
#[test]
fn a_doubled_mill_needs_a_pair_of_eligible_cards_and_only_repeats_once() {
    for (first, n) in [([L, U, Z, R], 4), ([R, Z, U, R], 8), ([R, R, R, R], 8)] {
        let mut cards = first.to_vec();
        cards.extend([Z, Z, Z, Z, R]);
        let mut s = scene(&cards, true, false);
        s.pass_all();
        finish(&mut s);
        assert_eq!(s.st.zones.list(Graveyard, B).len(), n);
    }
}
#[test]
fn a_public_replacement_and_a_departed_source_still_allow_a_repeat() {
    let mut s = scene(&[R, "Test Lost Bird", U], false, false);
    s.cast("Test Dust").target(NAME).pay().pass_all().pass_all();
    finish(&mut s);
    assert!(s.find(B, Exile, "Test Lost Bird").is_some());
    assert!(s.find(B, Graveyard, U).is_some());
    assert!(s.find(A, Hand, NAME).is_some());
}
#[test]
fn short_and_empty_libraries_do_not_lose_and_an_illegal_target_does_not_mill() {
    for n in 0..5 {
        let mut s = scene(&vec![R; n], false, false);
        s.pass_all();
        finish(&mut s);
        assert!(!s.st.player(B).has_lost);
        assert_eq!(s.st.zones.list(Graveyard, B).len(), n);
    }
    let mut s = scene(&[R, R, R], false, false);
    s.pass()
        .cast("Test Rain Shield")
        .pay()
        .pass_all()
        .pass_all();
    finish(&mut s);
    assert_eq!(s.st.zones.list(Library, B).len(), 3);
}
#[test]
fn block_incomplete_or_different_repeats() {
    for bad in [
        BOOK.replace("Opponent", "Creature"),
        BOOK.replace("GE2", "GE1"),
        BOOK.replace("ClearRemembered$ True", "ClearRemembered$ False"),
        BOOK.replace("TargetedPlayer$CardsInLibrary", "Number$2"),
        BOOK.replace("NumCards$ 2", "NumCards$ 1"),
        BOOK.replace("nonLand", "Creature"),
        activate().replace(
            "SharesColorWithOther Remembered",
            "SharesColorWithOther Self",
        ),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
