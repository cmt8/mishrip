//! D-560. See docs/rules-notes/d560-target-as-measure.md.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const DRAW: &str = "Name:Test Field Notes
ManaCost:0
Types:Sorcery
A:SP$ Pump | ValidTgts$ Creature.YouCtrl | SubAbility$ Measure | SpellDescription$ Text.
SVar:Measure:DB$ Draw | NumCards$ Value
SVar:Value:Targeted$CardPower
Oracle:Draw cards equal to the power of target creature you control.";
const WATCHER:&str="Name:Test Twilight Lesson
ManaCost:2
Types:Enchantment
T:Mode$ Phase | Phase$ End of Turn | ValidPlayer$ You | TriggerZones$ Battlefield | Execute$ Select | OptionalDecider$ You | TriggerDescription$ Text.
SVar:Select:DB$ Pump | ValidTgts$ Creature.YouCtrl | SubAbility$ Heal
SVar:Heal:DB$ GainLife | Defined$ You | LifeAmount$ HowMuch
SVar:HowMuch:Targeted$CardPower
Oracle:At the beginning of your end step, you may gain life equal to the power of target creature you control.";
const RETURN:&str="Name:Test Sky Recall
ManaCost:0
Types:Instant
A:SP$ ChangeZone | Origin$ Battlefield | Destination$ Hand | ValidTgts$ Creature | SpellDescription$ Text.
Oracle:Text.";
const BUFF: &str = "Name:Test Lift
ManaCost:0
Types:Instant
A:SP$ Pump | ValidTgts$ Creature | NumAtt$ 2 | SpellDescription$ Text.
Oracle:Text.";
const HARE: &str = "Test Meadow Hare";
const STUDY: &str = "Test Field Notes";
const LESSON: &str = "Test Twilight Lesson";
fn setup() -> Scenario {
    let hare = "Name:Test Meadow Hare\nManaCost:1\nTypes:Creature Rabbit\nPT:2/1\nOracle:";
    let db = forge_test_catalog(&[DRAW, WATCHER, RETURN, BUFF, hare], &[]);
    let mut sc = Scenario::new(GameConfig::commander(2), db, 560);
    for p in [A, B] {
        sc.library(p, "Forest", 10);
    }
    sc.turn(A, Step::PostcombatMain);
    sc.card(B, Battlefield, HARE);
    sc
}
#[test]
fn no_other_instruction_is_needed_to_require_the_target() {
    let mut sc = setup();
    sc.card(A, Hand, STUDY);
    assert!(!Script::new(sc.build()).can_cast(STUDY));
    for (reply, n) in [("Test Sky Recall", 0), ("Test Lift", 4)] {
        let mut sc = setup();
        let spell = sc.card(A, Hand, STUDY);
        sc.card(A, Hand, reply);
        let hare = sc.card(A, Battlefield, HARE);
        let mut s = Script::new(sc.build());
        let text = rules_text(s.st.card_def(spell)).join(" ");
        assert_eq!(
            text,
            "Draw cards equal to the power of target creature you control."
        );
        s.cast(STUDY).target_object(hare).pay();
        s.cast(reply)
            .target_object(hare)
            .pay()
            .pass_all()
            .pass_all();
        assert_eq!(s.st.zones.libraries[A.index()].len(), 10 - n);
    }
}
#[test]
fn one_target_on_the_stack_precedes_the_optional_life_gain() {
    let mut sc = setup();
    let source = sc.card(A, Battlefield, LESSON);
    let hare = sc.card(A, Battlefield, HARE);
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(source)).join(" ");
    assert!(
        text.contains("may gain life equal to the power of target creature you control"),
        "{text}"
    );
    s.pass_all().target_object(hare).pass_all();
    assert_eq!(s.kind(), ChoiceKind::MayAbility);
    let saved = save_json(&s.st);
    for (choice, n) in [(OptionDesc::Accept, 2), (OptionDesc::Decline, 0)] {
        let mut s = Script::new(load_json(&saved).unwrap());
        let old = s.st.players[A.index()].life;
        s.pick("reply", |_, o| *o == choice);
        assert_eq!(s.st.players[A.index()].life, old + n);
    }
}
#[test]
fn reject_ambiguous_targets_unused_choices_and_unhandled_continuations() {
    for bad in [
        DRAW.replace("Creature.YouCtrl", "Artifact.YouCtrl"),
        DRAW.replace("Targeted$CardPower", "Number$3"),
        DRAW.replace("NumCards$ Value", "NumCards$ Value | Defined$ Opponent"),
        DRAW.replace("NumCards$ Value", "NumCards$ Value | SubAbility$ More"),
        DRAW.replace("Creature.YouCtrl", "Creature.YouCtrl | TargetMax$ 2"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
