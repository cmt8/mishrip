//! D-748. See docs/rules-notes/d748-graveyard-mana-limit.md.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, Response, player_view, stack::Target,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Hollow Owl";
const OWL: &str = "Name:Test Hollow Owl\nManaCost:2\nTypes:Creature Bird\nPT:2/4\n\
 T:Mode$ Phase | Phase$ End of Turn | ValidPlayer$ You | TriggerZones$ Battlefield | Execute$ Back | TriggerDescription$ Text.\n\
 SVar:Back:DB$ ChangeZone | Origin$ Graveyard | Destination$ Battlefield | ValidTgts$ Creature.YouOwn+cmcLEX\n\
 SVar:X:Count$CardPower\nOracle:At the beginning of your end step, return target creature card with mana value less than or equal to Test Hollow Owl's power from your graveyard to the battlefield.";
const FOX: &str = "Name:Test Hollow Fox\nManaCost:2\nTypes:Creature Fox\nPT:2/2\nOracle:";
const DOG: &str = "Name:Test Hollow Dog\nManaCost:3\nTypes:Creature Dog\nPT:3/3\nOracle:";
const FADE: &str = "Name:Test Hollow Fade\nManaCost:0\nTypes:Instant\nA:SP$ Pump | ValidTgts$ Creature | NumAtt$ -3 | SpellDescription$ Text.\nOracle:Text.";
const KILL: &str = "Name:Test Hollow Blast\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const GAIN: &str = "Name:Test Hollow Rise\nManaCost:0\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 2 | SpellDescription$ Text.\nOracle:Text.";
const LOSE: &str = "Name:Test Hollow Fall\nManaCost:0\nTypes:Instant\nA:SP$ LoseLife | Defined$ You | LifeAmount$ 3 | SpellDescription$ Text.\nOracle:Text.";
fn scene(text: &str) -> (Script, ObjectId, ObjectId, ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[text, FOX, DOG, FADE, KILL, GAIN, LOSE], &[]),
        748,
    );
    sc.turn(A, Step::PostcombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    sc.cards(
        A,
        Hand,
        &[
            "Test Hollow Rise",
            "Test Hollow Fall",
            "Test Hollow Fade",
            "Test Hollow Blast",
        ],
    );
    let owl = sc.card(A, Battlefield, NAME);
    let fox = sc.card(A, Graveyard, "Test Hollow Fox");
    sc.card(A, Graveyard, "Test Hollow Dog");
    let land = sc.card(A, Graveyard, "Forest");
    sc.card(B, Graveyard, "Test Hollow Fox");
    (Script::new(sc.build()), owl, fox, land)
}
fn target(id: ObjectId) -> OptionDesc {
    OptionDesc::Target {
        target: Target::Object(id),
    }
}
#[test]
fn recheck_the_power_of_the_source_or_its_last_known_power() {
    for destroyed in [false, true] {
        for reduced in [false, true] {
            let (mut s, owl, fox, _) = scene(OWL);
            let words = rules_text(s.st.card_def(owl)).join(" ");
            assert!(words.contains("this creature's power"), "{words}");
            s.pass_all();
            assert_eq!(s.options(), [target(fox)]);
            s.target_object(fox);
            if reduced {
                s.cast("Test Hollow Fade")
                    .target_object(owl)
                    .pay()
                    .pass_all();
            }
            if destroyed {
                s.cast("Test Hollow Blast")
                    .target_object(owl)
                    .pay()
                    .pass_all();
            }
            let mark = s.events.len();
            let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
            for g in [&mut s, &mut saved] {
                g.pass_all();
                assert_eq!(
                    g.find(A, Battlefield, "Test Hollow Fox").is_some(),
                    !reduced
                );
                assert_eq!(g.st.still_there(fox), reduced);
            }
            assert_eq!(&s.events[mark..], saved.events);
            assert_eq!(s.st.state_hash(), saved.st.state_hash());
            assert_eq!(player_view(&s.st, B), player_view(&saved.st, B));
        }
    }
}
#[test]
fn optional_permanent_target_includes_zero_unless_power_is_negative() {
    let text = OWL.replace(
        "Creature.YouOwn+cmcLEX",
        "Permanent.YouOwn+cmcLEX | TargetMin$ 0 | TargetMax$ 1",
    );
    let (mut s, _, fox, land) = scene(&text);
    s.pass_all();
    assert_eq!(s.options(), [target(fox), target(land)]);
    s.respond(Response::Pick(vec![]));
    assert!(s.st.still_there(fox) && s.st.still_there(land));
    let (mut s, owl, _, _) = scene(&text);
    s.cast("Test Hollow Fade")
        .target_object(owl)
        .pay()
        .pass_all()
        .pass_all();
    assert!(!s.has(|_, o| matches!(o, OptionDesc::Target { .. })));
}
#[test]
fn use_actual_life_gained_this_turn_even_after_losing_life() {
    let text = OWL
        .replace("Creature.YouOwn+cmcLEX", "Creature.cmcLEX+YouOwn")
        .replace("Count$CardPower", "Count$LifeYouGainedThisTurn");
    for gain in [false, true] {
        let (mut s, owl, fox, _) = scene(&text);
        let words = rules_text(s.st.card_def(owl)).join(" ");
        assert!(words.contains("life you gained this turn"), "{words}");
        if gain {
            s.cast("Test Hollow Rise").pay().pass_all();
        }
        s.cast("Test Hollow Fall").pay().pass_all().pass_all();
        if gain {
            assert_eq!(s.options(), [target(fox)]);
            s.target_object(fox).pass_all();
            assert!(s.find(A, Battlefield, "Test Hollow Fox").is_some());
        } else {
            assert_eq!(s.kind(), ChoiceKind::Priority);
            assert!(s.st.stack.is_empty());
        }
    }
}
#[test]
fn reject_unbound_amounts_and_foreign_graveyards() {
    for text in [
        OWL.replace("Count$CardPower", "Count$CardToughness"),
        OWL.replace("YouOwn", "OppOwn"),
        OWL.replace("cmcLEX", "cmcLEX | TargetMax$ 2"),
        OWL.replace("SVar:X:", "SVar:Y:"),
    ] {
        assert!(!forge_test_blockers(&text).is_empty());
    }
}
#[test]
fn reflexive_return_can_target_a_zero_with_no_life_gained() {
    let text=OWL.replace("Execute$ Back","Execute$ MayPay").replace("SVar:Back:","SVar:MayPay:AB$ ImmediateTrigger | Cost$ 1 | Execute$ Back | TriggerDescription$ Text.\nSVar:Back:").replace("Count$CardPower","Count$LifeYouGainedThisTurn");
    let free = FOX.replace("ManaCost:2", "ManaCost:0");
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[&text, &free, DOG], &[]),
        748,
    );
    sc.turn(A, Step::PostcombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    sc.cards(A, Battlefield, &[NAME, "Forest"]);
    let fox = sc.card(A, Graveyard, "Test Hollow Fox");
    sc.card(A, Graveyard, "Test Hollow Dog");
    let mut s = Script::new(sc.build());
    s.pass_all().pass_all();
    assert_eq!(s.kind(), ChoiceKind::PayUnlessCost);
    s.pick("pay", |_, o| *o == OptionDesc::Accept).pay();
    assert_eq!(s.options(), [target(fox)]);
    s.target_object(fox).pass_all();
    assert!(s.find(A, Battlefield, "Test Hollow Fox").is_some());
}
