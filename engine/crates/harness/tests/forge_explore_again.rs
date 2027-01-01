//! D-2305. CR 614.5, 616.1, 701.44. See docs/rules-notes/d2305-explore-again.md.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, PlayerId, Response, testing::Scenario, turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const MAP: &str = "Test Fog Atlas";
const TRACK: &str = "Name:Test Fog Atlas
ManaCost:2
Types:Artifact
R:Event$ Explore | ActiveZones$ Battlefield | ValidExplorer$ Creature.YouCtrl | ReplaceWith$ Again | Description$ Text.
SVar:Again:DB$ Explore | Defined$ ReplacedCard | Num$ 2
Oracle:Text.";
const WALK: &str = "Test Fog Trek";
const HIKER: &str = "Test Fog Hiker";
const SCOUT: &str = "Name:Test Fog Hiker\nManaCost:0\nTypes:Creature Human Scout\nPT:1/2\nOracle:";
fn scene(body: &str) -> Scenario {
    let spell = format!(
        "Name:{WALK}\nManaCost:0\nTypes:Instant\nA:SP$ Explore | {body} | SpellDescription$ Text.\nOracle:Text."
    );
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(&[TRACK, SCOUT, &spell], &[]),
        2305,
    );
    sc.turn(A, Step::PrecombatMain);
    sc.card(A, Hand, WALK);
    sc
}
fn explored(s: &Script) -> Vec<ObjectId> {
    s.events
        .iter()
        .filter_map(|e| match e {
            Event::Explored { object, .. } => Some(*object),
            _ => None,
        })
        .collect()
}
#[test]
fn each_replacement_applies_once_per_branch_to_the_explorers_controller() {
    for (copies, originals) in [(0, 1), (1, 1), (2, 1), (1, 2), (2, 2)] {
        let mut sc = scene(if originals == 1 {
            "ValidTgts$ Creature"
        } else {
            "ValidTgts$ Creature | Num$ 2"
        });
        let id = sc.card(B, Battlefield, HIKER);
        let own = sc.card(A, Battlefield, MAP);
        for _ in 0..copies {
            sc.card(B, Battlefield, MAP);
        }
        sc.library(B, "Forest", 9);
        let mut s = Script::new(sc.build());
        assert!(
            rules_text(s.st.card_def(own))
                .join(" ")
                .contains("explores twice")
        );
        s.cast(WALK).target_object(id).pass_all();
        let expected = originals << copies;
        assert_eq!(explored(&s), vec![id; expected]);
        assert_eq!(s.st.zones.hands[B.index()].len(), expected);
    }
}
#[test]
fn decisions_finish_in_sequence_across_save_and_reload() {
    let mut sc = scene("ValidTgts$ Creature");
    let id = sc.card(B, Battlefield, HIKER);
    sc.card(B, Battlefield, MAP);
    sc.cards(B, Library, &["Forest", HIKER]);
    let mut s = Script::new(sc.build());
    s.cast(WALK).target_object(id).pass_all();
    assert_eq!((s.kind(), s.who()), (ChoiceKind::ExploreGraveyard, B));
    assert!(explored(&s).is_empty());
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.respond(Response::Pick(vec![0]));
        assert_eq!(explored(g), [id, id]);
        assert_eq!(g.st.object(id).counters_of(CounterKind::PlusOne), 1);
        assert!(g.find(B, Hand, "Forest").is_some());
        assert!(g.find(B, Graveyard, HIKER).is_some());
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
#[test]
fn complete_both_explorations_before_selecting_the_next_creature() {
    let mut sc = scene("Defined$ Valid Creature.Human");
    let ids = sc.cards(A, Battlefield, &[HIKER; 3]);
    sc.card(A, Battlefield, MAP);
    let other = sc.card(B, Battlefield, HIKER);
    let mut s = Script::new(sc.build());
    s.cast(WALK).pass_all();
    assert_eq!(s.kind(), ChoiceKind::ExploreOrder);
    s.respond(Response::Pick(vec![1]));
    assert_eq!(explored(&s), [ids[1], ids[1]]);
    assert_eq!(s.kind(), ChoiceKind::ExploreOrder);
    s.respond(Response::Pick(vec![1]));
    assert_eq!(
        explored(&s),
        [ids[1], ids[1], ids[2], ids[2], ids[0], ids[0], other]
    );
}
#[test]
fn reject_different_replacements() {
    for bad in [
        TRACK.replace("ReplacedCard", "Self"),
        TRACK.replace("Num$ 2", "Num$ 3"),
        TRACK.replace("Battlefield", "Graveyard"),
        TRACK.replace("Creature.YouCtrl", "Creature"),
        TRACK.replace("Num$ 2", "Num$ 2 | Optional$ True"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
