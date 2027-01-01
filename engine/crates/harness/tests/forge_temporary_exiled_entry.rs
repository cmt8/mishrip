//! D-2478. CR 608.2c, 608.2i, 400.7j, 603.7c, 614.6, 701.8a.
use card_model::{Keyword, describe::rules_text};
use engine_core::{
    GameConfig, OptionDesc, PlayerId, Response, layers::chars, testing::Scenario, turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Iron Echo";
const SPELL:&str="Name:Test Iron Echo
ManaCost:0
Types:Sorcery
A:SP$ DestroyAll | ValidCards$ Artifact.YouDontCtrl | SubAbility$ Look | SpellDescription$ Text.
SVar:Look:DB$ Dig | DigNum$ N | ChangeNum$ All | ChangeValid$ Card | DestinationZone$ Exile | RememberChanged$ True | SubAbility$ Bring
SVar:Bring:DB$ ChangeZone | Origin$ Exile | Destination$ Battlefield | Imprint$ True | ChangeType$ Creature.IsRemembered | Hidden$ True | Optional$ True | ChangeNum$ 1 | SubAbility$ Run
SVar:Run:DB$ Animate | Keywords$ Haste | Duration$ Permanent | Defined$ Imprinted | SubAbility$ End | AtEOT$ Hand
SVar:End:DB$ Cleanup | ClearRemembered$ True | ClearImprinted$ True
SVar:N:Count$ThisTurnEntered_Graveyard_from_Battlefield_Card.Artifact
Oracle:Text.";
const THING: &str = "Name:Test Glass Coil\nManaCost:1\nTypes:Artifact\nOracle:";
const STURDY: &str =
    "Name:Test Hard Coil\nManaCost:2\nTypes:Artifact\nK:Indestructible\nOracle:Indestructible";
const POWDER: &str = "Name:Test Powder Coil\nManaCost:1\nTypes:Artifact\nR:Event$ Moved | Destination$ Graveyard | ValidCard$ Card.Self | ReplaceWith$ Ash | Description$ Text.\nSVar:Ash:DB$ ChangeZone | Hidden$ True | Origin$ All | Destination$ Exile | Defined$ ReplacedCard\nOracle:Text.";
const BIRD: &str = "Name:Test Spark Bird\nManaCost:2\nTypes:Creature Bird\nPT:2/1\nOracle:";
const FOX: &str = "Name:Test Spark Fox\nManaCost:1\nTypes:Creature Fox\nPT:1/1\nOracle:";
const BREAK: &str = "Name:Test Crack Coil\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Artifact | SpellDescription$ Text.\nOracle:Text.";
const BLINK:&str="Name:Test Quick Loop
ManaCost:0
Types:Instant
A:SP$ ChangeZone | ValidTgts$ Creature | Origin$ Battlefield | Destination$ Exile | RememberChanged$ True | SubAbility$ Back | SpellDescription$ Text.
SVar:Back:DB$ ChangeZone | Defined$ Remembered | Origin$ Exile | Destination$ Battlefield | SubAbility$ Forget
SVar:Forget:DB$ Cleanup | ClearRemembered$ True
Oracle:Text.";
fn setup() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(
            &[SPELL, THING, STURDY, POWDER, BIRD, FOX, BREAK, BLINK],
            &[],
        ),
        2478,
    );
    sc.turn(A, Step::PostcombatMain);
    sc.library(B, "Plains", 4);
    sc.card(A, Hand, NAME);
    sc
}
#[test]
fn earlier_token_and_new_death_both_count_but_redirected_and_indestructible_do_not() {
    let mut sc = setup();
    sc.library(A, "Forest", 6);
    sc.card(A, Hand, "Test Crack Coil");
    let earlier = sc.card(A, Battlefield, "Test Glass Coil");
    sc.st.objects.get_mut(&earlier).unwrap().is_token = true;
    let own = sc.card(A, Battlefield, "Test Glass Coil");
    sc.cards(
        B,
        Battlefield,
        &["Test Hard Coil", "Test Powder Coil", "Test Glass Coil"],
    );
    let mut s = Script::new(sc.build());
    s.cast("Test Crack Coil")
        .target_object(earlier)
        .pay()
        .pass_all();
    s.cast(NAME).pay().pass_all().keep_graveyard_order();
    assert_eq!(s.st.zones.list(Library, A).len(), 4);
    assert_eq!(s.st.object(own).zone, Battlefield);
    assert!(s.find(B, Exile, "Test Powder Coil").is_some());
    assert!(s.find(B, Battlefield, "Test Hard Coil").is_some());
    assert!(s.find(B, Graveyard, "Test Glass Coil").is_some());
    s.pass_all();
    assert!(s.st.stack.is_empty());
}
fn offer() -> Script {
    let mut sc = setup();
    sc.cards(B, Battlefield, &["Test Glass Coil"; 3]);
    sc.cards(A, Library, &["Test Spark Bird", "Forest", "Test Spark Fox"]);
    let old = sc.card(A, Exile, "Test Spark Bird");
    sc.card(A, Hand, "Test Quick Loop");
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(s.find(A, Hand, NAME).unwrap())).join(" ");
    assert!(
        text.contains("haste") && text.contains("next end step"),
        "{text}"
    );
    s.cast(NAME).pay().pass_all().keep_graveyard_order();
    assert_eq!(s.options().len(), 2);
    assert!(!s.options().contains(&OptionDesc::Card { card: old }));
    s
}
#[test]
fn reload_preserves_the_choice_and_only_the_entrant_returns() {
    let mut s = offer();
    let mut copy = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut copy] {
        let fox = g.find(A, Exile, "Test Spark Fox").unwrap();
        g.pick("fox", |_, o| *o == OptionDesc::Card { card: fox });
        let id = g.find(A, Battlefield, "Test Spark Fox").unwrap();
        assert!(chars(&g.st, id).keywords.contains(&Keyword::Haste));
        g.pass_all();
        assert_eq!(g.st.turn.step, Step::End);
        assert_eq!(g.st.stack.len(), 1);
        g.pass_all();
        assert!(g.find(A, Hand, "Test Spark Fox").is_some());
        assert_eq!(g.st.zones.list(Exile, A).len(), 3);
    }
    assert_eq!(s.st.state_hash(), copy.st.state_hash());
}
#[test]
fn declining_creates_no_delayed_return() {
    let mut s = offer();
    s.respond(Response::Pick(vec![])).pass_all();
    assert!(s.st.stack.is_empty());
    assert_eq!(s.st.zones.list(Exile, A).len(), 4);
}
#[test]
fn reentry_is_a_new_object_with_neither_haste_nor_a_return() {
    let mut s = offer();
    let fox = s.find(A, Exile, "Test Spark Fox").unwrap();
    s.pick("fox", |_, o| *o == OptionDesc::Card { card: fox });
    s.cast("Test Quick Loop")
        .target("Test Spark Fox")
        .pay()
        .pass_all();
    s.pass_all().pass_all();
    let id = s.find(A, Battlefield, "Test Spark Fox").unwrap();
    assert!(!chars(&s.st, id).keywords.contains(&Keyword::Haste));
}
#[test]
fn old_exiles_do_not_qualify_if_nothing_died() {
    let mut sc = setup();
    sc.card(A, Exile, "Test Spark Fox");
    sc.library(A, "Forest", 2);
    let mut s = Script::new(sc.build());
    s.cast(NAME).pay().pass_all().pass_all();
    assert!(s.st.stack.is_empty());
    assert_eq!(s.st.zones.list(Library, A).len(), 2);
}
#[test]
fn reject_ambiguous_choice_links_and_malformed_delay() {
    for (from, to) in [
        ("Creature.IsRemembered", "Creature"),
        ("Imprint$ True", "Imprint$ False"),
        ("AtEOT$ Hand", "AtEOT$ Combat"),
        ("ChangeNum$ 1", "ChangeNum$ 2"),
        ("ClearRemembered$ True", "ClearRemembered$ False"),
        ("Duration$ Permanent", "Duration$ UntilEndOfTurn"),
    ] {
        assert!(
            !forge_test_blockers(&SPELL.replace(from, to)).is_empty(),
            "{from}"
        );
    }
}
