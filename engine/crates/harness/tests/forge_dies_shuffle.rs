//! D-2276. See docs/rules-notes/d2276-dies-shuffle.md.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, Response, player_view, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const DIVER:&str="Name:Test Reef Diver
ManaCost:1 U
Types:Creature Otter
PT:2/2
T:Mode$ ChangesZone | Origin$ Battlefield | Destination$ Graveyard | ValidCard$ Card.Self | Execute$ Dive | TriggerDescription$ Text.
SVar:Dive:DB$ ChangeZone | Destination$ Library | Shuffle$ True | Defined$ TriggeredNewCardLKICopy | SubAbility$ Survey
SVar:Survey:DB$ Scry | ScryNum$ 2
Oracle:Text.";
const MOUSE: &str =
    "Name:Test Reef Mouse\nManaCost:2\nTypes:Creature Mouse\nPT:1/1\nK:Mutate:1\nOracle:Text.";
const KILL: &str = "Name:Test Reef Collapse\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const PULL: &str = "Name:Test Reef Departure\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Graveyard | Destination$ Exile | ValidTgts$ Card | SpellDescription$ Text.\nOracle:Text.";
const TAKE: &str = "Name:Test Reef Capture\nManaCost:0\nTypes:Instant\nA:SP$ GainControl | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";

fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(&[DIVER, MOUSE, KILL, PULL, TAKE], &[]),
        2276,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    sc.cards(
        A,
        Hand,
        &[
            "Test Reef Collapse",
            "Test Reef Departure",
            "Test Reef Capture",
        ],
    );
    sc
}

#[test]
fn a_missing_card_still_leaves_the_owners_shuffle_and_controllers_scry() {
    for remove in [false, true] {
        let mut sc = scene();
        let diver = sc.card(B, Battlefield, "Test Reef Diver");
        let mut s = Script::new(sc.build());
        let text = rules_text(s.st.card_def(diver)).join(" ");
        assert!(
            text.contains("shuffle") && text.contains("scry 2"),
            "{text}"
        );
        s.cast("Test Reef Capture")
            .target_object(diver)
            .pass_all()
            .cast("Test Reef Collapse")
            .target_object(diver)
            .pass_all();
        let card = s.find(B, Graveyard, "Test Reef Diver").unwrap();
        if remove {
            s.cast("Test Reef Departure").target_object(card).pass_all();
        }
        s.pass_all();
        assert!(
            s.find(B, if remove { Exile } else { Library }, "Test Reef Diver")
                .is_some()
        );
        assert_eq!(s.count(|e| matches!(e, Event::Shuffled { player: B })), 1);
        assert_eq!(s.count(|e| matches!(e, Event::Shuffled { player: A })), 0);
        assert_eq!((s.kind(), s.who()), (ChoiceKind::ScryBottom, A));
        assert_eq!(player_view(&s.st, A).revealed.len(), 2);
        assert!(player_view(&s.st, B).revealed.is_empty());
        let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut replay] {
            g.respond(Response::Pick(vec![1]));
            assert!(g.st.stack.is_empty());
        }
        assert_eq!(s.st.state_hash(), replay.st.state_hash());
    }
}

#[test]
fn shuffle_the_remaining_components_of_one_death_once() {
    for remove in [false, true] {
        let mut sc = scene();
        let diver = sc.card(A, Battlefield, "Test Reef Diver");
        sc.card(A, Battlefield, "Forest");
        sc.card(A, Hand, "Test Reef Mouse");
        let mut s = Script::new(sc.build());
        s.cast_with("Test Reef Mouse")
            .target_object(diver)
            .pay()
            .pass_all()
            .pick("below", |_, o| *o == OptionDesc::Mutate { above: false })
            .cast("Test Reef Collapse")
            .target_object(diver)
            .pass_all();
        assert!(matches!(
            s.kind(),
            ChoiceKind::OrderMeld {
                zone: Graveyard,
                ..
            }
        ));
        s.respond(Response::Order(vec![0, 1]));
        if remove {
            let card = s.find(A, Graveyard, "Test Reef Diver").unwrap();
            s.cast("Test Reef Departure").target_object(card).pass_all();
        }
        s.pass_all();
        assert!(
            s.find(A, if remove { Exile } else { Library }, "Test Reef Diver")
                .is_some()
        );
        assert!(s.find(A, Library, "Test Reef Mouse").is_some());
        assert_eq!(s.count(|e| matches!(e, Event::Shuffled { player: A })), 1);
        assert_eq!((s.kind(), s.who()), (ChoiceKind::ScryBottom, A));
    }
}

#[test]
fn omitted_zone_requires_the_matching_shuffle_and_self_death() {
    for invalid in [
        DIVER.replace("Card.Self", "Creature.YouCtrl"),
        DIVER.replace("Destination$ Graveyard", "Destination$ Exile"),
        DIVER.replace("Shuffle$ True | ", ""),
        DIVER.replace(
            "Destination$ Library",
            "Origin$ Exile | Destination$ Library",
        ),
    ] {
        assert!(!forge_test_blockers(&invalid).is_empty(), "{invalid}");
    }
}
