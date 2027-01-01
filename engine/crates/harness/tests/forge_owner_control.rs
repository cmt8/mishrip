//! D-557. See docs/rules-notes/d557-owner-control.md.
use card_model::{ContinuousEffect, CounterKind::PlusOne, describe::rules_text};
use engine_core::{
    Event, GameConfig, PlayerId, layers::controller_of, testing::Scenario, turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const LAND: &str = "Test Compass";
const STEAL: &str = "Test Seize";
const RECLAIM:&str="Name:Test Compass
ManaCost:no cost
Types:Land
A:AB$ Mana | Cost$ T | Produced$ C | SpellDescription$ Text.
A:AB$ GainControlVariant | Cost$ T | AllValid$ Creature | ChangeController$ CardOwner | SpellDescription$ Text.
Oracle:Text.";
const TAKE: &str = "Name:Test Seize
ManaCost:0
Types:Instant
A:SP$ GainControl | ValidTgts$ Permanent | SpellDescription$ Text.
Oracle:Gain control of target permanent.";
fn setup(which: &str) -> Scenario {
    let reclaim = RECLAIM.replace("AllValid$ Creature", &format!("AllValid$ {which}"));
    let cat = "Name:Test Home Cat\nManaCost:1\nTypes:Creature Cat\nPT:1/1\nOracle:";
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[&reclaim, TAKE, cat], &[]),
        557,
    );
    for p in [A, B, C] {
        sc.library(p, "Forest", 8);
    }
    sc.turn(A, Step::PrecombatMain);
    sc.card(A, Battlefield, LAND);
    sc.cards(A, Hand, &[STEAL; 4]);
    sc
}
#[test]
fn create_one_control_effect_across_owners_without_replacing_the_objects() {
    let mut sc = setup("Creature");
    let home = sc.card(A, Battlefield, "Test Home Cat");
    let b = sc.card(B, Battlefield, "Test Home Cat");
    let c = sc.card(C, Battlefield, "Test Home Cat");
    let other = sc.card(C, Battlefield, "Island");
    sc.tapped(b);
    sc.counters(b, PlusOne, 3);
    let mut s = Script::new(sc.build());
    let land = s.find(A, Battlefield, LAND).unwrap();
    let text = rules_text(s.st.card_def(land)).join(" ");
    assert!(
        text.contains("Each player gains control of all creatures they own."),
        "{text}"
    );
    for oid in [b, c, other] {
        s.cast(STEAL).target_object(oid).pay().pass_all();
        assert_eq!(controller_of(&s.st, oid), A);
    }
    s.activate(LAND).pay().pass_all();
    assert!(s.st.object(land).tapped);
    let effect = s.st.continuous.last().unwrap();
    assert_eq!(effect.effects, [ContinuousEffect::OwnerControl]);
    assert_eq!(effect.affected.len(), 3);
    assert!(effect.affected.contains(&home));
    assert!(!effect.until_end_of_turn);
    assert_eq!(s.count(|e| matches!(e, Event::ControlChanged { .. })), 5);
    let mut s = Script::new(load_json(&save_json(&s.st)).unwrap());
    assert_eq!(
        [home, b, c, other].map(|oid| controller_of(&s.st, oid)),
        [A, B, C, A]
    );
    assert!(s.st.object(b).tapped);
    assert_eq!(s.st.object(b).counters_of(PlusOne), 3);
    s.cast(STEAL).target_object(b).pay().pass_all();
    assert_eq!(controller_of(&s.st, b), A);
    assert_eq!(controller_of(&s.st, c), C);
}
#[test]
fn wider_selector_can_restore_a_stolen_land() {
    let mut sc = setup("Permanent.!token");
    let land = sc.card(B, Battlefield, "Island");
    let mut s = Script::new(sc.build());
    s.cast(STEAL).target_object(land).pay().pass_all();
    assert_eq!(controller_of(&s.st, land), A);
    s.activate(LAND).pay().pass_all();
    assert_eq!(controller_of(&s.st, land), B);
}
#[test]
fn reject_other_distributions_and_extra_parameters() {
    for bad in [
        RECLAIM.replace("CardOwner", "Random"),
        RECLAIM.replace("CardOwner", "NextPlayerInChosenDirection"),
        RECLAIM.replace("CardOwner", "CardOwner | LoseControl$ EOT"),
        RECLAIM.replace("AllValid$ Creature", "ValidTgts$ Creature"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

// D-659. Control and ownership can be on different players.
const WATCH: &str = "Name:Test Visitor Book\nManaCost:1\nTypes:Artifact\n\
T:Mode$ Phase | Phase$ End of Turn | ValidPlayer$ You | Execute$ Gift | TriggerZones$ Battlefield | IsPresent$ Permanent.YouDontOwn+YouCtrl | PresentCompare$ GE3 | TriggerDescription$ Text.\n\
SVar:Gift:DB$ Draw | Defined$ You | NumCards$ 3\nOracle:Text.";
#[test]
fn count_only_other_players_permanents_you_control_and_recheck_on_resolution() {
    const CAT: &str = "Name:Test Home Cat\nManaCost:1\nTypes:Creature Cat\nPT:1/1\nOracle:";
    for (stolen, restore) in [(2, false), (3, false), (3, true)] {
        let mut sc = Scenario::new(
            GameConfig::free_for_all(3),
            forge_test_catalog(&[WATCH, RECLAIM, TAKE, CAT], &[]),
            659,
        );
        sc.turn(A, Step::PostcombatMain);
        for p in [A, B, C] {
            sc.library(p, "Forest", 6);
        }
        sc.cards(
            A,
            Battlefield,
            &["Test Visitor Book", LAND, "Test Home Cat"],
        );
        sc.cards(A, Hand, &[STEAL; 3]);
        let cats = [B, C, B].map(|p| sc.card(p, Battlefield, "Test Home Cat"));
        let mut s = Script::new(sc.build());
        for &id in &cats[..stolen] {
            s.cast(STEAL).target_object(id).pass_all();
            assert_eq!(controller_of(&s.st, id), A);
            assert_ne!(s.st.object(id).owner, A);
        }
        s.pass_all();
        assert_eq!(s.st.turn.step, Step::End);
        assert_eq!(s.st.stack.len(), usize::from(stolen == 3));
        if stolen == 3 {
            if restore {
                s.activate(LAND).pay().pass_all();
            }
            s.st = load_json(&save_json(&s.st)).unwrap();
            s.pass_all();
            assert_eq!(
                s.st.zones.hands[A.index()].len(),
                if restore { 0 } else { 3 }
            );
        }
    }
}
#[test]
fn reject_conflicting_or_unknown_owner_qualifiers() {
    for name in ["YouOwn+YouDontOwn", "YouDontOwn+YouOwn", "YouDontOwnZone"] {
        assert!(!forge_test_blockers(&WATCH.replace("YouDontOwn", name)).is_empty());
    }
}
