//! D-1058. Cleanup of temporary memory and an extra end step.
use card_model::{AddedPhase, CounterKind, describe::rules_text};
use engine_core::{
    GameConfig, PlayerId, layers::controller_of, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const ORACLE: &str = "Name:Test Last Light\nManaCost:2\nTypes:Creature Bird\nPT:1/2\n\
T:Mode$ Phase | Phase$ End of Turn | ValidPlayer$ You | TriggerZones$ Battlefield | Execute$ Away | TriggerDescription$ Text.\n\
SVar:Away:DB$ ChangeZone | ValidTgts$ Creature.YouCtrl | Origin$ Battlefield | Destination$ Exile | RememberChanged$ True | SubAbility$ Home\n\
SVar:Home:DB$ ChangeZone | Defined$ Remembered | Origin$ All | Destination$ Battlefield | SubAbility$ Clear\n\
SVar:Clear:DB$ Cleanup | ClearRemembered$ True | SubAbility$ Again\n\
SVar:Again:DB$ AddPhase | ExtraPhase$ End of Turn | AfterPhase$ End of Turn | ConditionCheckSVar$ N | ConditionSVarCompare$ LT1\n\
SVar:N:Count$FinishedEndOfTurnsThisTurn\nOracle:Exile target creature you control, then return that card to the battlefield.";
const MIST: &str = "Name:Test Mist Voyage\nManaCost:0\nTypes:Instant\n\
A:SP$ ChangeZone | ValidTgts$ Creature.YouCtrl | Origin$ Battlefield | Destination$ Exile | RememberTargets$ True | SubAbility$ Home | SpellDescription$ Text.\n\
SVar:Home:DB$ ChangeZone | Defined$ Remembered | Origin$ All | Destination$ Battlefield | SubAbility$ Clear\n\
SVar:Clear:DB$ Cleanup | ClearRemembered$ True | SubAbility$ Gift\n\
SVar:Gift:DB$ Draw | SpellDescription$ Text.\nOracle:Exile target creature you control, then return that card to the battlefield.";
const FOX: &str = "Name:Test Brisk Fox\nManaCost:1\nTypes:Creature Fox\nPT:2/1\nOracle:Text.";
const KILL: &str = "Name:Test Winter Wind\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const CLAIM: &str = "Name:Test Borrow Fox\nManaCost:0\nTypes:Instant\nA:SP$ GainControl | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
fn board() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[ORACLE, MIST, FOX, KILL, CLAIM], &[]),
        1058,
    );
    sc.turn(A, Step::PostcombatMain);
    for p in [A, B] {
        sc.library(p, "Island", 8);
    }
    sc
}
#[test]
fn first_end_step_insertion_survives_a_self_return_without_looping() {
    let mut sc = board();
    let light = sc.card(A, Battlefield, "Test Last Light");
    sc.counters(light, CounterKind::PlusOne, 3);
    let mut s = Script::new(sc.build());
    let words = rules_text(s.st.card_def(light)).join(" ").to_lowercase();
    assert!(
        words.contains("first end step") && words.contains("additional end step"),
        "{words}"
    );
    s.pass_all().target_object(light).pass_all();
    assert_eq!(s.st.turn.step, Step::End);
    assert_eq!(s.st.turn.phases.pending[0].phase, AddedPhase::End);
    let second = s.find(A, Battlefield, "Test Last Light").unwrap();
    assert_ne!(second, light);
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    let mark = s.events.len();
    for g in [&mut s, &mut saved] {
        g.pass_all();
        assert_eq!(g.st.turn.step, Step::End);
        assert_eq!(g.st.turn.phases.resume, Some(Step::Cleanup));
        g.target_object(second).pass_all();
        assert_ne!(g.find(A, Battlefield, "Test Last Light"), Some(second));
        assert!(g.st.turn.phases.pending.is_empty());
        g.pass_all();
        assert_eq!(g.st.turn.active, B);
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
    assert_eq!(&s.events[mark..], saved.events);
}
#[test]
fn return_a_borrowed_creature_to_its_owner_and_then_draw() {
    let mut sc = board();
    let fox = sc.card(B, Battlefield, "Test Brisk Fox");
    sc.cards(A, Hand, &["Test Borrow Fox", "Test Mist Voyage"]);
    let mut s = Script::new(sc.build());
    s.cast("Test Borrow Fox").target_object(fox).pass_all();
    assert_eq!(controller_of(&s.st, fox), A);
    s.cast("Test Mist Voyage").target_object(fox).pass_all();
    let new = s.find(B, Battlefield, "Test Brisk Fox").unwrap();
    assert_ne!(fox, new);
    assert_eq!(controller_of(&s.st, new), B);
    assert!(s.find(A, Hand, "Island").is_some());
    assert_eq!(s.st.zones.list(Library, A).len(), 7);
}
#[test]
fn losing_the_only_target_prevents_the_draw_or_extra_step() {
    for draw in [true, false] {
        let mut sc = board();
        let fox = sc.card(A, Battlefield, "Test Brisk Fox");
        sc.card(B, Hand, "Test Winter Wind");
        if draw {
            sc.card(A, Hand, "Test Mist Voyage");
        } else {
            sc.card(A, Battlefield, "Test Last Light");
        }
        let mut s = Script::new(sc.build());
        if draw {
            s.cast("Test Mist Voyage");
        } else {
            s.pass_all();
        }
        s.target_object(fox)
            .pass()
            .cast("Test Winter Wind")
            .target_object(fox)
            .pass_all()
            .pass_all();
        assert!(s.st.turn.phases.pending.is_empty());
        assert_eq!(s.st.zones.list(Library, A).len(), 8);
        assert!(s.find(A, Graveyard, "Test Brisk Fox").is_some());
    }
}
#[test]
fn reject_unguarded_repeat_wrong_phase_and_a_read_after_forgetting() {
    for bad in [
        ORACLE.replace("LT1", "LE1"),
        ORACLE.replace("AfterPhase$ End of Turn", "AfterPhase$ EndCombat"),
        ORACLE.replace(
            "Phase$ End of Turn | ValidPlayer",
            "Phase$ Upkeep | ValidPlayer",
        ),
        ORACLE.replace(
            "Count$FinishedEndOfTurnsThisTurn",
            "Count$FinishedUpkeepsThisTurn",
        ),
        MIST.replace("DB$ Draw", "DB$ Draw | Defined$ RememberedController"),
        MIST.replace("ClearRemembered$ True", "ClearRemembered$ False"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
#[test]
fn draw_once_with_zero_or_two_targets_and_keep_their_owners_distinct() {
    let pair = MIST
        .replace(
            "ValidTgts$ Creature.YouCtrl",
            "ValidTgts$ Creature.YouCtrl | TargetMin$ 0 | TargetMax$ 2",
        )
        .replace("target creature", "target creatures");
    for empty in [true, false] {
        let mut sc = Scenario::new(
            GameConfig::commander(2),
            forge_test_catalog(&[&pair, FOX, CLAIM], &[]),
            1058,
        );
        sc.turn(A, Step::PostcombatMain);
        for p in [A, B] {
            sc.library(p, "Forest", 7);
        }
        let own = sc.card(A, Battlefield, "Test Brisk Fox");
        let borrowed = sc.card(B, Battlefield, "Test Brisk Fox");
        sc.cards(A, Hand, &["Test Borrow Fox", "Test Mist Voyage"]);
        let mut s = Script::new(sc.build());
        s.cast("Test Borrow Fox")
            .target_object(borrowed)
            .pass_all()
            .cast("Test Mist Voyage");
        if empty {
            s.respond(engine_core::Response::Pick(vec![]));
        } else {
            s.target_object(own).target_object(borrowed);
        }
        s.pass_all();
        for (p, old) in [(A, own), (B, borrowed)] {
            let id = s.find(p, Battlefield, "Test Brisk Fox").unwrap();
            assert_eq!(id == old, empty);
            assert_eq!(controller_of(&s.st, id), if empty { A } else { p });
        }
        assert_eq!(s.st.zones.list(Library, A).len(), 6);
    }
}
