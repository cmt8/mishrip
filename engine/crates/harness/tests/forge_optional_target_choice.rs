//! D-1120. The controller makes one choice after announcing a target.
use card_model::{CounterKind as C, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, Response, stack::Target,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const SHIP: &str = "Name:Test Mirror Ship\nManaCost:0\nTypes:Artifact Spacecraft\nPT:3/6\nK:Station:6\n\
 S:Mode$ Continuous | AffectedDefined$ Self | Affected$ Card.counters_GE2_CHARGE | AddTrigger$ Call | Description$ STATION 2+ Text.\n\
 SVar:Call:Mode$ Phase | Phase$ BeginCombat | ValidPlayer$ You | Execute$ Pitch | TriggerZones$ Battlefield | TriggerDescription$ Text.\n\
 SVar:Pitch:DB$ GenericChoice | ValidTgts$ Artifact.Other | TargetMin$ 0 | TargetMax$ 1 | Choices$ Tune,Raise | ConditionDefined$ Targeted | ConditionPresent$ Card | Defined$ You\n\
 SVar:Tune:DB$ PutCounter | Defined$ Targeted | CounterType$ CHARGE | CounterNum$ 3 | SpellDescription$ Text.\n\
 SVar:Raise:DB$ PutCounter | Defined$ Targeted | CounterType$ P1P1 | CounterNum$ 1 | SpellDescription$ Text.\n\
 S:Mode$ Continuous | AffectedDefined$ Self | Affected$ Card.counters_GE6_CHARGE | AddType$ Creature | AddKeyword$ Flying | AddStaticAbility$ Signal | Description$ STATION 6+ Flying,,,Text.\n\
 SVar:Signal:Mode$ Continuous | Affected$ Artifact.YouCtrl+Other | AddKeyword$ Hexproof & Indestructible | Description$ Text.\nOracle:Station";
const BOT: &str =
    "Name:Test Mirror Guard\nManaCost:0\nTypes:Artifact Creature Construct\nPT:1/2\nOracle:";
const STOP: &str = "Name:Test Mirror Hush\nManaCost:0\nTypes:Enchantment\n\
 S:Mode$ CantPutCounter | ValidCard$ Creature.OppCtrl | CounterType$ P1P1 | Description$ Text.\nOracle:Text.";
const BLOCK: &str = "Name:Test Mirror Seal\nManaCost:0\nTypes:Enchantment\n\
 S:Mode$ CantPutCounter | ValidCard$ Creature | Description$ Text.\nOracle:Text.";
const LIFT: &str = "Name:Test Mirror Lift\nManaCost:0\nTypes:Instant\n\
 A:SP$ ChangeZone | Origin$ Battlefield | Destination$ Hand | ValidTgts$ Permanent | SpellDescription$ Text.\nOracle:Text.";
fn game(charges: u32, lock: Option<&str>) -> (Script, ObjectId, ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[SHIP, BOT, STOP, BLOCK, LIFT], &[]),
        1120,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 5);
    }
    let ship = sc.card(A, Battlefield, "Test Mirror Ship");
    sc.counters(ship, C::CHARGE, charges);
    let bot = sc.card(B, Battlefield, "Test Mirror Guard");
    if let Some(name) = lock {
        sc.card(A, Battlefield, name);
    }
    sc.card(B, Hand, "Test Mirror Lift");
    let mut s = Script::new(sc.build());
    s.pass_all();
    (s, ship, bot)
}
#[test]
fn controller_selects_a_target_then_chooses_counters_on_resolution() {
    for index in [0, 1] {
        let (mut s, ship, bot) = game(2, None);
        let text = rules_text(s.st.card_def(ship)).join(" ");
        assert!(text.contains("your choice of three charge counters or a +1/+1 counter on up to one other target artifact"),"{text}");
        assert_eq!(s.kind(), ChoiceKind::ChooseTargets { slot: 0 });
        assert!(!s.has(|_, o| *o
            == OptionDesc::Target {
                target: Target::Object(ship)
            }));
        s.target_object(bot);
        assert_eq!(s.kind(), ChoiceKind::Priority);
        s.pass_all();
        assert!(matches!(s.kind(), ChoiceKind::ChooseOne { .. }));
        assert_eq!(s.who(), A);
        assert_eq!(s.options().len(), 2);
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut saved] {
            g.pick(
                "instruction",
                |_, o| matches!(o,OptionDesc::Instruction{index:i,..} if *i==index),
            );
            assert_eq!(
                g.st.object(bot).counters_of(C::CHARGE),
                if index == 0 { 3 } else { 0 }
            );
            assert_eq!(
                g.st.object(bot).counters_of(C::PlusOne),
                u32::from(index == 1)
            );
        }
        assert_eq!(saved.st.state_hash(), s.st.state_hash());
    }
}
#[test]
fn no_trigger_below_the_threshold_and_no_question_with_no_target() {
    let (s, _, _) = game(1, None);
    assert_eq!(s.kind(), ChoiceKind::Priority);
    assert!(s.st.stack.is_empty());
    let (mut s, _, bot) = game(2, None);
    s.respond(Response::Pick(vec![]));
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all();
    assert!(s.st.stack.is_empty());
    assert!(s.st.object(bot).counters.is_empty());
}
#[test]
fn sole_illegal_target_prevents_the_question() {
    let (mut s, _, bot) = game(2, None);
    s.target_object(bot)
        .pass()
        .cast("Test Mirror Lift")
        .target_object(bot)
        .pass_all()
        .pass_all();
    assert_eq!(s.kind(), ChoiceKind::Priority);
    assert!(s.st.stack.is_empty());
    assert!(!s.st.objects.contains_key(&bot));
}
#[test]
fn prohibited_counter_placements_cannot_be_chosen() {
    let (mut s, _, bot) = game(2, Some("Test Mirror Hush"));
    s.target_object(bot).pass_all();
    assert!(matches!(
        s.options(),
        [OptionDesc::Instruction { index: 0, .. }]
    ));
    s.respond(Response::Pick(vec![0]));
    assert_eq!(s.st.object(bot).counters_of(C::CHARGE), 3);
    let (mut s, _, bot) = game(2, Some("Test Mirror Seal"));
    s.target_object(bot).pass_all();
    assert!(s.st.stack.is_empty());
    assert!(s.st.object(bot).counters.is_empty());
}
#[test]
fn ambiguous_chooser_count_and_shared_target_stay_blocked() {
    for invalid in [
        SHIP.replace("TargetMax$ 1", "TargetMax$ 2"),
        SHIP.replace(
            "ConditionPresent$ Card | Defined$ You",
            "ConditionPresent$ Card | Defined$ Opponent",
        ),
        SHIP.replace("ConditionDefined$ Targeted", "ConditionDefined$ Self"),
        SHIP.replace("ValidTgts$ Artifact.Other", "ValidTgts$ Player"),
    ] {
        assert!(!forge_test_blockers(&invalid).is_empty(), "{invalid}");
    }
}
