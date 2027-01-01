//! D-666. See docs/rules-notes/d666-goaded-attackers.md.
use engine_core::{
    ChoiceKind, Event, GameConfig, OptionDesc, PlayerId,
    events::DamageTarget,
    testing::Scenario,
    turn::Step,
    zones::Zone::{Battlefield, Hand},
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const WATCH: &str = "Name:Test Watch Fires\nManaCost:2\nTypes:Enchantment\n\
    T:Mode$ Attacks | ValidCard$ Creature.IsGoaded | Execute$ Sting | TriggerZones$ Battlefield | TriggerDescription$ Text.\n\
    SVar:Sting:DB$ DealDamage | Defined$ TriggeredAttackerController | DamageSource$ TriggeredAttackerLKICopy | NumDmg$ 1\nOracle:Text.";
const BAN: &str = "Name:Test Panic\nManaCost:1\nTypes:Artifact\n\
    S:Mode$ CantBlock | ValidCard$ Creature.IsGoaded+OppCtrl | Description$ Text.\nOracle:Text.";
const BELL: &str = "Name:Test Bell\nManaCost:0\nTypes:Artifact\n\
    S:Mode$ Continuous | Affected$ Creature.Crab | Goad$ True | Description$ Text.\nOracle:Text.";
const CRAB: &str = "Name:Test Rust Crab\nManaCost:0\nTypes:Creature Crab\nPT:2/4\nOracle:";
const KILL: &str = "Name:Test End\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Permanent | SpellDescription$ Text.\nOracle:Text.";
const TAKE: &str = "Name:Test Seize\nManaCost:0\nTypes:Instant\nA:SP$ GainControl | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const RUSH: &str = "Name:Test Beach\nManaCost:0\nTypes:Instant\nA:SP$ Token | TokenScript$ u_1_1_crab | TokenAttacking$ True | SpellDescription$ Text.\nOracle:Text.";
const TOKEN: (&str, &str) = (
    "u_1_1_crab",
    "Name:Test Sand Crab\nManaCost:no cost\nColors:blue\nTypes:Creature Crab\nPT:1/1\nOracle:",
);
fn setup() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[WATCH, BAN, BELL, CRAB, KILL, TAKE, RUSH], &[TOKEN]),
        666,
    );
    for p in [A, B, C] {
        sc.library(p, "Forest", 7);
    }
    sc.turn(A, Step::BeginningOfCombat);
    sc
}
fn attack(s: &mut Script) {
    s.pass_all().pick("attack B", |_, o| {
        matches!(o, OptionDesc::Attack { defender: B, .. })
    });
}
#[test]
fn trigger_once_per_goaded_attacker_and_use_its_current_or_last_controller() {
    for change in [
        "none",
        "gone",
        "taken",
        "taken and gone",
        "bell gone",
        "ungoaded",
    ] {
        let mut sc = setup();
        sc.card(C, Battlefield, "Test Watch Fires");
        let bell = (change != "ungoaded").then(|| sc.card(C, Battlefield, "Test Bell"));
        let id = sc.card(A, Battlefield, "Test Rust Crab");
        sc.card(A, Hand, "Test End");
        sc.card(C, Hand, "Test Seize");
        let mut st = sc.build();
        if change == "none" {
            st.objects.get_mut(&id).unwrap().goaded = vec![B];
        }
        let mut s = Script::new(st);
        attack(&mut s);
        if change == "ungoaded" {
            assert!(s.st.stack.is_empty());
            continue;
        }
        assert_eq!(s.st.stack.len(), 1);
        let target = if change.starts_with("taken") {
            s.pass()
                .pass()
                .cast("Test Seize")
                .target_object(id)
                .pass_all();
            C
        } else {
            A
        };
        if change.ends_with("gone") {
            s.cast("Test End")
                .target_object(if change == "bell gone" {
                    bell.unwrap()
                } else {
                    id
                })
                .pass_all();
        }
        let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
        let start = s.events.len();
        s.pass_all();
        replay.pass_all();
        assert_eq!(&s.events[start..], replay.events.as_slice());
        assert_eq!(s.st.state_hash(), replay.st.state_hash());
        assert_eq!(s.st.player(target).life, 39, "{change}");
        assert_eq!(s.count(|e|matches!(e,Event::DamageDealt{source,target:DamageTarget::Player(p),amount:1,combat:false,..} if *source==id && *p==target)),1,"{change}");
    }
}
#[test]
fn a_goaded_creature_put_into_combat_did_not_attack() {
    let mut sc = setup();
    sc.card(C, Battlefield, "Test Watch Fires");
    sc.card(C, Battlefield, "Test Bell");
    sc.card(A, Hand, "Test Beach");
    let mut s = Script::new(sc.build());
    s.cast("Test Beach").pass_all().pick("attacking B", |_, o| {
        matches!(o, OptionDesc::Attack { defender: B, .. })
    });
    assert!(s.st.stack.is_empty());
    assert_eq!(s.st.combat.as_ref().unwrap().attackers.len(), 1);
}
#[test]
fn blocking_restriction_is_live_and_only_applies_to_opponents() {
    for owner in [B, C] {
        for goad in ["none", "timed", "static", "removed"] {
            let mut sc = setup();
            sc.card(owner, Battlefield, "Test Panic");
            sc.card(A, Battlefield, "Test Rust Crab");
            let blocker = sc.card(B, Battlefield, "Test Rust Crab");
            let bell =
                matches!(goad, "static" | "removed").then(|| sc.card(C, Battlefield, "Test Bell"));
            sc.card(A, Hand, "Test End");
            let mut st = sc.build();
            if goad == "timed" {
                st.objects.get_mut(&blocker).unwrap().goaded = vec![A];
            }
            let mut s = Script::new(st);
            attack(&mut s);
            if goad == "removed" {
                s.cast("Test End").target_object(bell.unwrap()).pass_all();
            }
            s.pass_all();
            assert_eq!(
                s.kind() == ChoiceKind::DeclareBlockers,
                owner == B || matches!(goad, "none" | "removed"),
                "{owner:?} {goad}"
            );
        }
    }
}
#[test]
fn reject_other_filters_sources_and_trigger_contexts() {
    for bad in [
        BAN.replace("OppCtrl", "YouCtrl"),
        WATCH.replace("IsGoaded", "IsGoaded+Other"),
        WATCH.replace("TriggeredAttackerLKICopy", "Self"),
        WATCH.replace("Attacks", "SpellCast"),
        WATCH.replace("Creature.IsGoaded", "Creature.IsGoaded | Alone$ True"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
