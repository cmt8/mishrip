//! D-257. Later instructions about the same group of legal targets.
//! Invented scripts. See docs/rules-notes/d257-follow-group.md.

use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    GameConfig, PlayerId, Response, layers::chars, testing::Scenario, turn::Step, zones::Zone,
};
use harness::{forge_test_blockers, forge_test_catalog, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const MOTH: &str = "Name:Test Moth\nManaCost:1\nTypes:Creature Insect\nPT:1/2\nOracle:Text.";
const REST: &str = "Name:Test Rest\nManaCost:0\nTypes:Instant\n\
    A:SP$ Tap | ValidTgts$ Creature | TargetMin$ 0 | TargetMax$ 2 | SubAbility$ Add | SpellDescription$ Text.\n\
    SVar:Add:DB$ PutCounter | Defined$ Targeted | CounterType$ STUN | CounterNum$ 1 | SubAbility$ Draw\n\
    SVar:Draw:DB$ Draw | NumCards$ 1\nOracle:Text.";
const BOUNCE: &str = "Name:Test Rescue\nManaCost:0\nTypes:Instant\n\
    A:SP$ ChangeZone | ValidTgts$ Creature | Origin$ Battlefield | Destination$ Hand | SpellDescription$ Text.\nOracle:Text.";

fn setup(spell: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::free_for_all(2),
        forge_test_catalog(&[MOTH, BOUNCE, spell], &[]),
        257,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    sc
}

#[test]
fn before_and_after_tapping_the_same_creatures_get_the_counter() {
    for n in 0..=2 {
        let mut sc = setup(REST);
        let spell = sc.card(A, Zone::Hand, "Test Rest");
        let ids = sc.cards(B, Zone::Battlefield, &["Test Moth"; 3]);
        sc.tapped(ids[0]);
        let mut s = Script::new(sc.build());
        let text = &rules_text(s.st.card_def(spell))[0];
        assert_eq!(text.matches("target").count(), 1, "{text}");
        assert!(text.contains("those permanents"), "{text}");
        s.cast("Test Rest");
        for id in &ids[..n] {
            s.target_object(*id);
        }
        if n < 2 {
            s.respond(Response::Pick(vec![]));
        }
        s.pass_all();
        for (i, id) in ids.iter().enumerate() {
            let o = s.st.object(*id);
            assert_eq!(o.tapped, i == 0 || i < n);
            assert_eq!(o.counters_of(CounterKind::STUN), u32::from(i < n));
        }
        assert_eq!(s.st.zones.hands[0].len(), 1);
    }
}

#[test]
fn an_illegal_first_target_does_not_skip_the_second_or_select_a_new_one() {
    let mut sc = setup(REST);
    sc.cards(A, Zone::Hand, &["Test Rest", "Test Rescue"]);
    let ids = sc.cards(B, Zone::Battlefield, &["Test Moth"; 3]);
    let mut s = Script::new(sc.build());
    s.cast("Test Rest")
        .target_object(ids[0])
        .target_object(ids[1]);
    s.cast("Test Rescue")
        .target_object(ids[0])
        .pass_all()
        .pass_all();
    assert!(s.find(B, Zone::Hand, "Test Moth").is_some());
    assert_eq!(s.st.object(ids[1]).counters_of(CounterKind::STUN), 1);
    assert_eq!(s.st.object(ids[2]).counters_of(CounterKind::STUN), 0);
    assert_eq!(s.st.zones.hands[0].len(), 1);
}

#[test]
fn changing_the_target_quality_does_not_invalidate_the_follow_up() {
    let spell = "Name:Test Renew\nManaCost:0\nTypes:Instant\n\
        A:SP$ Untap | ValidTgts$ Creature.tapped | TargetMin$ 2 | TargetMax$ 2 | SubAbility$ Pump | SpellDescription$ Text.\n\
        SVar:Pump:DB$ Pump | Defined$ Targeted | NumAtt$ +3 | NumDef$ +1\nOracle:Text.";
    let mut sc = setup(spell);
    sc.card(A, Zone::Hand, "Test Renew");
    let ids = sc.cards(B, Zone::Battlefield, &["Test Moth"; 2]);
    for &id in &ids {
        sc.tapped(id);
    }
    let mut s = Script::new(sc.build());
    s.cast("Test Renew")
        .target_object(ids[0])
        .target_object(ids[1])
        .pass_all();
    for id in ids {
        assert!(!s.st.object(id).tapped);
        assert_eq!(chars(&s.st, id).power, Some(4));
    }
}

#[test]
fn a_division_is_followed_by_doubling_each_result() {
    let spell = "Name:Test Flourish\nManaCost:0\nTypes:Instant\n\
        A:SP$ PutCounter | ValidTgts$ Creature | TargetMin$ 1 | TargetMax$ 2 | DividedAsYouChoose$ 3 | CounterType$ P1P1 | CounterNum$ 3 | SubAbility$ Grow | SpellDescription$ Text.\n\
        SVar:Grow:DB$ MultiplyCounter | Defined$ Targeted | CounterType$ P1P1\nOracle:Text.";
    let mut sc = setup(spell);
    sc.card(A, Zone::Hand, "Test Flourish");
    let ids = sc.cards(B, Zone::Battlefield, &["Test Moth"; 2]);
    sc.counters(ids[1], CounterKind::PlusOne, 2);
    let mut s = Script::new(sc.build());
    s.cast("Test Flourish")
        .target_object(ids[0])
        .target_object(ids[1]);
    s.respond(Response::Allocate(vec![1, 2])).pass_all();
    assert_eq!(s.st.object(ids[0]).counters_of(CounterKind::PlusOne), 2);
    assert_eq!(s.st.object(ids[1]).counters_of(CounterKind::PlusOne), 8);
}

#[test]
fn a_later_separate_target_would_change_the_set() {
    let mixed = REST
        .replace("TargetMin$ 0", "TargetMin$ 2")
        .replace("DB$ Draw | NumCards$ 1", "DB$ Tap | ValidTgts$ Creature");
    assert!(
        forge_test_blockers(&mixed)
            .iter()
            .any(|b| b == "defined:Targeted-with-several-targets")
    );
}
