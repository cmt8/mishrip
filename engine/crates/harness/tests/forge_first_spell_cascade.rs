//! D-1622. A permanent grants cascade to the first spell cast each turn.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, PlayerId, Response, layers::chars, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const FALLS: &str = "Name:Test Singing Falls\nManaCost:0\nTypes:Enchantment\n\
S:Mode$ Continuous | Affected$ Card.YouCtrl | AffectedZone$ Stack | CheckSVar$ Earlier | SVarCompare$ EQ0 | AddKeyword$ Cascade | Description$ Text.\n\
SVar:Earlier:Count$ThisTurnCast_Card.YouCtrl\nOracle:Text.";
const WIND: &str = "Name:Test Echo Wind\nManaCost:1\nTypes:Instant\nK:Flashback:1\n\
A:SP$ GainLife | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:You gain 1 life.\\nFlashback {1}";
const STAR: &str = "Name:Test Singing Star\nManaCost:0\nTypes:Artifact\nOracle:";
const STOP: &str = "Name:Test Singing Silence\nManaCost:0\nTypes:Instant\nA:SP$ Counter | TargetType$ Spell | ValidTgts$ Card | SpellDescription$ Text.\nOracle:Counter target spell.";

fn setup() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[FALLS, WIND, STAR, STOP], &[]),
        1622,
    );
    for seat in [A, B] {
        sc.library(seat, "Test Singing Star", 12);
    }
    sc.cards(A, Battlefield, &["Island"; 4]);
    sc.cards(A, Hand, &["Test Echo Wind"; 3]);
    sc.turn(A, Step::PrecombatMain);
    sc
}
fn has_cascade(s: &Script, id: ObjectId) -> bool {
    chars(&s.st, id)
        .abilities
        .iter()
        .any(|&ability| *s.st.catalog.ability(ability) == card_model::cascade())
}

#[test]
fn first_spell_stays_first_through_responses_and_a_cast_from_cascade() {
    let mut sc = setup();
    let falls = sc.card(A, Battlefield, "Test Singing Falls");
    let mut s = Script::new(sc.build());
    assert_eq!(
        rules_text(s.st.card_def(falls)),
        ["The first spell you cast each turn has cascade."]
    );
    s.cast("Test Echo Wind").pay();
    assert_eq!(s.st.stack.len(), 2);
    let first = s.st.stack[0].id;
    s.cast("Test Echo Wind").pay();
    assert_eq!(s.st.stack.len(), 3);
    assert!(has_cascade(&s, first));
    assert!(!has_cascade(&s, s.st.stack[2].id));
    s.pass_all().pass_all();
    assert!(matches!(s.kind(), ChoiceKind::PlayNow { free: true, .. }));
    let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
    for game in [&mut s, &mut replay] {
        game.respond(Response::Pick(vec![0]));
        assert_eq!(game.st.stack.len(), 2);
        assert!(has_cascade(game, first));
        assert!(!has_cascade(game, game.st.stack[1].id));
        game.pass_all().pass_all();
        assert!(game.find(A, Battlefield, "Test Singing Star").is_some());
        assert_eq!(game.st.player(A).cast_this_turn.len(), 3);
    }
    assert_eq!(s.st.state_hash(), replay.st.state_hash());
}

#[test]
fn count_on_an_opponents_turn_and_start_again_next_turn() {
    let mut sc = setup();
    sc.card(A, Battlefield, "Test Singing Falls");
    sc.turn(B, Step::End);
    let mut s = Script::new(sc.build());
    s.pass().cast("Test Echo Wind").pay();
    assert_eq!(s.st.stack.len(), 2);
    s.pass_all()
        .respond(Response::Pick(vec![]))
        .pass_all()
        .pass_all();
    assert_eq!(s.st.turn.step, Step::Upkeep);
    s.cast("Test Echo Wind").pay();
    assert_eq!(s.st.stack.len(), 2);
}

#[test]
fn a_first_spell_from_the_graveyard_can_have_cascade() {
    let mut sc = setup();
    sc.card(A, Battlefield, "Test Singing Falls");
    sc.card(A, Graveyard, "Test Echo Wind");
    let mut s = Script::new(sc.build());
    s.cast_with("Test Echo Wind").pay();
    assert_eq!(s.st.stack.len(), 2);
    assert!(has_cascade(&s, s.st.stack[0].id));
}

#[test]
fn a_countered_spell_counts_even_if_the_grant_enters_later() {
    let mut sc = setup();
    sc.card(A, Hand, "Test Singing Falls");
    sc.card(B, Hand, "Test Singing Silence");
    let mut s = Script::new(sc.build());
    s.cast("Test Echo Wind").pay();
    let first = s.st.stack[0].id;
    s.pass()
        .cast("Test Singing Silence")
        .target_object(first)
        .pay()
        .pass_all();
    assert!(s.find(A, Graveyard, "Test Echo Wind").is_some());
    s.cast("Test Singing Falls").pay().pass_all();
    s.cast("Test Echo Wind").pay();
    assert_eq!(s.st.stack.len(), 1);
}

#[test]
fn reject_counts_of_a_different_set_or_turn() {
    for bad in [
        FALLS.replace("EQ0", "EQ1"),
        FALLS.replace(
            "ThisTurnCast_Card.YouCtrl",
            "ThisTurnCast_Card.YouCtrl+wasCastFromExile",
        ),
        FALLS.replace("ThisTurnCast", "LastTurnCast"),
        FALLS.replace("AddKeyword$ Cascade", "AddKeyword$ Cascade & Cascade"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty());
    }
}
