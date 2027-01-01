//! D-435. See docs/rules-notes/d435-mentor.md.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, Response, stack::Target,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Marshal";
const SMALL: &str = "Test Scout";
const KNIGHT: &str = "Name:Test Marshal\nManaCost:1\nTypes:Artifact Creature Knight\nPT:3/3\nK:Mentor\nOracle:Mentor";
const SCOUT: &str = "Name:Test Scout\nManaCost:0\nTypes:Creature Elf\nPT:2/2\nOracle:";
const GUARD: &str = "Name:Test Guard\nManaCost:0\nTypes:Creature Elf\nPT:3/3\nOracle:";
const SHADE: &str =
    "Name:Test Shade\nManaCost:0\nTypes:Creature Elf\nPT:1/1\nK:Shroud\nOracle:Shroud";
const DESTROY: &str = "Name:Test Storm\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const BOOST: &str = "Name:Test Boost\nManaCost:0\nTypes:Instant\nA:SP$ Pump | ValidTgts$ Creature | NumAtt$ +1 | SpellDescription$ Text.\nOracle:Text.";
const LOWER: &str = "Name:Test Weaken\nManaCost:0\nTypes:Instant\nA:SP$ Pump | ValidTgts$ Creature | NumAtt$ -1 | SpellDescription$ Text.\nOracle:Text.";
const LEAVE: &str = "Name:Test Truce\nManaCost:0\nTypes:Instant\nA:SP$ RemoveFromCombat | ValidTgts$ Creature.attacking,Creature.blocking | SpellDescription$ Text.\nOracle:Text.";
const GRANT: &str = "Name:Test Drum\nManaCost:1\nTypes:Artifact\nS:Mode$ Continuous | Affected$ Creature.Artifact+YouCtrl | AddKeyword$ Mentor | Description$ Text.\nOracle:Text.";
fn scene(negative: bool) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(
            &[
                &KNIGHT.replace("3/3", if negative { "-1/3" } else { "3/3" }),
                &SCOUT.replace("2/2", if negative { "-2/2" } else { "2/2" }),
                GUARD,
                SHADE,
                DESTROY,
                BOOST,
                LOWER,
                LEAVE,
                GRANT,
            ],
            &[],
        ),
        435,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    sc.turn(A, Step::BeginningOfCombat);
    sc
}
fn attack(sc: Scenario, ids: &[ObjectId]) -> Script {
    let mut s = Script::new(sc.build());
    s.pass_all();
    for &attacker in ids {
        s.pick("attack", |_, o| {
            *o == OptionDesc::Attack {
                attacker,
                defender: B,
            }
        });
    }
    s
}
#[test]
fn cr_702_134a_only_attacking_targetable_creatures_of_strictly_lesser_power() {
    for negative in [true, false] {
        let mut sc = scene(negative);
        let ids = sc.cards(A, Battlefield, &[NAME, SMALL, "Test Guard", "Test Shade"]);
        sc.card(B, Battlefield, SMALL);
        let mut s = attack(sc, &ids);
        let text = rules_text(s.st.card_def(ids[0])).join(" ");
        assert!(
            text.contains("Mentor") && text.contains("target attacking creature with lesser power"),
            "{text}"
        );
        assert!(matches!(s.kind(), ChoiceKind::ChooseTargets { .. }));
        assert_eq!(
            s.options(),
            [OptionDesc::Target {
                target: Target::Object(ids[1])
            }]
        );
        s.target_object(ids[1]).pass_all();
        assert_eq!(s.st.object(ids[1]).counters_of(CounterKind::PlusOne), 1);
    }
}
#[test]
fn cr_603_3d_no_legal_target() {
    let mut sc = scene(false);
    let ids = sc.cards(A, Battlefield, &[NAME, "Test Guard"]);
    let s = attack(sc, &ids);
    assert_eq!(s.kind(), ChoiceKind::Priority);
    assert!(s.st.stack.is_empty());
}
#[test]
fn cr_608_2b_recheck_power_attack_status_and_source_lki() {
    for (name, i, expected) in [
        ("Test Boost", 1, 0),
        ("Test Weaken", 0, 0),
        ("Test Truce", 1, 0),
        ("Test Truce", 0, 1),
        ("Test Storm", 0, 1),
    ] {
        let mut sc = scene(false);
        let ids = sc.cards(A, Battlefield, &[NAME, SMALL]);
        sc.card(A, Hand, name);
        let mut s = attack(sc, &ids);
        s.target_object(ids[1])
            .cast(name)
            .target_object(ids[i])
            .pay()
            .pass_all();
        let mut loaded = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut loaded] {
            g.pass_all();
            assert_eq!(
                g.st.object(ids[1]).counters_of(CounterKind::PlusOne),
                expected,
                "{name} on {i}"
            );
        }
        assert_eq!(s.st.state_hash(), loaded.st.state_hash());
    }
}
#[test]
fn cr_702_134b_the_second_trigger_loses_its_target_after_the_first() {
    let mut sc = scene(false);
    sc.card(A, Battlefield, "Test Drum");
    let ids = sc.cards(A, Battlefield, &[NAME, SMALL]);
    let mut s = attack(sc, &ids);
    assert_eq!(s.kind(), ChoiceKind::OrderTriggers);
    s.respond(Response::Order(vec![1, 0]));
    s.target_object(ids[1]).target_object(ids[1]);
    assert_eq!(s.st.stack.len(), 2);
    s.pass_all().pass_all();
    assert_eq!(s.st.object(ids[1]).counters_of(CounterKind::PlusOne), 1);
}
#[test]
fn malformed_or_related_keywords_stay_blocked() {
    for s in ["Mentor:2", "Mentors", "Mentor:Creature"] {
        assert!(!forge_test_blockers(&KNIGHT.replace("K:Mentor", &format!("K:{s}"))).is_empty());
    }
}
