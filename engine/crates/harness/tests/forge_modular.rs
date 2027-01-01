//! D-247. See docs/rules-notes/d247-modular.md.
use card_model::CounterKind::PlusOne;
use engine_core::actions::{GameAction, execute};
use engine_core::stack::Target;
use engine_core::testing::Scenario;
use engine_core::turn::Step;
use engine_core::zones::Zone::{Battlefield, Hand};
use engine_core::{ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, Response};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const FRAME: &str = "Name:Test Graphite\nManaCost:0\nTypes:Artifact Creature Construct\nPT:0/0\nK:Modular:2\nOracle:Text.";
const CUT: &str = "Name:Test Thin Foil\nManaCost:0\nTypes:Instant\n\
    A:SP$ Destroy | ValidTgts$ Artifact | SpellDescription$ Text.\nOracle:Text.";
const CUB: &str = "Name:Test Metal Cub\nManaCost:0\nTypes:Artifact Creature Bear\nPT:1/1\nOracle:";
const BEAR: &str = "Name:Test Gold Cub\nManaCost:0\nTypes:Creature Bear\nPT:2/2\nOracle:";
const GLASS: &str = "Name:Test Spool\nManaCost:0\nTypes:Artifact\nOracle:";

fn scene(card: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[card, CUT, CUB, BEAR, GLASS], &[]),
        247,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 12);
    }
    sc.cards(A, Battlefield, &["Test Gold Cub", "Test Spool"]);
    sc.cards(
        A,
        Hand,
        &["Test Graphite", "Test Thin Foil", "Test Thin Foil"],
    );
    sc
}

fn cast(s: &mut Script) -> ObjectId {
    s.cast("Test Graphite").pay().pass_all();
    if s.kind() == ChoiceKind::ChooseReplacement {
        s.respond(Response::Pick(vec![0]));
    }
    s.find(A, Battlefield, "Test Graphite").unwrap()
}

fn transfer(s: &mut Script, accept: bool) {
    s.pass_all();
    assert_eq!(s.kind(), ChoiceKind::MayAbility);
    let choice = if accept {
        OptionDesc::Accept
    } else {
        OptionDesc::Decline
    };
    s.pick("transfer", |_, o| *o == choice);
}

#[test]
fn all_final_counters_can_go_to_either_players_artifact_creature() {
    for (to_opponent, accept) in [(false, true), (true, true), (true, false)] {
        let mut sc = scene(FRAME);
        let ours = sc.card(A, Battlefield, "Test Metal Cub");
        let theirs = sc.card(B, Battlefield, "Test Metal Cub");
        let mut s = Script::new(sc.build());
        let source = cast(&mut s);
        assert_eq!(s.st.object(source).counters_of(PlusOne), 2);
        execute(
            &mut s.st,
            GameAction::PutCounters {
                object: source,
                kind: PlusOne,
                n: 3,
            },
        );
        s.cast("Test Thin Foil")
            .target_object(source)
            .pay()
            .pass_all();
        assert!(matches!(s.kind(), ChoiceKind::ChooseTargets { .. }));
        assert_eq!(s.options().len(), 2);
        for id in [ours, theirs] {
            assert!(s.options().contains(&OptionDesc::Target {
                target: Target::Object(id)
            }));
        }
        let dest = if to_opponent { theirs } else { ours };
        s.target_object(dest);
        let saved = load_json(&save_json(&s.st)).unwrap();
        assert_eq!(saved.state_hash(), s.st.state_hash());
        let mut s = Script::new(saved);
        transfer(&mut s, accept);
        assert_eq!(
            s.st.object(dest).counters_of(PlusOne),
            if accept { 5 } else { 0 }
        );
        assert!(s.st.stack.is_empty());
    }
}

#[test]
fn no_choice_when_no_legal_artifact_creature_remains() {
    for remove_target in [false, true] {
        let mut sc = scene(FRAME);
        let target = remove_target.then(|| sc.card(A, Battlefield, "Test Metal Cub"));
        let mut s = Script::new(sc.build());
        let source = cast(&mut s);
        s.cast("Test Thin Foil")
            .target_object(source)
            .pay()
            .pass_all();
        if let Some(id) = target {
            s.target_object(id);
            s.cast("Test Thin Foil")
                .target_object(id)
                .pay()
                .pass_all()
                .pass_all();
        }
        assert!(s.st.stack.is_empty());
        assert_eq!(s.kind(), ChoiceKind::Priority);
    }
}

#[test]
fn both_instances_see_the_entire_total_even_on_a_noncreature_artifact() {
    let twice = FRAME.replace(
        "Artifact Creature Construct\nPT:0/0",
        "Artifact\nK:Modular:3",
    );
    let mut sc = scene(&twice);
    let target = sc.card(A, Battlefield, "Test Metal Cub");
    let mut s = Script::new(sc.build());
    let source = cast(&mut s);
    assert_eq!(s.st.object(source).counters_of(PlusOne), 5);
    s.cast("Test Thin Foil")
        .target_object(source)
        .pay()
        .pass_all();
    if s.kind() == ChoiceKind::OrderTriggers {
        s.respond(Response::Order(vec![0, 1]));
    }
    s.target_object(target).target_object(target);
    transfer(&mut s, true);
    transfer(&mut s, true);
    assert_eq!(s.st.object(target).counters_of(PlusOne), 10);
}

#[test]
fn reject_unimplemented_counts_and_extra_attributes() {
    for n in ["Sunburst", "-2", "X", "2:3", ""] {
        let card = FRAME.replace("Modular:2", &format!("Modular:{n}"));
        assert!(!forge_test_blockers(&card).is_empty(), "{card}");
    }
}
