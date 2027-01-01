//! D-1213. See docs/rules-notes/d1213-exile-mixed-targets.md.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, Primitive, Response, stack::Target,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const NAME: &str = "Test Frost Collector";
const WOLF: &str = "Test Snow Pup";
const KILL: &str = "Test Summer Heat";
const HOST: &str = "Name:Test Frost Collector\nManaCost:0\nTypes:Creature Fox\nPT:2/3\n\
 T:Mode$ ChangesZone | ValidCard$ Card.Self | Origin$ Any | Destination$ Battlefield | OptionalDecider$ You | Execute$ Freeze | TriggerDescription$ Text.\n\
 SVar:Freeze:DB$ ChangeZone | ValidTgts$ Creature.Other | Origin$ Battlefield,Graveyard | Destination$ Exile | TargetMin$ 0 | TargetMax$ 3 | RememberChanged$ True\n\
 T:Mode$ ChangesZone | ValidCard$ Card.Self | Origin$ Battlefield | Destination$ Any | Execute$ Thaw | TriggerDescription$ Text.\n\
 SVar:Thaw:DB$ ChangeZone | Origin$ Exile | Destination$ Hand | Defined$ Remembered | SubAbility$ Clear\n\
 SVar:Clear:DB$ Cleanup | ClearRemembered$ True\nOracle:Text.";
const PUP: &str = "Name:Test Snow Pup\nManaCost:1\nTypes:Creature Wolf\nPT:1/1\nOracle:";
const FIRE: &str = "Name:Test Summer Heat\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature\nOracle:Text.";
const HIDDEN: &str =
    "Name:Test Hidden Pup\nManaCost:2\nTypes:Creature Wolf\nPT:2/2\nK:Hexproof\nOracle:Hexproof";

fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[HOST, PUP, FIRE, HIDDEN], &[]),
        1213,
    );
    for p in [A, B, C] {
        sc.library(p, "Island", 8);
    }
    sc.turn(A, Step::PrecombatMain);
    sc.cards(A, Hand, &[NAME, KILL, KILL]);
    sc
}

#[test]
fn cr_115_3_one_group_of_mixed_targets_and_one_choice() {
    for take in [false, true] {
        let mut sc = scene();
        let one = sc.card(B, Battlefield, WOLF);
        let two = sc.card(A, Graveyard, WOLF);
        let three = sc.card(C, Graveyard, "Test Hidden Pup");
        sc.card(C, Battlefield, "Test Hidden Pup");
        sc.card(B, Graveyard, "Forest");
        sc.card(A, Exile, WOLF);
        let mut s = Script::new(sc.build());
        let text = rules_text(s.st.card_def(s.find(A, Hand, NAME).unwrap())).join(" ");
        assert!(
            text.contains("other target creatures")
                && text.contains("creature cards from graveyards")
                && text.contains("owners' hands"),
            "{text}"
        );
        s.cast(NAME).pass_all();
        assert_eq!(s.decision().prim, Primitive::PickN { min: 0, max: 1 });
        assert_eq!(s.options().len(), 3);
        s.target_object(three);
        assert!(!s.options().contains(&OptionDesc::Target {
            target: Target::Object(three)
        }));
        s.target_object(one).target_object(two).pass_all();
        s.pick("one optional exile", |_, o| {
            *o == if take {
                OptionDesc::Accept
            } else {
                OptionDesc::Decline
            }
        });
        assert_eq!(s.st.zones.exile.len(), if take { 4 } else { 1 });
        s.cast(KILL).target(NAME).pass_all();
        s.st = load_json(&save_json(&s.st)).unwrap();
        s.pass_all();
        assert_eq!(s.st.zones.exile.len(), 1);
        assert!(s.find(A, Exile, WOLF).is_some());
        for (owner, name) in [(B, WOLF), (A, WOLF), (C, "Test Hidden Pup")] {
            assert_eq!(s.find(owner, Hand, name).is_some(), take);
        }
    }
}

#[test]
fn cr_400_7_a_chosen_creature_dies_but_its_card_is_a_different_object() {
    let mut sc = scene();
    let live = sc.card(B, Battlefield, WOLF);
    let dead = sc.card(C, Graveyard, WOLF);
    sc.card(A, Graveyard, WOLF);
    let mut s = Script::new(sc.build());
    s.cast(NAME)
        .pass_all()
        .target_object(live)
        .target_object(dead)
        .respond(Response::Pick(vec![]))
        .cast(KILL)
        .target_object(live)
        .pass_all()
        .pass_all()
        .pick("exile", |_, o| *o == OptionDesc::Accept);
    assert_eq!(s.st.zones.exile.len(), 1);
    assert!(s.find(B, Graveyard, WOLF).is_some());
    s.cast(KILL).target(NAME).pass_all().pass_all();
    assert!(s.find(C, Hand, WOLF).is_some());
    assert!(s.find(A, Graveyard, WOLF).is_some());
}

#[test]
fn cr_113_7a_the_departure_can_resolve_first() {
    let mut sc = scene();
    let live = sc.card(B, Battlefield, WOLF);
    let dead = sc.card(C, Graveyard, WOLF);
    sc.card(A, Graveyard, WOLF);
    let mut s = Script::new(sc.build());
    s.cast(NAME)
        .pass_all()
        .target_object(live)
        .target_object(dead)
        .respond(Response::Pick(vec![]))
        .cast(KILL)
        .target(NAME)
        .pass_all()
        .pass_all()
        .pass_all()
        .pick("exile", |_, o| *o == OptionDesc::Accept);
    assert!(s.st.stack.is_empty());
    assert_eq!(s.st.zones.exile.len(), 2);
}

#[test]
fn cr_608_2b_all_targets_illegal_and_none_chosen() {
    for none in [false, true] {
        let mut sc = scene();
        let live = sc.card(B, Battlefield, WOLF);
        sc.card(C, Graveyard, WOLF);
        let mut s = Script::new(sc.build());
        s.cast(NAME).pass_all();
        if !none {
            s.target_object(live);
        }
        s.respond(Response::Pick(vec![]));
        if !none {
            s.cast(KILL).target_object(live).pass_all();
        }
        s.pass_all();
        if none && s.kind() != ChoiceKind::Priority {
            s.pick("skip", |_, o| *o == OptionDesc::Decline);
        }
        assert_eq!(s.kind(), ChoiceKind::Priority);
        assert!(s.st.zones.exile.is_empty());
    }
}

#[test]
fn reject_unverified_targets_cleanup_and_departure() {
    for bad in [
        HOST.replace("Creature.Other", "Creature.YouCtrl"),
        HOST.replace("Battlefield,Graveyard", "Battlefield,Exile"),
        HOST.replace("TargetMax$ 3", "TargetMax$ X"),
        HOST.replace("Destination$ Hand", "Destination$ Graveyard"),
        HOST.replace("ClearRemembered$ True", "ClearRemembered$ False"),
        HOST.replace("Defined$ Remembered", "Defined$ Targeted"),
        HOST.replace(
            "RememberChanged$ True",
            "RememberChanged$ True | Tapped$ True",
        ),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
