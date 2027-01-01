//! D-448. Invented scripts. See docs/rules-notes/d448-copy-chosen-type.md.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, Event, GameConfig, OptionDesc, PlayerId,
    testing::Scenario,
    turn::Step,
    zones::Zone::{Battlefield, Hand, Stack},
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const ECHO: &str = "Name:Test Shore Chorus\nManaCost:0\nTypes:Artifact\n\
 K:ETBReplacement:Other:PickType\n\
 SVar:PickType:DB$ ChooseType | Defined$ You | Type$ Creature | SpellDescription$ Text.\n\
 T:Mode$ SpellCast | ValidCard$ Card.ChosenType | ValidActivatingPlayer$ You | TriggerZones$ Battlefield | Execute$ Echo | TriggerDescription$ Text.\n\
 SVar:Echo:DB$ CopySpellAbility | Defined$ TriggeredSpellAbility | MayChooseTarget$ True\n\
 Oracle:As this artifact enters, choose a creature type.\\nWhenever you cast a spell of the chosen type, copy that spell.";
const SONG: &str = "Name:Test Shore Song\nManaCost:0\nTypes:Kindred Instant Bird\nA:SP$ GainLife | LifeAmount$ 3 | ValidTgts$ Player | SpellDescription$ Text.\nOracle:Target player gains 3 life.";
const BIRD: &str = "Name:Test Shore Bird\nManaCost:0\nTypes:Creature Bird\nPT:1/2\nOracle:";
const FOX: &str = "Name:Test Shore Fox\nManaCost:0\nTypes:Creature Fox\nPT:2/1\nOracle:";
const COUNTER: &str = "Name:Test Shore Silence\nManaCost:0\nTypes:Instant\nA:SP$ Counter | ValidTgts$ Instant | TargetType$ Spell | SpellDescription$ Text.\nOracle:Counter target instant spell.";

fn setup(echo: &str) -> Script {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[echo, SONG, BIRD, FOX, COUNTER], &[]),
        448,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 8);
        sc.card(p, Hand, "Test Shore Song");
    }
    sc.cards(
        A,
        Hand,
        &["Test Shore Chorus", "Test Shore Bird", "Test Shore Fox"],
    );
    sc.card(B, Hand, "Test Shore Silence");
    let mut s = Script::new(sc.build());
    s.cast("Test Shore Chorus").pay().pass_all().pick(
        "Bird",
        |_, o| matches!(o,OptionDesc::CreatureType{name} if name.name()=="Bird"),
    );
    s
}

#[test]
fn kindred_spells_keep_their_original_targets_even_when_countered() {
    for counter in [true, false] {
        let mut s = setup(ECHO);
        let src = s.find(A, Battlefield, "Test Shore Chorus").unwrap();
        let words = rules_text(s.st.card_def(src)).join(" ");
        assert!(
            words.contains("spell of the chosen type") && !words.contains("new target"),
            "{words}"
        );
        s.cast("Test Shore Song").target_player(B).pay();
        assert_eq!(s.st.stack.len(), 2);
        if counter {
            let spell = s.find(A, Stack, "Test Shore Song").unwrap();
            s.pass()
                .cast("Test Shore Silence")
                .target_object(spell)
                .pay()
                .pass_all();
        }
        let mark = s.events.len();
        let mut restored = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut restored] {
            g.pass_all();
            assert_eq!(g.kind(), ChoiceKind::Priority);
            assert_eq!(g.count(|e| matches!(e, Event::CopiedOnStack { .. })), 1);
            while !g.st.stack.is_empty() {
                g.pass_all();
            }
            assert_eq!(g.st.player(A).life, 40);
            assert_eq!(g.st.player(B).life, if counter { 43 } else { 46 });
        }
        assert_eq!(&s.events[mark..], restored.events);
        assert_eq!(s.st.state_hash(), restored.st.state_hash());
    }
}

#[test]
fn copy_a_matching_permanent_once_and_ignore_other_casts() {
    let mut s = setup(ECHO);
    s.cast("Test Shore Fox").pay();
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all().cast("Test Shore Bird").pay();
    assert_eq!(s.st.stack.len(), 2);
    s.pass_all().pass_all().pass_all();
    let birds: Vec<_> =
        s.st.zones
            .battlefield
            .iter()
            .filter(|id| engine_core::layers::chars(&s.st, **id).name == "Test Shore Bird")
            .collect();
    assert_eq!(birds.len(), 2);
    assert_eq!(
        birds
            .into_iter()
            .filter(|id| s.st.object(**id).is_token)
            .count(),
        1
    );
    s.pass().cast("Test Shore Song").target_player(A).pay();
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all();
    assert_eq!(s.count(|e| matches!(e, Event::CopiedOnStack { .. })), 1);
}

#[test]
fn explicit_permission_still_allows_a_different_target() {
    let mut s = setup(&format!("{ECHO} You may choose new targets for the copy."));
    s.cast("Test Shore Song").target_player(A).pay().pass_all();
    assert!(matches!(s.kind(), ChoiceKind::NewTarget { .. }));
    s.target_player(B).pass_all().pass_all();
    assert_eq!((s.st.player(A).life, s.st.player(B).life), (43, 43));
}

#[test]
fn reject_nonmatching_copy_text_or_a_different_event() {
    for bad in [
        ECHO.replace("Card.ChosenType", "Creature.ChosenType"),
        ECHO.replace("of the chosen type", "of the chosen color"),
        ECHO.replace(
            "ValidActivatingPlayer$ You",
            "ValidActivatingPlayer$ Opponent",
        ),
        ECHO.replace("copy that spell.", "copy that spell twice."),
        ECHO.replace("MayChooseTarget$ True", "MayChooseTarget$ True | Amount$ 2"),
        ECHO.replace("MayChooseTarget$ True", "MayChooseTarget$ False"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "compiled {bad}");
    }
}
