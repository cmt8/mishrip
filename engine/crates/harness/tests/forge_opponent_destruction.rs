//! D-1328. An actual destruction carries the controller of the responsible effect.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, Response, stack::Target,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const WARD: &str = "Name:Test Moss Ward\nManaCost:2\nTypes:Enchantment\n\
T:Mode$ Destroyed | ValidCauser$ Player.Opponent | ValidCard$ Permanent.nonCreature+YouCtrl | TriggerZones$ Battlefield | OptionalDecider$ You | Execute$ Answer | TriggerDescription$ Text.\n\
SVar:Answer:DB$ Destroy | ValidTgts$ Permanent | TargetsWithDefinedController$ TriggeredCauser\nOracle:Text.";
const SHRINE: &str = "Name:Test Moss Shrine\nManaCost:1\nTypes:Enchantment\nOracle:";
const FOX: &str = "Name:Test Moss Fox\nManaCost:3\nTypes:Enchantment Creature Fox\nPT:2/2\nOracle:";
const KILL: &str = "Name:Test Falling Stone\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Permanent | SpellDescription$ Text.\nOracle:Text.";
const SWEEP: &str = "Name:Test Moss Storm\nManaCost:0\nTypes:Instant\nA:SP$ DestroyAll | ValidCards$ Enchantment | SpellDescription$ Text.\nOracle:Text.";
const TAKE: &str = "Name:Test Moss Theft\nManaCost:0\nTypes:Instant\nA:SP$ GainControl | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const SAC: &str = "Name:Test Moss Gift\nManaCost:0\nTypes:Instant\nA:SP$ Sacrifice | ValidTgts$ Opponent | SacValid$ Enchantment | SpellDescription$ Text.\nOracle:Text.";
const ROD: &str = "Name:Test Cracked Rod\nManaCost:0\nTypes:Artifact\nA:AB$ Destroy | Cost$ T | ValidTgts$ Enchantment | SpellDescription$ Text.\nOracle:Text.";

fn scene(active: PlayerId) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[WARD, SHRINE, FOX, KILL, SWEEP, TAKE, SAC, ROD], &[]),
        1328,
    );
    sc.turn(active, Step::PrecombatMain);
    sc.card(A, Battlefield, "Test Moss Ward");
    for p in [A, B, C] {
        sc.library(p, "Forest", 5);
    }
    sc.card(C, Battlefield, "Island");
    sc
}
fn target(s: &mut Script, object: ObjectId) {
    assert_eq!(s.who(), A);
    assert_eq!(
        s.options(),
        [OptionDesc::Target {
            target: Target::Object(object)
        }]
    );
    s.st = load_json(&save_json(&s.st)).unwrap();
    s.target_object(object);
}
#[test]
fn destroying_the_observer_can_destroy_any_permanent_of_the_spell_controller() {
    for accept in [true, false] {
        let mut sc = scene(B);
        let forest = sc.card(B, Battlefield, "Forest");
        sc.card(B, Hand, "Test Falling Stone");
        let mut s = Script::new(sc.build());
        let text =
            rules_text(s.st.card_def(s.find(A, Battlefield, "Test Moss Ward").unwrap())).join(" ");
        assert!(
            text.contains("noncreature permanent") && text.contains("that player controls"),
            "{text}"
        );
        s.cast("Test Falling Stone")
            .target("Test Moss Ward")
            .pass_all();
        target(&mut s, forest);
        s.pass_all().pick("may destroy", |_, o| {
            matches!(o, OptionDesc::Accept) == accept
        });
        assert_eq!(s.find(B, Graveyard, "Forest").is_some(), accept);
        s.st.check_invariants().unwrap();
    }
}
#[test]
fn an_activation_can_trigger_it_and_control_is_rechecked() {
    let mut sc = scene(B);
    let rod = sc.card(B, Battlefield, "Test Cracked Rod");
    let fox = sc.card(B, Battlefield, "Test Moss Fox");
    sc.card(A, Battlefield, "Test Moss Shrine");
    sc.card(C, Hand, "Test Moss Theft");
    let mut s = Script::new(sc.build());
    s.activate("Test Cracked Rod")
        .target("Test Moss Shrine")
        .pay()
        .pass_all();
    assert_eq!(s.options().len(), 2);
    assert!(s.options().contains(&OptionDesc::Target {
        target: Target::Object(rod)
    }));
    s.target_object(fox)
        .pass()
        .cast("Test Moss Theft")
        .target_object(fox)
        .pass_all()
        .pass_all();
    assert_eq!(s.kind(), ChoiceKind::Priority);
    assert!(s.st.zones.battlefield.contains(&fox));
    assert!(s.st.stack.is_empty());
}
#[test]
fn simultaneous_destruction_looks_back_once_for_each_eligible_permanent() {
    let mut sc = scene(B);
    sc.card(A, Battlefield, "Test Moss Shrine");
    sc.card(A, Battlefield, "Test Moss Fox");
    sc.card(C, Battlefield, "Test Moss Shrine");
    sc.card(B, Hand, "Test Moss Storm");
    let land = sc.card(B, Battlefield, "Forest");
    let mut s = Script::new(sc.build());
    s.cast("Test Moss Storm").pass_all();
    while matches!(
        s.kind(),
        ChoiceKind::OrderGraveyard | ChoiceKind::OrderTriggers
    ) {
        s.respond(Response::Order((0..s.options().len()).collect()));
    }
    target(&mut s, land);
    target(&mut s, land);
    assert_eq!(s.st.stack.len(), 2);
    s.pass_all()
        .pick("destroy", |_, o| *o == OptionDesc::Accept)
        .pass_all();
    assert!(s.find(B, Graveyard, "Forest").is_some());
    assert!(s.st.stack.is_empty());
}
#[test]
fn no_trigger_for_sacrifice_creature_shield_or_your_own_spell() {
    for scenario in 0..4 {
        let p = if scenario == 3 { A } else { B };
        let mut sc = scene(p);
        sc.card(B, Battlefield, "Forest");
        if scenario == 0 {
            sc.card(B, Hand, "Test Moss Gift");
        } else {
            sc.card(p, Hand, "Test Falling Stone");
            let victim = sc.card(
                A,
                Battlefield,
                if scenario == 1 {
                    "Test Moss Fox"
                } else {
                    "Test Moss Shrine"
                },
            );
            if scenario == 2 {
                sc.counters(victim, CounterKind::SHIELD, 1);
            }
        }
        let mut s = Script::new(sc.build());
        if scenario == 0 {
            s.cast("Test Moss Gift").target_player(A).pass_all();
            if s.kind() != ChoiceKind::Priority {
                s.respond(Response::Pick(vec![0]));
            }
        } else {
            s.cast("Test Falling Stone")
                .target(if scenario == 1 {
                    "Test Moss Fox"
                } else {
                    "Test Moss Shrine"
                })
                .pass_all();
        }
        assert_eq!(s.count(|e| matches!(e, Event::Triggered { .. })), 0);
        assert!(s.st.stack.is_empty());
        assert_eq!(s.kind(), ChoiceKind::Priority);
        if scenario == 0 {
            assert!(s.find(A, Graveyard, "Test Moss Ward").is_some());
        }
        if scenario == 2 {
            assert!(s.find(A, Battlefield, "Test Moss Shrine").is_some());
        }
    }
}
#[test]
fn reject_different_causers_objects_and_event_references() {
    for (x, y) in [
        ("Player.Opponent", "Player.You"),
        ("Permanent.nonCreature+YouCtrl", "Permanent.YouCtrl"),
        ("TriggeredCauser", "TriggeredPlayer"),
        ("YouCtrl", "OppCtrl"),
    ] {
        assert!(!forge_test_blockers(&WARD.replace(x, y)).is_empty(), "{x}");
    }
}
