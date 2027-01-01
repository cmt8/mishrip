//! D-302. CR 702.123. See docs/rules-notes/d302-fabricate.md.
use card_model::{CardType, ContinuousEffect, CounterKind};
use engine_core::actions::{GameAction, execute};
use engine_core::testing::Scenario;
use engine_core::zones::Zone::{Battlefield, Hand};
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, Primitive, Response, player_view,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const BUILDER: &str = "Test Workshop Builder";
const SERVO: (&str, &str) = (
    "c_1_1_a_servo",
    "Name:Test Workshop Servo Token\nManaCost:no cost\nTypes:Artifact Creature Servo\nPT:1/1\nOracle:",
);
const DOUBLE: &str = "Name:Test Twin Foundry\nManaCost:2\nTypes:Enchantment\n\
    R:Event$ AddCounter | ActiveZones$ Battlefield | ValidCard$ Permanent.YouCtrl+inZoneBattlefield | EffectOnly$ True | ReplaceWith$ More | Description$ Text.\n\
    SVar:More:DB$ ReplaceCounter | ChooseCounter$ True | Amount$ X\nSVar:X:ReplaceCount$CounterNum/Twice\n\
    R:Event$ CreateToken | ValidToken$ Card.YouCtrl | ActiveZones$ Battlefield | ReplaceWith$ Twice | Description$ Text.\nSVar:Twice:DB$ ReplaceToken | Type$ Amount\nOracle:Text.";
const GRANT: &str = "Name:Test Foundry Seal\nManaCost:1\nTypes:Enchantment\nS:Mode$ Continuous | Affected$ Creature.Other+!token+YouCtrl | AddKeyword$ Fabricate:1 | Description$ Text.\nOracle:Text.";
const FADE: &str = "Name:Test Veil\nManaCost:0\nTypes:Instant\nA:SP$ Phases | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const SMASH: &str = "Name:Test Destroy\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";

fn card(k: &str) -> String {
    format!("Name:{BUILDER}\nManaCost:0\nTypes:Creature Elf\nPT:2/2\n{k}\nOracle:Text.")
}
fn game(k: &str) -> Scenario {
    let cat = forge_test_catalog(&[&card(k), DOUBLE, GRANT, FADE, SMASH], &[SERVO]);
    let mut sc = Scenario::new(GameConfig::commander(2), cat, 302);
    for p in [A, B] {
        sc.library(p, "Forest", 10);
    }
    sc.card(A, Hand, BUILDER);
    sc
}
fn cast(sc: Scenario) -> (Script, ObjectId) {
    let mut s = Script::new(sc.build());
    s.cast(BUILDER).pay().pass_all();
    if matches!(s.decision().prim, Primitive::Order) {
        s.respond(Response::Order((0..s.options().len()).collect()));
    }
    let id = s.find(A, Battlefield, BUILDER).unwrap();
    (s, id)
}
fn servos(s: &Script) -> usize {
    let ids =
        s.st.zones
            .battlefield
            .iter()
            .copied()
            .filter(|&id| s.name(id) == "Test Workshop Servo Token");
    ids.inspect(|&id| {
        let c = engine_core::layers::chars(&s.st, id);
        assert!(c.is(CardType::Creature) && c.is(CardType::Artifact) && c.has_subtype("Servo"));
        assert_eq!((c.power, c.toughness), (Some(1), Some(1)));
        assert!(c.colors.is_empty());
        assert_eq!(c.controller, A);
    })
    .count()
}
fn choose(s: &mut Script, yes: bool) {
    assert!(matches!(s.kind(), ChoiceKind::Fabricate { .. }));
    s.pick("fabricate", |_, o| {
        *o == if yes {
            OptionDesc::Accept
        } else {
            OptionDesc::Decline
        }
    });
}
#[test]
fn choose_on_resolution_even_with_shroud_then_apply_only_the_chosen_replacement() {
    for counters in [true, false] {
        let mut sc = game("K:Shroud\nK:Fabricate:2");
        sc.card(A, Battlefield, "Test Twin Foundry");
        let (mut s, id) = cast(sc);
        assert_eq!(s.kind(), ChoiceKind::Priority);
        assert_eq!(s.st.stack.len(), 1);
        let words = card_model::describe::rules_text(s.st.card_def(id)).join(" ");
        assert!(
            words.contains("Fabricate 2") && words.contains("Servo"),
            "{words}"
        );
        s.pass_all();
        assert_eq!(
            s.kind(),
            ChoiceKind::Fabricate {
                source: id,
                count: 2
            }
        );
        let prompt = harness::text::decision_prompt(&player_view(&s.st, A), s.decision());
        assert!(
            prompt.contains(BUILDER) && prompt.contains("2 Servo"),
            "{prompt}"
        );
        let mut loaded = load_json(&save_json(&s.st)).unwrap();
        let before = loaded.state_hash();
        assert!(engine_core::step(&mut loaded, Response::Pick(vec![0, 1])).is_err());
        assert_eq!(loaded.state_hash(), before);
        let mut copy = Script::new(loaded);
        choose(&mut s, counters);
        choose(&mut copy, counters);
        assert_eq!(s.st.state_hash(), copy.st.state_hash());
        assert_eq!(
            s.st.object(id).counters_of(CounterKind::PlusOne),
            if counters { 4 } else { 0 }
        );
        assert_eq!(servos(&s), if counters { 0 } else { 4 });
    }
}
#[test]
fn absent_source_requires_tokens() {
    for removal in ["Test Destroy", "Test Veil"] {
        let mut sc = game("K:Fabricate:2");
        sc.card(A, Hand, removal);
        let (mut s, id) = cast(sc);
        s.cast(removal).target_object(id).pass_all();
        assert!(!s.st.zones.battlefield.contains(&id));
        s.pass_all();
        assert_eq!(s.kind(), ChoiceKind::Priority);
        assert_eq!(servos(&s), 2);
    }
}
#[test]
fn separate_granted_and_printed_instances() {
    let mut sc = game("K:Fabricate:1");
    sc.card(A, Battlefield, "Test Foundry Seal");
    let (mut s, id) = cast(sc);
    assert_eq!(s.st.stack.len(), 2);
    s.pass_all();
    choose(&mut s, false);
    assert_eq!(s.st.stack.len(), 1, "no additional grant to the token");
    s.pass_all();
    choose(&mut s, true);
    assert_eq!(servos(&s), 1);
    assert_eq!(s.st.object(id).counters_of(CounterKind::PlusOne), 1);
}
#[test]
fn trigger_controller_still_chooses_when_an_opponent_gains_control() {
    for counters in [true, false] {
        let mut sc = game("K:Fabricate:1");
        let source = sc.card(B, Battlefield, "Test Twin Foundry");
        let (mut s, id) = cast(sc);
        let card = s.st.object(source).card;
        execute(
            &mut s.st,
            GameAction::AddContinuous {
                source,
                controller: B,
                affected: vec![id],
                effects: vec![ContinuousEffect::GainControl],
                until_end_of_turn: false,
                card,
            },
        );
        s.pass_all();
        assert_eq!(s.who(), A);
        if counters {
            choose(&mut s, true);
        } else {
            let mut ai = harness::Agents::Heuristic.make(302, 0, &s.st.catalog);
            let answer = ai.decide(&player_view(&s.st, A), s.decision());
            s.respond(answer);
        }
        assert_eq!(servos(&s), usize::from(!counters));
        assert_eq!(
            s.st.object(id).counters_of(CounterKind::PlusOne),
            if counters { 2 } else { 0 }
        );
    }
}
#[test]
fn invalid_amounts_and_grants_never_load() {
    for k in [
        "K:Fabricate:0",
        "K:Fabricate:X",
        "K:Fabricate:-1",
        "K:Fabricate:1:Other",
        "S:Mode$ Continuous | Affected$ Creature.YouCtrl | AddKeyword$ Fabricate:X",
    ] {
        let reasons = forge_test_blockers(&card(k));
        assert!(
            reasons.iter().any(|s| s.contains("Fabricate")),
            "{reasons:?}"
        );
    }
}
