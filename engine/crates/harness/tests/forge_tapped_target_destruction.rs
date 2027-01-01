//! D-2624. Both color triggers may target the same untapped creature.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, Response, layers::chars,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const HOST:&str="Name:Test Night Judge
ManaCost:2 W B
Types:Creature Spirit
PT:2/2
S:Mode$ Continuous | Affected$ Creature.White+Other+YouCtrl | AddPower$ 1 | AddToughness$ 1
S:Mode$ Continuous | Affected$ Creature.Black+Other+YouCtrl | AddPower$ 1 | AddToughness$ 1
T:Mode$ SpellCast | ValidCard$ Card.Black | ValidActivatingPlayer$ You | TriggerZones$ Battlefield | Execute$ Break | OptionalDecider$ You
T:Mode$ SpellCast | ValidCard$ Card.White | ValidActivatingPlayer$ You | TriggerZones$ Battlefield | Execute$ Still | OptionalDecider$ You
SVar:Still:DB$ Tap | ValidTgts$ Creature
SVar:Break:DB$ Destroy | ValidTgts$ Creature | ConditionDefined$ Targeted | ConditionPresent$ Creature.tapped
Oracle:Text.";
const FOX: &str = "Name:Test Evening Fox\nManaCost:1\nTypes:Creature Fox\nPT:2/3\nOracle:";
const SPELL: &str = "Name:Test Dusk Moth\nManaCost:W B\nTypes:Creature Insect\nPT:1/2\nOracle:";
const WAKE: &str = "Name:Test Twilight Awake\nManaCost:0\nTypes:Instant\nA:SP$ Untap | ValidTgts$ Creature\nOracle:Text.";
const RECALL: &str = "Name:Test Twilight Recall\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Battlefield | Destination$ Hand | ValidTgts$ Creature\nOracle:Text.";
fn cast(tap_first: bool) -> (Script, ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[HOST, FOX, SPELL, WAKE, RECALL], &[]),
        2624,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 6);
    }
    let id = sc.card(A, Battlefield, "Test Night Judge");
    let fox = sc.card(B, Battlefield, "Test Evening Fox");
    sc.cards(A, Battlefield, &["Plains", "Swamp"]);
    sc.card(A, Hand, "Test Dusk Moth");
    sc.cards(B, Hand, &["Test Twilight Awake", "Test Twilight Recall"]);
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(id)).join(" ").to_lowercase();
    assert!(
        text.contains("you may destroy target creature if it's tapped"),
        "{text}"
    );
    s.cast("Test Dusk Moth").pay();
    assert_eq!(s.kind(), ChoiceKind::OrderTriggers);
    s.respond(Response::Order(if tap_first {
        vec![0, 1]
    } else {
        vec![1, 0]
    }));
    s.target_object(fox).target_object(fox);
    assert_eq!(s.st.stack.len(), 3);
    assert!(!s.st.object(fox).tapped);
    (s, fox)
}
fn yes(s: &mut Script) {
    assert_eq!(s.kind(), ChoiceKind::MayAbility);
    s.pick("accept", |_, o| *o == OptionDesc::Accept);
}
#[test]
fn tap_then_destroy_is_optional_and_remains_so_after_reloading() {
    for destroy in [true, false] {
        let (mut s, fox) = cast(true);
        s.pass_all();
        yes(&mut s);
        assert!(s.st.object(fox).tapped);
        s.pass_all();
        assert_eq!(s.kind(), ChoiceKind::MayAbility);
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut saved] {
            if destroy {
                yes(g);
            } else {
                g.pick("decline", |_, o| *o != OptionDesc::Accept);
            }
            assert_eq!(g.st.still_there(fox), !destroy);
            assert_eq!(g.find(B, Graveyard, "Test Evening Fox").is_some(), destroy);
            g.pass_all();
            let moth = g.find(A, Battlefield, "Test Dusk Moth").unwrap();
            let c = chars(&g.st, moth);
            assert_eq!((c.power, c.toughness), (Some(3), Some(4)));
        }
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
    }
}
#[test]
fn reversed_order_and_skipping_the_tap_never_offer_destruction() {
    for tap_first in [true, false] {
        let (mut s, fox) = cast(tap_first);
        s.pass_all();
        if tap_first {
            s.pick("decline", |_, o| *o != OptionDesc::Accept)
                .pass_all();
        } else {
            assert_eq!(s.kind(), ChoiceKind::Priority);
            s.pass_all();
            yes(&mut s);
        }
        assert_eq!(s.kind(), ChoiceKind::Priority);
        assert_eq!(s.st.stack.len(), 1);
        assert_eq!(s.st.object(fox).tapped, !tap_first);
    }
}
#[test]
fn the_target_can_untap_or_leave_between_the_two_triggers() {
    for spell in ["Test Twilight Awake", "Test Twilight Recall"] {
        let (mut s, fox) = cast(true);
        s.pass_all();
        yes(&mut s);
        s.pass()
            .cast(spell)
            .target_object(fox)
            .pass_all()
            .pass_all();
        assert_eq!(s.kind(), ChoiceKind::Priority);
        assert_eq!(s.st.stack.len(), 1);
        assert!(s.find(B, Graveyard, "Test Evening Fox").is_none());
    }
}
#[test]
fn no_ambiguous_target_or_later_instruction_can_use_the_status_check() {
    assert!(forge_test_blockers(HOST).is_empty());
    for bad in [
        HOST.replace("ConditionDefined$ Targeted", "ConditionDefined$ Self"),
        HOST.replace(
            "DB$ Destroy | ValidTgts$ Creature",
            "DB$ Destroy | ValidTgts$ Permanent",
        ),
        HOST.replace("Creature.tapped", "Creature.tapped+White"),
        HOST.replace("Creature.tapped", "Creature.tapped | ConditionCompare$ GE2"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
