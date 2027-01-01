//! D-2415. CR 106.4, 508.3a, 605.1b, 608.2h, 702.151.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, Response, layers::chars,
    mana::ManaType::Green, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Cypress Saw";
const CRITTER: &str = "Test Cypress Wolf";
const WATCH: &str = "Name:Test Cypress Saw\nManaCost:2\nTypes:Artifact Creature Equipment Fox\nPT:2/3\n\
 T:Mode$ Attacks | ValidCard$ Card.Self,Creature.EquippedBy | Execute$ Yield | TriggerDescription$ Text.\n\
 SVar:Yield:DB$ Mana | Produced$ G | Amount$ Total | PersistentMana$ True\n\
 SVar:Total:TriggeredAttacker$CardPower\nK:Reconfigure:1\nOracle:Reconfigure {1}";
const WOLF: &str = "Name:Test Cypress Wolf\nManaCost:1\nTypes:Creature Wolf\nPT:4/4\nOracle:";
const LIFT: &str = "Name:Test Cypress Wind\nManaCost:0\nTypes:Instant\nA:SP$ Pump | ValidTgts$ Creature | NumAtt$ +1 | SpellDescription$ Text.\nOracle:Text.";
const DROP: &str = "Name:Test Cypress Fall\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Permanent | SpellDescription$ Text.\nOracle:Text.";
const SHRINK: &str = "Name:Test Cypress Fog\nManaCost:0\nTypes:Instant\nA:SP$ Pump | ValidTgts$ Creature | NumAtt$ -6 | SpellDescription$ Text.\nOracle:Text.";

fn scene(watch: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[watch, WOLF, LIFT, DROP, SHRINK], &[]),
        2415,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 9);
    }
    sc
}

// CR 702.151b. Attaching starts a duration that removes the creature type.
fn attach(sc: &mut Scenario, aura: ObjectId, to: ObjectId) {
    use engine_core::actions::{GameAction, execute};
    execute(&mut sc.st, GameAction::Attach { aura, to });
}

fn attack(s: &mut Script, attacker: ObjectId) {
    s.pass_all().pass_all();
    let option = OptionDesc::Attack {
        attacker,
        defender: B,
    };
    while s.kind() == ChoiceKind::DeclareAttackers && !s.options().contains(&option) {
        s.respond(Response::Pick(vec![]));
    }
    s.pick("attack", |_, o| *o == option);
    while s.kind() == ChoiceKind::DeclareAttackers {
        s.respond(Response::Pick(vec![]));
    }
}

fn green(s: &Script, p: PlayerId) -> u32 {
    s.st.player(p).mana_pool.amounts[Green.index()]
}

#[test]
fn the_attack_trigger_allows_responses_and_reads_the_actual_attackers_last_power() {
    for host in [false, true] {
        for gone in [false, true] {
            let mut sc = scene(WATCH);
            let gear = sc.card(A, Battlefield, NAME);
            let attacker = if host {
                sc.card(A, Battlefield, "Forest");
                sc.card(A, Battlefield, CRITTER)
            } else {
                gear
            };
            sc.cards(A, Hand, &["Test Cypress Wind", "Test Cypress Fall"]);
            let mut s = Script::new(sc.build());
            let words = rules_text(s.st.card_def(gear)).join(" ");
            assert!(
                words.contains("or the equipped creature") && words.contains("power"),
                "{words}"
            );
            if host {
                s.activate(NAME).target_object(attacker).pay().pass_all();
            }
            attack(&mut s, attacker);
            assert_eq!(s.st.stack.len(), 1);
            assert_eq!(green(&s, A), 0);
            s.cast("Test Cypress Wind")
                .target_object(attacker)
                .pass_all();
            if gone {
                s.cast("Test Cypress Fall")
                    .target_object(attacker)
                    .pass_all();
            }
            s.st = load_json(&save_json(&s.st)).unwrap();
            s.pass_all();
            assert_eq!(green(&s, A), if host { 5 } else { 3 });
            assert_eq!(green(&s, B), 0);
        }
    }
}

#[test]
fn the_trigger_controller_keeps_only_the_added_mana_through_the_turn() {
    let mut sc = scene(WATCH);
    let gear = sc.card(B, Battlefield, NAME);
    let wolf = sc.card(A, Battlefield, CRITTER);
    attach(&mut sc, gear, wolf);
    sc.card(B, Battlefield, "Forest");
    let mut s = Script::new(sc.build());
    attack(&mut s, wolf);
    s.pass_all();
    assert_eq!(green(&s, A), 0);
    assert_eq!(green(&s, B), 4);
    s.pass().tap("Forest", Green);
    assert_eq!(green(&s, B), 5);
    s.st = load_json(&save_json(&s.st)).unwrap();
    let mut saw_main = false;
    for _ in 0..60 {
        if s.st.turn.active == B {
            break;
        }
        if s.st.turn.step == Step::PostcombatMain {
            saw_main = true;
            assert_eq!(green(&s, B), 4);
        }
        match s.kind() {
            ChoiceKind::Priority => s.pass(),
            ChoiceKind::DeclareBlockers => s.respond(Response::Pick(vec![])),
            k => panic!("unexpected {k:?}"),
        };
    }
    assert!(saw_main);
    assert_eq!(s.st.turn.active, B);
    assert_eq!(green(&s, B), 0);
}

#[test]
fn removing_the_equipment_does_not_change_the_attacker_and_negative_power_adds_nothing() {
    let reversed = WATCH.replace(
        "Card.Self,Creature.EquippedBy",
        "Creature.EquippedBy,Card.Self",
    );
    for shrink in [false, true] {
        let mut sc = scene(&reversed);
        let gear = sc.card(A, Battlefield, NAME);
        let wolf = sc.card(A, Battlefield, CRITTER);
        attach(&mut sc, gear, wolf);
        sc.cards(A, Hand, &["Test Cypress Fall", "Test Cypress Fog"]);
        let mut s = Script::new(sc.build());
        attack(&mut s, wolf);
        s.cast("Test Cypress Fall").target_object(gear).pass_all();
        if shrink {
            s.cast("Test Cypress Fog").target_object(wolf).pass_all();
        }
        s.pass_all();
        assert_eq!(green(&s, A), if shrink { 0 } else { 4 });
    }
}

#[test]
fn another_attacker_unrelated_to_the_equipment_does_not_trigger() {
    let mut sc = scene(WATCH);
    let gear = sc.card(A, Battlefield, NAME);
    let wolf = sc.card(A, Battlefield, CRITTER);
    attach(&mut sc, gear, wolf);
    let other = sc.card(A, Battlefield, CRITTER);
    let mut s = Script::new(sc.build());
    attack(&mut s, other);
    assert!(s.st.stack.is_empty());
    assert_eq!(green(&s, A), 0);
}

#[test]
fn a_pump_uses_the_same_attacker_in_both_roles() {
    let watch = WATCH
        .replace(
            "DB$ Mana | Produced$ G | Amount$ Total | PersistentMana$ True",
            "DB$ Pump | Defined$ TriggeredAttackerLKICopy | NumAtt$ +2",
        )
        .replace("SVar:Total:TriggeredAttacker$CardPower\n", "");
    for host in [false, true] {
        let mut sc = scene(&watch);
        let gear = sc.card(A, Battlefield, NAME);
        let attacker = if host {
            let wolf = sc.card(A, Battlefield, CRITTER);
            attach(&mut sc, gear, wolf);
            wolf
        } else {
            gear
        };
        let mut s = Script::new(sc.build());
        attack(&mut s, attacker);
        s.pass_all();
        assert_eq!(chars(&s.st, attacker).power, Some(if host { 6 } else { 4 }));
    }
}

#[test]
fn wrong_relationships_and_unbound_mana_inputs_stay_blocked() {
    for bad in [
        WATCH.replace("Creature.EquippedBy", "Creature.EnchantedBy"),
        WATCH
            .replace("Equipment Fox", "Fox")
            .replace("K:Reconfigure:1\n", ""),
        WATCH.replace("TriggeredAttacker$", "TriggeredBlocker$"),
        WATCH.replace("Creature.EquippedBy", "Creature.EquippedBy+YouCtrl"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
