//! D-1634. See docs/rules-notes/d1634-excess-damage-triggers.md.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, Response, player_view,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const WATCH: &str = "Name:Test Cinder Dial\nManaCost:2\nTypes:Enchantment\n\
T:Mode$ ExcessDamage | ValidTarget$ Creature.OppCtrl,Planeswalker.OppCtrl | CombatDamage$ False | TriggerZones$ Battlefield | Execute$ Gain | TriggerDescription$ Text.\n\
SVar:Gain:DB$ GainLife | LifeAmount$ X\nSVar:X:TriggerCount$DamageAmount\nOracle:Text.";
const GROUP: &str = "Name:Test Cinder Dial\nManaCost:2\nTypes:Enchantment\n\
T:Mode$ ExcessDamageAll | ValidTarget$ Creature.OppCtrl | CombatDamage$ False | TriggerZones$ Battlefield | Execute$ Gain | TriggerDescription$ Text.\n\
SVar:Gain:DB$ GainLife | LifeAmount$ 1\nOracle:Text.";
const WOLF: &str = "Name:Test Cinder Wolf\nManaCost:2\nTypes:Creature Wolf\nPT:5/3\nOracle:";
const WALL: &str = "Name:Test Cinder Wall\nManaCost:2\nTypes:Creature Wall\nPT:0/2\nK:Indestructible\nOracle:Indestructible";
const WALKER: &str = "Name:Test Cinder Walker\nManaCost:2\nTypes:Legendary Planeswalker Toy\nLoyalty:2\nA:AB$ Draw | Cost$ AddCounter<0/LOYALTY> | Planeswalker$ True | NumCards$ 1 | SpellDescription$ Text.\nOracle:Text.";
const HIT: &str = "Name:Test Cinder Hit\nManaCost:0\nTypes:Instant\nA:SP$ DealDamage | ValidTgts$ Any | NumDmg$ 5 | SpellDescription$ Text.\nOracle:Text.";
const HAIL: &str = "Name:Test Cinder Hail\nManaCost:0\nTypes:Instant\nA:SP$ DamageAll | ValidCards$ Creature | NumDmg$ 5 | SpellDescription$ Text.\nOracle:Text.";
const ARMY: (&str, &str) = (
    "b_0_0_orc_army",
    "Name:Test Cinder Band\nManaCost:no cost\nColors:black\nTypes:Creature Orc Army\nPT:0/0\nOracle:",
);
fn scene(watch: &str) -> (Scenario, ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[watch, WOLF, WALL, WALKER, HIT, HAIL], &[ARMY]),
        1634,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B, C] {
        sc.library(p, "Forest", 8);
    }
    sc.cards(A, Hand, &["Test Cinder Hit", "Test Cinder Hail"]);
    let source = sc.card(A, Battlefield, "Test Cinder Dial");
    (sc, source)
}
#[test]
fn measure_per_recipient_or_once_for_the_group_only_after_prevention() {
    for grouped in [false, true] {
        let (mut sc, source) = scene(if grouped { GROUP } else { WATCH });
        sc.card(A, Battlefield, "Test Cinder Wolf");
        let wolf = sc.card(B, Battlefield, "Test Cinder Wolf");
        let shield = sc.card(B, Battlefield, "Test Cinder Wolf");
        sc.counters(shield, CounterKind::SHIELD, 1);
        let wall = sc.card(C, Battlefield, "Test Cinder Wall");
        sc.st.objects.get_mut(&wall).unwrap().damage_marked = 1;
        let mut s = Script::new(sc.build());
        let words = rules_text(s.st.card_def(source)).join(" ");
        assert!(words.contains("excess noncombat damage"), "{words}");
        s.cast("Test Cinder Hail").pay().pass_all();
        if grouped {
            assert_eq!(s.st.stack.len(), 1);
            assert_eq!(s.st.stack[0].subject, None);
            assert!(words.contains("one or more"), "{words}");
        } else {
            assert_eq!(s.kind(), ChoiceKind::OrderTriggers);
            s.respond(Response::Order(vec![1, 0]));
            for (id, n) in [(wolf, 2), (wall, 4)] {
                assert!(
                    s.st.stack
                        .iter()
                        .any(|so| so.subject == Some(id) && so.facts.amount == n)
                );
            }
        }
        assert_eq!(s.st.object(shield).damage_marked, 0);
        assert_eq!(s.st.object(wall).damage_marked, 6);
        let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
        let mark = s.events.len();
        for g in [&mut s, &mut replay] {
            while !g.st.stack.is_empty() {
                g.pass_all();
            }
            assert_eq!(g.st.player(A).life, if grouped { 41 } else { 46 });
        }
        assert_eq!(s.events[mark..], replay.events);
        assert_eq!(s.st.state_hash(), replay.st.state_hash());
        assert_eq!(player_view(&s.st, B), player_view(&replay.st, B));
    }
}
#[test]
fn pre_damage_loyalty_and_exact_lethal() {
    for exact in [false, true] {
        let (mut sc, _) = scene(WATCH);
        let walker = sc.card(B, Battlefield, "Test Cinder Walker");
        sc.counters(walker, CounterKind::LOYALTY, if exact { 5 } else { 2 });
        let mut s = Script::new(sc.build());
        s.cast("Test Cinder Hit")
            .target_object(walker)
            .pay()
            .pass_all();
        assert_eq!(s.st.stack.len(), usize::from(!exact));
        if !exact {
            s.pass_all();
        }
        assert_eq!(s.st.player(A).life, if exact { 40 } else { 43 });
    }
}
#[test]
fn excess_amount_can_amass_but_combat_does_not_trigger() {
    let amass = WATCH
        .replace("Creature.OppCtrl,Planeswalker.OppCtrl", "Creature.OppCtrl")
        .replace("GainLife | LifeAmount$ X", "Amass | Type$ Orc | Num$ X");
    let (mut sc, _) = scene(&amass);
    let wall = sc.card(B, Battlefield, "Test Cinder Wall");
    let wolf = sc.card(A, Battlefield, "Test Cinder Wolf");
    let mut s = Script::new(sc.build());
    s.cast("Test Cinder Hit")
        .target_object(wall)
        .pay()
        .pass_all()
        .pass_all();
    let army = s.find(A, Battlefield, "Test Cinder Band").unwrap();
    assert_eq!(s.st.object(army).counters_of(CounterKind::PlusOne), 3);
    s.pass_all().pass_all().pick("attack", |_, o| {
        *o == OptionDesc::Attack {
            attacker: wolf,
            defender: B,
        }
    });
    if s.kind() == ChoiceKind::DeclareAttackers {
        s.respond(Response::Pick(vec![]));
    }
    s.pass_all().pick("block", |_, o| {
        *o == OptionDesc::Block {
            attacker: wolf,
            blocker: wall,
        }
    });
    s.pass_all();
    assert!(s.st.stack.is_empty());
    assert_eq!(s.st.object(wall).damage_marked, 10);
}
#[test]
fn reject_missing_damage_conditions_or_group_amount() {
    for bad in [
        WATCH.replace("CombatDamage$ False", "CombatDamage$ True"),
        WATCH.replace("CombatDamage$ False | ", ""),
        WATCH.replace("Creature.OppCtrl", "Creature.YouCtrl"),
        WATCH.replace("ValidTarget$", "ValidSource$ Creature | ValidTarget$"),
        WATCH
            .replace("ExcessDamage", "ExcessDamageAll")
            .replace(",Planeswalker.OppCtrl", ""),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
