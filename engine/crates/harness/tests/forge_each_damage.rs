//! D-1456. Each source deals its own noncombat damage.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    Event, GameConfig, ObjectId, OptionDesc, PlayerId, events::DamageTarget, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const WAVE: &str = "Name:Test Echo\nManaCost:0\nTypes:Sorcery\nA:SP$ EachDamage | ValidCards$ Creature | EachToItself$ True | NumDmg$ Count$CardPower | SpellDescription$ Text.\nOracle:Each creature deals damage to itself equal to its power.";
const GUARD: &str = "Name:Test Ember Guard\nManaCost:2\nTypes:Legendary Planeswalker Ajani\nLoyalty:4\n\
T:Mode$ Attacks | ValidCard$ Creature | Attacked$ You,Planeswalker.YouCtrl | TriggerZones$ Battlefield | Execute$ Burn | TriggerDescription$ Text.\n\
SVar:Burn:DB$ EachDamage | ValidCards$ Dragon.YouCtrl | NumDmg$ 1 | Defined$ TriggeredAttackerLKICopy\nOracle:Whenever a creature attacks you or a planeswalker you control, each Dragon you control deals 1 damage to that creature.";
const PACK: &str = "Name:Test Together\nManaCost:0\nTypes:Instant\nA:SP$ Pump | ValidTgts$ Creature.YouDontCtrl | SubAbility$ Strike | SpellDescription$ Text.\n\
SVar:Strike:DB$ EachDamage | DefinedDamagers$ Valid Creature.Wolf+YouCtrl,Creature.Werewolf+YouCtrl | Defined$ Targeted | NumDmg$ Count$CardPower\nOracle:Text.";
const GROW: &str = "Name:Test Reach\nManaCost:0\nTypes:Instant\nA:SP$ PutCounter | ValidTgts$ Creature.YouCtrl | CounterType$ P1P1 | SubAbility$ Strike | SpellDescription$ Text.\n\
SVar:Strike:DB$ EachDamage | DefinedDamagers$ Valid Creature.modified+YouCtrl | ValidTgts$ Creature.YouDontCtrl | NumDmg$ Count$CardPower\nOracle:Put a +1/+1 counter on target creature you control, then each modified creature you control deals damage equal to its power to target creature you don't control.";
const DRAKE: &str =
    "Name:Test Emberwing\nManaCost:1\nTypes:Creature Dragon\nPT:2/2\nK:Lifelink\nOracle:Lifelink";
const HOUND: &str =
    "Name:Test Wild Patron\nManaCost:1\nTypes:Creature Wolf Werewolf\nPT:3/5\nOracle:";
const SLEEPER: &str = "Name:Test Wall\nManaCost:1\nTypes:Creature Dragon\nPT:0/8\nOracle:";
const BOUNCE: &str = "Name:Test Returning Mist\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | ValidTgts$ Creature | Origin$ Battlefield | Destination$ Hand | SpellDescription$ Text.\nOracle:Text.";
fn scene(first: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(&[first, DRAKE, HOUND, SLEEPER, BOUNCE], &[]),
        1456,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 6);
    }
    sc.turn(A, Step::PrecombatMain);
    sc
}
fn hits(s: &Script, by: ObjectId, to: ObjectId, n: u32) -> usize {
    s.count(|e|matches!(e,Event::DamageDealt{source,target,amount,combat:false} if *source==by &&*target==DamageTarget::Object(to)&& *amount==n))
}
#[test]
fn self_damage_uses_current_power_and_source_abilities() {
    for tapped in [false, true] {
        let mut sc = scene(&WAVE.replace(
            "ValidCards$ Creature",
            if tapped {
                "ValidCards$ Creature.tapped"
            } else {
                "ValidCards$ Creature"
            },
        ));
        sc.card(A, Hand, "Test Echo");
        let drake = sc.card(B, Battlefield, "Test Emberwing");
        let hound = sc.card(A, Battlefield, "Test Wild Patron");
        sc.card(B, Battlefield, "Test Wall");
        sc.tapped(drake);
        let mut s = Script::new(sc.build());
        s.cast("Test Echo").pay().pass_all();
        assert_eq!(hits(&s, drake, drake, 2), 1);
        assert_eq!(hits(&s, hound, hound, 3), usize::from(!tapped));
        assert_eq!(s.st.player(B).life, 22);
        assert!(s.find(B, Graveyard, "Test Emberwing").is_some());
        assert_eq!(
            s.count(|e| matches!(e, Event::DamageDealt { .. })),
            if tapped { 1 } else { 2 }
        );
    }
}
#[test]
fn one_creature_in_both_groups_hits_only_once() {
    let mut sc = scene(PACK);
    let wolf = sc.card(A, Battlefield, "Test Wild Patron");
    sc.card(A, Battlefield, "Test Emberwing");
    sc.card(B, Battlefield, "Test Wild Patron");
    let wall = sc.card(B, Battlefield, "Test Wall");
    sc.card(A, Hand, "Test Together");
    let mut s = Script::new(sc.build());
    s.cast("Test Together").target_object(wall).pay().pass_all();
    assert_eq!(hits(&s, wolf, wall, 3), 1);
    assert_eq!(s.st.object(wall).damage_marked, 3);
}
#[test]
fn a_counter_in_the_first_instruction_affects_the_group_and_the_power() {
    let mut sc = scene(GROW);
    let drake = sc.card(A, Battlefield, "Test Emberwing");
    sc.card(A, Battlefield, "Test Wild Patron");
    let wall = sc.card(B, Battlefield, "Test Wall");
    sc.card(A, Hand, "Test Reach");
    let mut s = Script::new(sc.build());
    s.cast("Test Reach")
        .target_object(drake)
        .target_object(wall)
        .pay()
        .pass_all();
    assert_eq!(hits(&s, drake, wall, 3), 1);
    assert_eq!(s.st.object(wall).damage_marked, 3);
    assert_eq!(s.st.player(A).life, 23);
}
#[test]
fn attack_trigger_uses_present_dragons_and_the_original_attacker() {
    for (walker, depart) in [
        (false, None),
        (true, None),
        (false, Some(true)),
        (true, Some(false)),
    ] {
        let mut sc = scene(GUARD);
        sc.turn(A, Step::BeginningOfCombat);
        let pw = sc.card(B, Battlefield, "Test Ember Guard");
        sc.counters(pw, CounterKind::LOYALTY, 4);
        let drake = sc.card(B, Battlefield, "Test Emberwing");
        let wall = sc.card(B, Battlefield, "Test Wall");
        let wolf = sc.card(A, Battlefield, "Test Wild Patron");
        sc.card(A, Battlefield, "Test Emberwing");
        sc.card(A, Hand, "Test Returning Mist");
        let mut s = Script::new(sc.build());
        let words = rules_text(s.st.card_def(pw)).join(" ");
        assert!(
            words.contains("Dragon") && words.contains("1 damage"),
            "{words}"
        );
        s.pass_all().pick("attack", |_, o| {
            *o == if walker {
                OptionDesc::AttackPlaneswalker {
                    attacker: wolf,
                    planeswalker: pw,
                }
            } else {
                OptionDesc::Attack {
                    attacker: wolf,
                    defender: B,
                }
            }
        });
        s.respond(engine_core::Response::Pick(vec![]));
        assert_eq!(s.st.stack.len(), 1);
        if let Some(attacker) = depart {
            s.cast("Test Returning Mist")
                .target_object(if attacker { wolf } else { drake })
                .pay()
                .pass_all();
        }
        let mut g = Script::new(load_json(&save_json(&s.st)).unwrap());
        g.pass_all();
        assert_eq!(hits(&g, drake, wolf, 1), usize::from(depart.is_none()));
        assert_eq!(hits(&g, wall, wolf, 1), usize::from(depart != Some(true)));
        assert_eq!(g.st.player(B).life, if depart.is_none() { 21 } else { 20 });
    }
}
#[test]
fn block_unsupported_sources_and_destination_links() {
    for bad in [
        WAVE.replace("EachToItself$ True", "EachToItself$ False"),
        WAVE.replace("Count$CardPower", "Count$CardToughness"),
        WAVE.replace("ValidCards$ Creature", "ValidCards$ Artifact"),
        GUARD.replace("TriggeredAttackerLKICopy", "Self"),
        PACK.replace("Defined$ Targeted", "Defined$ Remembered"),
        PACK.replace("ValidTgts$ Creature.YouDontCtrl", "ValidTgts$ Player"),
        GROW.replace("Valid Creature.modified+YouCtrl", "Remembered"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
