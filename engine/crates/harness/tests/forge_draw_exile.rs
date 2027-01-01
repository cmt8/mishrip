//! D-2307. CR 121.6, 614.5, 616.1. See docs/rules-notes/d2307-replace-draw-with-exile.md.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, testing::Scenario, turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const MOTH: &str = "Test Ember Moth";
const MOTH_SCRIPT:&str="Name:Test Ember Moth
ManaCost:1
Types:Creature Insect
PT:1/1
R:Event$ Draw | ActiveZones$ Battlefield | ValidPlayer$ You | ReplaceWith$ Show | Description$ Text.
SVar:Show:DB$ Dig | Defined$ You | DigNum$ 2 | ChangeNum$ All | DestinationZone$ Exile | RememberChanged$ True | SubAbility$ Grant
SVar:Grant:DB$ Effect | RememberObjects$ RememberedCard | StaticAbilities$ Play | SubAbility$ Clear | ForgetOnMoved$ Exile
SVar:Play:Mode$ Continuous | MayPlay$ True | Affected$ Card.IsRemembered | AffectedZone$ Exile
SVar:Clear:DB$ Cleanup | ClearRemembered$ True
Oracle:Text.";
const ONE: &str = "Test Ember Page";
const TWO: &str = "Test Ember Book";
const DRAW: &str = "Name:Test Ember Page\nManaCost:0\nTypes:Instant\nA:SP$ Draw | NumCards$ 1 | SpellDescription$ Text.\nOracle:Text.";
const PAIR: &str = "Name:Test Ember Book\nManaCost:0\nTypes:Instant\nA:SP$ Draw | NumCards$ 2 | SpellDescription$ Text.\nOracle:Text.";
const COPY: &str = "Name:Test Ember Glass\nManaCost:0\nTypes:Instant\nA:SP$ CopyPermanent | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const REMOVE: &str = "Name:Test Ember Snare\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
fn scene(step: Step) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(&[MOTH_SCRIPT, DRAW, PAIR, COPY, REMOVE], &[]),
        2307,
    );
    sc.turn(A, step);
    sc.library(B, "Island", 6);
    sc
}
#[test]
fn even_an_empty_library_replaces_the_whole_draw() {
    for cards in 0..=2 {
        let mut sc = scene(Step::PrecombatMain);
        let id = sc.card(A, Battlefield, MOTH);
        sc.card(A, Hand, ONE);
        sc.library(A, "Forest", cards);
        let mut s = Script::new(sc.build());
        let text = rules_text(s.st.card_def(id)).join(" ");
        assert!(
            text.contains("top two cards") && text.contains("play those cards this turn"),
            "{text}"
        );
        s.cast(ONE).pass_all();
        assert_eq!(s.kind(), ChoiceKind::Priority);
        assert_eq!(
            s.count(|e| matches!(e, Event::Drew { .. } | Event::DrewFromEmptyLibrary { .. })),
            0
        );
        assert_eq!(s.st.player(A).drawn_this_turn, 0);
        assert_eq!(s.st.zones.exile.len(), cards);
        assert_eq!(
            s.options()
                .iter()
                .filter(|o| matches!(o, OptionDesc::PlayLand { .. }))
                .count(),
            cards
        );
    }
}
#[test]
fn independent_pairs_remain_playable_after_source_loss() {
    let mut sc = scene(Step::PrecombatMain);
    sc.card(A, Battlefield, MOTH);
    sc.cards(A, Hand, &[TWO, "Test Ember Snare"]);
    sc.cards(A, Library, &["Mountain", ONE, "Forest", "Island", "Plains"]);
    sc.card(A, Exile, TWO);
    let mut s = Script::new(sc.build());
    s.cast(TWO).pass_all();
    assert_eq!(s.count(|e| matches!(e, Event::Replaced { .. })), 2);
    assert_eq!(s.st.zones.exile.len(), 5);
    s.cast("Test Ember Snare").target(MOTH).pass_all();
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        assert!(!g.can_cast(TWO));
        assert_eq!(
            g.options()
                .iter()
                .filter(|o| matches!(o, OptionDesc::PlayLand { .. }))
                .count(),
            3
        );
        g.cast(ONE).pass_all();
        assert!(g.find(A, Hand, "Mountain").is_some());
        assert_eq!(g.st.player(A).drawn_this_turn, 1);
        g.pick("one land", |_, o| matches!(o, OptionDesc::PlayLand { .. }));
        assert!(!g.has(|_, o| matches!(o, OptionDesc::PlayLand { .. })));
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
#[test]
fn a_copied_replacement_controls_its_own_permission() {
    let mut sc = scene(Step::End);
    sc.card(B, Battlefield, MOTH);
    sc.cards(A, Hand, &[ONE, "Test Ember Glass"]);
    sc.cards(A, Library, &[TWO, "Island"]);
    let mut s = Script::new(sc.build());
    s.cast("Test Ember Glass").target(MOTH).pass_all();
    s.cast(ONE).pass_all();
    assert!(s.can_cast(TWO));
    assert!(!s.has(|_, o| matches!(o, OptionDesc::PlayLand { .. })));
    s.pass_all();
    assert_eq!(s.st.turn.active, B);
    s.pass();
    assert_eq!(s.who(), A);
    assert!(!s.can_cast(TWO));
}
#[test]
fn competing_effects_replace_the_same_draw_only_once() {
    let mut sc = scene(Step::PrecombatMain);
    let first = sc.card(A, Battlefield, MOTH);
    sc.card(A, Battlefield, MOTH);
    sc.card(A, Hand, ONE);
    sc.library(A, "Forest", 5);
    let mut s = Script::new(sc.build());
    s.cast(ONE).pass_all();
    assert_eq!(s.kind(), ChoiceKind::ChooseReplacement);
    s.pick(
        "first",
        |_, o| matches!(o,OptionDesc::Replacement{source,..} if *source==first),
    );
    assert_eq!(s.st.zones.exile.len(), 2);
    assert_eq!(s.count(|e| matches!(e, Event::Replaced { .. })), 1);
}
#[test]
fn refuse_other_draws_durations_and_recipients() {
    for bad in [
        MOTH_SCRIPT.replace("ValidPlayer$ You", "ValidPlayer$ Opponent"),
        MOTH_SCRIPT.replace("DigNum$ 2", "DigNum$ 0"),
        MOTH_SCRIPT.replace("Defined$ You", "Defined$ Opponent"),
        MOTH_SCRIPT.replace("DB$ Effect", "DB$ Effect | Duration$ Permanent"),
        MOTH_SCRIPT.replace("MayPlay$ True", "MayPlay$ True | MayPlayPlayer$ Opponent"),
        MOTH_SCRIPT.replace("Event$ Draw", "Event$ Draw | Optional$ True"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
