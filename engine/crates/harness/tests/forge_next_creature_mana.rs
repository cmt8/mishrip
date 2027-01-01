//! D-1138. CR 605.3b, 603.7. The delayed trigger does not ride the mana.
use card_model::{CounterKind::PlusOne, describe::rules_text};
use engine_core::{
    GameConfig, PlayerId, mana::ManaType::Green, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const SPRING: &str = "Name:Test Faerie Spring\nManaCost:2\nTypes:Artifact\n\
A:AB$ Mana | Cost$ T | Produced$ Any | SubAbility$ Create | SpellDescription$ Text.\n\
SVar:Create:DB$ Effect | Triggers$ Next\n\
SVar:Next:Mode$ SpellCast | ValidCard$ Creature | ValidActivatingPlayer$ You | TriggerZones$ Command | OneOff$ True | Execute$ Install | TriggerDescription$ Text.\n\
SVar:Install:DB$ Effect | RememberObjects$ TriggeredCard | ReplacementEffects$ Entry\n\
SVar:Entry:Event$ Moved | Origin$ Stack | ValidCard$ Card.IsRemembered | Destination$ Battlefield | ReplaceWith$ Add | ReplacementResult$ Updated\n\
SVar:Add:DB$ PutCounter | Defined$ ReplacedCard | CounterType$ P1P1 | ETB$ True | CounterNum$ 2 | SubAbility$ End\n\
SVar:End:DB$ ChangeZone | Defined$ Self | Origin$ Command | Destination$ Exile\n\
Oracle:{T}: Add one mana of any color. When you next cast a creature spell this turn, that creature enters with two additional +1/+1 counters on it.";
const MOTH: &str =
    "Name:Test Minute Moth\nManaCost:0\nTypes:Creature Insect\nPT:1/1\nK:Flash\nOracle:Flash";
const ELF: &str = "Name:Test Small Forager\nManaCost:G\nTypes:Creature Elf\nPT:1/1\nK:etbCounter:P1P1:1\nOracle:Text.";
const TIDE: &str = "Name:Test Quiet Tide\nManaCost:G\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";
fn scene(step: Step) -> Script {
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(&[SPRING, MOTH, ELF, TIDE], &[]),
        1138,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 10);
        sc.card(p, Hand, "Test Minute Moth");
    }
    sc.card(A, Battlefield, "Test Faerie Spring");
    sc.cards(A, Hand, &["Test Small Forager", "Test Quiet Tide"]);
    sc.turn(A, step);
    Script::new(sc.build())
}
fn counters(s: &Script, p: PlayerId, card: &str) -> u32 {
    s.st.object(s.find(p, Battlefield, card).unwrap())
        .counters_of(PlusOne)
}
#[test]
fn payment_precedes_the_cast_and_the_entry_counts_both_replacements() {
    let mut s = scene(Step::PrecombatMain);
    let source = s.find(A, Battlefield, "Test Faerie Spring").unwrap();
    let words = rules_text(s.st.card_def(source)).join(" ");
    assert!(
        words.contains("cast your next creature spell this turn"),
        "{words}"
    );
    assert!(words.contains("two additional +1/+1 counters"), "{words}");
    s.cast("Test Small Forager")
        .tap("Test Faerie Spring", Green);
    assert_eq!(s.st.stack.len(), 2);
    assert!(s.st.delayed.is_empty());
    s.st = load_json(&save_json(&s.st)).unwrap();
    s.pass_all();
    s.cast("Test Minute Moth").pass_all();
    assert_eq!(counters(&s, A, "Test Minute Moth"), 0);
    s.pass_all();
    if s.kind() == engine_core::ChoiceKind::ChooseReplacement {
        s.respond(engine_core::Response::Pick(vec![0]));
    }
    assert_eq!(counters(&s, A, "Test Small Forager"), 3);
}
#[test]
fn spending_the_mana_on_an_instant_does_not_use_up_the_next_cast() {
    let mut s = scene(Step::PrecombatMain);
    s.cast("Test Quiet Tide")
        .tap("Test Faerie Spring", Green)
        .pass_all();
    assert_eq!(s.st.delayed.len(), 1);
    s.st = load_json(&save_json(&s.st)).unwrap();
    s.pass().cast("Test Minute Moth").pass_all();
    assert_eq!(counters(&s, B, "Test Minute Moth"), 0);
    assert_eq!(s.st.delayed.len(), 1);
    s.cast("Test Minute Moth").pass_all().pass_all();
    assert_eq!(counters(&s, A, "Test Minute Moth"), 2);
}
#[test]
fn an_unused_delay_expires_at_cleanup() {
    let mut s = scene(Step::End);
    s.tap("Test Faerie Spring", Green);
    assert_eq!(s.st.delayed.len(), 1);
    s.pass_all();
    assert_eq!(s.st.turn.active, B);
    assert!(s.st.delayed.is_empty());
    s.pass().cast("Test Minute Moth").pass_all();
    assert_eq!(counters(&s, A, "Test Minute Moth"), 0);
}
#[test]
fn reject_unrelated_trigger_replacement_or_cleanup() {
    for bad in [
        SPRING.replace(
            "ValidActivatingPlayer$ You",
            "ValidActivatingPlayer$ Opponent",
        ),
        SPRING.replace("OneOff$ True", "OneOff$ False"),
        SPRING.replace("TriggerZones$ Command", "TriggerZones$ Battlefield"),
        SPRING.replace("TriggeredCard", "Self"),
        SPRING.replace("Origin$ Stack", "Origin$ Hand"),
        SPRING.replace("ETB$ True", "ETB$ False"),
        SPRING.replace("CounterNum$ 2", "CounterNum$ 0"),
        SPRING.replace("Origin$ Command", "Origin$ Battlefield"),
        SPRING.replace("Destination$ Exile", "Destination$ Hand"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
