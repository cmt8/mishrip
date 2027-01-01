//! D-478. Read the bearer and completed temptation count at resolution.
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);

const WANDERER: &str = "Name:Test Far Traveller\nManaCost:0\nTypes:Creature Human\nPT:2/4\n\
 A:AB$ RingTemptsYou | Cost$ 0 | SubAbility$ Prize | SpellDescription$ Text.\n\
 SVar:Prize:DB$ Draw | ConditionCheckSVar$ Count | ConditionSVarCompare$ GE2 | ConditionPresent$ Card.Self+IsRingbearer | ConditionCompare$ GE1\n\
 SVar:Count:PlayerCountPropertyYou$RingTemptedYou\nOracle:Text.";
const TRAP: &str = "Name:Test Cave In\nManaCost:0\nTypes:Instant\n\
 A:SP$ RingTemptsYou | SubAbility$ Bury | SpellDescription$ Text.\n\
 SVar:Bury:DB$ Mill | NumCards$ X | Defined$ Player\n\
 SVar:X:Count$Valid Creature.YouCtrl+IsRingbearer$CardPower\nOracle:Text.";
const SCOUT: &str = "Name:Test Trail Rider\nManaCost:0\nTypes:Creature Human\nPT:4/5\n\
 T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Land.YouCtrl | TriggerZones$ Battlefield | IsPresent$ Card.YouCtrl+IsRingbearer | PresentCompare$ EQ0 | Execute$ Invite | TriggerDescription$ Text.\n\
 SVar:Invite:DB$ RingTemptsYou\nOracle:Text.";
const SMALL: &str =
    "Name:Test Fading Dream\nManaCost:0\nTypes:Creature Spirit\nPT:-1/1\nOracle:Text.";
const LOSE: &str = "Name:Test Depart Spirit\nManaCost:0\nTypes:Instant\n\
 A:SP$ ChangeZone | Origin$ Battlefield | Destination$ Hand | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";

fn setup() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[WANDERER, TRAP, SCOUT, SMALL, LOSE], &[]),
        478,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B, C] {
        sc.library(p, "Forest", 12);
    }
    sc
}

#[test]
fn the_source_and_the_count_are_checked_after_the_choice() {
    let mut sc = setup();
    let me = sc.card(A, Battlefield, "Test Far Traveller");
    let other = sc.card(A, Battlefield, "Test Trail Rider");
    let mut s = Script::new(sc.build());
    for (id, drawn) in [(me, 0), (other, 0), (me, 1), (me, 2)] {
        s.activate("Test Far Traveller").pay().pass_all();
        assert_eq!(s.kind(), ChoiceKind::ChooseRingBearer);
        s.st = load_json(&save_json(&s.st)).unwrap();
        s.pick("bearer", |_, o| *o == OptionDesc::Card { card: id });
        assert_eq!(s.st.zones.hands[A.index()].len(), drawn);
    }
}

#[test]
fn no_last_known_bearer_for_a_departed_source() {
    let mut sc = setup();
    let me = sc.card(A, Battlefield, "Test Far Traveller");
    sc.card(A, Hand, "Test Depart Spirit");
    let mut s = Script::new(sc.build());
    s.activate("Test Far Traveller").pay().pass_all();
    s.activate("Test Far Traveller")
        .pay()
        .cast("Test Depart Spirit")
        .target_object(me)
        .pay()
        .pass_all()
        .pass_all();
    assert_eq!(s.st.player(A).ring.unwrap().times, 2);
    assert_eq!(s.st.ring_bearer(A), None);
    assert_eq!(s.st.zones.hands[A.index()].len(), 1);
    assert!(s.find(A, Hand, "Test Far Traveller").is_some());
}

#[test]
fn mill_uses_the_chosen_power_once_for_every_player() {
    for (creature, mill) in [
        (None, 0),
        (Some("Test Fading Dream"), 0),
        (Some("Test Trail Rider"), 4),
    ] {
        let mut sc = setup();
        sc.card(A, Hand, "Test Cave In");
        if let Some(name) = creature {
            sc.card(A, Battlefield, name);
        }
        let mut s = Script::new(sc.build());
        s.cast("Test Cave In").pay().pass_all();
        for p in [A, B, C] {
            assert_eq!(s.st.zones.libraries[p.index()].len(), 12 - mill);
        }
    }
}

#[test]
fn a_missing_bearer_is_required_twice_for_the_land_trigger() {
    for before in [true, false] {
        let mut sc = setup();
        sc.card(A, Battlefield, "Test Trail Rider");
        let land = sc.card(A, Hand, "Forest");
        sc.card(A, Hand, "Test Cave In");
        let mut s = Script::new(sc.build());
        if before {
            s.cast("Test Cave In")
                .pay()
                .pass_all()
                .keep_graveyard_order();
        }
        s.pick("play", |_, o| *o == OptionDesc::PlayLand { card: land });
        assert_eq!(s.st.stack.len(), usize::from(!before));
        if !before {
            s.cast("Test Cave In")
                .pay()
                .pass_all()
                .keep_graveyard_order()
                .pass_all();
        }
        assert_eq!(s.st.player(A).ring.unwrap().times, 1);
    }
}

#[test]
fn unrelated_filters_and_conflicting_zone_tests_remain_blocked() {
    for bad in [
        SCOUT.replace("EQ0", "EQ1"),
        SCOUT.replace("EQ0", "EQ0 | PresentZone$ Graveyard"),
        WANDERER.replace("GE2", "GE0"),
        WANDERER.replace("Self+", "Other+"),
        TRAP.replace("YouCtrl", "OppCtrl"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
