//! D-342. See docs/rules-notes/d342-combat-power.md.
use card_model::CounterKind;
use engine_core::{
    GameConfig, ObjectId, OptionDesc, PlayerId, player_view, testing::Scenario, turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const SELF: &str = "Name:Test Hill Fox\nManaCost:1\nTypes:Creature Fox\nPT:2/4\n\
 S:Mode$ CantBlockBy | ValidAttacker$ Creature.Self | ValidBlocker$ Creature.powerLTX | Description$ Text.\n\
 SVar:X:Count$CardPower\nOracle:Text.";
const ALL: &str = "Name:Test Hill Fox\nManaCost:1\nTypes:Creature Fox\nPT:2/4\n\
 S:Mode$ CantBlockBy | ValidAttacker$ Creature.YouCtrl | ValidBlocker$ Creature.YouDontCtrl+powerLTX | Description$ Text.\n\
 SVar:X:Count$CardPower\nOracle:Text.";
const HAND: &str = "Name:Test Hill Gate\nManaCost:1\nTypes:Artifact\n\
 S:Mode$ CantAttack | ValidCard$ Creature.powerGTX | Description$ Text.\n\
 SVar:X:Count$ValidHand Card.YouOwn\nOracle:Text.";
const PUMP: &str = "Name:Test Hill Sprint\nManaCost:0\nTypes:Instant\nA:SP$ Pump | ValidTgts$ Creature | NumAtt$ +2 | NumDef$ +0 | SpellDescription$ Text.\nOracle:Text.";
const KILL: &str = "Name:Test Hill Fall\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const BEAR: &str = "Name:Test Hill Bear\nManaCost:2\nTypes:Creature Bear\nPT:2/3\nOracle:";
const SMALL: &str = "Name:Test Hill Pup\nManaCost:1\nTypes:Creature Dog\nPT:-2/2\nOracle:";

fn scenario(ability: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[ability, PUMP, KILL, BEAR, SMALL], &[]),
        342,
    );
    for p in [A, B, C] {
        sc.library(p, "Forest", 8);
    }
    sc.turn(A, Step::BeginningOfCombat);
    sc
}
fn attack(s: &mut Script, id: ObjectId) {
    s.pass_all();
    s.pick("attack", |_, o| {
        *o == OptionDesc::Attack {
            attacker: id,
            defender: B,
        }
    });
}
fn may_block(s: &Script, id: ObjectId) -> bool {
    s.has(|_, o| matches!(o,OptionDesc::Block{blocker,..} if *blocker==id))
}

#[test]
fn a_nonattacking_source_supplies_current_power_at_the_block_declaration() {
    for (controller, action, permitted) in [
        (A, "none", true),
        (A, "pump", false),
        (A, "bigger", false),
        (A, "destroy", true),
        (C, "bigger", true),
    ] {
        let mut sc = scenario(ALL);
        let source = sc.card(controller, Battlefield, "Test Hill Fox");
        sc.tapped(source);
        if matches!(action, "bigger" | "destroy") {
            sc.counters(source, CounterKind::PlusOne, 1);
        }
        let bear = sc.card(A, Battlefield, "Test Hill Bear");
        let blocker = sc.card(B, Battlefield, "Test Hill Bear");
        sc.cards(A, Hand, &["Test Hill Sprint", "Test Hill Fall"]);
        let mut s = Script::new(sc.build());
        attack(&mut s, bear);
        match action {
            "pump" => {
                s.cast("Test Hill Sprint")
                    .target_object(source)
                    .pay()
                    .pass_all();
            }
            "destroy" => {
                s.cast("Test Hill Fall")
                    .target_object(source)
                    .pay()
                    .pass_all();
            }
            _ => {}
        }
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        let i = s.events.len();
        s.pass_all();
        saved.pass_all();
        assert_eq!(s.events[i..], saved.events);
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
        assert_eq!(may_block(&s, blocker), permitted, "{controller:?} {action}");
        assert_eq!(may_block(&saved, blocker), permitted);
    }
}

#[test]
fn signed_power_is_compared_strictly_in_both_directions() {
    for (test, weaker, stronger) in [("LT", false, true), ("GT", true, false)] {
        let text = SELF
            .replace("powerLTX", &format!("power{test}X"))
            .replace("PT:2/4", "PT:-1/4");
        for (plus, allowed) in [(0, weaker), (1, true), (2, stronger)] {
            let mut sc = scenario(&text);
            let attacker = sc.card(A, Battlefield, "Test Hill Fox");
            let blocker = sc.card(B, Battlefield, "Test Hill Pup");
            sc.counters(blocker, CounterKind::PlusOne, plus);
            let mut s = Script::new(sc.build());
            attack(&mut s, attacker);
            s.pass_all();
            assert_eq!(may_block(&s, blocker), allowed, "{test} {plus}");
        }
    }
}

#[test]
fn blocker_restrictions_compare_the_attacker_to_the_blocker() {
    let text = SELF.replace(
        "Creature.Self | ValidBlocker$ Creature.powerLTX",
        "Creature.powerGTX | ValidBlocker$ Creature.Self",
    );
    for plus in [0, 1] {
        let mut sc = scenario(&text);
        let bear = sc.card(A, Battlefield, "Test Hill Bear");
        let fox = sc.card(B, Battlefield, "Test Hill Fox");
        sc.counters(bear, CounterKind::PlusOne, plus);
        let mut s = Script::new(sc.build());
        attack(&mut s, bear);
        s.pass_all();
        assert_eq!(may_block(&s, fox), plus == 0);
    }
}

#[test]
fn the_limit_uses_the_source_controllers_hand_even_in_another_players_turn() {
    for controller in [A, B, C] {
        for count in [0, 1, 2] {
            for (name, allowed) in [("Test Hill Bear", count >= 2), ("Test Hill Pup", true)] {
                let mut sc = scenario(HAND);
                sc.card(controller, Battlefield, "Test Hill Gate");
                sc.cards(controller, Hand, &vec!["Forest"; count]);
                if controller != A {
                    sc.cards(A, Hand, &["Forest"; 4]);
                }
                let id = sc.card(A, Battlefield, name);
                let mut s = Script::new(sc.build());
                s.pass_all();
                assert_eq!(
                    s.has(|_, o| matches!(o,OptionDesc::Attack{attacker,..} if *attacker==id)),
                    allowed
                );
                let viewer = if controller == A { B } else { A };
                let view = player_view(&s.st, viewer);
                assert!(view.players[controller.index()].hand.is_none());
                assert!(view.revealed.is_empty());
            }
        }
    }
}

#[test]
fn unsupported_comparisons_or_wrong_variable_bindings_are_rejected() {
    for bad in [
        SELF.replace("CardPower", "CardToughness"),
        SELF.replace("powerLTX", "powerLEX"),
        SELF.replace("powerLTX", "powerLTX | ValidDefender$ Player.You"),
        ALL.replace("Creature.YouCtrl", "Creature.OppCtrl"),
        ALL.replace("Count$CardPower", "Remembered$CardPower"),
        HAND.replace("ValidHand Card.YouOwn", "ValidHand Card.OppOwn"),
        HAND.replace("powerGTX", "powerLTX"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
