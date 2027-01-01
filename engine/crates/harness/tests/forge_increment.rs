//! D-1251. CR 702.191 and 603.4.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, PlayerId, Response, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const LAMP: &str = "Name:Test Growing Lamp\nManaCost:3\nTypes:Artifact Creature Spirit\nPT:3/1\nK:Increment\nOracle:Text.";
const SPELL: &str = "Name:Test First Light\nManaCost:2\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 1\nOracle:Text.";
const TOOL: &str = "Name:Test First Bell\nManaCost:0\nTypes:Artifact\nOracle:";
const AID: &str = "Name:Test Bracing Light\nManaCost:0\nTypes:Instant\nA:SP$ Pump | ValidTgts$ Creature | NumAtt$ +1 | NumDef$ +1\nOracle:Text.";
const SHIFT: &str = "Name:Test Bending Light\nManaCost:0\nTypes:Instant\nA:SP$ Pump | ValidTgts$ Creature | NumAtt$ -2 | NumDef$ +1\nOracle:Text.";
const STOP: &str = "Name:Test Blackout\nManaCost:0\nTypes:Instant\nA:SP$ Counter | TargetType$ Spell | ValidTgts$ Card\nOracle:Text.";
const REDUCE: &str = "Name:Test Dimmer\nManaCost:1\nTypes:Artifact\nS:Mode$ ReduceCost | Type$ Spell | ValidCard$ Instant | Activator$ You | Amount$ 1\nOracle:Text.";
const BEARER: &str = "Test Growing Lamp";
const LIGHT: &str = "Test First Light";
fn scene(lamp: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[lamp, SPELL, AID, SHIFT, STOP, TOOL, REDUCE], &[]),
        1251,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 8);
        sc.cards(p, Battlefield, &["Forest"; 2]);
        sc.card(p, Hand, LIGHT);
    }
    sc.card(A, Battlefield, BEARER);
    sc.card(A, Hand, "Test First Bell");
    sc.cards(
        B,
        Hand,
        &["Test Bracing Light", "Test Bending Light", "Test Blackout"],
    );
    sc
}

#[test]
fn cr_603_4_toughness_can_qualify_first_then_power_or_neither() {
    for (response, expected) in [
        ("Test Bracing Light", 0),
        ("Test Bending Light", 1),
        ("Test Blackout", 1),
    ] {
        let mut s = Script::new(scene(LAMP).build());
        let id = s.find(A, Battlefield, BEARER).unwrap();
        let text = rules_text(s.st.card_def(id)).join(" ");
        assert!(
            text.contains("if this is a creature")
                && text.contains("mana spent")
                && text.contains("power or toughness")
                && text.contains("+1/+1 counter"),
            "{text}"
        );
        s.cast(LIGHT).pay();
        assert_eq!(s.st.stack.len(), 2);
        assert_eq!(s.st.stack[1].facts.spell_payment.total(), 2);
        s.pass().cast(response);
        if response == "Test Blackout" {
            s.target(LIGHT);
        } else {
            s.target_object(id);
        }
        s.pass_all();
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        let mark = s.events.len();
        for g in [&mut s, &mut saved] {
            g.pass_all();
            assert_eq!(g.st.object(id).counters_of(CounterKind::PlusOne), expected);
        }
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
        assert_eq!(&s.events[mark..], saved.events);
    }
}

#[test]
fn cr_702_191_only_your_cast_actual_payment_and_a_creature() {
    for lamp in [
        LAMP.to_string(),
        LAMP.replace("Artifact Creature Spirit\nPT:3/1", "Artifact"),
    ] {
        let mut sc = scene(&lamp);
        if lamp == LAMP {
            sc.card(A, Battlefield, "Test Dimmer");
        }
        let mut s = Script::new(sc.build());
        s.pass().cast(LIGHT).pay();
        assert_eq!(s.st.stack.len(), 1);
        s.pass_all().cast(LIGHT).pay();
        assert_eq!(s.st.stack.len(), 1);
    }
}

#[test]
fn cr_702_191b_instances_trigger_separately_and_recheck_after_the_first_counter() {
    let twice = LAMP.replace("PT:3/1\nK:Increment", "PT:-1/2\nK:Increment\nK:Increment");
    let mut s = Script::new(scene(&twice).build());
    let id = s.find(A, Battlefield, BEARER).unwrap();
    s.cast("Test First Bell").pay();
    assert_eq!(s.kind(), ChoiceKind::OrderTriggers);
    s.respond(Response::Order(vec![1, 0]));
    assert_eq!(s.st.stack.len(), 3);
    s.pass_all().pass_all();
    assert_eq!(s.st.object(id).counters_of(CounterKind::PlusOne), 1);
    assert!(!forge_test_blockers(&LAMP.replace("K:Increment", "K:Increment:2")).is_empty());
}
