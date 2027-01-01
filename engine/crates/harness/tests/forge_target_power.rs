//! D-1778. A whole group of graveyard creatures shares one signed limit.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, Primitive, Response, layers::chars,
    stack::Target, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const SOURCE: &str = "Name:Test Willow Stag\nManaCost:4\nTypes:Creature Elk\nPT:3/3\nK:Mutate:1\n\
T:Mode$ Mutates | ValidCard$ Card.Self | Execute$ Grow | TriggerDescription$ Text.\n\
SVar:Grow:DB$ ChangeZone | Origin$ Graveyard | Destination$ Battlefield | TargetMin$ 0 | TargetMax$ All | ValidTgts$ Creature.YouOwn | MaxTotalTargetPower$ 3 | TgtPrompt$ Select creatures\n\
SVar:All:Count$ValidGraveyard Creature.YouOwn\nOracle:Text.";
const REMOVE: &str = "Name:Test Pale Air\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Graveyard | Destination$ Exile | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const KILL: &str = "Name:Test Dark Air\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const MIRROR: &str = "Name:Test Willow Echo\nManaCost:2\nTypes:Artifact\nA:AB$ CopySpellAbility | Cost$ T | TargetType$ Triggered.YouCtrl | ValidTgts$ Card,Emblem | MayChooseTarget$ True\nOracle:Copy target triggered ability you control. You may choose new targets for the copy.";
const HOST: &str =
    "Name:Test Marsh Crow\nManaCost:0\nTypes:Creature Bird\nPT:1/1\nK:Flash\nOracle:Flash";
const STAR: &str = "Name:Test Marsh Tree\nManaCost:4\nTypes:Creature Treefolk\nPT:*/*\nS:Mode$ Continuous | CharacteristicDefining$ True | SetPower$ N | SetToughness$ N | Description$ Text.\nSVar:N:Count$Valid Creature.YouCtrl\nOracle:Text.";
const NAMES: [&str; 6] = [
    "Test Tiny Ram",
    "Test Slow Ram",
    "Test Small Ram",
    "Test Large Ram",
    "Test Giant Ram",
    "Test Huge Ram",
];
fn setup(extra: bool) -> (Script, [ObjectId; 6], ObjectId) {
    let rams: Vec<_> = NAMES
        .iter()
        .zip([-2, 0, 1, 3, 5, 6])
        .map(|(name, n)| {
            format!("Name:{name}\nManaCost:4\nTypes:Creature Sheep\nPT:{n}/2\nOracle:")
        })
        .collect();
    let mut cards = vec![SOURCE, REMOVE, MIRROR, HOST, STAR, KILL];
    cards.extend(rams.iter().map(String::as_str));
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&cards, &[]),
        1778,
    );
    sc.turn(A, Step::PrecombatMain);
    sc.library(A, "Forest", 8);
    sc.library(B, "Forest", 8);
    sc.cards(
        A,
        Hand,
        &[
            "Test Willow Stag",
            "Test Pale Air",
            "Test Dark Air",
            "Test Marsh Crow",
        ],
    );
    sc.cards(A, Battlefield, &["Forest", "Test Willow Echo"]);
    let host = sc.card(A, Battlefield, "Test Marsh Crow");
    if extra {
        sc.card(A, Battlefield, NAMES[1]);
    }
    sc.card(B, Graveyard, NAMES[0]);
    sc.card(A, Graveyard, "Forest");
    let ids = NAMES.map(|n| sc.card(A, Graveyard, n));
    let tree = sc.card(A, Graveyard, "Test Marsh Tree");
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(s.find(A, Hand, "Test Willow Stag").unwrap())).join(" ");
    assert!(
        text.contains("any number of target creature cards with total power 3 or less"),
        "{text}"
    );
    s.cast_with("Test Willow Stag")
        .target_object(host)
        .pay()
        .pass_all()
        .pick("under", |_, o| *o == OptionDesc::Mutate { above: false });
    assert!(matches!(s.kind(), ChoiceKind::ChooseTargets { .. }));
    (s, ids, tree)
}
fn offered(s: &Script, id: ObjectId) -> bool {
    s.options().contains(&OptionDesc::Target {
        target: Target::Object(id),
    })
}
fn finish(s: &mut Script) {
    if matches!(s.kind(), ChoiceKind::ChooseTargets { .. }) {
        s.respond(Response::Pick(vec![]));
    }
}
#[test]
fn cr_107_1b_allow_any_order_but_require_completion_under_the_limit() {
    for negative_first in [true, false] {
        let (mut s, [negative, zero, _, _, five, six], _) = setup(false);
        assert!(offered(&s, five) && !offered(&s, six));
        assert!(!offered(&s, s.find(B, Graveyard, NAMES[0]).unwrap()));
        assert!(!offered(&s, s.find(A, Graveyard, "Forest").unwrap()));
        if negative_first {
            s.target_object(negative).target_object(five);
        } else {
            s.target_object(five);
            assert_eq!(s.decision().prim, Primitive::PickN { min: 1, max: 1 });
            assert!(offered(&s, zero) && offered(&s, negative));
            s.st = load_json(&save_json(&s.st)).unwrap();
            s.target_object(negative);
        }
        assert_eq!(s.decision().prim, Primitive::PickN { min: 0, max: 1 });
        assert_eq!(s.options().len(), 1);
        s.target_object(zero);
        finish(&mut s);
        s.pass_all();
        for i in [0, 1, 4] {
            assert!(s.find(A, Battlefield, NAMES[i]).is_some());
        }
    }
}
#[test]
fn cr_608_2b_only_cards_still_present_contribute_to_the_sum() {
    for banish_negative in [true, false] {
        let (mut s, [negative, _, _, three, five, _], _) = setup(false);
        let first = if banish_negative { negative } else { three };
        let second = if banish_negative { five } else { negative };
        s.target_object(first).target_object(second);
        finish(&mut s);
        s.cast("Test Pale Air")
            .target_object(first)
            .pass_all()
            .pass_all();
        assert_eq!(s.find(A, Battlefield, NAMES[0]).is_some(), !banish_negative);
        assert!(s.find(A, Graveyard, NAMES[4]).is_some());
        assert!(s.find(A, Battlefield, NAMES[3]).is_none());
    }
}
#[test]
fn cr_604_3_power_changes_in_the_graveyard_affect_the_entire_group() {
    for growing in [false, true] {
        let (mut s, [_, _, one, ..], tree) = setup(true);
        assert_eq!(chars(&s.st, tree).power, Some(2));
        s.target_object(tree).target_object(one);
        finish(&mut s);
        if growing {
            s.cast("Test Marsh Crow");
        } else {
            s.cast("Test Dark Air").target(NAMES[1]);
        }
        s.pass_all();
        assert_eq!(chars(&s.st, tree).power, Some(if growing { 3 } else { 1 }));
        s.pass_all();
        for name in [NAMES[2], "Test Marsh Tree"] {
            assert_eq!(s.find(A, Battlefield, name).is_some(), !growing);
        }
    }
}
#[test]
fn cr_115_7d_copy_reserves_the_required_negative_target() {
    let (mut s, [negative, zero, _, three, five, six], _) = setup(false);
    s.target_object(three).target_object(zero);
    finish(&mut s);
    let trigger = s.st.stack[0].id;
    s.activate("Test Willow Echo")
        .target_object(trigger)
        .pass_all();
    assert!(offered(&s, five) && !offered(&s, six));
    s.target_object(five);
    if matches!(s.kind(), ChoiceKind::NewTarget { .. }) {
        assert!(offered(&s, negative) && !offered(&s, three) && !offered(&s, zero));
        s.target_object(negative);
    }
    assert_eq!(
        s.st.stack[1].targets[0],
        [Target::Object(five), Target::Object(negative)]
    );
    s.pass_all().pass_all();
    for i in [0, 1, 3, 4] {
        assert!(s.find(A, Battlefield, NAMES[i]).is_some());
    }
}
#[test]
fn choose_no_targets_and_reject_unsupported_cost_or_group_shapes() {
    let (mut s, _, _) = setup(false);
    finish(&mut s);
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all();
    assert!(NAMES.iter().all(|n| s.find(A, Graveyard, n).is_some()));
    for bad in [
        SOURCE.replace("TargetMin$ 0", "TargetMin$ 1"),
        SOURCE.replace("TargetMax$ All", "TargetMax$ 2"),
        SOURCE.replace("Power$ 3", "Power$ 3 | MaxTotalTargetCMC$ 1"),
        SOURCE.replace("Power$ 3", "Power$ All"),
        SOURCE.replace(
            "Count$ValidGraveyard Creature.YouOwn",
            "Count$ValidGraveyard Creature",
        ),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
