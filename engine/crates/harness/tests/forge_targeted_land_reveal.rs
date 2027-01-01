//! D-1804. See docs/rules-notes/d1804-targeted-land-reveal.md.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, Response, layers::chars, stack::Target,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const FIND:&str="Name:Test Winding River
ManaCost:0
Types:Artifact
T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ Fetch | TriggerDescription$ Text.
SVar:Fetch:DB$ DigUntil | ValidTgts$ Opponent | IsCurse$ True | Valid$ Land | ValidDescription$ land card | FoundDestination$ Battlefield | GainControl$ True | Tapped$ True | RevealedDestination$ Graveyard
Oracle:Target opponent reveals cards from the top of their library until they reveal a land. Put that land onto the battlefield tapped under your control and the rest into their graveyard.";
const ARCHIVE:&str="Name:Test Gather Notes
ManaCost:0
Types:Sorcery
A:SP$ DigUntil | ValidTgts$ Player | Amount$ 2 | Valid$ Land | ValidDescription$ land | RevealedDestination$ Graveyard | SpellDescription$ Text.
Oracle:Target player reveals cards from the top of their library until they reveal two land cards, then puts those cards into their graveyard.";
const BIRD: &str = "Name:Test Marsh Finch\nManaCost:1\nTypes:Creature Bird\nPT:1/2\nOracle:";
const FOX: &str = "Name:Test Marsh Fox\nManaCost:1\nTypes:Creature Fox\nPT:2/1\nOracle:";
const WATCH:&str="Name:Test Quiet Path
ManaCost:1
Types:Enchantment
T:Mode$ Milled | ValidPlayer$ Player | ValidCard$ Card.nonLand | TriggerZones$ Battlefield | Execute$ Gain | TriggerDescription$ Text.
SVar:Gain:DB$ GainLife | LifeAmount$ 1
Oracle:Text.";
fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::free_for_all(2),
        forge_test_catalog(&[FIND, ARCHIVE, BIRD, FOX, WATCH], &[]),
        1804,
    );
    sc.turn(A, Step::PrecombatMain);
    sc.card(A, Battlefield, "Test Quiet Path");
    sc
}
fn order(s: &mut Script, owner: PlayerId, n: usize) {
    assert_eq!((s.kind(), s.who()), (ChoiceKind::OrderGraveyard, owner));
    assert_eq!(s.options().len(), n);
    s.st = load_json(&save_json(&s.st)).unwrap();
    s.respond(Response::Order((0..n).rev().collect()));
    assert!(s.st.stack.is_empty());
}
#[test]
fn one_land_changes_controller_but_keeps_its_owner() {
    let mut sc = scene();
    let spell = sc.card(A, Hand, "Test Winding River");
    let below = sc.card(B, Library, "Mountain");
    let reveal = sc.cards(
        B,
        Library,
        &["Island", "Test Marsh Finch", "Test Marsh Fox"],
    );
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(spell)).join(" ").to_lowercase();
    assert!(
        text.contains("target opponent reveals") && text.contains("tapped under your control"),
        "{text}"
    );
    s.cast("Test Winding River").pay().pass_all();
    assert!(!s.has(|_, o| *o
        == OptionDesc::Target {
            target: Target::Player(A)
        }));
    s.target_player(B).pass_all();
    order(&mut s, B, 2);
    assert_eq!(s.st.zones.libraries[B.index()], [below]);
    let id =
        s.st.zones
            .battlefield
            .iter()
            .copied()
            .find(|&id| s.name(id) == "Island")
            .unwrap();
    assert_eq!(s.st.object(id).owner, B);
    assert_eq!(chars(&s.st, id).controller, A);
    assert!(s.st.object(id).tapped);
    assert_eq!(s.count(|e|matches!(e,Event::Revealed{player:B,cards} if cards==&reveal.iter().copied().rev().collect::<Vec<_>>())),1);
}
#[test]
fn the_target_can_be_you_and_the_complete_reveal_moves_in_one_batch() {
    for player in [A, B] {
        let mut sc = scene();
        sc.card(A, Hand, "Test Gather Notes");
        let bottom = sc.card(player, Library, "Plains");
        sc.cards(
            player,
            Library,
            &["Forest", "Test Marsh Fox", "Island", "Test Marsh Finch"],
        );
        let mut s = Script::new(sc.build());
        s.cast("Test Gather Notes")
            .target_player(player)
            .pay()
            .pass_all();
        order(&mut s, player, 4);
        assert_eq!(s.st.zones.libraries[player.index()], [bottom]);
        assert_eq!(
            s.count(|e| matches!(e,Event::Revealed{player:p,cards} if *p==player&&cards.len()==4)),
            1
        );
        assert_eq!(s.st.player(A).life, 20);
    }
}
#[test]
fn a_short_library_moves_every_revealed_card_and_takes_no_nonland() {
    for name in ["Test Winding River", "Test Gather Notes"] {
        let mut sc = scene();
        sc.card(A, Hand, name);
        sc.cards(B, Library, &["Test Marsh Finch", "Test Marsh Fox"]);
        let mut s = Script::new(sc.build());
        s.cast(name).pay().pass_all();
        s.target_player(B).pay().pass_all();
        order(&mut s, B, 2);
        assert!(s.st.zones.libraries[B.index()].is_empty());
        assert_eq!(s.st.zones.graveyards[B.index()].len(), 2);
    }
}
#[test]
fn reject_other_moves_unspecified_control_and_ambiguous_instructions() {
    for bad in [
        FIND.replace("GainControl$ True", "GainControl$ False"),
        FIND.replace("Tapped$ True", "Tapped$ False"),
        FIND.replace("Valid$ Land", "Valid$ Creature"),
        FIND.replace("ValidTgts$ Opponent", "ValidTgts$ Creature"),
        ARCHIVE.replace("Amount$ 2", "Amount$ 0"),
        ARCHIVE.replace(
            "RevealedDestination$ Graveyard",
            "RevealedDestination$ Exile",
        ),
        ARCHIVE.replace("reveals cards", "mills cards"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
