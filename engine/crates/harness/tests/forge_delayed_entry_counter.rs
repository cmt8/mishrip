//! D-803. CR 400.7j, 603.7c–e and 608.2c (2026-11-06).
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, Response, layers::controller_of,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const RIDER: &str = "Name:Test Rift Rider\nManaCost:2\nTypes:Creature Knight\nPT:3/2\n\
 T:Mode$ Attacks | ValidCard$ Card.Self | TriggerZones$ Battlefield | Execute$ Away | TriggerDescription$ Text.\n\
 SVar:Away:DB$ ChangeZone | ValidTgts$ Permanent.Other+nonLand | TargetMin$ 0 | TargetMax$ 1 | Origin$ Battlefield | Destination$ Exile | RememberChanged$ True | SubAbility$ Wait\n\
 SVar:Wait:DB$ DelayedTrigger | Mode$ Phase | Phase$ End of Turn | Execute$ Come | RememberObjects$ RememberedLKI | SubAbility$ End\n\
 SVar:Come:DB$ ChangeZone | Origin$ Exile | Destination$ Battlefield | Defined$ DelayTriggerRememberedLKI | Imprint$ True | SubAbility$ Grow\n\
 SVar:Grow:DB$ PutCounter | Defined$ Self | CounterType$ P1P1 | CounterNum$ 2 | ConditionDefined$ Imprinted | ConditionPresent$ Card.YouCtrl+ThisTurnEntered | SubAbility$ End\n\
 SVar:End:DB$ Cleanup | ClearRemembered$ True | ClearImprinted$ True\nOracle:Text.";
const FOX: &str = "Name:Test Rift Fox\nManaCost:3\nTypes:Creature Fox\nPT:3/4\nOracle:";
const TAKE: &str = "Name:Test Rift Loan\nManaCost:0\nTypes:Instant\nA:SP$ GainControl | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const KILL: &str = "Name:Test Rift Fall\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";

fn attack(owner: PlayerId, stolen: bool) -> (Script, ObjectId, ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(&[RIDER, FOX, TAKE, KILL], &[]),
        803,
    );
    sc.turn(A, Step::BeginningOfCombat);
    for p in [A, B] {
        sc.library(p, "Forest", 6);
        sc.card(p, Hand, "Test Rift Loan");
        sc.card(p, Battlefield, "Forest");
    }
    sc.card(A, Hand, "Test Rift Fall");
    let source = sc.card(A, Battlefield, "Test Rift Rider");
    let fox = sc.card(owner, Battlefield, "Test Rift Fox");
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(source)).join(" ");
    assert!(
        text.contains("under its owner's control")
            && text.contains("if it entered under your control"),
        "{text}"
    );
    if stolen {
        if owner == A {
            s.pass();
        }
        s.cast("Test Rift Loan").target_object(fox).pass_all();
        assert_ne!(controller_of(&s.st, fox), owner);
    }
    s.pass_all().pick(
        "attack",
        |_, o| matches!(o,OptionDesc::Attack{attacker,..} if *attacker==source),
    );
    if s.kind() == ChoiceKind::DeclareAttackers {
        s.respond(Response::Pick(vec![]));
    }
    assert!(matches!(s.kind(), ChoiceKind::ChooseTargets { .. }));
    assert_eq!(s.options().len(), 1);
    (s, source, fox)
}

fn end(s: &mut Script) {
    for _ in 0..24 {
        if s.st.turn.step == Step::End && s.st.stack.is_empty() {
            return;
        }
        match s.kind() {
            ChoiceKind::Priority => s.pass(),
            ChoiceKind::DeclareBlockers => s.respond(Response::Pick(vec![])),
            other => panic!("{other:?}"),
        };
    }
    panic!("end step never finished")
}

#[test]
fn cr_603_7e_use_the_control_of_the_new_permanent_even_if_the_old_one_was_stolen() {
    for owner in [A, B] {
        for stolen in [false, true] {
            let (mut s, source, fox) = attack(owner, stolen);
            s.target_object(fox).pass_all();
            let exiled = s.find(owner, Exile, "Test Rift Fox").unwrap();
            assert_eq!(s.st.delayed[0].objects, [exiled]);
            assert_eq!(s.st.object(source).counters_of(CounterKind::PlusOne), 0);
            let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
            for game in [&mut s, &mut saved] {
                end(game);
                assert!(game.st.delayed.is_empty());
                let back = game.find(owner, Battlefield, "Test Rift Fox").unwrap();
                assert_ne!(back, fox);
                assert_eq!(controller_of(&game.st, back), owner);
                assert_eq!(
                    game.st.object(source).counters_of(CounterKind::PlusOne),
                    if owner == A { 2 } else { 0 }
                );
            }
            assert_eq!(s.st.state_hash(), saved.st.state_hash());
        }
    }
}
#[test]
fn cr_603_7e_a_change_of_control_does_not_change_the_delayed_controller() {
    let (mut s, source, fox) = attack(A, false);
    s.target_object(fox).pass_all();
    s.pass()
        .cast("Test Rift Loan")
        .target_object(source)
        .pass_all();
    assert_eq!(controller_of(&s.st, source), B);
    end(&mut s);
    assert_eq!(s.st.object(source).counters_of(CounterKind::PlusOne), 2);
}

#[test]
fn a_destroyed_source_does_not_prevent_the_return() {
    let (mut s, source, fox) = attack(A, false);
    s.target_object(fox).pass_all();
    s.cast("Test Rift Fall").target_object(source).pass_all();
    end(&mut s);
    let dead = s.find(A, Graveyard, "Test Rift Rider").unwrap();
    assert_eq!(s.st.object(dead).counters_of(CounterKind::PlusOne), 0);
    assert_ne!(s.find(A, Battlefield, "Test Rift Fox").unwrap(), fox);
}
#[test]
fn a_declined_or_illegal_target_leaves_nothing_to_return() {
    for choose in [true, false] {
        let (mut s, source, fox) = attack(A, false);
        if choose {
            s.target_object(fox)
                .cast("Test Rift Fall")
                .target_object(fox)
                .pass_all();
        } else {
            s.respond(Response::Pick(vec![]));
        }
        s.pass_all();
        assert!(s.st.delayed.is_empty());
        end(&mut s);
        assert_eq!(s.st.object(source).counters_of(CounterKind::PlusOne), 0);
        assert_eq!(
            s.find(A, Battlefield, "Test Rift Fox"),
            (!choose).then_some(fox)
        );
    }
}
#[test]
fn unrelated_imprints_and_different_conditions_stay_blocked() {
    for bad in [
        RIDER.replace("Card.YouCtrl+ThisTurnEntered", "Card.YouOwn"),
        RIDER.replace("ClearImprinted$ True", "ClearImprinted$ False"),
        RIDER.replace("Imprint$ True", "Imprint$ True | GainControl$ True"),
        RIDER.replace("TargetMax$ 1", "TargetMax$ 2"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty());
    }
}
