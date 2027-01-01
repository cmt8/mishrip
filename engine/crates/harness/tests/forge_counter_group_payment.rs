//! D-2314. CR 101.4, 118.12, 701.6. See docs/rules-notes/d2314-stack-group-payment.md.
use ai::{HeuristicAgent, RandomAgent};
use card_model::describe::rules_text;
use engine_core::{
    Agent, ChoiceKind, Event, GameConfig, PlayerId, Primitive, Response, player_view,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{
    forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script, text,
};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const SWEEP: &str = "Test Sharp Breeze";
const PRICE:&str="Name:Test Sharp Breeze
ManaCost:0
Types:Instant
A:SP$ RepeatEach | RepeatSpellAbilities$ Spell.OppCtrl,Activated.OppCtrl,Triggered.OppCtrl | RepeatSubAbility$ Cancel | SpellDescription$ Text.
SVar:Cancel:DB$ Counter | Defined$ Remembered | UnlessCost$ 2 | UnlessPayer$ RememberedController | StackDescription$ Text.
Oracle:Text unless its controller pays {2}.";
const HEAL: &str = "Name:Test Sweet Breeze\nManaCost:0\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 2\nOracle:Text.";
const SAFE: &str = "Name:Test Sure Breeze\nManaCost:0\nTypes:Instant\nR:Event$ Counter | ValidCard$ Card.Self | ValidSA$ Spell | Layer$ CantHappen | Description$ Text.\nA:SP$ GainLife | LifeAmount$ 3\nOracle:This spell can't be countered.";
const COPY: &str = "Name:Test Twin Breeze\nManaCost:0\nTypes:Instant\nA:SP$ CopySpellAbility | TargetType$ Spell | ValidTgts$ Instant,Sorcery | SpellDescription$ Text.\nOracle:Text.";
const CHIME: &str = "Name:Test Quiet Bell\nManaCost:0\nTypes:Artifact\nA:AB$ GainLife | Cost$ T | LifeAmount$ 4\nOracle:Text.";
const PET: &str = "Name:Test Quiet Dog\nManaCost:0\nTypes:Creature Dog\nPT:1/2\nT:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ Heal | TriggerDescription$ Text.\nSVar:Heal:DB$ GainLife | LifeAmount$ 5\nOracle:Text.";
fn game(forests: [usize; 3]) -> Script {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[PRICE, HEAL, SAFE, COPY, CHIME, PET], &[]),
        2314,
    );
    sc.turn(A, Step::PrecombatMain);
    for (p, n) in [A, B, C].into_iter().zip(forests) {
        sc.card(p, Battlefield, "Test Quiet Bell");
        sc.cards(
            p,
            Hand,
            &[
                SWEEP,
                "Test Sweet Breeze",
                "Test Sure Breeze",
                "Test Twin Breeze",
                "Test Quiet Dog",
            ],
        );
        sc.library(p, "Forest", 5);
        for _ in 0..n {
            sc.card(p, Battlefield, "Forest");
        }
    }
    Script::new(sc.build())
}
fn counters(s: &Script) -> usize {
    s.count(|e| matches!(e, Event::Countered { .. }))
}
#[test]
fn each_opponent_pays_one_aggregate_before_the_next_choice() {
    let mut s = game([4, 3, 0]);
    let def = s.st.card_def(s.find(A, Hand, SWEEP).unwrap());
    let text = rules_text(def).join(" ");
    assert!(
        text.contains("each spell and ability") && text.contains("pays {2}"),
        "{text}"
    );
    s.cast("Test Quiet Dog")
        .pass_all()
        .activate("Test Quiet Bell")
        .cast("Test Sweet Breeze")
        .pass()
        .activate("Test Quiet Bell")
        .cast("Test Sweet Breeze")
        .pass()
        .activate("Test Quiet Bell")
        .cast(SWEEP)
        .pass_all();
    assert_eq!(s.st.stack.len(), 7);
    assert_eq!(s.who(), A);
    assert_eq!(s.kind(), ChoiceKind::PayForStack { generic: 2 });
    assert_eq!(s.options().len(), 3);
    assert_eq!(s.decision().prim, Primitive::PickN { min: 0, max: 2 });
    let earlier = vec![s.st.stack[0].id, s.st.stack[1].id];
    let view = player_view(&s.st, A);
    assert!(text::decision_prompt(&view, s.decision()).contains("{2}"));
    assert!(text::option_line(&view, &s.options()[1]).contains("stack #"));
    for action in [
        HeuristicAgent::new(42, s.st.catalog.clone()).decide(&view, s.decision()),
        RandomAgent::new(42).decide(&view, s.decision()),
    ] {
        assert!(s.decision().validate(&action).is_ok());
    }
    s.respond(Response::Pick(vec![0, 1])).pay();
    assert_eq!(s.who(), B);
    assert_eq!(s.options().len(), 2);
    assert_eq!(s.decision().prim, Primitive::PickN { min: 0, max: 1 });
    assert!(s.decision().validate(&Response::Pick(vec![0, 1])).is_err());
    assert_eq!(player_view(&s.st, B).public_choices, vec![(A, earlier)]);
    assert_eq!(s.st.stack.len(), 7);
    assert_eq!(counters(&s), 0);
    assert!(
        s.st.zones
            .battlefield
            .iter()
            .all(|&id| s.st.object(id).owner != A
                || s.name(id) != "Forest"
                || s.st.object(id).tapped)
    );
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.respond(Response::Pick(vec![1])).pay();
        assert_eq!(counters(g), 2);
        assert_eq!(g.st.stack.len(), 4);
        for _ in 0..4 {
            g.pass_all();
        }
        assert_eq!([A, B, C].map(|p| g.st.player(p).life), [49, 42, 44]);
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
#[test]
fn caster_is_active_and_declining_counters_abilities_and_spells_but_respects_protection() {
    let mut s = game([0, 4, 2]);
    s.cast("Test Sweet Breeze")
        .pass()
        .cast("Test Sure Breeze")
        .activate("Test Quiet Bell")
        .pass()
        .cast("Test Sweet Breeze")
        .pass()
        .cast(SWEEP)
        .pass_all();
    assert_eq!(s.who(), B);
    assert_eq!(s.options().len(), 2);
    s.respond(Response::Pick(vec![]));
    assert_eq!(s.who(), C);
    assert_eq!(counters(&s), 0);
    assert_eq!(player_view(&s.st, C).public_choices, vec![(B, Vec::new())]);
    s.respond(Response::Pick(vec![]));
    assert_eq!(counters(&s), 2);
    assert_eq!(s.st.stack.len(), 2);
    s.pass_all().pass_all();
    assert_eq!([A, B, C].map(|p| s.st.player(p).life), [42, 43, 40]);
}
#[test]
fn insufficient_mana_skips_payment_and_counters_spell_copies_together() {
    let mut s = game([1, 0, 0]);
    s.cast("Test Sweet Breeze");
    let id = s.st.stack[0].id;
    s.cast("Test Twin Breeze").target_object(id).pass_all();
    assert_eq!(s.st.stack.len(), 2);
    s.pass().cast(SWEEP).pass_all();
    assert!(s.st.stack.is_empty());
    assert_eq!(counters(&s), 2);
    assert_eq!(s.kind(), ChoiceKind::Priority);
}
#[test]
fn no_opposing_stack_objects_is_legal() {
    let mut s = game([3; 3]);
    s.activate("Test Quiet Bell").cast(SWEEP).pass_all();
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all();
    assert_eq!(s.st.player(A).life, 44);
}
#[test]
fn reject_wrong_payer_price_scope_or_extra_action() {
    for bad in [
        PRICE.replace("RememberedController", "You"),
        PRICE.replace("Cost$ 2", "Cost$ U"),
        PRICE.replace("Cost$ 2", "Cost$ 0"),
        PRICE.replace("Activated.OppCtrl,", ""),
        PRICE.replace("Remembered |", "Self |"),
        PRICE.replace("StackDescription$ Text.", "Destination$ Exile"),
        PRICE.replace("RepeatSubAbility$", "Optional$ True | RepeatSubAbility$"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
