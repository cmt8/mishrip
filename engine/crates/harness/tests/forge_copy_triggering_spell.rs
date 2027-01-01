//! D-1722. The target becomes a copy while the spell is on
//! the stack, even if a counterspell later removes the model.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    Event, GameConfig, ObjectId, OptionDesc, PlayerId, layers::chars, mana::ManaType::Green,
    stack::Target, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test River Gate";
const GATE:&str="Name:Test River Gate
ManaCost:2
Types:Artifact
A:AB$ Mana | Cost$ T | Produced$ G | SpellDescription$ Text.
T:Mode$ SpellCast | ValidCard$ Permanent | ValidSA$ Spell.ManaFromCard.StrictlySelf | ValidActivatingPlayer$ You | Execute$ Alter | TriggerDescription$ Text.
SVar:Alter:DB$ Clone | Defined$ TriggeredCardLKICopy | CloneTarget$ Targeted | ValidTgts$ Permanent.YouCtrl+Other | TargetMin$ 0 | TargetMax$ 1 | Duration$ UntilEndOfTurn
Oracle:Whenever you cast a permanent spell using mana from this artifact, up to one other target permanent you control becomes a copy of the spell until end of turn.";
const MOLD: &str = "Name:Test Ruby Mold
ManaCost:2
Types:Artifact
Oracle:";
const STAG: &str = "Name:Test Glass Stag
ManaCost:G
Types:Creature Elk
PT:2/3
K:etbCounter:P1P1:2
Oracle:Text.";
const FOX: &str = "Name:Test Glass Fox
ManaCost:X G
Types:Creature Fox
PT:2/2
Oracle:";
const STOP: &str = "Name:Test Quiet
ManaCost:0
Types:Instant
A:SP$ Counter | TargetType$ Spell | ValidTgts$ Card | SpellDescription$ Text.
Oracle:Text.";
const BACK:&str="Name:Test Wave
ManaCost:0
Types:Instant
A:SP$ ChangeZone | Origin$ Battlefield | Destination$ Hand | ValidTgts$ Artifact | SpellDescription$ Text.
Oracle:Text.";
const SPELL: &str = "Name:Test Dew
ManaCost:G
Types:Instant
A:SP$ GainLife | LifeAmount$ 1 | SpellDescription$ Text.
Oracle:Text.";
fn scene() -> (Script, ObjectId, ObjectId) {
    assert!(
        forge_test_blockers(GATE).is_empty(),
        "{:?}",
        forge_test_blockers(GATE)
    );
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[GATE, MOLD, FOX, STAG, STOP, BACK, SPELL], &[]),
        1722,
    );
    sc.turn(A, Step::PostcombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    let gate = sc.card(A, Battlefield, NAME);
    let mold = sc.card(A, Battlefield, "Test Ruby Mold");
    sc.counters(mold, CounterKind::PlusOne, 1);
    sc.tapped(mold);
    sc.card(B, Battlefield, "Test Ruby Mold");
    sc.card(A, Battlefield, "Forest");
    sc.cards(
        A,
        Hand,
        &[
            "Test Glass Stag",
            "Test Glass Fox",
            "Test Dew",
            "Test Quiet",
            "Test Wave",
        ],
    );
    (Script::new(sc.build()), gate, mold)
}
fn cast(s: &mut Script, id: ObjectId) {
    s.cast("Test Glass Stag").tap(NAME, Green).pay();
    assert!(s.options().contains(&OptionDesc::Target {
        target: Target::Object(id)
    }));
    s.target_object(id);
    assert_eq!(s.st.stack.len(), 2);
}
#[test]
fn copy_does_not_enter_preserves_status_and_expires_at_cleanup() {
    let (mut s, gate, mold) = scene();
    let text = rules_text(s.st.card_def(gate)).join(" ");
    assert!(
        text.contains("up to one other target permanent you control")
            && text.contains("becomes a copy of that spell until end of turn"),
        "{text}"
    );
    cast(&mut s, mold);
    s.pass_all();
    assert_eq!(s.st.stack.len(), 1);
    assert_eq!(chars(&s.st, mold).name, "Test Glass Stag");
    assert_eq!(chars(&s.st, mold).power, Some(3));
    assert!(s.st.object(mold).tapped);
    assert_eq!(s.st.object(mold).counters_of(CounterKind::PlusOne), 1);
    s.pass_all();
    let entering = s.find(A, Battlefield, "Test Glass Stag").unwrap();
    assert_ne!(entering, mold);
    assert_eq!(chars(&s.st, entering).power, Some(4));
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        for _ in 0..12 {
            if g.st.turn.active == B {
                break;
            }
            g.pass_all();
        }
        assert_eq!(g.st.turn.active, B);
        assert_eq!(chars(&g.st, mold).name, "Test Ruby Mold");
        assert!(g.st.object(mold).tapped);
        assert_eq!(g.st.object(mold).counters_of(CounterKind::PlusOne), 1);
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
#[test]
fn a_countered_model_still_supplies_its_values_but_the_target_must_survive() {
    let (mut s, _, mold) = scene();
    cast(&mut s, mold);
    let spell = s.st.stack[0].id;
    s.cast("Test Quiet").target_object(spell).pass_all();
    assert!(s.find(A, Graveyard, "Test Glass Stag").is_some());
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    saved.pass_all();
    assert_eq!(chars(&saved.st, mold).name, "Test Glass Stag");
    let (mut s, _, mold) = scene();
    cast(&mut s, mold);
    s.cast("Test Wave")
        .target_object(mold)
        .pass_all()
        .pass_all();
    assert!(s.find(A, Hand, "Test Ruby Mold").is_some());
    assert_eq!(s.count(|e| matches!(e, Event::BecameCopy { .. })), 0);
}
#[test]
fn the_cast_and_its_payment_limit_the_trigger_and_the_target_is_optional() {
    let (mut s, gate, _) = scene();
    s.cast("Test Glass Stag").tap(NAME, Green).pay();
    let theirs = s.find(B, Battlefield, "Test Ruby Mold").unwrap();
    for id in [gate, theirs] {
        assert!(!s.has(|_, o| *o
            == OptionDesc::Target {
                target: Target::Object(id)
            }));
    }
    s.respond(engine_core::Response::Pick(Vec::new()))
        .pass_all();
    assert_eq!(s.count(|e| matches!(e, Event::BecameCopy { .. })), 0);
    for (spell, source) in [("Test Glass Stag", "Forest"), ("Test Dew", NAME)] {
        let (mut s, _, _) = scene();
        s.cast(spell).tap(source, Green).pay();
        assert_eq!(s.st.stack.len(), 1);
        assert_eq!(s.kind(), engine_core::ChoiceKind::Priority);
    }
}
#[test]
fn x_is_zero_in_the_permanents_mana_value() {
    let (mut s, _, mold) = scene();
    s.cast("Test Glass Fox")
        .x(1)
        .tap(NAME, Green)
        .pay()
        .target_object(mold)
        .pass_all();
    assert_eq!(chars(&s.st, mold).name, "Test Glass Fox");
    assert_eq!(chars(&s.st, mold).mana_value(), 1);
}
#[test]
fn refuse_other_spell_kinds_models_targets_and_durations() {
    for bad in [
        GATE.replace("ValidCard$ Permanent", "ValidCard$ Card"),
        GATE.replace("ValidCard$ Permanent", "ValidCard$ Instant"),
        GATE.replace("Defined$ TriggeredCardLKICopy", "Defined$ Self"),
        GATE.replace("Permanent.YouCtrl+Other", "Player"),
        GATE.replace("TargetMax$ 1", "TargetMax$ 2"),
        GATE.replace("UntilEndOfTurn", "Permanent"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
#[test]
fn copy_uses_the_face_cast_and_survives_the_mana_sources_removal() {
    let card = "Name:Test Glass Reed\nManaCost:3\nTypes:Artifact\nAlternateMode:Modal\nOracle:\n\nALTERNATE\n\nName:Test Glass Lynx\nManaCost:G\nTypes:Creature Cat\nPT:3/2\nOracle:";
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[card, GATE, MOLD, BACK], &[]),
        1722,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    sc.turn(A, Step::PostcombatMain);
    let gate = sc.card(A, Battlefield, NAME);
    let mold = sc.card(A, Battlefield, "Test Ruby Mold");
    sc.cards(A, Hand, &["Test Glass Reed", "Test Wave"]);
    let mut s = Script::new(sc.build());
    s.cast_face("Test Glass Lynx")
        .tap(NAME, Green)
        .pay()
        .target_object(mold)
        .cast("Test Wave")
        .target_object(gate)
        .pass_all()
        .pass_all();
    assert_eq!(chars(&s.st, mold).name, "Test Glass Lynx");
    assert_eq!(chars(&s.st, mold).power, Some(3));
    assert!(s.find(A, Hand, NAME).is_some());
}
