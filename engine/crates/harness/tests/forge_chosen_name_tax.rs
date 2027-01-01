//! D-2140. A spell tax and an activation restriction use the same entry choice.
use card_model::{ChoiceOf, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, layers::chars, testing::Scenario, turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const LOCK:&str="Name:Test Amber Chime
ManaCost:0
Types:Artifact
K:Flash
K:ETBReplacement:Other:NameIt
SVar:NameIt:DB$ NameCard | Defined$ You | SpellDescription$ Text.
S:Mode$ RaiseCost | EffectZone$ Battlefield | ValidCard$ Card.NamedCard | Type$ Spell | Activator$ Player | Amount$ 2 | Description$ Text.
S:Mode$ CantBeActivated | ValidCard$ Card.NamedCard | ValidSA$ Activated.!ManaAbility | Description$ Text.
Oracle:As this artifact enters, choose a card name. Spells with the chosen name cost {2} more to cast. Activated abilities of sources with the chosen name can't be activated unless they're mana abilities.";
const BELL: &str = "Name:Test River Bell\nManaCost:1\nTypes:Artifact\nA:AB$ Mana | Cost$ T | Produced$ G | SpellDescription$ Text.\nA:AB$ GainLife | Cost$ T | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";
const MEND: &str = "Name:Test Cloud Mend\nManaCost:0\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";
const REDUCE: &str = "Name:Test River Key\nManaCost:1\nTypes:Artifact\nS:Mode$ ReduceCost | ValidCard$ Artifact | Type$ Spell | Activator$ You | Amount$ 1 | Description$ Text.\nOracle:Text.";
const BREAK: &str = "Name:Test Break Chime\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Artifact | SpellDescription$ Text.\nOracle:Text.";
const TWO: &str = "Test Mist // Test Pearl";
const SPLIT: &str = "Name:Test Mist\nManaCost:0\nTypes:Instant\nK:Fuse\nA:SP$ GainLife | LifeAmount$ 1\nAlternateMode:Split\nOracle:Text.\n\nALTERNATE\n\nName:Test Pearl\nManaCost:0\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 2\nOracle:Text.";
const MASK: &str =
    "Name:Test Mist Fox\nManaCost:4\nTypes:Creature Fox\nPT:1/3\nK:Morph:0\nOracle:Text.";
fn setup() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::free_for_all(2),
        forge_test_catalog(&[LOCK, BELL, MEND, REDUCE, BREAK, SPLIT, MASK], &[]),
        2140,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 5);
    }
    sc.card(A, Hand, "Test Amber Chime");
    sc
}
fn name(s: &mut Script, choice: &str) {
    s.cast("Test Amber Chime").pass_all();
    assert!(matches!(
        s.kind(),
        ChoiceKind::Choose {
            what: ChoiceOf::CardName { nonland: false },
            ..
        }
    ));
    s.pick(
        "choose",
        |_, o| matches!(o,OptionDesc::CardName{name}if name==choice),
    );
}
fn spent(s: &Script) -> u32 {
    s.st.object(s.st.stack.last().unwrap().id)
        .spent_to_cast
        .total()
}
#[test]
fn stack_taxes_before_reductions_modify_cost_without_changing_mana_value() {
    let mut sc = setup();
    sc.cards(
        A,
        Hand,
        &["Test Amber Chime", "Test River Bell", "Test Break Chime"],
    );
    sc.card(A, Battlefield, "Test River Key");
    let first = sc.card(A, Battlefield, "Test River Bell");
    sc.card(A, Battlefield, "Forest");
    let mut s = Script::new(sc.build());
    name(&mut s, "Test River Bell");
    let chime = s.find(A, Battlefield, "Test Amber Chime").unwrap();
    let text = rules_text(s.st.card_def(chime)).join(" ");
    assert!(
        text.contains("Spells with the chosen name cost {2} more to cast")
            && text.contains("mana abilities"),
        "{text}"
    );
    assert!(s.can_cast("Test River Bell"));
    assert!(!s.has(|_, o| matches!(o,OptionDesc::ActivateAbility{source,..} if *source==first)));
    assert!(s.has(|_, o| matches!(o,OptionDesc::TapForMana{source,..} if *source==first)));
    name(&mut s, "Test River Bell");
    assert!(!s.can_cast("Test River Bell"));
    s.cast("Test Break Chime").target_object(chime).pass_all();
    s.cast("Test River Bell");
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.pay();
        assert_eq!(spent(g), 2);
        assert_eq!(chars(&g.st, g.st.stack[0].id).mana_value(), 1);
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
#[test]
fn both_players_pay_and_names_are_independent_for_separate_entries() {
    let mut sc = setup();
    sc.cards(
        A,
        Hand,
        &["Test Cloud Mend", "Test Amber Chime", "Test River Bell"],
    );
    sc.card(B, Hand, "Test Cloud Mend");
    sc.cards(B, Battlefield, &["Forest", "Forest"]);
    let mut s = Script::new(sc.build());
    name(&mut s, "Test Cloud Mend");
    name(&mut s, "Test River Bell");
    assert!(!s.can_cast("Test Cloud Mend"));
    s.pass().cast("Test Cloud Mend").pay();
    assert_eq!(spent(&s), 2);
}
#[test]
fn selected_half_and_fused_spell_pay_but_other_half_does_not() {
    for spell in ["Test Mist", "Test Pearl", TWO] {
        let mut sc = setup();
        sc.card(A, Hand, TWO);
        sc.cards(A, Battlefield, &["Forest", "Forest"]);
        let mut s = Script::new(sc.build());
        name(&mut s, "Test Pearl");
        if spell == TWO {
            s.cast(TWO);
        } else {
            s.cast_face(spell);
        }
        s.pay();
        assert_eq!(spent(&s), if spell == "Test Mist" { 0 } else { 2 });
    }
}
#[test]
fn face_down_spell_has_no_name() {
    let mut sc = setup();
    let fox = sc.card(A, Hand, "Test Mist Fox");
    sc.cards(A, Battlefield, &["Forest"; 3]);
    let mut s = Script::new(sc.build());
    name(&mut s, "Test Mist Fox");
    s.pick(
        "face down",
        |_, o| matches!(o,OptionDesc::CastFaceDown{card,..} if *card==fox),
    )
    .pay();
    assert_eq!(spent(&s), 3);
    assert!(chars(&s.st, s.st.stack[0].id).name.is_empty());
}
#[test]
fn only_whole_linked_rules_compile() {
    let tax_only = LOCK
        .lines()
        .filter(|line| !line.starts_with("S:Mode$ CantBeActivated"))
        .collect::<Vec<_>>()
        .join("\n").replace(" Activated abilities of sources with the chosen name can't be activated unless they're mana abilities.", "");
    assert!(
        forge_test_blockers(&tax_only).is_empty(),
        "{:?}",
        forge_test_blockers(&tax_only)
    );
    let tax = LOCK
        .lines()
        .find(|line| line.starts_with("S:Mode$ RaiseCost"))
        .unwrap();
    for bad in [
        LOCK.replace("K:ETBReplacement:Other:NameIt", ""),
        LOCK.replace("Amount$ 2", "Amount$ 0"),
        LOCK.replace("EffectZone$ Battlefield", "EffectZone$ Command"),
        LOCK.replace(tax, &format!("{tax}\n{tax}")),
        tax_only.replace("Card.NamedCard", "Card"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
