//! D-2481. CR 603.3d, 608.2b, 701.14b, 704.4, 614.1a, 514.2.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    Event, GameConfig, ObjectId, PlayerId, Primitive, Response, testing::Scenario, turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Hungry Hunter";
const HUNTER:&str="Name:Test Hungry Hunter
ManaCost:X 1
Types:Creature Beast
PT:1/3
K:Ravenous
T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ Bite | TriggerDescription$ Text.
SVar:Bite:DB$ Fight | Defined$ TriggeredCardLKICopy | ValidTgts$ Creature.OppCtrl | TargetMin$ 0 | TargetMax$ 1 | ReplaceDyingDefined$ Targeted
SVar:X:Count$xPaid
Oracle:Ravenous";
const NAME_B: &str = "Test Moss Bird";
const BIRD: &str = "Name:Test Moss Bird\nManaCost:2\nTypes:Creature Bird\nPT:1/2\nOracle:";
const KILL: &str = "Name:Test Moss Cutter\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
fn scene(x: u32) -> (Script, ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[HUNTER, BIRD, KILL], &[]),
        2481,
    );
    sc.turn(A, Step::PostcombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    sc.cards(A, Battlefield, &["Forest"; 4]);
    sc.cards(A, Hand, &[NAME, "Test Moss Cutter", "Test Moss Cutter"]);
    let bird = sc.card(B, Battlefield, NAME_B);
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(s.find(A, Hand, NAME).unwrap())).join(" ");
    assert!(text.contains("fight") && text.contains("exile"), "{text}");
    s.cast(NAME).x(x).pay().pass_all();
    assert_eq!(s.decision().prim, Primitive::PickN { min: 0, max: 1 });
    (s, bird)
}
#[test]
fn the_retained_target_dies_to_lethal_damage_only_after_the_replacement_exists() {
    let (mut s, bird) = scene(1);
    s.target_object(bird);
    let mut copy = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut copy] {
        g.pass_all();
        assert!(g.find(B, Exile, NAME_B).is_some());
        let hunter = g.find(A, Battlefield, NAME).unwrap();
        assert_eq!(g.st.object(hunter).counters_of(CounterKind::PlusOne), 1);
        assert_eq!(g.st.object(hunter).damage_marked, 1);
    }
    assert_eq!(s.st.state_hash(), copy.st.state_hash());
}
#[test]
fn skipping_the_target_or_losing_it_to_a_response_leaves_no_replacement() {
    for skip in [false, true] {
        let (mut s, bird) = scene(1);
        if skip {
            s.respond(Response::Pick(vec![])).pass_all();
        } else {
            s.target_object(bird);
        }
        s.cast("Test Moss Cutter")
            .target_object(bird)
            .pay()
            .pass_all();
        if !skip {
            s.pass_all();
        }
        assert!(s.find(B, Graveyard, NAME_B).is_some());
        assert_eq!(s.count(|e| matches!(e, Event::DamageDealt { .. })), 0);
        assert!(s.st.lasting.is_empty());
    }
}
#[test]
fn removing_the_first_fighter_prevents_damage_but_not_the_target_replacement() {
    let (mut s, bird) = scene(1);
    s.target_object(bird);
    s.cast("Test Moss Cutter")
        .target(NAME)
        .pay()
        .pass_all()
        .pass_all();
    assert_eq!(s.count(|e| matches!(e, Event::DamageDealt { .. })), 0);
    s.cast("Test Moss Cutter")
        .target_object(bird)
        .pay()
        .pass_all();
    assert!(s.find(B, Exile, NAME_B).is_some());
}
#[test]
fn later_destruction_respects_the_replacement_only_through_this_turn() {
    for later in [false, true] {
        let (mut s, bird) = scene(0);
        s.target_object(bird).pass_all();
        assert_eq!(s.st.object(bird).damage_marked, 1);
        if later {
            s.pass_all().pass_all();
            assert_eq!(s.st.turn.active, B);
            s.pass();
        }
        s.cast("Test Moss Cutter")
            .target_object(bird)
            .pay()
            .pass_all();
        assert!(
            s.find(B, if later { Graveyard } else { Exile }, NAME_B)
                .is_some()
        );
    }
}
#[test]
fn different_scope_optional_resolution_or_several_targets_stay_blocked() {
    for (from, to) in [
        ("TargetMax$ 1", "TargetMax$ 2"),
        (
            "Defined$ TriggeredCardLKICopy",
            "Defined$ TriggeredCardLKICopy | Optional$ True",
        ),
        ("ReplaceDyingDefined$ Targeted", "ReplaceDyingDefined$ Self"),
        ("Creature.OppCtrl", "Artifact.OppCtrl"),
    ] {
        assert!(
            !forge_test_blockers(&HUNTER.replace(from, to)).is_empty(),
            "{from}"
        );
    }
}
