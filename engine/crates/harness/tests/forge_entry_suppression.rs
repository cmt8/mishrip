//! D-585. See docs/rules-notes/d585-entry-suppression.md.
use card_model::describe::rules_text;
use engine_core::{
    GameConfig, PlayerId,
    layers::chars,
    testing::Scenario,
    turn::Step,
    zones::Zone::{Battlefield, Graveyard, Hand},
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const QUIET: &str = "Name:Test Quiet Town\nManaCost:1\nTypes:Creature Fox\nPT:1/2\n\
 S:Mode$ DisableTriggers | ValidCause$ Creature | ValidMode$ ChangesZone,ChangesZoneAll | Destination$ Battlefield | Description$ Text.\n\
 Oracle:Creatures entering don't cause abilities to trigger.";
const MIRROR: &str = "Name:Test Half Moon\nManaCost:1\nTypes:Artifact\n\
 S:Mode$ Panharmonicon | ValidMode$ ChangesZone,ChangesZoneAll | ValidCard$ Permanent.YouCtrl | ValidCause$ Permanent | Destination$ Battlefield | Description$ Text.\n\
 S:Mode$ DisableTriggers | ValidCause$ Permanent | ValidMode$ ChangesZone,ChangesZoneAll | Destination$ Battlefield | ValidCard$ Permanent.OppCtrl+inZoneBattlefield | Description$ Text.\n\
 Oracle:If a permanent entering causes a triggered ability of a permanent you control to trigger, that ability triggers an additional time.\\nPermanents entering don't cause abilities of permanents your opponents control to trigger.";
const WATCH: &str = "Name:Test Loud Bell\nManaCost:1\nTypes:Artifact\n\
 T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Permanent | TriggerZones$ Battlefield | Execute$ Gain | TriggerDescription$ Text.\n\
 SVar:Gain:DB$ GainLife | LifeAmount$ 1\nOracle:Text.";
const BATCH: &str = "Name:Test Loud Market\nManaCost:1\nTypes:Artifact\n\
 T:Mode$ ChangesZoneAll | ValidCards$ Permanent | Destination$ Battlefield | TriggerZones$ Battlefield | Execute$ Gain | TriggerDescription$ Text.\n\
 SVar:Gain:DB$ GainLife | LifeAmount$ 3\nOracle:Whenever one or more permanents enter, gain 3 life.";
const COUNTERS: &str = "Name:Test Loud Drum\nManaCost:1\nTypes:Artifact\n\
 T:Mode$ CounterAddedOnce | ValidCard$ Creature | CounterType$ P1P1 | ValidSource$ You | TriggerZones$ Battlefield | Execute$ Gain | TriggerDescription$ Text.\n\
 SVar:Gain:DB$ GainLife | LifeAmount$ 5\nOracle:Text.";
const FOX: &str = "Name:Test Loud Fox\nManaCost:0\nTypes:Creature Fox\nPT:2/2\nK:etbCounter:P1P1:2\n\
 T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ Gain | TriggerDescription$ Text.\n\
 SVar:Gain:DB$ GainLife | LifeAmount$ 2\nOracle:Text.";
const RETURN: &str = "Name:Test Town Hall\nManaCost:0\nTypes:Sorcery\n\
 A:SP$ ChangeZoneAll | ChangeType$ Creature.YouOwn | Origin$ Graveyard | Destination$ Battlefield | SpellDescription$ Text.\nOracle:Text.";
const EMPTY: &str = "Name:Test Bell Metal\nManaCost:0\nTypes:Artifact\nOracle:";
fn setup(watch: &str, quiet: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(
            &[quiet, MIRROR, watch, BATCH, COUNTERS, FOX, RETURN, EMPTY],
            &[],
        ),
        585,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 12);
    }
    sc.cards(
        A,
        Hand,
        &["Test Loud Fox", "Test Town Hall", "Test Bell Metal"],
    );
    sc
}
#[test]
fn include_restrictions_entering_alongside_the_others_without_suppressing_counters() {
    let mut sc = setup(WATCH, QUIET);
    sc.cards(
        A,
        Battlefield,
        &["Test Loud Bell", "Test Loud Market", "Test Loud Drum"],
    );
    sc.cards(A, Graveyard, &["Test Loud Fox", "Test Quiet Town"]);
    let mut s = Script::new(sc.build());
    s.cast("Test Town Hall").pay().pass_all();
    let fox = s.find(A, Battlefield, "Test Loud Fox").unwrap();
    assert_eq!(chars(&s.st, fox).power, Some(4));
    assert_eq!(s.st.stack.len(), 1);
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.pass_all();
        assert_eq!(g.st.player(A).life, 45);
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
#[test]
fn opposing_permanents_are_tested_independently_of_the_entrant() {
    let mut sc = setup(WATCH, QUIET);
    let src = sc.card(B, Battlefield, "Test Half Moon");
    sc.card(A, Battlefield, "Test Loud Bell");
    sc.card(B, Battlefield, "Test Loud Bell");
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(src)).join(" ");
    assert!(
        text.contains("abilities of permanents your opponents control"),
        "{text}"
    );
    s.cast("Test Loud Fox").pay().pass_all();
    if s.kind() == engine_core::ChoiceKind::OrderTriggers {
        s.respond(engine_core::Response::Order(vec![0, 1]));
    }
    assert_eq!(s.st.stack.len(), 2);
    assert!(s.st.stack.iter().all(|so| so.controller == B));
    s.pass_all().pass_all();
    assert_eq!(s.st.player(A).life, 40);
    assert_eq!(s.st.player(B).life, 42);
}

#[test]
fn permanent_type_and_once_per_turn_checks_see_only_permitted_events() {
    let once = WATCH.replace("Execute$ Gain", "ActivationLimit$ 1 | Execute$ Gain");
    for ty in ["Creature", "Artifact,Creature", "Creature,Artifact"] {
        let mut sc = setup(
            &once,
            &QUIET.replace("ValidCause$ Creature", &format!("ValidCause$ {ty}")),
        );
        sc.cards(A, Battlefield, &["Test Quiet Town", "Test Loud Bell"]);
        sc.card(A, Hand, "Mountain");
        let mut s = Script::new(sc.build());
        s.cast("Test Loud Fox").pay().pass_all();
        assert!(s.st.stack.is_empty());
        assert!(s.st.triggered_this_turn.is_empty());
        s.cast("Test Bell Metal").pay().pass_all();
        assert_eq!(s.st.stack.len(), usize::from(ty == "Creature"));
        if ty == "Creature" {
            s.pass_all();
        }
        s.pick("land", |_, o| {
            matches!(o, engine_core::OptionDesc::PlayLand { .. })
        });
        assert_eq!(s.st.stack.len(), usize::from(ty != "Creature"));
        if ty != "Creature" {
            s.pass_all();
        }
        assert_eq!(s.st.player(A).life, 41);
    }
}
#[test]
fn suppression_wins_even_with_competing_extra_triggers() {
    let mut sc = setup(WATCH, QUIET);
    for p in [A, B] {
        sc.cards(p, Battlefield, &["Test Half Moon", "Test Loud Market"]);
    }
    let mut s = Script::new(sc.build());
    s.cast("Test Loud Fox").pay().pass_all();
    assert!(s.st.stack.is_empty());
}
#[test]
fn reject_unsupported_zones_sources_and_kinds_of_ability() {
    for bad in [
        QUIET.replace("Destination$ Battlefield", "Destination$ Graveyard"),
        QUIET.replace("ValidCause$ Creature", "ValidCause$ Creature.YouCtrl"),
        QUIET.replace("ChangesZone,ChangesZoneAll", "ChangesZone"),
        MIRROR.replace("Permanent.OppCtrl+inZoneBattlefield", "Permanent.OppCtrl"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
#[test]
fn a_batch_can_still_trigger_for_an_entrant_of_a_different_type() {
    let both = RETURN.replace("Creature.YouOwn", "Creature.YouOwn,Artifact.YouOwn");
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[QUIET, BATCH, FOX, EMPTY, &both], &[]),
        585,
    );
    sc.cards(A, Battlefield, &["Test Quiet Town", "Test Loud Market"]);
    sc.cards(A, Graveyard, &["Test Loud Fox", "Test Bell Metal"]);
    sc.card(A, Hand, "Test Town Hall");
    let mut s = Script::new(sc.build());
    s.cast("Test Town Hall").pay().pass_all();
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all();
    assert_eq!(s.st.player(A).life, 43);
}
