//! D-1870. A single private search, one independent copy effect per activation.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, PlayerId, Response, layers::chars, player_view,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Valley Echo";
const ECHO: &str = "Name:Test Valley Echo\nManaCost:2\nTypes:Creature Spirit\nPT:2/2\n\
A:AB$ ChangeZone | Cost$ 1 | Origin$ Library | Destination$ Graveyard | ChangeType$ Permanent.Bird | ChangeNum$ 1 | Shuffle$ True | SubAbility$ Shape | RememberChanged$ True | SpellDescription$ Text.\n\
SVar:Shape:DB$ Clone | Defined$ Remembered | Duration$ UntilEndOfTurn\nOracle:Text.";
const BIRD: &str = "Name:Test Valley Lark\nManaCost:3\nTypes:Creature Bird\nPT:4/4\n\
T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ Gain | TriggerDescription$ Text.\n\
SVar:Gain:DB$ GainLife | LifeAmount$ 5\nOracle:Text.";
const CALL: &str = "Name:Test Valley Call\nManaCost:1\nTypes:Kindred Instant Bird\nA:SP$ Draw | NumCards$ 1 | SpellDescription$ Text.\nOracle:Text.";
const ROOST: &str = "Name:Test Valley Roost\nManaCost:1\nTypes:Kindred Enchantment Bird\nOracle:";
const ASH: &str = "Name:Test Vanishing Tern\nManaCost:1\nTypes:Creature Bird\nPT:3/1\n\
R:Event$ Moved | Destination$ Graveyard | ValidCard$ Card.Self | ReplaceWith$ Exile | Description$ Text.\n\
SVar:Exile:DB$ ChangeZone | Hidden$ True | Origin$ All | Destination$ Exile | Defined$ ReplacedCard\nOracle:Text.";
const REMOVE: &str = "Name:Test Quiet Wind\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
fn scene(model: &str) -> (ObjectId, Script) {
    let hidden = ASH
        .replace("Test Vanishing Tern", "Test Hidden Tern")
        .replace("Hidden$ True | ", "")
        .replace("Destination$ Exile", "Destination$ Library | Shuffle$ True");
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[ECHO, BIRD, CALL, ROOST, REMOVE, ASH, &hidden], &[]),
        1870,
    );
    sc.turn(A, Step::End);
    for p in [A, B] {
        sc.library(p, "Forest", 6);
    }
    sc.card(A, Library, model);
    sc.card(A, Library, "Test Valley Call");
    sc.card(A, Hand, "Test Quiet Wind");
    sc.cards(A, Battlefield, &["Forest"; 2]);
    let source = sc.card(A, Battlefield, NAME);
    (source, Script::new(sc.build()))
}
#[test]
fn cr_707_4_the_new_object_in_the_graveyard_is_copied_until_cleanup_without_entering() {
    for (model, pt) in [("Test Valley Lark", Some(4)), ("Test Valley Roost", None)] {
        let (id, mut s) = scene(model);
        let words = rules_text(s.st.card_def(id)).join(" ");
        assert!(
            words.contains("Bird")
                && words.contains("copy of that card until end of turn")
                && words.ends_with("Then shuffle."),
            "{words}"
        );
        s.activate(NAME).pay().pass_all();
        assert_eq!((s.who(), s.kind()), (A, ChoiceKind::SearchLibrary));
        assert_eq!(s.options().len(), 1);
        assert!(player_view(&s.st, B).decision.is_none());
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut saved] {
            g.respond(Response::Pick(vec![0]));
            assert!(g.find(A, Graveyard, model).is_some());
            assert!(g.find(A, Library, "Test Valley Call").is_some());
            assert_eq!(chars(&g.st, id).power, pt);
            assert!(chars(&g.st, id).has_subtype("Bird"));
            assert!(g.st.stack.is_empty());
            let events = g
                .events
                .iter()
                .filter_map(|e| match e {
                    Event::ZoneChange {
                        from: Library,
                        to: Graveyard,
                        ..
                    } => Some("move"),
                    Event::BecameCopy { object, .. } if *object == id => Some("copy"),
                    Event::Shuffled { player: A } => Some("shuffle"),
                    _ => None,
                })
                .collect::<Vec<_>>();
            assert_eq!(events, ["move", "copy", "shuffle"]);
            g.pass_all();
            assert_eq!(chars(&g.st, id).power, Some(2));
            assert_eq!(g.st.player(A).life, 40);
        }
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
    }
}
#[test]
fn two_activations_may_resolve_independently_and_failing_to_find_still_shuffles() {
    let (id, mut s) = scene("Test Valley Lark");
    s.activate(NAME).pay().activate(NAME).pay().pass_all();
    s.respond(Response::Pick(vec![]));
    assert_eq!(chars(&s.st, id).power, Some(2));
    assert_eq!(s.count(|e| matches!(e, Event::Shuffled { .. })), 1);
    s.pass_all().respond(Response::Pick(vec![0]));
    assert_eq!(chars(&s.st, id).power, Some(4));
    assert_eq!(s.count(|e| matches!(e, Event::Shuffled { .. })), 2);
    assert_eq!(s.count(|e| matches!(e, Event::BecameCopy { .. })), 1);
}
#[test]
fn cr_118_12_the_card_exiled_instead_is_still_the_card_found() {
    let (id, mut s) = scene("Test Vanishing Tern");
    s.activate(NAME)
        .pay()
        .pass_all()
        .respond(Response::Pick(vec![0]));
    assert!(s.find(A, Exile, "Test Vanishing Tern").is_some());
    assert_eq!(chars(&s.st, id).power, Some(3));
    assert_eq!(s.count(|e| matches!(e, Event::Shuffled { .. })), 1);
}
#[test]
fn cr_400_7j_a_hidden_object_is_no_longer_a_copy_model() {
    let (id, mut s) = scene("Test Hidden Tern");
    s.activate(NAME)
        .pay()
        .pass_all()
        .respond(Response::Pick(vec![0]));
    assert!(s.find(A, Library, "Test Hidden Tern").is_some());
    assert_eq!(chars(&s.st, id).power, Some(2));
    assert_eq!(
        s.count(|e| matches!(e, Event::BecameCopy { .. } | Event::Revealed { .. })),
        0
    );
}
#[test]
fn removing_the_source_does_not_stop_the_search() {
    let (_, mut s) = scene("Test Valley Lark");
    s.activate(NAME)
        .pay()
        .cast("Test Quiet Wind")
        .target(NAME)
        .pay()
        .pass_all()
        .pass_all();
    s.respond(Response::Pick(vec![0]));
    assert!(s.find(A, Graveyard, NAME).is_some());
    assert!(s.find(A, Graveyard, "Test Valley Lark").is_some());
    assert_eq!(s.count(|e| matches!(e, Event::BecameCopy { .. })), 0);
    assert_eq!(s.count(|e| matches!(e, Event::Shuffled { .. })), 1);
}
#[test]
fn fail_closed_on_nonpermanents_nonlocal_memory_or_another_search() {
    assert!(forge_test_blockers(ECHO).is_empty());
    for bad in [
        ECHO.replace("Permanent.Bird", "Bird"),
        ECHO.replace("ChangeNum$ 1", "ChangeNum$ 2"),
        ECHO.replace("Shuffle$ True", "Shuffle$ False"),
        ECHO.replace("Destination$ Graveyard", "Destination$ Hand"),
        ECHO.replace("Remembered", "Targeted"),
        ECHO.replace("UntilEndOfTurn", "Permanent"),
        ECHO.replace("UntilEndOfTurn", "UntilEndOfTurn | SubAbility$ Shape"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
