//! D-1612. See docs/rules-notes/d1612-target-controller-counts.md.
use card_model::describe::rules_text;
use engine_core::{GameConfig, PlayerId, testing::Scenario, turn::Step, zones::Zone::*};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const STORM: &str = "Name:Test Cinder Harvest
ManaCost:0
Types:Sorcery
A:SP$ LoseLife | ValidTgts$ Opponent | LifeAmount$ N | SubAbility$ Sweep | SpellDescription$ Text.
SVar:Sweep:DB$ DestroyAll | ValidCards$ Creature
SVar:N:Count$Valid Creature.TargetedPlayerCtrl
Oracle:Text.";
const STUDY: &str = "Name:Test Stolen Dreams
ManaCost:0
Types:Instant
A:SP$ Draw | Defined$ You | ValidTgts$ Opponent | NumCards$ N | SpellDescription$ Text.
SVar:N:Count$Valid Creature.tapped+TargetedPlayerCtrl
Oracle:Text.";
const SHOCK:&str="Name:Test Sand Drifter
ManaCost:0
Types:Creature Spirit
PT:1/2
T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ Burn | TriggerDescription$ Text.
SVar:Burn:DB$ DealDamage | ValidTgts$ Player | NumDmg$ N
SVar:N:Count$Valid Land.nonBasic+TargetedPlayerCtrl
Oracle:Text.";
const LAND: &str = "Name:Test Dunes\nManaCost:no cost\nTypes:Land\nOracle:";
const FOX: &str = "Name:Test Sand Fox\nManaCost:1\nTypes:Creature Fox\nPT:2/2\nOracle:";
const TAKE: &str = "Name:Test Seizure\nManaCost:0\nTypes:Instant\nA:SP$ GainControl | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const SHIELD: &str = "Name:Test Veil\nManaCost:0\nTypes:Enchantment\nK:Flash\nS:Mode$ Continuous | Affected$ You | AddKeyword$ Hexproof | Description$ Text.\nOracle:Text.";
fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[STORM, STUDY, SHOCK, LAND, FOX, TAKE, SHIELD], &[]),
        1612,
    );
    for p in [A, B, C] {
        sc.library(p, "Forest", 7);
    }
    sc.turn(A, Step::PrecombatMain);
    sc
}
#[test]
fn the_target_supplies_a_count_before_destruction_even_if_it_is_zero() {
    for n in [0, 2] {
        let mut sc = scene();
        for _ in 0..n {
            sc.card(B, Battlefield, "Test Sand Fox");
        }
        for p in [A, C] {
            sc.card(p, Battlefield, "Test Sand Fox");
        }
        let spell = sc.card(A, Hand, "Test Cinder Harvest");
        let mut s = Script::new(sc.build());
        let text = rules_text(s.st.card_def(spell)).join(" ");
        assert!(
            text.contains(
                "Target opponent loses life equal to the number of creatures that player controls"
            ) && text.contains("Then destroy all creatures"),
            "{text}"
        );
        s.cast("Test Cinder Harvest").target_player(B);
        let mut restored = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut restored] {
            g.pass_all();
            assert_eq!(g.st.player(B).life, 40 - n);
            for p in [A, C] {
                assert_eq!(g.st.player(p).life, 40);
            }
            assert!(g.st.zones.battlefield.is_empty());
        }
        assert_eq!(s.st.state_hash(), restored.st.state_hash());
    }
}
#[test]
fn an_illegal_target_prevents_the_entire_spell() {
    let mut sc = scene();
    for p in [A, B, C] {
        sc.card(p, Battlefield, "Test Sand Fox");
    }
    sc.card(A, Hand, "Test Cinder Harvest");
    sc.card(B, Hand, "Test Veil");
    let mut s = Script::new(sc.build());
    s.cast("Test Cinder Harvest")
        .target_player(B)
        .pass()
        .cast("Test Veil")
        .pass_all()
        .pass_all();
    assert_eq!(s.st.player(B).life, 40);
    for p in [A, B, C] {
        assert!(s.find(p, Battlefield, "Test Sand Fox").is_some());
    }
}
#[test]
fn caster_draws_for_tapped_creatures_under_the_targets_current_control() {
    let mut sc = scene();
    let fox = sc.card(A, Battlefield, "Test Sand Fox");
    sc.tapped(fox);
    for p in [B, C] {
        sc.card(p, Battlefield, "Test Sand Fox");
        let id = sc.card(p, Battlefield, "Test Sand Fox");
        sc.tapped(id);
    }
    sc.card(A, Hand, "Test Stolen Dreams");
    sc.card(B, Hand, "Test Seizure");
    let mut s = Script::new(sc.build());
    s.cast("Test Stolen Dreams")
        .target_player(B)
        .pass()
        .cast("Test Seizure")
        .target_object(fox)
        .pass_all()
        .pass_all();
    assert_eq!(s.st.zones.hands[A.index()].len(), 2);
    assert!(s.st.zones.hands[B.index()].is_empty());
}
#[test]
fn entry_trigger_counts_nonbasic_lands_only_for_its_target() {
    let mut sc = scene();
    sc.cards(B, Battlefield, &["Test Dunes", "Test Dunes", "Forest"]);
    sc.card(A, Battlefield, "Test Dunes");
    let id = sc.card(A, Hand, "Test Sand Drifter");
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(id)).join(" ");
    assert!(text.contains("deals damage to target player equal to the number of nonbasic lands that player controls"),"{text}");
    s.cast("Test Sand Drifter")
        .pass_all()
        .target_player(B)
        .pass_all();
    assert_eq!(s.st.player(B).life, 38);
    assert_eq!(s.st.player(A).life, 40);
}
#[test]
fn require_a_single_player_and_a_count_scoped_to_that_player() {
    for bad in [
        STORM.replace("Opponent |", "Opponent | TargetMax$ 2 |"),
        STORM.replace("ValidTgts$ Opponent", "Defined$ You"),
        STORM.replace(".TargetedPlayerCtrl", ".YouOwn+TargetedPlayerCtrl"),
        STUDY.replace("Opponent", "Creature"),
        STUDY.replace("tapped+", "YouCtrl+"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
