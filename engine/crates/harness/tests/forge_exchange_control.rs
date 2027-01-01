//! D-814. CR 115.3, 400.7, 608.2b, 701.12a–b (2026-11-06).
use card_model::describe::rules_text;
use engine_core::{
    Event, GameConfig, PlayerId, layers::chars, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const SWITCH: &str = "Name:Test Switch\nManaCost:0\nTypes:Instant\n\
 A:SP$ ExchangeControl | ValidTgts$ Creature | TargetMin$ 2 | TargetMax$ 2 | SpellDescription$ Text.\nOracle:Text.";
const TRADE: &str = "Name:Test Dealer\nManaCost:1\nTypes:Artifact\n\
 A:AB$ Pump | Cost$ T | ValidTgts$ Artifact.YouCtrl,Creature.YouCtrl | SubAbility$ Give | SpellDescription$ Text.\n\
 SVar:Give:DB$ ExchangeControl | Defined$ ParentTarget | ValidTgts$ Creature.OppCtrl+powerLE2\nOracle:Trade target artifact or creature you control.";
const FERRY: &str = "Name:Test Ferry\nManaCost:1\nTypes:Creature Boat\nPT:1/1\n\
 A:AB$ ExchangeControl | Cost$ T | ValidTgts$ Creature | Defined$ Self | SpellDescription$ Text.\nOracle:Text.";
const FOX: &str = "Name:Test Fox\nManaCost:0\nTypes:Creature Fox\nPT:2/2\nOracle:";
const BOOST: &str = "Name:Test Leap\nManaCost:0\nTypes:Instant\n\
 A:SP$ Pump | ValidTgts$ Creature | NumAtt$ +1 | NumDef$ +1 | SpellDescription$ Text.\nOracle:Text.";
const STEAL: &str = "Name:Test Steal\nManaCost:0\nTypes:Instant\n\
 A:SP$ GainControl | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const RETURN: &str = "Name:Test Retreat\nManaCost:0\nTypes:Instant\n\
 A:SP$ ChangeZone | ValidTgts$ Creature | Origin$ Battlefield | Destination$ Hand | SpellDescription$ Text.\nOracle:Text.";

fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::free_for_all(3),
        forge_test_catalog(&[SWITCH, TRADE, FERRY, FOX, BOOST, STEAL, RETURN], &[]),
        814,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B, C] {
        sc.library(p, "Forest", 5);
    }
    sc
}

#[test]
fn cr_115_3_two_distinct_targets_can_change_between_two_opponents() {
    let mut sc = scene();
    let switch = sc.card(A, Hand, "Test Switch");
    let a = sc.card(B, Battlefield, "Test Fox");
    let b = sc.card(C, Battlefield, "Test Fox");
    let mut s = Script::new(sc.build());
    assert_eq!(
        rules_text(s.st.card_def(switch)),
        ["Exchange control of two target creatures."]
    );
    s.cast("Test Switch").target_object(a);
    assert_eq!(s.options().len(), 1);
    s.target_object(b).pay();
    s.st = load_json(&save_json(&s.st)).unwrap();
    s.pass_all();
    assert_eq!(
        (chars(&s.st, a).controller, chars(&s.st, b).controller),
        (C, B)
    );
    assert_eq!((s.st.object(a).owner, s.st.object(b).owner), (B, C));
    assert_eq!(s.st.object(a).last_controller, C);
    assert_eq!(s.count(|e| matches!(e, Event::ControlChanged { .. })), 2);
}

#[test]
fn cr_701_12b_same_controller_does_not_prohibit_casting_or_start_an_effect() {
    let mut sc = scene();
    sc.card(A, Hand, "Test Switch");
    let a = sc.card(B, Battlefield, "Test Fox");
    let b = sc.card(B, Battlefield, "Test Fox");
    let mut s = Script::new(sc.build());
    s.cast("Test Switch")
        .target_object(a)
        .target_object(b)
        .pay()
        .pass_all();
    assert_eq!(
        s.count(|e| matches!(
            e,
            Event::Fizzled { .. } | Event::ContinuousEffectBegan { .. }
        )),
        0
    );
}

#[test]
fn cr_608_2b_each_target_has_its_own_restrictions_and_both_are_needed() {
    for pump in [true, false] {
        let mut sc = scene();
        let dealer = sc.card(A, Battlefield, "Test Dealer");
        let fox = sc.card(B, Battlefield, "Test Fox");
        sc.card(B, Hand, "Test Leap");
        let mut s = Script::new(sc.build());
        let text = rules_text(s.st.card_def(dealer)).join(" ");
        assert!(
            text.contains(
                "Exchange control of target artifact you control or creature you control"
            ) && text.contains("power 2 or less"),
            "{text}"
        );
        s.activate("Test Dealer");
        assert_eq!(s.options().len(), 1);
        s.target_object(dealer);
        assert_eq!(s.options().len(), 1);
        s.target_object(fox);
        if pump {
            s.pass()
                .cast("Test Leap")
                .target_object(fox)
                .pay()
                .pass_all();
        }
        s.pass_all();
        assert_eq!(s.count(|e| matches!(e, Event::Fizzled { .. })), 0);
        assert_eq!(chars(&s.st, dealer).controller, if pump { A } else { B });
        assert_eq!(chars(&s.st, fox).controller, if pump { B } else { A });
        assert!(s.st.object(dealer).tapped);
    }
}

#[test]
fn cr_400_7_use_the_sources_current_controller_or_do_nothing_if_absent() {
    for left in [true, false] {
        let mut sc = scene();
        let ferry = sc.card(A, Battlefield, "Test Ferry");
        let fox = sc.card(C, Battlefield, "Test Fox");
        let reply = if left { "Test Retreat" } else { "Test Steal" };
        sc.card(B, Hand, reply);
        let mut s = Script::new(sc.build());
        s.activate("Test Ferry")
            .target_object(fox)
            .pass()
            .cast(reply)
            .target_object(ferry)
            .pay()
            .pass_all()
            .pass_all();
        if left {
            assert!(s.find(A, Hand, "Test Ferry").is_some());
            assert_eq!(chars(&s.st, fox).controller, C);
        } else {
            assert_eq!(
                (chars(&s.st, ferry).controller, chars(&s.st, fox).controller),
                (C, B)
            );
            assert!(s.st.object(ferry).tapped);
        }
    }
}

#[test]
fn reject_incomplete_pairs_and_unhandled_qualifiers() {
    for bad in [
        SWITCH.replace("TargetMin$ 2", "TargetMin$ 1"),
        SWITCH.replace("TargetMax$ 2", "TargetMax$ 3"),
        SWITCH.replace("ValidTgts$ Creature", "ValidTgts$ Player"),
        SWITCH.replace("ValidTgts$ Creature", "Defined$ Self | ValidTgts$ Creature"),
        SWITCH.replace("TargetMin$ 2", "RememberExchanged$ True | TargetMin$ 2"),
        FERRY.replace("Defined$ Self", "Defined$ ParentTarget"),
        TRADE.replace(
            "Defined$ ParentTarget",
            "TargetsWithSharedCardType$ True | Defined$ ParentTarget",
        ),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
