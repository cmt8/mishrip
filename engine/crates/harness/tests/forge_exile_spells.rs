//! CR 115.5, 118.9, 608.2b, 800.4i. Exile any number of target spells.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, Primitive, Response,
    stack::Target,
    testing::Scenario,
    turn::Step,
    zones::Zone::{Battlefield, Exile, Graveyard, Hand},
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const VEIL: &str = "Name:Test Fading Veil\nManaCost:1 U\nTypes:Instant\n\
    S:Mode$ AlternativeCost | ValidSA$ Spell.Self | EffectZone$ All | Cost$ 0 | CheckSVar$ Casts | Description$ Text.\n\
    A:SP$ ChangeZone | TargetType$ Spell | ValidTgts$ Card | TgtZone$ Stack | Origin$ Stack | Destination$ Exile | TargetMin$ 0 | TargetMax$ Cap | SpellDescription$ Text.\n\
    SVar:Casts:PlayerCountOpponents$ConditionGE3 SpellsCastThisTurn\nSVar:Cap:Count$ValidStack Card\nOracle:Exile any number of target spells.";
const PULSE: &str = "Name:Test Air Pulse\nManaCost:0\nTypes:Instant\n\
    R:Event$ Counter | ValidCard$ Card.Self | ValidSA$ Spell | Layer$ CantHappen | Description$ Text.\n\
    A:SP$ GainLife | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";
const CHIME: &str = "Name:Test Chime\nManaCost:0\nTypes:Artifact\n\
    A:AB$ GainLife | Cost$ T | LifeAmount$ 3 | SpellDescription$ Text.\nOracle:Text.";
const RETURN: &str = "Name:Test Turn Over\nManaCost:0\nTypes:Instant\n\
    A:SP$ ChangeZone | TargetType$ Spell | ValidTgts$ Card | Origin$ Stack | Destination$ Hand | TgtZone$ Stack | SpellDescription$ Text.\nOracle:Text.";
const MIRROR: &str = "Name:Test False Echo\nManaCost:0\nTypes:Instant\n\
    A:SP$ CopySpellAbility | TargetType$ Spell | ValidTgts$ Instant,Sorcery | SpellDescription$ Text.\nOracle:Text.";
fn setup(mana: bool) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::free_for_all(3),
        forge_test_catalog(&[VEIL, PULSE, CHIME, RETURN, MIRROR], &[]),
        460,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B, C] {
        sc.library(p, "Island", 10);
        sc.cards(p, Hand, &["Test Air Pulse"; 3]);
    }
    if mana {
        sc.cards(A, Battlefield, &["Island"; 2]);
    }
    sc.card(A, Hand, "Test Fading Veil");
    sc.card(A, Hand, "Test Turn Over");
    sc.card(B, Hand, "Test False Echo");
    sc.card(B, Battlefield, "Test Chime");
    sc
}
fn choose(s: &mut Script, ids: &[ObjectId]) {
    let picks = ids
        .iter()
        .map(|id| {
            s.options()
                .iter()
                .position(|o| matches!(o,OptionDesc::Target{target:Target::Object(t)}if t==id))
                .unwrap()
        })
        .collect();
    s.respond(Response::Pick(picks)).pay();
}
fn last(s: &Script) -> ObjectId {
    s.st.stack.last().unwrap().id
}
#[test]
fn one_opponent_must_have_cast_all_three_spells_and_abilities_are_ineligible() {
    for same in [true, false] {
        let mut s = Script::new(setup(false).build());
        assert!(!s.can_cast("Test Fading Veil") && !s.can_cast_with("Test Fading Veil"));
        s.pass()
            .cast("Test Air Pulse")
            .cast("Test Air Pulse")
            .activate("Test Chime");
        let ability = last(&s);
        if !same {
            s.pass();
        }
        s.cast("Test Air Pulse");
        if same {
            s.pass();
        }
        s.pass();
        assert_eq!(s.who(), A);
        assert_eq!(s.can_cast_with("Test Fading Veil"), same);
        if !same {
            continue;
        }
        let spells: Vec<_> =
            s.st.stack
                .iter()
                .filter(|so| so.id != ability)
                .map(|so| so.id)
                .collect();
        s.cast_with("Test Fading Veil");
        assert_eq!(s.kind(), ChoiceKind::ChooseTargets { slot: 0 });
        assert_eq!(s.decision().prim, Primitive::PickN { min: 0, max: 3 });
        assert_eq!(s.options().len(), 3);
        s.st = load_json(&save_json(&s.st)).unwrap();
        let hash = s.st.state_hash();
        assert!(engine_core::step(&mut s.st, Response::Pick(vec![0, 0])).is_err());
        assert_eq!(hash, s.st.state_hash());
        choose(&mut s, &spells);
        s.pass_all();
        assert_eq!(s.st.stack.len(), 1);
        assert_eq!(last(&s), ability);
        assert_eq!(s.st.zones.exile.len(), 3);
        assert_eq!(s.count(|e| matches!(e, Event::Countered { .. })), 0);
        assert!(s.find(A, Graveyard, "Test Fading Veil").is_some());
        let life = s.st.player(B).life;
        s.pass_all();
        assert_eq!(s.st.player(B).life, life + 3);
    }
}
#[test]
fn paid_cast_can_choose_no_spells_and_self_is_never_offered() {
    let mut s = Script::new(setup(true).build());
    let card = s.find(A, Hand, "Test Fading Veil").unwrap();
    let text = rules_text(s.st.card_def(card)).join(" ");
    assert!(
        text.contains("an opponent cast three or more spells this turn")
            && text.contains("Exile any number of target spells"),
        "{text}"
    );
    s.cast("Test Air Pulse").cast("Test Fading Veil");
    assert_eq!(s.options().len(), 1);
    choose(&mut s, &[]);
    s.pass_all();
    assert_eq!(s.st.stack.len(), 1);
    assert!(s.st.zones.exile.is_empty());
}
#[test]
fn still_exiles_the_remaining_spell_after_the_other_leaves() {
    let mut s = Script::new(setup(true).build());
    s.cast("Test Air Pulse");
    let first = last(&s);
    s.pass().cast("Test Air Pulse");
    let second = last(&s);
    s.pass().pass().cast("Test Fading Veil");
    choose(&mut s, &[first, second]);
    s.cast("Test Turn Over")
        .target_object(second)
        .pass_all()
        .pass_all();
    assert!(s.st.stack.is_empty());
    assert!(s.find(A, Exile, "Test Air Pulse").is_some());
    assert!(s.find(B, Exile, "Test Air Pulse").is_none());
}
#[test]
fn a_spell_copy_can_be_exiled_but_does_not_count_as_a_cast() {
    let mut s = Script::new(setup(true).build());
    s.pass().cast("Test Air Pulse");
    let original = last(&s);
    s.cast("Test False Echo").target_object(original).pass_all();
    let copy = last(&s);
    assert_ne!(copy, original);
    while s.who() != A {
        s.pass();
    }
    assert!(!s.can_cast_with("Test Fading Veil"));
    s.cast("Test Fading Veil");
    choose(&mut s, &[copy]);
    s.pass_all();
    assert_eq!(last(&s), original);
    assert_eq!(s.st.stack.len(), 1);
    assert!(s.st.zones.exile.is_empty());
}
#[test]
fn maxima_and_conditions_do_not_drop_restrictions() {
    for text in [
        VEIL.replace("ValidStack Card", "ValidStack Card.YouCtrl"),
        VEIL.replace("TargetType$ Spell", "TargetType$ Activated"),
        VEIL.replace("TargetMin$ 0", "TargetMin$ 1"),
        VEIL.replace("ConditionGE3", "ConditionLE3"),
        VEIL.replace("CheckSVar$ Casts", "CheckSVar$ Casts | SVarCompare$ GE2"),
        VEIL.replace("SpellsCastThisTurn", "CreaturesCastThisTurn"),
    ] {
        assert!(!forge_test_blockers(&text).is_empty(), "{text}");
    }
}
