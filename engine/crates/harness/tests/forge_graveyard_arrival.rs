//! D-1359. CR 603.6c checks a single arrival in the graveyard.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, GameConfig, PlayerId, Response, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const WATCH: &str = "Name:Test Fox Den\nManaCost:2 G\nTypes:Enchantment\n\
T:Mode$ ChangesZone | ValidCard$ Permanent.Fox+YouOwn | Origin$ Library,Hand,Exile,Stack,Command | Destination$ Graveyard | TriggerZones$ Battlefield | Execute$ Restore | TriggerDescription$ Whenever a Fox permanent card is put into your graveyard from anywhere other than the battlefield, put it onto the battlefield.\n\
SVar:Restore:DB$ ChangeZone | Origin$ Graveyard | Defined$ TriggeredCard | Destination$ Battlefield\nOracle:Whenever a Fox permanent card enters your graveyard from outside the battlefield, put it onto the battlefield.";
const FOX: &str = "Name:Test Den Scout\nManaCost:1\nTypes:Creature Fox Scout\nPT:1/1\nOracle:";
const BANNER: &str = "Name:Test Den Banner\nManaCost:1\nTypes:Kindred Enchantment Fox\nOracle:";
const KINDRED: &str = "Name:Test Den Cry\nManaCost:0\nTypes:Kindred Instant Fox\nA:SP$ Draw | NumCards$ 1 | SpellDescription$ Text.\nOracle:Text.";
const MILL: &str = "Name:Test Den Storm\nManaCost:0\nTypes:Instant\nA:SP$ Mill | ValidTgts$ Player | NumCards$ 3 | SpellDescription$ Text.\nOracle:Text.";
const KILL: &str = "Name:Test Den Collapse\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Permanent | SpellDescription$ Text.\nOracle:Text.";
const EXILE: &str = "Name:Test Den Seal\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Graveyard | Destination$ Exile | ValidTgts$ Card | SpellDescription$ Text.\nOracle:Text.";
const ASH: &str = "Name:Test Ash Field\nManaCost:2\nTypes:Artifact\n\
R:Event$ Moved | ActiveZones$ Battlefield | Destination$ Graveyard | ValidCard$ Card.!token+OppOwn | ReplaceWith$ Banish | Description$ Text.\n\
SVar:Banish:DB$ ChangeZone | Hidden$ True | Origin$ All | Destination$ Exile | Defined$ ReplacedCard\nOracle:Text.";
fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(&[WATCH, FOX, BANNER, KINDRED, MILL, KILL, EXILE, ASH], &[]),
        1359,
    );
    sc.turn(A, Step::PrecombatMain);
    sc.card(A, Battlefield, "Test Fox Den");
    sc.cards(
        A,
        Hand,
        &["Test Den Storm", "Test Den Collapse", "Test Den Seal"],
    );
    for p in [A, B] {
        sc.library(p, "Forest", 5);
        sc.cards(
            p,
            Library,
            &["Test Den Scout", "Test Den Banner", "Test Den Cry"],
        );
    }
    sc
}
#[test]
fn each_qualifying_permanent_returns_even_after_the_source_leaves() {
    let mut s = Script::new(scene().build());
    let text = rules_text(s.st.card_def(s.find(A, Battlefield, "Test Fox Den").unwrap())).join(" ");
    assert!(
        text.contains("Fox permanent card")
            && text.contains("your graveyard from anywhere other than the battlefield")
            && text.contains("onto the battlefield"),
        "{text}"
    );
    s.cast("Test Den Storm")
        .target_player(A)
        .pass_all()
        .keep_graveyard_order();
    assert_eq!(s.kind(), ChoiceKind::OrderTriggers);
    s.respond(Response::Order(vec![1, 0]));
    assert_eq!(s.st.stack.len(), 2);
    s.cast("Test Den Collapse")
        .target("Test Fox Den")
        .pass_all();
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for game in [&mut saved, &mut s] {
        game.pass_all().pass_all();
        assert!(game.find(A, Battlefield, "Test Den Scout").is_some());
        assert!(game.find(A, Battlefield, "Test Den Banner").is_some());
        assert!(game.find(A, Graveyard, "Test Den Cry").is_some());
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
#[test]
fn losing_one_graveyard_object_does_not_substitute_an_older_card_with_the_same_name() {
    let mut sc = scene();
    let old = sc.card(A, Graveyard, "Test Den Scout");
    let mut s = Script::new(sc.build());
    s.cast("Test Den Storm")
        .target_player(A)
        .pass_all()
        .keep_graveyard_order()
        .respond(Response::Order(vec![0, 1]));
    let new = *s.st.zones.graveyards[A.index()]
        .iter()
        .find(|&&id| id != old && s.name(id) == "Test Den Scout")
        .unwrap();
    s.cast("Test Den Seal")
        .target_object(new)
        .pass_all()
        .pass_all()
        .pass_all();
    assert!(s.find(A, Battlefield, "Test Den Banner").is_some());
    assert!(s.find(A, Battlefield, "Test Den Scout").is_none());
    assert_eq!(s.find(A, Graveyard, "Test Den Scout"), Some(old));
}
#[test]
fn deaths_opponents_and_replaced_arrivals_do_not_trigger() {
    let mut sc = scene();
    let fox = sc.card(A, Battlefield, "Test Den Scout");
    let mut s = Script::new(sc.build());
    s.cast("Test Den Collapse").target_object(fox).pass_all();
    assert!(s.st.stack.is_empty());
    s.cast("Test Den Storm")
        .target_player(B)
        .pass_all()
        .keep_graveyard_order();
    assert!(s.st.stack.is_empty());
    let mut sc = scene();
    sc.card(B, Battlefield, "Test Ash Field");
    let mut s = Script::new(sc.build());
    s.cast("Test Den Storm").target_player(A).pass_all();
    assert!(s.st.stack.is_empty());
    assert!(s.find(A, Exile, "Test Den Scout").is_some());
}
#[test]
fn requires_one_permanent_card_in_your_graveyard() {
    for bad in [
        WATCH.replace("Permanent.Fox", "Card.Fox"),
        WATCH.replace("YouOwn", "OppOwn"),
        WATCH.replace("TriggeredCard", "TriggeredCards"),
        WATCH.replace(
            "onto the battlefield.",
            "onto the battlefield under its owner's control.",
        ),
        WATCH.replace("Library,Hand,Exile,Stack,Command", "Any"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
