//! D-2157. Both exile instructions link to this permanent.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, Response, testing::Scenario, turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);

const GATE:&str = "Name:Test Swap Gate
ManaCost:0
Types:Artifact
T:Mode$ ChangesZone | Origin$ Any | ValidCard$ Card.Self | Destination$ Battlefield | Execute$ Store | TriggerDescription$ Text.
SVar:Store:DB$ Dig | Defined$ Player | DigNum$ 1 | ChangeNum$ All | DestinationZone$ Exile | Imprint$ True
T:Mode$ SpellCast | ValidCard$ Card.wasCastFromTheirHand | TriggerZones$ Battlefield | Execute$ Hold | TriggerDescription$ Text.
SVar:Hold:DB$ ChangeZone | Origin$ Stack | Defined$ TriggeredCardLKICopy | Destination$ Exile | RememberChanged$ True | Imprint$ True | SubAbility$ Choose
SVar:Choose:DB$ Play | Optional$ True | WithoutManaCost$ True | Controller$ TriggeredCardController | ValidZone$ Exile | Valid$ Card.IsImprinted+!IsRemembered+nonLand | ConditionDefined$ TriggeredCard | ConditionCompare$ EQ1 | ConditionPresent$ Card.IsRemembered | SubAbility$ Finish
SVar:Finish:DB$ Cleanup | ClearRemembered$ True
T:Mode$ ChangesZone | ValidCard$ Card.IsImprinted | Origin$ Exile | Destination$ Any | Execute$ Forget | Static$ True
SVar:Forget:DB$ Pump | ForgetImprinted$ TriggeredCard | Defined$ TriggeredCard
T:Mode$ ChangesZone | ValidCard$ Card.Self | Origin$ Battlefield | Destination$ Any | Execute$ Reset | Static$ True
SVar:Reset:DB$ Cleanup | ClearImprinted$ True
Oracle:When CARDNAME enters, exile one card per player.\\nWhenever a player casts a spell from their hand, trade it for another spell.";
const FLASH: &str = "Name:Test Gate Spark\nManaCost:0\nTypes:Instant\nK:Flashback:0\nA:SP$ GainLife | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";
const BIRD: &str = "Name:Test Shore Bird\nManaCost:5 W\nTypes:Creature Bird\nPT:5/4\nOracle:";
const BEAR: &str = "Name:Test Hill Bear\nManaCost:5 G\nTypes:Creature Bear\nPT:3/6\nOracle:";
const DENY: &str = "Name:Test Denial Well\nManaCost:2\nTypes:Artifact\nA:AB$ Counter | Cost$ T | TargetType$ Spell | ValidTgts$ Card | SpellDescription$ Text.\nOracle:Text.";
const BLINK: &str = "Name:Test Refresh\nManaCost:3\nTypes:Artifact\n\
A:AB$ ChangeZone | Cost$ T | Origin$ Battlefield | Destination$ Exile | ValidTgts$ Artifact | RememberChanged$ True | SubAbility$ Back | SpellDescription$ Text.\n\
SVar:Back:DB$ ChangeZone | Origin$ Exile | Destination$ Battlefield | Defined$ Remembered | SubAbility$ Clear\n\
SVar:Clear:DB$ Cleanup | ClearRemembered$ True\nOracle:Text.";

fn setup() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[GATE, FLASH, BIRD, BEAR, DENY, BLINK], &[]),
        2157,
    );
    sc.turn(A, Step::PrecombatMain);
    sc.library(A, "Island", 3);
    sc.library(B, "Plains", 3);
    sc.card(A, Hand, "Test Swap Gate");
    sc.card(B, Hand, "Test Gate Spark");
    sc
}
fn enter(sc: Scenario) -> Script {
    let mut s = Script::new(sc.build());
    s.cast("Test Swap Gate").pass_all().pass_all();
    let gate = s.find(A, Battlefield, "Test Swap Gate").unwrap();
    let words = rules_text(s.st.card_def(gate)).join(" ");
    assert!(
        words.contains("their hand") && words.contains("other cards"),
        "{words}"
    );
    assert_eq!(s.st.zones.exile.len(), 2);
    s
}
fn offer(s: &Script, player: PlayerId, name: &str) {
    assert_eq!(s.who(), player);
    assert!(
        matches!(s.kind(), ChoiceKind::PlayNow { free: true, .. }),
        "{:?}",
        s.kind()
    );
    let [OptionDesc::Card { card }] = s.options() else {
        panic!("{:?}", s.options());
    };
    assert_eq!(s.name(*card), name);
}
#[test]
fn cr_608_2g_cast_another_players_creature_immediately_or_leave_both_exiled() {
    let mut sc = setup();
    sc.card(A, Library, "Test Shore Bird");
    let mut s = enter(sc);
    s.pass().cast("Test Gate Spark").pass_all();
    offer(&s, B, "Test Shore Bird");
    let mut accepted = Script::new(load_json(&save_json(&s.st)).unwrap());
    s.respond(Response::Pick(vec![]));
    assert_eq!(s.st.zones.exile.len(), 3);
    assert!(s.st.stack.is_empty());
    accepted.respond(Response::Pick(vec![0]));
    assert_eq!(
        accepted.st.stack.len(),
        1,
        "no trigger on the cast from exile"
    );
    accepted.pass_all();
    let bird = accepted.find(A, Battlefield, "Test Shore Bird").unwrap();
    assert_eq!(engine_core::layers::chars(&accepted.st, bird).controller, B);
    assert_eq!(accepted.st.player(B).life, 40);
    assert!(accepted.find(B, Exile, "Test Gate Spark").is_some());
}
#[test]
fn no_land_and_no_self_but_a_previous_spell_is_allowed() {
    let mut sc = setup();
    sc.card(A, Hand, "Test Gate Spark");
    let mut s = enter(sc);
    s.pass().cast("Test Gate Spark").pass_all();
    assert!(s.st.stack.is_empty());
    assert_eq!(s.st.zones.exile.len(), 3);
    s.cast("Test Gate Spark").pass_all();
    offer(&s, A, "Test Gate Spark");
    s.respond(Response::Pick(vec![0])).pass_all();
    assert_eq!(s.st.player(A).life, 41);
    assert!(s.find(B, Graveyard, "Test Gate Spark").is_some());
    assert!(s.find(A, Exile, "Test Gate Spark").is_some());
}
#[test]
fn cr_400_7_pending_trigger_keeps_the_original_group_after_blink() {
    let mut sc = setup();
    sc.cards(A, Library, &["Test Hill Bear", "Test Shore Bird"]);
    sc.card(A, Battlefield, "Test Refresh");
    sc.card(A, Hand, "Test Gate Spark");
    let mut s = enter(sc);
    let old = s.find(A, Battlefield, "Test Swap Gate").unwrap();
    s.pass()
        .cast("Test Gate Spark")
        .pass()
        .activate("Test Refresh")
        .target_object(old)
        .pay()
        .pass_all()
        .pass_all();
    assert_ne!(s.find(A, Battlefield, "Test Swap Gate"), Some(old));
    s.st = load_json(&save_json(&s.st)).unwrap();
    s.pass_all();
    offer(&s, B, "Test Shore Bird");
    s.respond(Response::Pick(vec![]))
        .cast("Test Gate Spark")
        .pass_all();
    offer(&s, A, "Test Hill Bear");
}
#[test]
fn only_the_first_gate_to_resolve_can_take_the_spell() {
    let mut sc = setup();
    // Both sources are present before casting the first spell.
    sc.card(A, Battlefield, "Test Swap Gate");
    sc.card(B, Battlefield, "Test Swap Gate");
    let mut s = Script::new(sc.build());
    s.pass().cast("Test Gate Spark");
    assert_eq!(s.st.stack.len(), 3);
    assert_eq!(s.st.stack[2].controller, B);
    s.pass_all().pass_all();
    assert!(s.st.stack.is_empty());
    assert_eq!(s.st.zones.exile.len(), 1);
    assert!(s.find(B, Exile, "Test Gate Spark").is_some());
    // The first gate is controlled by B. A's gate never got the spell.
    s.cast("Test Swap Gate").pass_all();
    offer(&s, A, "Test Gate Spark");
    s.respond(Response::Pick(vec![])).pass_all();
    assert!(s.st.stack.is_empty());
}
#[test]
fn a_countered_spell_or_a_graveyard_cast_never_supplies_a_trade() {
    let mut sc = setup();
    sc.card(A, Library, "Test Shore Bird");
    sc.card(A, Battlefield, "Test Denial Well");
    let mut s = enter(sc);
    s.pass().cast("Test Gate Spark");
    let spell = s.st.stack[0].id;
    s.pass()
        .activate("Test Denial Well")
        .target_object(spell)
        .pay()
        .pass_all()
        .pass_all();
    assert!(s.st.stack.is_empty());
    assert_eq!(s.st.zones.exile.len(), 2);
    s.pass().cast_with("Test Gate Spark").pass_all();
    assert_eq!(s.st.player(B).life, 41);
}
#[test]
fn require_exact_group_exclusion_success_condition_and_cleanup() {
    for bad in [
        GATE.replace("+!IsRemembered", ""),
        GATE.replace("Controller$ TriggeredCardController", "Controller$ You"),
        GATE.replace("ConditionCompare$ EQ1", "ConditionCompare$ EQ0"),
        GATE.replace("ClearImprinted$ True", "ClearRemembered$ True"),
        GATE.replace("Optional$ True", "Optional$ False"),
        GATE.replace("DigNum$ 1", "DigNum$ 0"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
