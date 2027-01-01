//! D-2019. An attack trigger changes the attacker at resolution.
use card_model::{Color, CounterKind, Keyword, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, Response, layers::chars,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const SKY:&str="Name:Test Prism Sky
ManaCost:1
Types:Enchantment
T:Mode$ Attacks | ValidCard$ Creature.YouCtrl+withFlying | TriggerZones$ Battlefield | Execute$ Shift | TriggerDescription$ Text.
SVar:Shift:DB$ Animate | Defined$ TriggeredAttackerLKICopy | Power$ 5 | Toughness$ 7 | Types$ Cat | Colors$ Green | Optional$ True
Oracle:Flying attackers change in addition to their other colors and types.";
const BIRD: &str = "Name:Test Tide Bird\nManaCost:U\nTypes:Creature Bird\nPT:1/2\nK:Flying\nK:Shroud\nOracle:Flying, shroud";
const CAT: &str = "Name:Test Tide Cat\nManaCost:W\nTypes:Creature Cat\nPT:3/4\nOracle:";

fn attack() -> (Script, ObjectId, ObjectId) {
    assert!(
        forge_test_blockers(SKY).is_empty(),
        "{:?}",
        forge_test_blockers(SKY)
    );
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[SKY, BIRD, CAT], &[]),
        2019,
    );
    sc.turn(A, Step::BeginningOfCombat);
    for p in [A, B] {
        sc.library(p, "Forest", 10);
    }
    let sky = sc.card(A, Battlefield, "Test Prism Sky");
    let bird = sc.card(A, Battlefield, "Test Tide Bird");
    sc.counters(bird, CounterKind::PlusOne, 1);
    let cat = sc.card(A, Battlefield, "Test Tide Cat");
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(sky)).join(" ");
    for part in ["may", "Cat", "green", "5/7"] {
        assert!(text.contains(part), "{text}");
    }
    s.pass_all();
    while s.kind() == ChoiceKind::DeclareAttackers {
        let next=s.options().iter().position(|o|matches!(o,OptionDesc::Attack{attacker,defender:B} if [bird,cat].contains(attacker)));
        s.respond(Response::Pick(next.into_iter().collect()));
    }
    assert_eq!(s.kind(), ChoiceKind::Priority);
    assert_eq!(s.st.stack.len(), 1);
    assert_eq!(chars(&s.st, bird).power, Some(2));
    (s, bird, cat)
}
#[test]
fn adding_colors_and_types_and_setting_base_are_one_optional_instruction() {
    for accept in [true, false] {
        let (mut s, bird, cat) = attack();
        s.pass_all();
        assert_eq!(s.kind(), ChoiceKind::MayAbility);
        assert_eq!(s.who(), A);
        let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut replay] {
            g.pick("change", |_, o| {
                *o == if accept {
                    OptionDesc::Accept
                } else {
                    OptionDesc::Decline
                }
            });
            let c = chars(&g.st, bird);
            assert!(c.has(Keyword::Flying) && c.has(Keyword::Shroud));
            assert!(c.colors.contains(&Color::Blue) && c.has_subtype("Bird"));
            assert_eq!(c.colors.contains(&Color::Green), accept);
            assert_eq!(c.has_subtype("Cat"), accept);
            assert_eq!(
                (c.power, c.toughness),
                if accept {
                    (Some(6), Some(8))
                } else {
                    (Some(2), Some(3))
                }
            );
            assert_eq!(chars(&g.st, cat).power, Some(3));
            for _ in 0..18 {
                if g.st.turn.active == B {
                    break;
                }
                assert_eq!(g.kind(), ChoiceKind::Priority);
                g.pass_all();
            }
            assert_eq!(g.st.turn.active, B);
            let c = chars(&g.st, bird);
            assert!(!c.has_subtype("Cat") && !c.colors.contains(&Color::Green));
            assert_eq!(c.power, Some(2));
        }
        assert_eq!(s.st.state_hash(), replay.st.state_hash());
    }
}
#[test]
fn reject_other_objects_choosers_and_unconfirmed_colors() {
    for bad in [
        SKY.replace("Optional$ True", "Optional$ Maybe"),
        SKY.replace(
            "Optional$ True",
            "Optional$ True | OptionalDecider$ Opponent",
        ),
        SKY.replace("TriggeredAttackerLKICopy", "TriggeredBlockerLKICopy"),
        SKY.replace("in addition to their other colors and types", "instead"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
