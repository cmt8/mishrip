//! D-1730. See docs/rules-notes/d1730-unattach.md.
use card_model::{CardType, describe::rules_text};
use engine_core::{
    Event, GameConfig, ObjectId, OptionDesc, PlayerId, layers::chars, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const NAME: &str = "Test Beetle Pin";
const GEAR:&str="Name:Test Beetle Pin
ManaCost:2
Types:Artifact Equipment
K:Equip:3
T:Mode$ DamageDone | CombatDamage$ True | ValidTarget$ Player | ValidSource$ Creature.AttachedBy | TriggerZones$ Battlefield | Execute$ BreakFree
SVar:BreakFree:DB$ Unattach | Defined$ Self | SubAbility$ Change
SVar:Change:DB$ SetState | Mode$ Transform | Defined$ Self
AlternateMode:DoubleFaced
Oracle:Text.

ALTERNATE

Name:Test Bright Beetle
ManaCost:no cost
Colors:green
Types:Creature Insect
PT:2/3
T:Mode$ LosesGame | TriggerZones$ Battlefield | Execute$ Grow
SVar:Grow:DB$ PutCounter | CounterNum$ 2 | CounterType$ P1P1 | Defined$ Self
Oracle:Text.";
const AURA: &str = "Name:Test Rust Grip\nManaCost:0\nTypes:Enchantment Aura\nK:Enchant:Equipment\nT:Mode$ ChangesZone | Origin$ Any | ValidCard$ Card.Self | Destination$ Battlefield | Execute$ Disrupt\nSVar:Disrupt:DB$ Unattach | Defined$ Enchanted\nOracle:Text.";
const HOST: &str = "Name:Test Walker\nManaCost:1\nTypes:Creature Scout\nPT:1/1\nOracle:";
const CUT: &str = "Name:Test Vanishing\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Permanent\nOracle:Text.";
const LOSS: &str = "Name:Test Forgetting\nManaCost:0\nTypes:Instant\nA:SP$ LoseLife | ValidTgts$ Player | LifeAmount$ 50\nOracle:Text.";
fn scene(equipment: &str) -> (Scenario, ObjectId, ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[equipment, HOST, CUT, LOSS], &[]),
        1730,
    );
    for p in [A, B, C] {
        sc.library(p, "Forest", 10);
    }
    sc.turn(A, Step::BeginningOfCombat);
    let host = sc.card(A, Battlefield, "Test Walker");
    let gear = sc.card(A, Battlefield, NAME);
    sc.attach(gear, host);
    sc.cards(A, Hand, &["Test Vanishing", "Test Forgetting"]);
    (sc, gear, host)
}
fn start(equipment: &str) -> (Script, ObjectId, ObjectId) {
    let (sc, gear, host) = scene(equipment);
    let mut s = Script::new(sc.build());
    s.pass_all()
        .pick("attack", |_, o| {
            *o == OptionDesc::Attack {
                attacker: host,
                defender: B,
            }
        })
        .pass_all()
        .pass_all();
    assert_eq!(s.st.stack.len(), 1);
    assert_eq!(s.st.player(B).life, 39);
    (s, gear, host)
}
#[test]
fn unattach_in_resolution_before_the_same_object_transforms_then_watch_losses() {
    let (mut s, gear, _) = start(GEAR);
    let words = rules_text(s.st.card_def(gear)).join(" ");
    assert!(
        words.contains("unattach") && words.contains("transform"),
        "{words}"
    );
    let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut replay] {
        g.pass_all();
        let events: Vec<_> = g
            .events
            .iter()
            .filter(|e| matches!(e, Event::Unattached { .. } | Event::Transformed { .. }))
            .collect();
        assert!(
            matches!(events.as_slice(),[Event::Unattached{object:a},Event::Transformed{object:b,face:1}]if *a==gear&&*b==gear),
            "{events:?}"
        );
        assert_eq!(s_power(g, gear), 2);
        g.cast("Test Forgetting").target_player(C).pay().pass_all();
        assert_eq!(g.st.stack.len(), 1);
        g.pass_all();
        assert_eq!(s_power(g, gear), 4);
    }
    assert_eq!(s.st.state_hash(), replay.st.state_hash());
}
fn s_power(s: &Script, gear: ObjectId) -> i32 {
    assert!(chars(&s.st, gear).is(CardType::Creature));
    assert!(s.st.object(gear).attached_to.is_none());
    chars(&s.st, gear).power.unwrap()
}
#[test]
fn no_duplicate_detachment_if_the_host_leaves_and_no_transformation_of_a_missing_source() {
    for remove_host in [true, false] {
        let (mut s, gear, host) = start(GEAR);
        s.cast("Test Vanishing")
            .target_object(if remove_host { host } else { gear })
            .pay()
            .pass_all();
        let before = s.count(|e| matches!(e, Event::Unattached { .. }));
        s.pass_all();
        assert_eq!(before, s.count(|e| matches!(e, Event::Unattached { .. })));
        if remove_host {
            assert_eq!(s_power(&s, gear), 2);
        } else {
            assert!(!s.st.still_there(gear));
        }
    }
}
#[test]
fn an_aura_detaches_its_host_without_touching_other_equipment() {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[GEAR, HOST, AURA], &[]),
        1730,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 10);
    }
    sc.turn(A, Step::PrecombatMain);
    let host = sc.card(A, Battlefield, "Test Walker");
    let first = sc.card(A, Battlefield, NAME);
    let other = sc.card(A, Battlefield, NAME);
    sc.attach(first, host);
    sc.attach(other, host);
    sc.card(A, Hand, "Test Rust Grip");
    let mut s = Script::new(sc.build());
    s.cast("Test Rust Grip")
        .target_object(first)
        .pay()
        .pass_all()
        .pass_all();
    assert!(s.st.object(first).attached_to.is_none());
    assert_eq!(s.st.object(other).attached_to, Some(host));
    assert_eq!(
        s.st.object(s.find(A, Battlefield, "Test Rust Grip").unwrap())
            .attached_to,
        Some(first)
    );
}
#[test]
fn keep_missing_trigger_zones_and_unsupported_attachments_blocked() {
    for text in [
        GEAR.replace(
            " | TriggerZones$ Battlefield | Execute$ Grow",
            " | Execute$ Grow",
        ),
        GEAR.replace(
            "Unattach | Defined$ Self",
            "Unattach | Defined$ TriggeredSource",
        ),
        GEAR.replace(
            "Unattach | Defined$ Self",
            "Unattach | Optional$ True | Defined$ Self",
        ),
        AURA.replace("Enchant:Equipment", "Enchant:Creature"),
    ] {
        assert!(!forge_test_blockers(&text).is_empty(), "{text}");
    }
}
