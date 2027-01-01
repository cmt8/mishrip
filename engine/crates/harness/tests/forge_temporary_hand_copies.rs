//! D-2235. See docs/rules-notes/d2235-temporary-hand-copies.md.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, Response,
    actions::move_object,
    layers::chars,
    testing::Scenario,
    turn::Step,
    zones::{LibraryPosition, Zone::*},
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const NAME: &str = "Test Moon Thief";
const THIEF:&str="Name:Test Moon Thief
ManaCost:0
Types:Creature Elf
PT:1/1
T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ Show
SVar:Show:DB$ RevealHand | Defined$ Player.Opponent | ImprintRevealed$ True | SubAbility$ Each
SVar:Each:DB$ RepeatEach | RepeatPlayers$ Player.Opponent | RepeatSubAbility$ Steal | SubAbility$ Clear
SVar:Steal:DB$ ChangeZone | Origin$ Hand | Destination$ Exile | DefinedPlayer$ Remembered | ChangeType$ Creature.IsImprinted | ChangeNum$ 1 | AlreadyRevealed$ True | Chooser$ You | Duration$ UntilHostLeavesPlay
SVar:Clear:DB$ Cleanup | ClearImprinted$ True
A:AB$ Clone | Cost$ X | ChoiceZone$ Exile | Choices$ Card.Creature+ExiledWithSource+cmcEQX | ChoiceTitle$ Pick | AILogic$ Never
SVar:X:Count$xPaid
Oracle:Text.";
const CAT: &str = "Name:Test Summer Cat\nManaCost:1\nTypes:Creature Cat\nPT:2/2\nOracle:";
const FOX: &str = "Name:Test Summer Fox\nManaCost:1\nTypes:Creature Fox\nPT:3/2\nOracle:";
const BEAR: &str = "Name:Test Summer Bear\nManaCost:2\nTypes:Creature Bear\nPT:4/4\nOracle:";
const BREAK: &str = "Name:Test Break Mask\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature\nOracle:Text.";

fn scene() -> Scenario {
    assert_eq!(forge_test_blockers(THIEF), Vec::<String>::new());
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[THIEF, CAT, FOX, BEAR, BREAK], &[]),
        2235,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B, C] {
        sc.library(p, "Forest", 7);
    }
    for _ in 0..4 {
        sc.card(A, Battlefield, "Forest");
    }
    sc.cards(A, Hand, &[NAME, "Test Break Mask", "Test Summer Bear"]);
    sc.card(A, Exile, "Test Summer Fox");
    sc
}

fn enter(second: &str) -> (Script, ObjectId) {
    let mut sc = scene();
    sc.card(B, Hand, "Test Summer Cat");
    sc.card(C, Hand, second);
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(s.find(A, Hand, NAME).unwrap())).join(" ");
    assert!(
        text.contains("each opponent reveals") && text.contains("mana value X"),
        "{text}"
    );
    s.cast(NAME).pass_all().pass_all();
    let host = s.find(A, Battlefield, NAME).unwrap();
    assert!(s.find(B, Exile, "Test Summer Cat").is_some());
    assert!(s.find(C, Exile, second).is_some());
    (s, host)
}

#[test]
fn no_match_is_legal_and_leaves_the_original_unchanged() {
    let (mut s, host) = enter("Test Summer Bear");
    s.activate(NAME).x(0).pay().pass_all();
    assert_eq!(chars(&s.st, host).power, Some(1));
    assert_eq!(s.kind(), ChoiceKind::Priority);
}

#[test]
fn all_hands_are_revealed_before_the_first_choice_and_hidden_after_the_last() {
    let mut sc = scene();
    let cat = sc.card(B, Hand, "Test Summer Cat");
    let bear = sc.card(B, Hand, "Test Summer Bear");
    let land = sc.card(B, Hand, "Forest");
    let fox = sc.card(C, Hand, "Test Summer Fox");
    let other = sc.card(C, Hand, "Test Summer Bear");
    let mut s = Script::new(sc.build());
    s.cast(NAME).pass_all().pass_all();
    assert_eq!(s.count(|e| matches!(e, Event::Revealed { .. })), 2);
    let all = [cat, bear, land, fox, other];
    let public = |s: &Script| {
        let view = engine_core::seat_view(&s.st, engine_core::client::Seat::Spectator);
        assert_eq!(view.revealed.len(), all.len());
        for id in all {
            assert!(view.revealed.iter().any(|o| o.id == id));
        }
    };
    public(&s);
    assert_eq!(s.options().len(), 2);
    let hash = s.st.state_hash();
    assert!(engine_core::step(&mut s.st, Response::Pick(vec![])).is_err());
    assert_eq!(s.st.state_hash(), hash);
    s.pick("cat", |_, o| *o == OptionDesc::Card { card: cat });
    assert_eq!(s.st.object(cat).zone, Hand);
    public(&s);
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for game in [&mut s, &mut saved] {
        game.pick("fox", |_, o| *o == OptionDesc::Card { card: fox });
        assert!(game.find(B, Exile, "Test Summer Cat").is_some());
        assert!(game.find(C, Exile, "Test Summer Fox").is_some());
        assert!(
            engine_core::seat_view(&game.st, engine_core::client::Seat::Spectator)
                .revealed
                .is_empty()
        );
        assert_eq!(game.st.object(bear).zone, Hand);
        assert_eq!(game.st.object(other).zone, Hand);
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}

#[test]
fn stacked_activations_still_copy_and_departure_returns_to_each_hand() {
    let (mut s, host) = enter("Test Summer Bear");
    s.activate(NAME).x(1).pay().activate(NAME).x(2).pay();
    assert_eq!(s.st.stack.len(), 2);
    s.pass_all();
    assert_eq!(chars(&s.st, host).power, Some(4));
    assert!(!s.has(|_, o| matches!(o,OptionDesc::ActivateAbility{source,..} if *source==host)));
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for game in [&mut s, &mut saved] {
        game.pass_all();
        assert_eq!(chars(&game.st, host).power, Some(2));
        game.cast("Test Break Mask").target_object(host).pass_all();
        assert!(game.find(B, Hand, "Test Summer Cat").is_some());
        assert!(game.find(C, Hand, "Test Summer Bear").is_some());
        assert!(game.find(A, Exile, "Test Summer Fox").is_some());
        assert_eq!(game.st.zones.exile.len(), 1);
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}

#[test]
fn choose_only_upon_resolution_from_this_sources_links() {
    let (mut s, host) = enter("Test Summer Fox");
    let fox = s.find(C, Exile, "Test Summer Fox").unwrap();
    s.activate(NAME).x(1).pay();
    assert_eq!(s.kind(), ChoiceKind::Priority);
    s.pass_all();
    assert_eq!(s.kind(), ChoiceKind::ChooseCards);
    assert_eq!(s.options().len(), 2);
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for game in [&mut s, &mut saved] {
        game.pick("one linked fox", |_, o| {
            *o == OptionDesc::Card { card: fox }
        });
        assert_eq!(chars(&game.st, host).power, Some(3));
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}

#[test]
fn source_already_gone_still_reveals_but_does_not_exile() {
    let mut sc = scene();
    let cat = sc.card(B, Hand, "Test Summer Cat");
    sc.card(C, Hand, "Forest");
    let mut s = Script::new(sc.build());
    s.cast(NAME).pass_all();
    let host = s.find(A, Battlefield, NAME).unwrap();
    s.cast("Test Break Mask")
        .target_object(host)
        .pass_all()
        .pass_all();
    assert_eq!(s.count(|e| matches!(e, Event::Revealed { .. })), 2);
    assert_eq!(s.st.object(cat).zone, Hand);
    assert_eq!(s.st.zones.exile.len(), 1);
}

#[test]
fn a_new_exile_object_cannot_be_copied_or_returned() {
    let (mut s, host) = enter("Test Summer Bear");
    s.activate(NAME).x(1).pay();
    let old = s.find(B, Exile, "Test Summer Cat").unwrap();
    let moved = move_object(&mut s.st, old, Graveyard, LibraryPosition::Top, None);
    move_object(&mut s.st, moved, Exile, LibraryPosition::Top, None);
    s.pass_all();
    assert_eq!(chars(&s.st, host).power, Some(1));
    s.cast("Test Break Mask").target_object(host).pass_all();
    assert!(s.find(B, Exile, "Test Summer Cat").is_some());
    assert!(s.find(C, Hand, "Test Summer Bear").is_some());
}
#[test]
fn reject_unrelated_links_targets_and_durations() {
    for (before, after) in [
        ("Chooser$ You", "Chooser$ Opponent"),
        ("Duration$ UntilHostLeavesPlay", "Duration$ UntilEndOfTurn"),
        ("ClearImprinted$ True", "ClearImprinted$ False"),
        ("ChangeNum$ 1", "ChangeNum$ 2"),
        (
            "Card.Creature+ExiledWithSource+cmcEQX",
            "Card.Creature+ExiledWithSource+cmcLEX",
        ),
        (
            "ChoiceZone$ Exile",
            "ChoiceZone$ Exile | ValidTgts$ Creature",
        ),
        (
            "ChoiceZone$ Exile",
            "ChoiceZone$ Exile | Duration$ UntilEndOfTurn",
        ),
        ("Count$xPaid", "Count$CardsInHand"),
    ] {
        assert!(
            !forge_test_blockers(&THIEF.replace(before, after)).is_empty(),
            "{before} => {after}"
        );
    }
}
