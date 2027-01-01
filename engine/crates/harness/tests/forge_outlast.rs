//! D-421. See docs/rules-notes/d421-outlast.md.
use card_model::{CounterKind, Keyword, describe::rules_text};
use engine_core::{
    GameConfig, ObjectId, OptionDesc, PlayerId, layers::chars, testing::Scenario, turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Aspen Trainer";
const TRAINER: &str = "Name:Test Aspen Trainer\nManaCost:0\nTypes:Creature Scout\nPT:1/1\nK:Outlast:G\nS:Mode$ Continuous | Affected$ Creature.YouCtrl+counters_GE1_P1P1 | AddKeyword$ Vigilance | Description$ Text.\nOracle:Text.";
const BEAR: &str = "Name:Test Quiet Bear\nManaCost:0\nTypes:Creature Bear\nPT:1/2\nOracle:";
const SCHOOL: &str = "Name:Test Bear School\nManaCost:0\nTypes:Enchantment\nS:Mode$ Continuous | Affected$ Creature.Bear+YouCtrl | AddKeyword$ Outlast:GW | Description$ Text.\nOracle:Text.";
const ERASE: &str = "Name:Test Shatter\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Permanent | SpellDescription$ Text.\nOracle:Text.";
fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[TRAINER, BEAR, SCHOOL, ERASE], &[]),
        421,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 10);
    }
    sc.turn(A, Step::PrecombatMain);
    sc
}
fn enabled(s: &Script, id: ObjectId) -> bool {
    s.has(|_, o| matches!(o,OptionDesc::ActivateAbility{source,..} if *source==id))
}
#[test]
fn cr_702_107a_tap_at_activation_and_place_the_counter_on_resolution() {
    let mut sc = scene();
    sc.card(A, Battlefield, "Forest");
    let id = sc.card(A, Battlefield, NAME);
    let mut s = Script::new(sc.build());
    let words = rules_text(s.st.card_def(id)).join(" ");
    assert!(
        words.contains("{T}") && words.contains("only as a sorcery"),
        "{words}"
    );
    assert!(enabled(&s, id));
    s.activate(NAME).pay();
    assert!(s.st.object(id).tapped);
    assert_eq!(s.st.object(id).counters_of(CounterKind::PlusOne), 0);
    assert!(!chars(&s.st, id).has(Keyword::Vigilance));
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for game in [&mut s, &mut saved] {
        game.pass_all();
        assert_eq!(game.st.object(id).counters_of(CounterKind::PlusOne), 1);
        assert!(chars(&game.st, id).has(Keyword::Vigilance));
        assert!(!enabled(game, id));
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
#[test]
fn cr_307_5_and_302_6_requires_sorcery_timing_and_a_ready_creature() {
    let mut sc = scene();
    sc.cards(A, Battlefield, &["Forest", "Forest"]);
    let id = sc.card(A, Battlefield, NAME);
    sc.card(A, Hand, NAME);
    let mut s = Script::new(sc.build());
    assert!(enabled(&s, id));
    s.cast(NAME).pay();
    assert!(!enabled(&s, id));
    s.pass_all();
    let new = *s
        .st
        .zones
        .battlefield
        .iter()
        .find(|&&o| o != id && chars(&s.st, o).name == NAME)
        .unwrap();
    assert!(!enabled(&s, new));
    assert!(enabled(&s, id));
    s.pass_all();
    assert!(!enabled(&s, id));
}
#[test]
fn cr_113_7a_granted_outlast_uses_the_bearer_as_source_after_the_grant_ends() {
    let mut sc = scene();
    sc.card(A, Battlefield, "Plains");
    let school = sc.card(A, Battlefield, "Test Bear School");
    let id = sc.card(A, Battlefield, "Test Quiet Bear");
    sc.card(A, Hand, "Test Shatter");
    let mut s = Script::new(sc.build());
    s.activate("Test Quiet Bear").pay();
    assert!(s.st.object(id).tapped);
    s.cast("Test Shatter")
        .target_object(school)
        .pay()
        .pass_all()
        .pass_all();
    assert_eq!(s.st.object(id).counters_of(CounterKind::PlusOne), 1);
}
#[test]
fn cr_400_7_departed_source_does_not_gain_a_counter_in_the_graveyard() {
    let mut sc = scene();
    sc.card(A, Battlefield, "Forest");
    let id = sc.card(A, Battlefield, NAME);
    sc.card(A, Hand, "Test Shatter");
    let mut s = Script::new(sc.build());
    s.activate(NAME).pay();
    s.cast("Test Shatter")
        .target_object(id)
        .pay()
        .pass_all()
        .pass_all();
    let dead = s.find(A, Graveyard, NAME).unwrap();
    assert_eq!(s.st.object(dead).counters_of(CounterKind::PlusOne), 0);
}
#[test]
fn malformed_or_unsupported_costs_are_blocked_on_printed_and_granted_abilities() {
    for bad in ["", "X", "no cost", "G:2", "G T"] {
        for line in [
            TRAINER.replace("Outlast:G", &format!("Outlast:{bad}")),
            SCHOOL.replace("Outlast:GW", &format!("Outlast:{bad}")),
        ] {
            assert!(!forge_test_blockers(&line).is_empty(), "{line}");
        }
    }
}
