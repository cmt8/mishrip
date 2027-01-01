//! D-1718. See docs/rules-notes/d1718-discard-condition.md.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    Event, GameConfig, OptionDesc, PlayerId, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const SENTRY: &str = "Name:Test Hill Sentry\nManaCost:2\nTypes:Creature Scout\nPT:1/1\n\
 A:AB$ Draw | Cost$ T Discard<1/Card> | NumCards$ 1 | SubAbility$ Reward | SpellDescription$ Text.\n\
 SVar:Reward:DB$ Amass | Type$ Zombie | Num$ 2 | ConditionPresent$ Card.Creature | ConditionDefined$ Discarded\nOracle:Text.";
const ARMY: (&str, &str) = (
    "b_0_0_zombie_army",
    "Name:Test Host\nManaCost:no cost\nColors:black\nTypes:Creature Zombie Army\nPT:0/0\nOracle:Text.",
);
const FOX: &str =
    "Name:Test Hill Fox\nManaCost:1\nTypes:Artifact Creature Fox\nPT:1/1\nOracle:Text.";
const BOND: &str = "Name:Test Hill Bond\nManaCost:1\nTypes:Kindred Enchantment Fox\nOracle:Text.";

fn play(sentry: &str, fox: &str, pay: &str, expected: bool) {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[sentry, fox, BOND], &[ARMY]),
        1718,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    let source = sc.card(A, Battlefield, "Test Hill Sentry");
    let card = sc.card(A, Hand, pay);
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(source)).join(" ").to_lowercase();
    assert!(
        text.contains("if the discarded card was") && text.contains("amass zombies 2"),
        "{text}"
    );
    s.activate("Test Hill Sentry")
        .pick("pay", |_, o| *o == OptionDesc::Card { card });
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.pass_all();
        assert_eq!(g.count(|e| matches!(e, Event::Drew { player: A, .. })), 1);
        let army = g.find(A, Battlefield, "Test Host");
        assert_eq!(army.is_some(), expected);
        if let Some(id) = army {
            assert_eq!(g.st.object(id).counters_of(CounterKind::PlusOne), 2);
        }
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
#[test]
fn card_type_and_subtype_are_separate_and_the_draw_is_unconditional() {
    for (test, name, expected) in [
        ("Card.Creature", "Test Hill Fox", true),
        ("Card.Creature", "Test Hill Bond", false),
        ("Card.Creature", "Forest", false),
        ("Card.Fox", "Test Hill Bond", true),
        ("Card.Artifact", "Test Hill Fox", true),
        ("Land", "Forest", true),
    ] {
        play(&SENTRY.replace("Card.Creature", test), FOX, name, expected);
    }
}

#[test]
fn discard_replacements_must_make_the_type_public() {
    for (dest, expected) in [("Exile", true), ("Library | Shuffle$ True", false)] {
        let fox=FOX.replace("Oracle:Text.",&format!("R:Event$ Moved | ValidCard$ Card.Self | Destination$ Graveyard | ReplaceWith$ Move | Description$ Text.\nSVar:Move:DB$ ChangeZone | Defined$ ReplacedCard | Origin$ All | Destination$ {dest}\nOracle:Text."));
        play(SENTRY, &fox, "Test Hill Fox", expected);
    }
}

#[test]
fn refuse_unbound_payments_other_comparisons_and_unsupported_filters() {
    let basic = SENTRY.replace("Amass | Type$ Zombie | Num$ 2", "GainLife | LifeAmount$ 2");
    assert!(forge_test_blockers(&basic).is_empty());
    for bad in [
        basic.replace("T Discard<1/Card>", "T"),
        basic.replace("Discard<1", "Discard<2"),
        basic.replace("Card.Creature", "Card.Creature+Black"),
        basic.replace(
            "ConditionDefined$ Discarded",
            "ConditionDefined$ Discarded | ConditionCompare$ EQ0",
        ),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
