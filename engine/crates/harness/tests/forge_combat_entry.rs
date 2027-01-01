//! CR 506.1, 601.2i, 603.2c. The event has a phase gate and the player has a turn gate.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, GameConfig, PlayerId, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const WATCH: &str = "Name:Test Blue Bell\nManaCost:0\nTypes:Creature Bird\nPT:2/2\n\
S:Mode$ CastWithFlash | ValidCard$ Creature | ValidSA$ Spell | Caster$ You | CheckSVar$ Prior | SVarCompare$ EQ0 | Description$ Text.\n\
T:Mode$ ChangesZone | Phase$ BeginCombat->EndCombat | Origin$ Any | Destination$ Battlefield | ValidCard$ Creature.!token+YouCtrl | TriggerZones$ Battlefield | Execute$ Ring | TriggerDescription$ Text.\n\
SVar:Ring:DB$ Draw\nSVar:Prior:Count$ThisTurnCast_Creature.YouCtrl\nOracle:Text.";
const FOX: &str = "Name:Test Blue Fox\nManaCost:0\nTypes:Creature Fox\nPT:1/1\nOracle:Text.";
const HOUND: &str =
    "Name:Test Blue Cat\nManaCost:0\nTypes:Creature Cat\nPT:1/1\nK:Flash\nOracle:Text.";
const STOP: &str = "Name:Test Silence Bell\nManaCost:0\nTypes:Instant\nA:SP$ Counter | ValidTgts$ Card | TargetType$ Spell | SpellDescription$ Text.\nOracle:Text.";
const TOKEN: &str = "Name:Test Blue Clock\nManaCost:0\nTypes:Instant\nA:SP$ Token | TokenScript$ u_1_1_test_bell | TokenAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";
const COPY: &str =
    "Name:Test Blue Kit\nManaCost:no cost\nColors:blue\nTypes:Creature Fox\nPT:1/1\nOracle:Text.";
const BELL: &str = "Test Blue Bell";
const NAME: &str = "Test Blue Fox";
fn scene(watch: &str, step: Step) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(
            &[watch, FOX, HOUND, STOP, TOKEN],
            &[("u_1_1_test_bell", COPY)],
        ),
        2541,
    );
    sc.turn(A, step);
    sc.library(A, "Island", 8);
    sc.library(B, "Island", 8);
    sc.card(A, Battlefield, BELL);
    sc.card(A, Hand, NAME);
    sc.card(A, Hand, NAME);
    sc
}
#[test]
fn draw_in_every_combat_step_and_exclude_adjacent_main_phases() {
    for step in [
        Step::PrecombatMain,
        Step::BeginningOfCombat,
        Step::DeclareAttackers,
        Step::DeclareBlockers,
        Step::CombatDamage,
        Step::EndOfCombat,
        Step::PostcombatMain,
    ] {
        let sc = scene(WATCH, step);
        let mut s = Script::new(sc.build());
        let text = rules_text(s.st.card_def(s.find(A, Battlefield, BELL).unwrap())).join(" ");
        assert!(text.contains("enters during combat"), "{text}");
        assert!(s.can_cast(NAME), "{step:?}");
        s.cast(NAME).pay().pass_all();
        if step.is_main_phase() {
            assert!(s.st.stack.is_empty());
            assert!(s.can_cast(NAME));
        } else {
            assert_eq!(s.st.stack.len(), 1, "{step:?}");
            s.st = load_json(&save_json(&s.st)).unwrap();
            s.pass_all();
            assert!(!s.can_cast(NAME));
            assert!(s.find(A, Hand, "Island").is_some());
        }
    }
}
#[test]
fn different_turns_controllers_and_tokens_do_not_consume_the_permission() {
    let mut sc = scene(WATCH, Step::BeginningOfCombat);
    sc.turn(B, Step::BeginningOfCombat);
    sc.card(B, Hand, "Test Blue Cat");
    sc.card(A, Hand, "Test Blue Clock");
    let mut s = Script::new(sc.build());
    s.cast("Test Blue Cat").pay().pass_all();
    assert!(s.st.stack.is_empty());
    s.pass().cast("Test Blue Clock").pay().pass_all();
    assert!(s.st.stack.is_empty());
    s.pass();
    assert!(s.can_cast(NAME));
    s.cast(NAME).pay().pass_all();
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all().pass();
    assert_eq!(s.kind(), ChoiceKind::Priority);
    assert!(!s.can_cast(NAME));
    assert!(s.find(A, Hand, "Island").is_some());
}
#[test]
fn countering_the_first_spell_still_consumes_its_cast() {
    let mut sc = scene(WATCH, Step::BeginningOfCombat);
    sc.card(B, Hand, "Test Silence Bell");
    let mut s = Script::new(sc.build());
    s.cast(NAME)
        .pay()
        .pass()
        .cast("Test Silence Bell")
        .target(NAME)
        .pay()
        .pass_all();
    assert_eq!(s.who(), A);
    assert!(s.st.stack.is_empty());
    assert!(s.find(A, Graveyard, NAME).is_some());
    assert!(!s.can_cast(NAME));
}
#[test]
fn the_watcher_sees_its_own_entry_and_already_knows_it_was_cast() {
    let mut sc = scene(WATCH, Step::EndOfCombat);
    sc.card(A, Hand, BELL);
    let mut s = Script::new(sc.build());
    s.cast(BELL).pay().pass_all();
    if s.kind() == ChoiceKind::OrderTriggers {
        s.respond(engine_core::Response::Order(vec![0, 1]));
    }
    assert_eq!(s.st.stack.len(), 2);
    s.pass_all().pass_all();
    assert_eq!(s.st.zones.list(Library, A).len(), 6);
    assert!(!s.can_cast(NAME));
}
#[test]
fn turn_and_phase_restrictions_both_apply() {
    let card = WATCH.replace(
        "Phase$ BeginCombat",
        "OpponentTurn$ True | Phase$ BeginCombat",
    );
    let mut s = Script::new(scene(&card, Step::BeginningOfCombat).build());
    s.cast(NAME).pay().pass_all();
    assert!(s.st.stack.is_empty());
    let mut sc = scene(&card, Step::BeginningOfCombat);
    sc.turn(B, Step::BeginningOfCombat);
    let mut s = Script::new(sc.build());
    s.pass().cast(NAME).pay().pass_all();
    assert_eq!(s.st.stack.len(), 1);
}
#[test]
fn unknown_phase_ranges_are_never_treated_as_unconditional() {
    for bad in [
        "BeginCombat->Main2",
        "Main1->EndCombat",
        "CombatDamage,Bogus",
    ] {
        assert!(!forge_test_blockers(&WATCH.replace("BeginCombat->EndCombat", bad)).is_empty());
    }
}

const DOG: &str = "Name:Test Bell Tower\nManaCost:2\nTypes:Creature Fox\nPT:1/1\n\
T:Mode$ ChangesZone | Origin$ Battlefield | Destination$ Graveyard | ValidCard$ Card.Self | Execute$ Ring | Phase$ BeginCombat->EndCombat | TriggerDescription$ Text.\n\
SVar:Ring:DB$ Token | ActivationPhases$ BeginCombat->EndCombat | TokenAmount$ 2 | TokenScript$ u_1_1_test_bell | TokenOwner$ You\nOracle:Text.";
const END: &str = "Name:Test Bell Fall\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
#[test]
fn a_dies_event_uses_the_phase_of_departure() {
    for step in [
        Step::PrecombatMain,
        Step::BeginningOfCombat,
        Step::EndOfCombat,
        Step::PostcombatMain,
    ] {
        let mut sc = Scenario::new(
            GameConfig::commander(2),
            forge_test_catalog(&[DOG, END], &[("u_1_1_test_bell", COPY)]),
            2541,
        );
        sc.turn(A, step);
        sc.card(A, Battlefield, "Test Bell Tower");
        sc.card(A, Hand, "Test Bell Fall");
        let mut s = Script::new(sc.build());
        s.cast("Test Bell Fall")
            .target("Test Bell Tower")
            .pay()
            .pass_all();
        if step.is_main_phase() {
            assert!(s.st.stack.is_empty());
            assert!(s.st.zones.battlefield.is_empty());
        } else {
            assert_eq!(s.st.stack.len(), 1);
            s.pass_all();
            assert_eq!(s.st.zones.battlefield.len(), 2);
        }
    }
}
#[test]
fn redundant_token_timing_must_match_the_trigger_window() {
    for text in [
        DOG.replace(" | Phase$ BeginCombat->EndCombat", ""),
        DOG.replace(
            "ActivationPhases$ BeginCombat->EndCombat",
            "ActivationPhases$ EndCombat",
        ),
    ] {
        let library = card_db::forge::Library::build(
            &[("bell".into(), text)],
            &[("u_1_1_test_bell".into(), COPY.into())],
            None,
        );
        assert!(!library.blocked.is_empty());
    }
}

#[test]
fn compiled_windows_are_scoped_to_zone_events_and_preserve_their_other_alternatives() {
    use card_model::{AbilityDef, CardScript, Timing, Trigger};
    let s = Script::new(scene(WATCH, Step::PrecombatMain).build());
    let source = s.find(A, Battlefield, BELL).unwrap();
    let mut script = CardScript {
        verified: true,
        tests: vec!["combat".into()],
        card: s.st.card_def(source).clone(),
    };
    assert!(card_db::validate(&script, card_db::Strictness::Strict).is_empty());
    let event = script
        .card
        .abilities
        .iter_mut()
        .find_map(|a| match a {
            AbilityDef::Triggered { when, .. } => Some(when),
            _ => None,
        })
        .unwrap();
    let both = Trigger::Any(vec![event.clone(), Trigger::CastDuringCombat]);
    let filtered = both.events_at(|time| !matches!(time, Timing::DuringPhase { .. }));
    assert_eq!(filtered, [&Trigger::CastDuringCombat]);
    assert_eq!(both.events().len(), 2);
    let Trigger::DuringPhase { event: inner, .. } = event else {
        panic!("phase restriction")
    };
    **inner = Trigger::CastDuringCombat;
    assert!(
        card_db::validate(&script, card_db::Strictness::Strict)
            .iter()
            .any(|p| p.contains("phase restrictions"))
    );
}
