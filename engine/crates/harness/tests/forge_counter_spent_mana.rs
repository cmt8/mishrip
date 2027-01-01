//! D-1075. A counterspell can remember actual mana paid to cast a spell.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, GameConfig, PlayerId, mana::ManaType::Colorless, testing::Scenario, turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const COUNTER: &str = "Name:Test Winter Reserve\nManaCost:0\nTypes:Instant\n\
A:SP$ Counter | TargetType$ Spell | RememberForCounter$ True | ValidTgts$ Card | SubAbility$ Later | SpellDescription$ Text.\n\
SVar:Later:DB$ DelayedTrigger | ConditionPresent$ Wizard.YouCtrl | Mode$ Phase | Phase$ Main1,Main2 | ValidPlayer$ You | Execute$ Collect | RememberObjects$ RememberedLKI | SubAbility$ Forget\n\
SVar:Forget:DB$ Cleanup | ClearRemembered$ True\n\
SVar:Collect:DB$ Mana | Produced$ C | Amount$ Paid\n\
SVar:Paid:TriggerRemembered$CastTotalManaSpent\nOracle:Text.";
const LETTER: &str = "Name:Test Winter Letter\nManaCost:4 G\nTypes:Instant\n\
S:Mode$ AlternativeCost | EffectZone$ All | ValidSA$ Spell.Self | Cost$ G | Description$ Text.\n\
A:SP$ Draw | NumCards$ 1 | SpellDescription$ Text.\nOracle:Text.";
const WIZARD: &str =
    "Name:Test Winter Sage\nManaCost:0\nTypes:Creature Wizard\nPT:1/1\nK:Defender\nOracle:Defender";
const REMOVE: &str = "Name:Test Silent Snow\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const OTHER: &str = "Name:Test April Rain\nManaCost:0\nTypes:Instant\nA:SP$ Counter | TargetType$ Spell | ValidTgts$ Card | SpellDescription$ Text.\nOracle:Text.";
const COPY: &str = "Name:Test Winter Mirror\nManaCost:0\nTypes:Instant\nA:SP$ CopySpellAbility | ValidTgts$ Instant,Sorcery | TargetType$ Spell | SpellDescription$ Text.\nOracle:Text.";
fn board(letter: &str) -> Script {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[COUNTER, letter, WIZARD, REMOVE, OTHER, COPY], &[]),
        1075,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Island", 8);
        sc.card(p, Battlefield, "Test Winter Sage");
    }
    sc.card(A, Battlefield, "Forest");
    sc.cards(
        A,
        Hand,
        &[
            "Test Winter Reserve",
            "Test Winter Letter",
            "Test Silent Snow",
            "Test April Rain",
            "Test Winter Mirror",
        ],
    );
    Script::new(sc.build())
}
fn cast(s: &mut Script) {
    s.cast_with("Test Winter Letter")
        .pay()
        .cast("Test Winter Reserve")
        .target("Test Winter Letter");
}
fn main_phase(mut s: Script, amount: u32) {
    assert_eq!(s.st.delayed.len(), 1);
    s.st = load_json(&save_json(&s.st)).unwrap();
    for _ in 0..30 {
        if s.st.turn.step == Step::PostcombatMain {
            assert_eq!(s.st.stack.len(), 1);
            assert!(s.st.delayed.is_empty());
            assert_eq!(s.st.player(A).mana_pool.total(), 0);
            s.pass_all();
            assert_eq!(s.st.player(A).mana_pool.amounts[Colorless.index()], amount);
            return;
        }
        assert_eq!(s.kind(), ChoiceKind::Priority);
        s.pass_all();
    }
    panic!("no main phase")
}
// CR 118.9, 601.2h, 603.7. The payment survives the counter and
// removing the Wizard after resolution has no effect on the trigger.
#[test]
fn actual_payment_instead_of_printed_value_and_one_check_for_control() {
    let mut s = board(LETTER);
    let text = rules_text(s.st.card_def(s.find(A, Hand, "Test Winter Reserve").unwrap())).join(" ");
    assert!(
        text.contains("if you control a Wizard")
            && text.contains("amount of mana spent to cast that spell"),
        "{text}"
    );
    cast(&mut s);
    s.pass_all();
    assert!(s.find(A, Graveyard, "Test Winter Letter").is_some());
    let sage = s.find(A, Battlefield, "Test Winter Sage").unwrap();
    s.cast("Test Silent Snow").target_object(sage).pass_all();
    main_phase(s, 1);
}
#[test]
fn only_the_opponents_wizard_at_resolution() {
    let mut s = board(LETTER);
    let sage = s.find(A, Battlefield, "Test Winter Sage").unwrap();
    cast(&mut s);
    s.cast("Test Silent Snow")
        .target_object(sage)
        .pass_all()
        .pass_all();
    assert!(s.find(A, Graveyard, "Test Winter Letter").is_some());
    assert!(s.st.delayed.is_empty());
}
// CR 608.2b, 609.3.
#[test]
fn uncounterable_is_still_legal_but_lost_target_stops_the_spell() {
    let protected=LETTER.replace("Oracle:","R:Event$ Counter | ValidCard$ Card.Self | ValidSA$ Spell | Layer$ CantHappen | Description$ Text.\nOracle:");
    let mut s = board(&protected);
    cast(&mut s);
    s.pass_all();
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all();
    main_phase(s, 1);
    let mut s = board(LETTER);
    cast(&mut s);
    s.cast("Test April Rain")
        .target("Test Winter Letter")
        .pass_all()
        .pass_all();
    assert!(s.st.delayed.is_empty());
}
// CR 707.10.
#[test]
fn a_copy_not_cast_has_no_payment() {
    let mut s = board(LETTER);
    s.cast_with("Test Winter Letter")
        .pay()
        .cast("Test Winter Mirror")
        .target("Test Winter Letter")
        .pass_all();
    let copy = s.st.stack.last().unwrap().id;
    s.cast("Test Winter Reserve").target_object(copy).pass_all();
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all();
    main_phase(s, 0);
}
#[test]
fn reject_other_references_phase_flags_and_uncleared_memory() {
    for bad in [
        COUNTER.replace("CastTotalManaSpent", "CMC"),
        COUNTER.replace("RememberedLKI", "Targeted"),
        COUNTER.replace("ClearRemembered$ True", "ClearRemembered$ False"),
        COUNTER.replace("Main1,Main2", "Main1,EndOfTurn"),
        COUNTER.replace("Wizard.YouCtrl", "Wizard.OppCtrl"),
        COUNTER.replace("Produced$ C", "Produced$ Any"),
        COUNTER.replace("TargetType$ Spell", "TargetType$ Spell,Activated"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
