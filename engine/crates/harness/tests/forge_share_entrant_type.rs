//! D-1071. Return another permanent sharing a permanent type.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, Primitive, Response, player_view,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const RELIC: &str = "Name:Test Mist Relic\nManaCost:1\nTypes:Artifact\n\
T:Mode$ ChangesZone | ValidCard$ Permanent.YouCtrl+nonArtifact | Origin$ Any | Destination$ Battlefield | TriggerZones$ Battlefield | Execute$ Recall | TriggerDescription$ Text.\n\
SVar:Recall:DB$ ChangeZone | DefinedPlayer$ TriggeredCardController | ChangeType$ Triggered.Other+sharesPermanentTypeWith | ChangeNum$ 1 | Origin$ Battlefield | Destination$ Hand | Hidden$ True | Optional$ You\n\
Oracle:Whenever a nonartifact permanent you control enters, you may return another permanent you control that shares a permanent type with it to its owner's hand.";
const FOX: &str =
    "Name:Test Mist Fox\nManaCost:0\nTypes:Creature Fox\nPT:2/2\nK:Shroud\nOracle:Text.";
const HARE: &str =
    "Name:Test Mist Hare\nManaCost:0\nTypes:Enchantment Creature Rabbit\nPT:1/1\nOracle:Text.";
const ROCK: &str =
    "Name:Test Mist Rock\nManaCost:0\nTypes:Artifact Creature Golem\nPT:2/2\nOracle:Text.";
const RAIN: &str = "Name:Test Mist Rain\nManaCost:0\nTypes:Enchantment\nOracle:Text.";
const KILL: &str = "Name:Test Mist Break\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const TAKE: &str = "Name:Test Mist Theft\nManaCost:0\nTypes:Instant\nA:SP$ GainControl | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const SHAPE: &str = "Name:Test Mist Form\nManaCost:0\nTypes:Instant\nA:SP$ Animate | ValidTgts$ Permanent | Types$ Artifact | SpellDescription$ Text.\nOracle:Text.";
fn board() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[RELIC, FOX, HARE, ROCK, RAIN, KILL, TAKE, SHAPE], &[]),
        1071,
    );
    sc.turn(A, Step::PostcombatMain);
    for p in [A, B] {
        sc.library(p, "Island", 8);
    }
    sc.card(A, Battlefield, "Test Mist Relic");
    sc.cards(
        A,
        Hand,
        &[
            "Test Mist Hare",
            "Test Mist Rock",
            "Test Mist Theft",
            "Test Mist Form",
        ],
    );
    sc.cards(B, Hand, &["Test Mist Break", "Test Mist Theft"]);
    sc
}
#[test]
fn choose_at_resolution_with_last_known_types_and_no_targets() {
    for answer in [None, Some("Test Mist Break"), Some("Test Mist Theft")] {
        let mut sc = board();
        let fox = sc.card(A, Battlefield, "Test Mist Fox");
        let rain = sc.card(A, Battlefield, "Test Mist Rain");
        sc.card(B, Battlefield, "Test Mist Fox");
        sc.card(A, Battlefield, "Plains");
        let mut s = Script::new(sc.build());
        let relic = s.find(A, Battlefield, "Test Mist Relic").unwrap();
        let text = rules_text(s.st.card_def(relic)).join(" ");
        assert!(
            text.contains("another permanent you control that shares a permanent type"),
            "{text}"
        );
        s.cast("Test Mist Hare").pass_all();
        let entrant = s.find(A, Battlefield, "Test Mist Hare").unwrap();
        if let Some(name) = answer {
            s.pass().cast(name).target_object(entrant).pass_all();
        }
        s.pass_all();
        assert_eq!((s.kind(), s.who()), (ChoiceKind::ChooseCards, A));
        assert!(player_view(&s.st, B).decision.is_none());
        assert!(matches!(
            s.decision().prim,
            Primitive::PickN { min: 0, max: 1 }
        ));
        assert_eq!(
            s.options(),
            [fox, rain].map(|card| OptionDesc::Card { card })
        );
        let mut g = Script::new(load_json(&save_json(&s.st)).unwrap());
        g.respond(Response::Pick(vec![0]));
        assert!(g.find(A, Hand, "Test Mist Fox").is_some());
        s.respond(Response::Pick(vec![]));
        assert!(s.st.still_there(fox) && s.st.still_there(rain));
    }
}
#[test]
fn new_types_can_match_the_source_and_borrowed_cards_go_to_their_owners() {
    let mut sc = board();
    let rock = sc.card(B, Battlefield, "Test Mist Rock");
    let mut s = Script::new(sc.build());
    let relic = s.find(A, Battlefield, "Test Mist Relic").unwrap();
    s.cast("Test Mist Theft").target_object(rock).pass_all();
    s.cast("Test Mist Hare").pass_all();
    let hare = s.find(A, Battlefield, "Test Mist Hare").unwrap();
    s.cast("Test Mist Form")
        .target_object(hare)
        .pass_all()
        .pass_all();
    assert_eq!(
        s.options(),
        [relic, rock].map(|card| OptionDesc::Card { card })
    );
    s.respond(Response::Pick(vec![1]));
    assert!(s.find(B, Hand, "Test Mist Rock").is_some());
}
#[test]
fn artifact_entry_and_no_other_matching_permanent_do_nothing() {
    let mut s = Script::new(board().build());
    s.cast("Test Mist Hare").pass_all().pass_all();
    assert_eq!(s.kind(), ChoiceKind::Priority);
    assert!(s.st.stack.is_empty());
    s.cast("Test Mist Rock").pass_all();
    assert!(s.st.stack.is_empty());
}
#[test]
fn reject_unknown_players_groups_and_different_destinations() {
    for bad in [
        RELIC.replace("Permanent.YouCtrl", "Permanent.OppCtrl"),
        RELIC.replace("Optional$ You", "Optional$ Opponent"),
        RELIC.replace("ChangeNum$ 1", "ChangeNum$ 2"),
        RELIC.replace("Destination$ Hand", "Destination$ Library"),
        RELIC.replace("Hidden$ True", "Hidden$ True | Mandatory$ True"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
