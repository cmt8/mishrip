//! D-677. Count only cards that arrive in the graveyard.
//! See docs/rules-notes/d677-exiled-remainders.md.
use engine_core::{
    ChoiceKind, Event, GameConfig, PlayerId, Response, events::StackExit, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const TOKEN: (&str, &str) = (
    "test_dusk_moth",
    "Name:Test Dusk Moth\nManaCost:no cost\nTypes:Creature Insect\nPT:1/1\nColors:white\nOracle:",
);
const FLASH: &str = "Name:Test Thunderclap\nManaCost:0\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:You gain 1 life.";
const ASH: &str = "Name:Test Dusk Ash\nManaCost:1\nTypes:Artifact\nR:Event$ Moved | Destination$ Graveyard | ValidCard$ Card.Self | ReplaceWith$ Instead | Description$ Text.\nSVar:Instead:DB$ ChangeZone | Hidden$ True | Origin$ All | Destination$ Exile | Defined$ ReplacedCard\nOracle:If this artifact would be put into a graveyard from anywhere, exile it instead.";
const TRAIL:&str="Name:Test Dusk Trail
ManaCost:0
Types:Sorcery
A:SP$ Dig | Defined$ You | DigNum$ 2 | ChangeNum$ All | DestinationZone$ Exile | RememberChanged$ True | SubAbility$ Grant | SpellDescription$ Text.
SVar:Grant:DB$ Effect | RememberObjects$ RememberedCard | StaticAbilities$ Open | SubAbility$ Wait | ForgetOnMoved$ Exile
SVar:Open:Mode$ Continuous | MayPlay$ True | Affected$ Card.IsRemembered | AffectedZone$ Exile | Description$ You may play those cards this turn.
SVar:Wait:DB$ DelayedTrigger | Mode$ Phase | RememberObjects$ Remembered | PresentZone$ Exile | IsPresent$ Card.IsTriggerRemembered | Phase$ End Of Turn | Execute$ Fall | SubAbility$ Clear | TriggerDescription$ Text.
SVar:Fall:DB$ ChangeZone | Defined$ DelayTriggerRememberedLKI | Origin$ Exile | Destination$ Graveyard | RememberChanged$ True | ForgetOtherRemembered$ True | SubAbility$ Hatch
SVar:Hatch:DB$ Token | TokenAmount$ X | TokenScript$ test_dusk_moth | TokenOwner$ You | SubAbility$ Clear
SVar:Clear:DB$ Cleanup | ClearRemembered$ True
SVar:X:Remembered$Amount
Oracle:Exile two cards. You may play those cards this turn.\\nAt the beginning of the next end step, if any remain exiled, put them into your graveyard. Create that many tokens.";
fn setup(top: [&str; 2]) -> Script {
    let mut sc = Scenario::new(
        GameConfig::free_for_all(2),
        forge_test_catalog(&[TRAIL, FLASH, ASH], &[TOKEN]),
        677,
    );
    sc.turn(A, Step::PostcombatMain);
    sc.library(A, "Forest", 6);
    sc.library(B, "Forest", 6);
    sc.cards(A, Library, &top);
    let spell = sc.card(A, Hand, "Test Dusk Trail");
    let text = card_model::describe::rules_text(sc.st.card_def(spell)).join(" ");
    assert!(text.contains("put into a graveyard this way"), "{text}");
    assert!(text.contains("into their owners' graveyards"), "{text}");
    let mut s = Script::new(sc.build());
    s.cast("Test Dusk Trail").pay().pass_all();
    assert_eq!(s.st.delayed.len(), 1);
    assert_eq!(s.st.delayed[0].objects.len(), 2);
    s
}
fn tokens(s: &Script) -> usize {
    s.count(|e| matches!(e, Event::TokenCreated { controller: A, .. }))
}
#[test]
fn count_only_new_graveyard_objects_after_replacement() {
    for (top, n) in [
        (["Forest", "Forest"], 2),
        (["Forest", "Test Dusk Ash"], 1),
        (["Test Dusk Ash", "Test Dusk Ash"], 0),
    ] {
        let mut s = setup(top);
        let ids = s.st.delayed[0].objects.clone();
        s.pass_all();
        assert_eq!(s.st.stack.len(), 1);
        assert_eq!(s.st.stack[0].remembered, ids);
        assert!(s.st.delayed.is_empty());
        let mut copy = Script::new(load_json(&save_json(&s.st)).unwrap());
        for trial in [&mut s, &mut copy] {
            trial.pass_all();
            if trial.kind() == ChoiceKind::OrderGraveyard {
                assert_eq!(trial.who(), A);
                trial.respond(Response::Order((0..trial.options().len()).rev().collect()));
            }
            assert_eq!(tokens(trial), n, "{top:?} {:?}", trial.kind());
            assert_eq!(trial.find(A, Graveyard, "Forest").is_some(), n > 0);
            assert_eq!(trial.find(A, Exile, "Test Dusk Ash").is_some(), n < 2);
            assert!(trial.find(A, Graveyard, "Test Dusk Ash").is_none());
        }
        assert_eq!(s.st.state_hash(), copy.st.state_hash());
    }
}
#[test]
fn casting_in_response_changes_the_count_and_can_make_the_condition_false() {
    for both in [false, true] {
        let mut s = setup(["Test Thunderclap", "Test Thunderclap"]);
        s.pass_all();
        assert_eq!(s.st.stack.len(), 1);
        for _ in 0..=usize::from(both) {
            s.cast("Test Thunderclap").pay().pass_all();
        }
        s.pass_all();
        assert!(s.st.stack.is_empty());
        assert_eq!(
            s.count(|e| matches!(
                e,
                Event::AbilityRemoved {
                    reason: StackExit::ConditionFalse,
                    ..
                }
            )),
            usize::from(both)
        );
        assert_eq!(tokens(&s), usize::from(!both));
    }
}
#[test]
fn spending_all_cards_before_the_end_step_never_queues_the_trigger() {
    let mut s = setup(["Test Thunderclap", "Test Thunderclap"]);
    for _ in 0..2 {
        s.cast("Test Thunderclap").pay().pass_all();
    }
    s.pass_all();
    assert!(s.st.stack.is_empty() && s.st.delayed.is_empty());
    assert_eq!(tokens(&s), 0);
    assert_eq!(s.count(|e| matches!(e, Event::Triggered { .. })), 0);
}
#[test]
fn only_the_checked_trigger_and_result_compile() {
    for bad in [
        TRAIL.replace("PresentZone$ Exile", "PresentZone$ Hand"),
        TRAIL.replace("Phase$ End Of Turn", "Phase$ Upkeep"),
        TRAIL.replace(
            "ForgetOtherRemembered$ True",
            "ForgetOtherRemembered$ False",
        ),
        TRAIL.replace("TokenOwner$ You", "TokenOwner$ Opponent"),
        TRAIL.replace("Remembered$Amount", "Remembered$Amount/Twice"),
    ] {
        let lib = card_db::forge::Library::build(
            &[("test".to_string(), bad.clone())],
            &[(TOKEN.0.to_string(), TOKEN.1.to_string())],
            None,
        );
        assert!(!lib.blocked.is_empty(), "{bad}");
    }
}
