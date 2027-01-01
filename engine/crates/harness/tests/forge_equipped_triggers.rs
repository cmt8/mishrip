//! D-619. See docs/rules-notes/d619-equipped-triggers.md.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, Event, GameConfig, PlayerId, Response, player_view, testing::Scenario, turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Checkpoint Scout";
const WATCH: &str = "Name:Test Checkpoint Scout\nManaCost:2\nTypes:Creature Scout\nPT:2/2\n\
 S:Mode$ Panharmonicon | ValidCard$ Card.Self+equipped,Equipment.Attached | Description$ Text.\n\
 T:Mode$ LifeGained | ValidPlayer$ Player | TriggerZones$ Battlefield | Execute$ Read | TriggerDescription$ Text.\n\
 SVar:Read:DB$ Draw | NumCards$ 1\n\
 T:Mode$ ChangesZone | Origin$ Battlefield | Destination$ Graveyard | ValidCard$ Card.Self | TriggerZones$ Battlefield | Execute$ Read | TriggerDescription$ Text.\n\
 Oracle:As long as Test Checkpoint Scout is equipped, if an ability of Test Checkpoint Scout or an Equipment attached to it triggers, that ability triggers an additional time.\\nWhenever a player gains life, draw a card.\\nWhen Test Checkpoint Scout dies, draw a card.";
const TOOL: &str = "Name:Test Checkpoint Key\nManaCost:1\nTypes:Artifact Equipment\nK:Equip:1\n\
 T:Mode$ LifeGained | ValidPlayer$ Player | TriggerZones$ Battlefield | Execute$ Learns | TriggerDescription$ Text.\n\
 SVar:Learns:DB$ Draw | NumCards$ 1\nOracle:Equip {1}\\nWhenever a player gains life, draw a card.";
const AURA: &str = "Name:Test Checkpoint Lamp\nManaCost:1\nTypes:Enchantment Aura\nK:Enchant:Creature\n\
 T:Mode$ LifeGained | ValidPlayer$ Player | TriggerZones$ Battlefield | Execute$ Learns | TriggerDescription$ Text.\n\
 SVar:Learns:DB$ Draw | NumCards$ 1\nOracle:Enchant creature\\nWhenever a player gains life, draw a card.";
const GAIN: &str = "Name:Test Checkpoint Drink\nManaCost:0\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:You gain 1 life.";
const BREAK: &str = "Name:Test Checkpoint Fall\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Permanent | SpellDescription$ Text.\nOracle:Destroy target permanent.";
const SWEEP: &str = "Name:Test Checkpoint Storm\nManaCost:0\nTypes:Sorcery\nA:SP$ DestroyAll | ValidCards$ Permanent | SpellDescription$ Text.\nOracle:Destroy all permanents.";
fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[WATCH, TOOL, AURA, GAIN, BREAK, SWEEP], &[]),
        619,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 16);
    }
    sc.cards(
        A,
        Hand,
        &[
            "Test Checkpoint Drink",
            "Test Checkpoint Fall",
            "Test Checkpoint Storm",
        ],
    );
    sc
}
fn order(s: &mut Script) {
    while s.kind() == ChoiceKind::OrderTriggers {
        assert!(
            player_view(&s.st, if s.who() == A { B } else { A })
                .decision
                .is_none()
        );
        s.respond(Response::Order((0..s.options().len()).collect()));
    }
}
#[test]
fn a_source_and_its_equipment_each_trigger_twice_even_under_different_controllers() {
    for n in 0..=2 {
        let mut sc = scene();
        let host = sc.card(A, Battlefield, NAME);
        let aura = sc.card(A, Battlefield, "Test Checkpoint Lamp");
        sc.attach(aura, host);
        let loose = sc.card(B, Battlefield, "Test Checkpoint Key");
        let gear: Vec<_> = (0..n)
            .map(|_| {
                let id = sc.card(B, Battlefield, "Test Checkpoint Key");
                sc.attach(id, host);
                id
            })
            .collect();
        let mut s = Script::new(sc.build());
        let text = rules_text(s.st.card_def(host)).join(" ");
        assert!(
            text.contains("is equipped") && text.contains("an Equipment attached to it"),
            "{text}"
        );
        s.cast("Test Checkpoint Drink").pass_all();
        let start = s.events.len();
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut saved] {
            order(g);
            let a = if n == 0 { 2 } else { 3 };
            let b = 1 + 2 * n;
            assert_eq!(g.st.stack.iter().filter(|so| so.controller == A).count(), a);
            assert_eq!(g.st.stack.iter().filter(|so| so.controller == B).count(), b);
            if let Some(&item) = gear.first() {
                g.cast("Test Checkpoint Fall")
                    .target_object(item)
                    .pass_all();
                assert_eq!(g.st.stack.len(), a + b);
            }
            for _ in 0..a + b {
                g.pass_all();
            }
            assert_eq!(g.st.zones.hands[B.index()].len(), b);
        }
        let times = |id| s.count(|e| matches!(e,Event::Triggered{source,..}if *source==id));
        assert_eq!(times(host), if n == 0 { 1 } else { 2 });
        assert_eq!(times(loose), 1);
        assert_eq!(times(aura), 1);
        for id in gear {
            assert_eq!(times(id), 2);
        }
        assert_eq!(&s.events[start..], saved.events);
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
    }
}
#[test]
fn a_death_trigger_uses_the_predeparture_attachment_snapshot() {
    for destroy_first in [true, false] {
        let mut sc = scene();
        let host = sc.card(A, Battlefield, NAME);
        let gear = sc.card(B, Battlefield, "Test Checkpoint Key");
        sc.attach(gear, host);
        let mut s = Script::new(sc.build());
        if destroy_first {
            s.cast("Test Checkpoint Fall")
                .target_object(gear)
                .pass_all();
        }
        s.cast("Test Checkpoint Storm").pass_all();
        order(&mut s);
        assert_eq!(s.st.stack.len(), if destroy_first { 1 } else { 2 });
    }
}
#[test]
fn differing_conditions_and_causes_stay_blocked() {
    for bad in [
        WATCH.replace("Self+equipped", "Self+enchanted"),
        WATCH.replace("Equipment.Attached", "Equipment.YouCtrl"),
        WATCH.replace("is equipped", "is enchanted"),
        WATCH.replace(
            "Equipment.Attached |",
            "Equipment.Attached | ValidZone$ Battlefield,Stack |",
        ),
        WATCH.replace(
            "Equipment.Attached |",
            "Equipment.Attached | ValidMode$ Attacks | ValidCause$ Creature |",
        ),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
