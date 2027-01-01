//! D-648. Public choices and a cast-time comparison. See
//! docs/rules-notes/d648-chosen-number-spells.md.
use card_model::{Chosen, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const WATCH: &str = "Name:Test Gate Watch\nManaCost:0\nTypes:Creature Elf\nPT:2/4\n\
K:ETBReplacement:Other:NameNumber\n\
SVar:NameNumber:DB$ ChooseNumber | Min$ 1 | Max$ 10 | Defined$ You | SpellDescription$ Text.\n\
T:Mode$ SpellCast | ValidActivatingPlayer$ Opponent | ValidCard$ Card.cmcEQChosen,Card.powerEQChosen,Card.toughnessEQChosen | TriggerZones$ Battlefield | Execute$ Toll | TriggerDescription$ Text.\n\
SVar:Toll:DB$ LoseLife | Defined$ TriggeredActivator | LifeAmount$ 2 | SubAbility$ Learn\n\
SVar:Learn:DB$ Draw\nOracle:Text.";
const MATCH: &str =
    "Name:Test Dusk Boar\nManaCost:2\nTypes:Creature Boar\nPT:2/2\nK:Flash\nOracle:Flash";
const X: &str = "Name:Test Waterworks\nManaCost:X\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ X | SpellDescription$ Text.\nSVar:X:Count$xPaid\nOracle:Text.";
const BLANK: &str = "Name:Test Pause\nManaCost:1\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";
const COPY: &str = "Name:Test Sound Again\nManaCost:0\nTypes:Instant\nA:SP$ CopySpellAbility | TargetType$ Spell | ValidTgts$ Instant,Sorcery | SpellDescription$ Text.\nOracle:Text.";

fn scene(watch: &str, creature: &str) -> Script {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[watch, creature, X, BLANK, COPY], &[]),
        648,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B, C] {
        sc.library(p, "Island", 9);
        sc.cards(p, Battlefield, &["Island", "Island", "Island"]);
    }
    sc.cards(A, Hand, &["Test Gate Watch", "Test Dusk Boar"]);
    sc.cards(
        B,
        Hand,
        &[
            "Test Dusk Boar",
            "Test Waterworks",
            "Test Pause",
            "Test Sound Again",
        ],
    );
    let mut s = Script::new(sc.build());
    s.cast("Test Gate Watch").pass_all();
    assert!(matches!(s.kind(), ChoiceKind::Choose { .. }));
    assert!(s.find(A, Battlefield, "Test Gate Watch").is_none());
    s
}
fn choose(s: &mut Script, value: u32) {
    s.pick("number", |_, o| *o == OptionDesc::ChosenNumber { value });
    let watch = s.find(A, Battlefield, "Test Gate Watch").unwrap();
    assert_eq!(s.st.object(watch).chosen, [Chosen::Number(value)]);
}
#[test]
fn test_each_characteristic_and_trigger_just_once_for_a_triple_match() {
    for (pt, number, hit) in [
        ("2/2", 2, true),
        ("4/3", 4, true),
        ("4/3", 3, true),
        ("4/3", 2, true),
        ("4/3", 1, false),
    ] {
        let mut s = scene(WATCH, &MATCH.replace("2/2", pt));
        assert_eq!(
            s.options(),
            (1..=10)
                .map(|value| OptionDesc::ChosenNumber { value })
                .collect::<Vec<_>>()
        );
        choose(&mut s, number);
        let id = s.find(A, Battlefield, "Test Gate Watch").unwrap();
        let text = rules_text(s.st.card_def(id)).join(" ");
        assert!(
            text.contains("between 1 and 10")
                && text.contains("mana value, power, or toughness")
                && text.contains("chosen number"),
            "{text}"
        );
        s.cast("Test Dusk Boar").pay();
        assert_eq!(s.st.stack.len(), 1);
        s.pass_all().pass().cast("Test Dusk Boar").pay();
        assert_eq!(s.st.stack.len(), 1 + usize::from(hit));
        let mut loaded = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut loaded] {
            g.pass_all();
            assert_eq!(g.st.player(B).life, if hit { 38 } else { 40 });
            assert_eq!(g.st.player(C).life, 40);
            assert_eq!(g.st.zones.hands[A.0 as usize].len(), usize::from(hit));
        }
        assert_eq!(s.st.state_hash(), loaded.st.state_hash());
    }
}

#[test]
fn mana_value_uses_stack_x_and_a_copy_is_not_another_cast() {
    let spec = WATCH.replace(",Card.powerEQChosen,Card.toughnessEQChosen", "");
    let mut s = scene(&spec, &MATCH.replace("2/2", "3/3"));
    choose(&mut s, 3);
    s.pass().cast("Test Dusk Boar").pay();
    assert_eq!(s.st.stack.len(), 1);
    let mut s = scene(&spec, MATCH);
    choose(&mut s, 2);
    s.pass().cast("Test Waterworks").x(2).pay();
    assert_eq!(s.st.stack.len(), 2);
    s.cast("Test Sound Again")
        .target("Test Waterworks")
        .pass_all();
    assert_eq!(s.st.stack.len(), 3);
    let before = s.st.zones.hands[0].len();
    s.pass_all().pass_all().pass_all();
    assert_eq!(s.st.zones.hands[0].len(), before + 1);
    assert_eq!(s.st.player(B).life, 42);
}
#[test]
fn vehicle_on_the_stack_has_its_printed_power_and_toughness() {
    let vehicle = MATCH
        .replace("Creature Boar", "Artifact Vehicle")
        .replace("2/2", "4/3");
    for n in [3, 4] {
        let mut s = scene(WATCH, &vehicle);
        choose(&mut s, n);
        s.pass().cast("Test Dusk Boar").pay();
        assert_eq!(s.st.stack.len(), 2);
    }
}
#[test]
fn zero_is_a_choice_but_missing_power_is_not_zero() {
    let mut s = scene(&WATCH.replace("Min$ 1", "Min$ 0"), MATCH);
    assert_eq!(s.options().len(), 11);
    choose(&mut s, 0);
    s.pass().cast("Test Pause").pay();
    assert_eq!(s.st.stack.len(), 1);
    let mut s = scene(
        &WATCH.replace("Min$ 1", "Min$ 0"),
        &MATCH.replace("2/2", "0/4"),
    );
    choose(&mut s, 0);
    s.pass().cast("Test Dusk Boar").pay();
    assert_eq!(s.st.stack.len(), 2);
}
#[test]
fn reject_hidden_random_absent_or_ambiguous_number_choices() {
    for bad in [
        WATCH.replace("Min$ 1", "Min$ 11"),
        WATCH.replace("Max$ 10 | ", ""),
        WATCH.replace("Max$ 10", "Max$ 10 | Random$ True"),
        WATCH.replace("Min$ 1", "Min$ 1 | Secretly$ True"),
        WATCH.replace("Defined$ You", "Defined$ Opponent"),
        WATCH.replace("K:ETBReplacement:Other:NameNumber\n", ""),
        WATCH.replace("Card.powerEQChosen", "Card.powerGTChosen"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
