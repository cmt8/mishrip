//! D-2523. Two independent objects, the targeted card and the source.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, Response, layers::chars, player_view,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const READER: &str = "Test Echo Reader";
const DONOR: &str = "Test Seed Bearer";
const GRANT: &str = "Name:Test Echo Reader\nManaCost:0\nTypes:Creature Wizard\nPT:2/3\n\
A:AB$ Effect | Cost$ 1 | Name$ Reading | TgtZone$ Graveyard | ValidTgts$ Creature | RememberObjects$ Targeted | StaticAbilities$ Read | Triggers$ Wait | ExileOnMoved$ Graveyard | SpellDescription$ Text.\n\
SVar:Read:Mode$ Continuous | MayPlay$ True | AffectedZone$ Graveyard | Affected$ Card.IsRemembered\n\
SVar:Wait:Mode$ SpellCast | ValidCard$ Card.IsRemembered+nonLand | Execute$ Borrow\n\
SVar:Borrow:DB$ Effect | StaticAbilities$ Grant | RememberObjects$ TriggeredCard\n\
SVar:Grant:Mode$ Continuous | AffectedDefined$ EffectSource | GainsAbilitiesOfDefined$ RememberedLKI\nOracle:Text.";
const CREATURE: &str = "Name:Test Seed Bearer\nManaCost:G\nTypes:Creature Elf\nPT:1/2\nK:Flying\n\
A:AB$ PutCounter | Cost$ 0 | Defined$ Self | CounterType$ P1P1 | CounterNum$ 1 | ActivationLimit$ 1 | SpellDescription$ Text.\n\
A:AB$ Mana | Cost$ T | Produced$ U | SpellDescription$ Text.\n\
T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ Life | TriggerDescription$ Text.\n\
SVar:Life:DB$ GainLife | LifeAmount$ 2\nOracle:Text.";
const STOP: &str = "Name:Test Stop Echo\nManaCost:0\nTypes:Instant\nA:SP$ Counter | TargetType$ Triggered | ValidTgts$ Card | SpellDescription$ Text.\nOracle:Text.";
const COUNTER: &str = "Name:Test Deny Leaf\nManaCost:0\nTypes:Instant\nA:SP$ Counter | TargetType$ Spell | ValidTgts$ Card | SpellDescription$ Text.\nOracle:Text.";
const RETURN: &str = "Name:Test Return Reader\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Battlefield | Destination$ Hand | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const EXILE: &str = "Name:Test Lose Leaf\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Graveyard | Destination$ Exile | ValidTgts$ Card | SpellDescription$ Text.\nOracle:Text.";

fn position(lands: usize) -> (Script, ObjectId, ObjectId) {
    let catalog = forge_test_catalog(&[GRANT, CREATURE, STOP, COUNTER, RETURN, EXILE], &[]);
    let mut sc = Scenario::new(GameConfig::commander(2), catalog, 2523);
    for p in [A, B] {
        sc.library(p, "Forest", 12);
    }
    sc.turn(A, Step::PostcombatMain);
    let source = sc.card(A, Battlefield, READER);
    for _ in 0..lands {
        sc.card(A, Battlefield, "Forest");
    }
    sc.card(A, Graveyard, DONOR);
    let card = sc.card(B, Graveyard, DONOR);
    sc.card(B, Graveyard, "Forest");
    sc.cards(
        B,
        Hand,
        &[
            "Test Deny Leaf",
            "Test Stop Echo",
            "Test Lose Leaf",
            "Test Return Reader",
        ],
    );
    (Script::new(sc.build()), source, card)
}

fn castable(s: &Script, id: ObjectId) -> bool {
    s.has(|_, o| matches!(o, OptionDesc::ZoneCast {card,..} if *card==id))
}
fn cast(s: &mut Script, id: ObjectId) {
    s.pick(
        "cast the named object",
        |_, o| matches!(o,OptionDesc::ZoneCast{card,..} if *card==id),
    );
    assert_eq!(s.kind(), ChoiceKind::PayMana);
    s.pay();
}
fn gains(s: &Script, id: ObjectId) -> usize {
    chars(&s.st, id)
        .abilities
        .iter()
        .filter(|a| a.gained_from.is_some())
        .count()
}
fn borrow(s: &mut Script, id: ObjectId) {
    s.pick("activate the new counter ability",|_,o|matches!(o,OptionDesc::ActivateAbility{source,ability} if *source==id && ability.gained_from.is_some() && ability.index==0)).pay().pass_all();
}

#[test]
fn cast_opponents_card_and_gain_only_activations_before_it_resolves() {
    let (mut s, id, card) = position(2);
    let words = rules_text(s.st.card_def(id)).join(" ");
    assert!(
        words.contains("target creature card") && words.contains("activated abilities"),
        "{words}"
    );
    s.activate(READER);
    assert_eq!(s.options().len(), 2);
    s.target_object(card).pay().pass_all();
    let own = s.find(A, Graveyard, DONOR).unwrap();
    assert!(!castable(&s, own));
    assert!(castable(&s, card));
    cast(&mut s, card);
    assert_eq!(s.st.stack.len(), 2);
    assert_eq!(gains(&s, id), 0);
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    let event = s.events.len();
    for g in [&mut s, &mut saved] {
        g.pass_all();
        assert_eq!(gains(g, id), 2);
        assert!(chars(&g.st, id).keywords.is_empty());
        assert_eq!(g.st.stack.len(), 1);
        let view = player_view(&g.st, A);
        assert!(view.decision.unwrap().options.iter().any(|o|matches!(o,OptionDesc::ActivateAbility{source,ability} if *source==id && ability.gained_from.is_some())));
        borrow(g, id);
        assert_eq!(g.st.object(id).counters_of(CounterKind::PlusOne), 1);
        g.pass_all();
        let permanent = g.find(B, Battlefield, DONOR).unwrap();
        assert_eq!(chars(&g.st, permanent).controller, A);
        assert_eq!(g.st.object(permanent).counters_of(CounterKind::PlusOne), 0);
        g.pass_all();
        assert_eq!(g.st.player(A).life, 42);
        g.st.check_invariants().unwrap();
    }
    assert_eq!(&s.events[event..], saved.events);
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}

#[test]
fn countering_the_spell_keeps_the_snapshot_and_does_not_exile_the_card() {
    let (mut s, id, card) = position(3);
    s.activate(READER).target_object(card).pay().pass_all();
    cast(&mut s, card);
    s.pass().cast("Test Deny Leaf").target(DONOR).pass_all();
    let returned = s.find(B, Graveyard, DONOR).unwrap();
    assert_ne!(returned, card);
    assert_eq!(gains(&s, id), 0);
    s.pass_all();
    assert_eq!(gains(&s, id), 2);
    assert!(!castable(&s, returned));
    borrow(&mut s, id);
    assert_eq!(s.st.object(id).counters_of(CounterKind::PlusOne), 1);
}

#[test]
fn countering_only_the_delayed_trigger_allows_the_creature_to_resolve() {
    let (mut s, id, card) = position(2);
    s.activate(READER).target_object(card).pay().pass_all();
    cast(&mut s, card);
    let trigger = s.st.stack.last().unwrap().id;
    s.pass()
        .cast("Test Stop Echo")
        .target_object(trigger)
        .pass_all()
        .pass_all();
    assert_eq!(gains(&s, id), 0);
    assert!(s.find(B, Battlefield, DONOR).is_some());
}

#[test]
fn no_free_spell_or_permission_for_a_lost_target() {
    let (mut s, _, card) = position(1);
    s.activate(READER).target_object(card).pay().pass_all();
    assert!(!castable(&s, card));
    let (mut s, _, card) = position(2);
    s.activate(READER)
        .target_object(card)
        .pay()
        .pass()
        .cast("Test Lose Leaf")
        .target_object(card)
        .pass_all()
        .pass_all();
    assert!(s.st.delayed.is_empty() && s.st.lasting.is_empty());
}

#[test]
fn an_activation_survives_a_bounce_but_cannot_give_abilities_to_the_new_permanent() {
    let (mut s, id, card) = position(2);
    s.activate(READER)
        .target_object(card)
        .pay()
        .pass()
        .cast("Test Return Reader")
        .target_object(id)
        .pass_all()
        .pass_all();
    s.cast(READER).pay().pass_all();
    let new = s.find(A, Battlefield, READER).unwrap();
    assert_ne!(id, new);
    cast(&mut s, card);
    assert_eq!(s.st.stack.len(), 2);
    s.pass_all();
    assert_eq!(gains(&s, new), 0);
}

#[test]
fn two_activations_create_independent_limits_and_both_expire() {
    let (mut s, id, card) = position(3);
    for _ in 0..2 {
        s.activate(READER).target_object(card).pay().pass_all();
    }
    cast(&mut s, card);
    if s.kind() != ChoiceKind::Priority {
        s.respond(Response::Order(vec![0, 1]));
    }
    assert_eq!(s.st.stack.len(), 3);
    s.pass_all().pass_all();
    assert_eq!(gains(&s, id), 4);
    borrow(&mut s, id);
    borrow(&mut s, id);
    assert_eq!(s.st.object(id).counters_of(CounterKind::PlusOne), 2);
    assert!(!s.has(|_,o|matches!(o,OptionDesc::ActivateAbility{source,ability} if *source==id && ability.gained_from.is_some() && ability.index==0)));
    s.pass_all().pass_all();
    for _ in 0..12 {
        if s.st.turn.active == B {
            break;
        }
        s.pass_all();
    }
    assert_eq!(s.st.turn.active, B);
    assert_eq!(gains(&s, id), 0);
}

#[test]
fn partial_watches_and_broader_grants_are_rejected() {
    for (before, after) in [
        ("TgtZone$ Graveyard", "TgtZone$ Exile"),
        ("ValidTgts$ Creature", "ValidTgts$ Card"),
        ("Card.IsRemembered+nonLand", "Card.nonLand"),
        ("Affected$ Card.IsRemembered", "Affected$ Card"),
        ("RememberObjects$ TriggeredCard", "RememberObjects$ Self"),
        ("AffectedDefined$ EffectSource", "AffectedDefined$ You"),
        ("RememberedLKI", "Remembered"),
        ("Mode$ SpellCast", "Mode$ SpellCast | OptionalDecider$ You"),
        ("Mode$ Continuous", "Mode$ Continuous | Unknown$ True"),
    ] {
        let bad = GRANT.replace(before, after);
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

#[test]
fn a_modal_card_uses_graveyard_abilities_even_when_the_back_spell_is_cast() {
    // CR 712.8b-c, 608.2h. A permission to cast the card lets its
    // controller choose the sorcery, but the grant reads the creature.
    let pair = format!(
        "{}\n\nALTERNATE\n\nName:Test Seed Shower\nManaCost:0\nTypes:Sorcery\nA:SP$ GainLife | LifeAmount$ 3 | SpellDescription$ Test.\nOracle:Test.",
        CREATURE.replace("K:Flying", "AlternateMode:Modal\nK:Flying")
    );
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[GRANT, &pair], &[]),
        2523,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 5);
    }
    sc.turn(A, Step::PostcombatMain);
    let id = sc.card(A, Battlefield, READER);
    sc.card(A, Battlefield, "Forest");
    let card = sc.card(B, Graveyard, DONOR);
    let mut s = Script::new(sc.build());
    s.activate(READER).target_object(card).pay().pass_all();
    s.pick(
        "cast the sorcery",
        |_, o| matches!(o,OptionDesc::ZoneCast{card:c,face:1,..} if *c==card),
    )
    .pay();
    assert_eq!(s.st.stack.len(), 2);
    s.pass_all();
    assert_eq!(gains(&s, id), 2);
    s.tap(READER, card_model::ManaType::Blue);
    assert!(s.st.object(id).tapped);
    s.pass_all();
    assert_eq!(s.st.player(A).life, 43);
    let returned = s.find(B, Graveyard, DONOR).unwrap();
    assert_ne!(returned, card);
    assert!(!castable(&s, returned));
}

#[test]
fn an_unused_permission_expires_and_never_changes_timing() {
    let (mut s, _, card) = position(3);
    s.activate(READER).target_object(card).pay().pass_all();
    assert!(castable(&s, card));
    s.activate(READER).target_object(card).pay();
    assert!(!castable(&s, card));
    s.pass_all();
    assert!(castable(&s, card));
    for _ in 0..40 {
        if s.st.turn.step == Step::PrecombatMain && s.st.turn.active == A {
            break;
        }
        s.pass_all();
    }
    assert_eq!(s.st.turn.step, Step::PrecombatMain);
    assert_eq!(s.st.turn.active, A);
    assert!(!castable(&s, card));
    assert!(s.st.lasting.is_empty() && s.st.delayed.is_empty());
}

#[test]
fn a_catalog_cannot_invent_a_snapshot_or_retarget_the_grant() {
    use card_model::{AbilityDef, Body, CardScript, ContinuousEffect, Effect};
    let (s, source, _) = position(1);
    let def = s.st.card_def(source);
    let clean = CardScript {
        verified: true,
        tests: vec!["reading".into()],
        card: def.clone(),
    };
    assert!(card_db::validate(&clean, card_db::Strictness::Strict).is_empty());
    let mut broken = clean.clone();
    let AbilityDef::Activated {
        body: Body::Effect(mode),
        ..
    } = &mut broken.card.abilities[0]
    else {
        unreachable!()
    };
    let Effect::Seq(parts) = &mut mode.effect else {
        unreachable!()
    };
    let Effect::DelayedTrigger { objects, .. } = &mut parts[1] else {
        unreachable!()
    };
    *objects = None;
    assert!(!card_db::validate(&broken, card_db::Strictness::Strict).is_empty());
    let mut broken = clean;
    broken.card.abilities.push(AbilityDef::Static {
        affected: card_model::Affected::This,
        only_if: None,
        effects: vec![ContinuousEffect::FixedActivations(vec![])],
    });
    assert!(!card_db::validate(&broken, card_db::Strictness::Strict).is_empty());
}
