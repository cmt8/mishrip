//! D-584. See docs/rules-notes/d584-entry-cause.md.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, Response, player_view,
    testing::Scenario,
    turn::Step,
    zones::Zone::{Battlefield, Hand},
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const WATCH: &str = "Name:Test Mirror Jar\nManaCost:0\nTypes:Artifact\n\
 A:AB$ Token | Cost$ T | TokenScript$ amber_bee | SpellDescription$ Text.\n\
 T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Permanent.YouCtrl+Other | NotThisAbility$ True | TriggerZones$ Battlefield | Execute$ Put | TriggerDescription$ Text.\n\
 SVar:Put:DB$ ChangeZone | Origin$ Hand | Destination$ Battlefield | ChangeType$ Permanent.YouCtrl+cmcLEX | ChangeNum$ 1\n\
 SVar:X:TriggeredCard$CardManaCost\n\
 Oracle:{T}: Create a 1/1 green Insect creature token.\\nWhenever another permanent you control enters, if it wasn't put onto the battlefield with this ability, you may put a permanent card with equal or lesser mana value from your hand onto the battlefield.";
const TOKEN: (&str, &str) = (
    "amber_bee",
    "Name:Test Amber Bee\nManaCost:no cost\nColors:green\nTypes:Creature Insect\nPT:1/1\nOracle:",
);
const BEAR: &str = "Name:Test Amber Bear\nManaCost:2\nTypes:Creature Bear\nPT:2/2\nOracle:";
const CHEAP: &str = "Name:Test Amber Fox\nManaCost:1\nTypes:Creature Fox\nPT:2/1\nOracle:";
const SAME: &str = "Name:Test Amber Tin\nManaCost:2\nTypes:Artifact\nOracle:";
const BIG: &str = "Name:Test Amber Wall\nManaCost:3\nTypes:Creature Wall\nPT:0/4\nOracle:";
const REMOVE: &str = "Name:Test Amber Hush\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Permanent | SpellDescription$ Text.\nOracle:Text.";
const COPY: &str = "Name:Test Mirror Nest\nManaCost:1\nTypes:Artifact\nA:AB$ CopySpellAbility | Cost$ T | TargetType$ Triggered.YouCtrl | ValidTgts$ Card,Emblem | MayChooseTarget$ True | SpellDescription$ Text.\nOracle:Copy target triggered ability you control. You may choose new targets for the copy.";
fn setup() -> (Script, ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[WATCH, BEAR, CHEAP, SAME, BIG, REMOVE, COPY], &[TOKEN]),
        584,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 12);
    }
    sc.cards(
        A,
        Hand,
        &[
            "Mountain",
            "Forest",
            "Test Amber Bear",
            "Test Amber Tin",
            "Test Amber Wall",
            "Test Amber Fox",
            "Test Amber Hush",
        ],
    );
    sc.cards(A, Battlefield, &["Forest", "Forest", "Test Mirror Nest"]);
    let source = sc.card(A, Battlefield, "Test Mirror Jar");
    (Script::new(sc.build()), source)
}
fn selected(s: &mut Script, name: &str) {
    assert_eq!(s.kind(), ChoiceKind::ChooseCards);
    let chosen = s.find(A, Hand, name).unwrap();
    s.pick("put", |_, o| *o == OptionDesc::Card { card: chosen });
}
fn play(s: &mut Script) {
    s.pick(
        "land",
        |s, o| matches!(o,OptionDesc::PlayLand{card} if s.name(*card)=="Mountain"),
    );
    assert_eq!(s.st.stack.len(), 1);
}
#[test]
fn use_the_entrants_mana_value_even_when_it_left_before_resolution() {
    for remove in [false, true] {
        let (mut s, src) = setup();
        let words = rules_text(s.st.card_def(src)).join(" ");
        assert!(
            words.contains("if this ability didn't put it")
                && words.contains("with equal or lesser mana value from your hand"),
            "{words}"
        );
        s.cast("Test Amber Bear").pay().pass_all();
        assert_eq!(s.st.stack.len(), 1);
        if remove {
            s.cast("Test Amber Hush")
                .target("Test Amber Bear")
                .pay()
                .pass_all();
        }
        s.pass_all();
        assert_eq!(s.kind(), ChoiceKind::ChooseCards);
        assert!(player_view(&s.st, B).decision.is_none());
        for (name, ok) in [
            ("Mountain", true),
            ("Test Amber Fox", true),
            ("Test Amber Tin", true),
            ("Test Amber Hush", false),
            ("Test Amber Wall", false),
        ] {
            assert_eq!(
                s.has(|s, o| matches!(o,OptionDesc::Card{card} if s.name(*card)==name)),
                ok,
                "{name}"
            );
        }
        let mut loaded = Script::new(load_json(&save_json(&s.st)).unwrap());
        let n = s.events.len();
        for g in [&mut s, &mut loaded] {
            selected(g, "Test Amber Tin");
            assert!(g.st.stack.is_empty());
            assert!(g.find(A, Battlefield, "Test Amber Tin").is_some());
        }
        assert_eq!(&s.events[n..], loaded.events);
        assert_eq!(s.st.state_hash(), loaded.st.state_hash());
    }
}
#[test]
fn another_ability_of_the_same_source_qualifies_and_zero_allows_a_land_or_nothing() {
    let (mut s, _) = setup();
    s.activate("Test Mirror Jar").pay().pass_all();
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all();
    assert_eq!(s.options().len(), 2);
    selected(&mut s, "Forest");
    assert!(s.st.stack.is_empty());
    assert_eq!(s.st.player(A).lands_played_this_turn, 0);
    play(&mut s);
    s.pass_all();
    s.respond(Response::Pick(vec![]));
    assert!(s.st.stack.is_empty());
}
#[test]
fn a_second_source_with_the_same_ability_still_triggers() {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[WATCH], &[TOKEN]),
        584,
    );
    let first = sc.card(A, Battlefield, "Test Mirror Jar");
    sc.cards(A, Hand, &["Test Mirror Jar", "Mountain", "Forest"]);
    let mut s = Script::new(sc.build());
    s.cast("Test Mirror Jar").pay().pass_all();
    let second = *s
        .st
        .zones
        .battlefield
        .iter()
        .find(|&&id| id != first)
        .unwrap();
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all();
    selected(&mut s, "Mountain");
    assert_eq!(s.st.stack.len(), 1);
    assert!(
        matches!(s.st.stack[0].kind,engine_core::stack::StackKind::Ability{source,..}if source==second)
    );
    s.pass_all();
    selected(&mut s, "Forest");
    assert_eq!(s.st.stack.len(), 1);
    assert!(
        matches!(s.st.stack[0].kind,engine_core::stack::StackKind::Ability{source,..}if source==first)
    );
}
#[test]
fn copies_on_the_stack_keep_their_source_and_ability() {
    let (mut s, _) = setup();
    play(&mut s);
    let trigger = s.st.stack[0].id;
    s.activate("Test Mirror Nest")
        .target_object(trigger)
        .pay()
        .pass_all();
    assert_eq!(s.st.stack.len(), 2);
    s.pass_all();
    selected(&mut s, "Forest");
    assert_eq!(s.st.stack.len(), 1);
    assert_eq!(s.st.stack[0].id, trigger);
}
#[test]
fn unsupported_event_identity_and_unbound_values_remain_blocked() {
    for bad in [
        WATCH.replace("NotThisAbility$ True", "NotThisAbility$ False"),
        WATCH.replace("NotThisAbility$ True", "NotThisAbility$ True | Produced$ R"),
        WATCH.replace("TriggeredCard$CardManaCost", "TriggeredCard$Unknown"),
        WATCH.replace("ChangesZone", "ChangesZoneAll"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
