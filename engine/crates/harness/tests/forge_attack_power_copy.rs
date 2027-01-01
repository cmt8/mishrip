//! D-1764. A strict power limit applies again on resolution.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, Response, layers::chars,
    stack::Target, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const OWL: &str = "Name:Test Lantern Owl\nManaCost:3\nTypes:Creature Bird\nPT:3/6\nK:Haste\n\
S:Mode$ Continuous | Affected$ Creature.YouCtrl | AddKeyword$ Prowess | Description$ Text.\n\
T:Mode$ Attacks | ValidCard$ Card.Self | Execute$ Lift | TriggerDescription$ Text.\n\
SVar:Lift:DB$ ChangeZone | Origin$ Graveyard | Destination$ Exile | ValidTgts$ Card.nonCreature+nonLand+cmcLTX | RememberChanged$ True | SubAbility$ Borrow\n\
SVar:Borrow:DB$ Play | Defined$ Remembered | CopyCard$ True | Controller$ You | ValidSA$ Spell | WithoutManaCost$ True | Optional$ True | SubAbility$ Clear\n\
SVar:Clear:DB$ Cleanup | ClearRemembered$ True\nSVar:X:Count$CardPower\nOracle:Text.";
const HAZE: &str = "Name:Test Haze\nManaCost:0\nTypes:Instant\nA:SP$ Pump | ValidTgts$ Creature | NumAtt$ -1 | SpellDescription$ Text.\nOracle:Text.";
const SNARE: &str = "Name:Test Snare\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const JAR: &str = "Name:Test Glass Jar\nManaCost:2\nTypes:Artifact\nAlternateMode:Modal\nOracle:\n\nALTERNATE\n\nName:Test Glass Shore\nManaCost:no cost\nTypes:Land\nOracle:";
const BELL: &str = "Name:Test Bell\nManaCost:3\nTypes:Artifact\nOracle:";
const CAT: &str = "Name:Test Kitten\nManaCost:1\nTypes:Creature Cat\nPT:1/1\nOracle:";

fn attack() -> (Script, ObjectId, ObjectId, ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[OWL, HAZE, SNARE, JAR, BELL, CAT], &[]),
        1764,
    );
    sc.turn(A, Step::BeginningOfCombat);
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    let owl = sc.card(A, Battlefield, "Test Lantern Owl");
    sc.cards(B, Hand, &["Test Haze", "Test Snare"]);
    let jar = sc.card(B, Graveyard, "Test Glass Jar");
    let own = sc.card(A, Graveyard, "Test Haze");
    sc.cards(A, Graveyard, &["Test Kitten", "Test Bell", "Forest"]);
    let mut s = Script::new(sc.build());
    let words = rules_text(s.st.card_def(owl)).join(" ");
    assert!(
        words.contains("less than") && words.contains("power"),
        "{words}"
    );
    s.pass_all().pick("attack", |_, o| {
        *o == OptionDesc::Attack {
            attacker: owl,
            defender: B,
        }
    });
    assert_eq!(s.options().len(), 2);
    for id in [own, jar] {
        assert!(s.options().contains(&OptionDesc::Target {
            target: Target::Object(id)
        }));
    }
    (s, owl, jar, own)
}

#[test]
fn free_copy_is_a_spell_and_triggers_prowess() {
    let (mut s, owl, jar, _) = attack();
    s.target_object(jar).pass_all();
    assert!(matches!(s.kind(), ChoiceKind::PlayNow { free: true, .. }));
    let [OptionDesc::Card { card }] = s.options() else {
        panic!("land face must not be offered")
    };
    assert!(s.st.object(*card).spell_copy);
    let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut replay] {
        g.respond(Response::Pick(vec![0]));
        assert_eq!(g.st.stack.len(), 2);
        g.pass_all();
        assert_eq!(chars(&g.st, owl).power, Some(4));
        g.pass_all();
        let token = g.find(A, Battlefield, "Test Glass Jar").unwrap();
        assert!(g.st.object(token).is_token);
        assert_eq!(g.st.zones.exile.len(), 1);
        assert!(g.find(B, Exile, "Test Glass Jar").is_some());
    }
    assert_eq!(s.st.state_hash(), replay.st.state_hash());
}

#[test]
fn equal_power_is_illegal_even_if_the_attacker_then_leaves() {
    for shrink in [false, true] {
        for leave in [false, true] {
            let (mut s, owl, jar, _) = attack();
            s.target_object(jar);
            if shrink {
                s.pass()
                    .cast("Test Haze")
                    .target_object(owl)
                    .pay()
                    .pass_all();
            }
            if leave {
                s.pass()
                    .cast("Test Snare")
                    .target_object(owl)
                    .pay()
                    .pass_all();
            }
            s.pass_all();
            if !shrink {
                assert!(matches!(s.kind(), ChoiceKind::PlayNow { free: true, .. }));
                s.respond(Response::Pick(vec![]));
            }
            assert_eq!(
                s.count(|e| matches!(e, Event::Fizzled { .. })),
                usize::from(shrink)
            );
            assert_eq!(s.find(B, Graveyard, "Test Glass Jar").is_some(), shrink);
            assert_eq!(s.st.zones.exile.len(), usize::from(!shrink));
            assert!(s.st.stack.is_empty());
        }
    }
}

#[test]
fn only_reviewed_spell_only_actions_and_known_power_sources() {
    assert!(forge_test_blockers(OWL).is_empty());
    for (old, new) in [
        ("ValidSA$ Spell | ", ""),
        ("Count$CardPower", "Count$CardToughness"),
        ("Card.Self", "Creature.YouCtrl"),
        ("cmcLTX", "cmcLEX"),
    ] {
        assert!(
            !forge_test_blockers(&OWL.replace(old, new)).is_empty(),
            "{new}"
        );
    }
}
