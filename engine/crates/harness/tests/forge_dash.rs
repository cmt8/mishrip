//! D-199. Dash alternative payments and the resulting permanent.
//! See docs/rules-notes/d199-dash.md.

use card_model::Keyword;
use engine_core::layers::chars;
use engine_core::testing::Scenario;
use engine_core::turn::Step;
use engine_core::zones::Zone;
use engine_core::{
    Agent, ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, Response, player_view, step,
};
use harness::script::Script;
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Roadrunner";
const BIRD: &str = "Name:Test Roadrunner\nManaCost:3 R\nTypes:Creature Bird\nPT:3/2\nK:Dash:2 R\nOracle:Dash {2}{R}";
const DISCOUNT: &str = "Name:Test Shortcut\nManaCost:0\nTypes:Enchantment\n\
    S:Mode$ ReduceCost | ValidCard$ Card | ValidSpell$ Spell.Dash | Activator$ You | Amount$ 2 | Description$ Text.\nOracle:Text.";
const STOP: &str = "Name:Test Wait\nManaCost:0\nTypes:Instant\n\
    A:SP$ Counter | TargetType$ Activated,Triggered | ValidTgts$ Card,Emblem | SpellDescription$ Text.\nOracle:Text.";
const COUNTER: &str = "Name:Test Halt\nManaCost:0\nTypes:Instant\n\
    A:SP$ Counter | TargetType$ Spell | ValidTgts$ Card | Destination$ Graveyard | SpellDescription$ Text.\nOracle:Text.";
const STRIP: &str = "Name:Test Blank\nManaCost:0\nTypes:Instant\n\
    A:SP$ Animate | ValidTgts$ Creature | RemoveAllAbilities$ True | SpellDescription$ Text.\nOracle:Text.";
const TAKE: &str = "Name:Test Exchange\nManaCost:0\nTypes:Instant\n\
    A:SP$ GainControl | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const SPELL_COPY: &str = "Name:Test Twin Paths\nManaCost:0\nTypes:Instant\n\
    A:SP$ CopySpellAbility | ValidTgts$ Creature.YouCtrl | TargetType$ Spell | SpellDescription$ Text.\nOracle:Copy target creature spell you control.";
const TOKEN_COPY: &str = "Name:Test Portrait\nManaCost:0\nTypes:Instant\n\
    A:SP$ CopyPermanent | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const BOUNCE: &str = "Name:Test Retreat\nManaCost:0\nTypes:Instant\n\
    A:SP$ ChangeZone | ValidTgts$ Creature | Origin$ Battlefield | Destination$ Hand | SpellDescription$ Text.\nOracle:Text.";

fn scene(mana: usize) -> Scenario {
    let cards = [
        BIRD, DISCOUNT, STOP, COUNTER, STRIP, TAKE, SPELL_COPY, TOKEN_COPY, BOUNCE,
    ];
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&cards, &[]),
        199,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 12);
    }
    for _ in 0..mana {
        sc.card(A, Zone::Battlefield, "Mountain");
    }
    sc
}

fn advance(s: &mut Script, p: PlayerId, step: Step) {
    for _ in 0..100 {
        if s.st.turn.active == p && s.st.turn.step == step && s.kind() == ChoiceKind::Priority {
            return;
        }
        match s.kind() {
            ChoiceKind::Priority => s.pass(),
            ChoiceKind::DeclareAttackers | ChoiceKind::DeclareBlockers => {
                s.respond(Response::Pick(vec![]))
            }
            ChoiceKind::OrderTriggers => {
                s.respond(Response::Order((0..s.options().len()).collect()))
            }
            kind => panic!("unexpected {kind:?}"),
        };
    }
    panic!("missed {step:?}");
}

fn bird(s: &Script) -> ObjectId {
    s.find(A, Zone::Battlefield, NAME).unwrap()
}

fn dashing(hand: &[&str]) -> (Script, ObjectId) {
    let mut sc = scene(3);
    sc.card(A, Zone::Hand, NAME);
    sc.cards(A, Zone::Hand, hand);
    let mut s = Script::new(sc.build());
    s.cast_with(NAME).pay().pass_all();
    let id = bird(&s);
    assert!(chars(&s.st, id).has(Keyword::Haste));
    (s, id)
}

#[test]
fn dash_is_an_alternative_cost_and_the_return_uses_the_stack() {
    let mut sc = scene(3);
    let object = sc.card(A, Zone::Hand, NAME);
    let mut s = Script::new(sc.build());
    assert!(!s.can_cast(NAME));
    assert!(s.can_cast_with(NAME));
    let words = card_model::describe::rules_text(s.st.card_def(object)).join(" ");
    for word in ["Dash {2}{R}", "haste", "owner's hand", "next end step"] {
        assert!(words.contains(word), "{words}");
    }
    let mut agent = ai::HeuristicAgent::new(199, s.st.catalog.clone());
    let Response::Pick(pick) = agent.decide(&player_view(&s.st, A), s.decision()) else {
        panic!()
    };
    assert!(matches!(s.options()[pick[0]], OptionDesc::CastWith { .. }));
    s.cast_with(NAME).pay().pass_all();
    let id = bird(&s);
    assert!(chars(&s.st, id).has(Keyword::Haste));
    assert_eq!(s.st.delayed.len(), 1);
    assert!(s.st.stack.is_empty());
    advance(&mut s, A, Step::End);
    assert_eq!(s.st.stack.len(), 1);
    assert!(s.st.still_there(id));
    let mut restored = load_json(&save_json(&s.st)).unwrap();
    let mut replay = s.st.clone();
    let pass = s
        .options()
        .iter()
        .position(|o| matches!(o, OptionDesc::Pass))
        .unwrap();
    let response = Response::Pick(vec![pass]);
    let x = step(&mut restored, response.clone()).unwrap();
    let y = step(&mut replay, response).unwrap();
    assert_eq!(x.truth, y.truth);
    assert_eq!(restored.state_hash(), replay.state_hash());
    s.pass_all();
    assert!(!s.st.still_there(id));
    assert!(s.find(A, Zone::Hand, NAME).is_some());
}

#[test]
fn regular_payment_grants_neither_haste_nor_a_trigger() {
    let mut sc = scene(4);
    sc.card(A, Zone::Hand, NAME);
    let mut s = Script::new(sc.build());
    assert!(s.can_cast_with(NAME));
    s.cast(NAME).pay().pass_all();
    assert!(!chars(&s.st, bird(&s)).has(Keyword::Haste));
    assert!(s.st.delayed.is_empty());
    advance(&mut s, A, Step::End);
    assert!(s.st.stack.is_empty());
}

#[test]
fn the_discount_follows_the_announced_cost_and_its_controller() {
    for p in [A, B] {
        let mut sc = scene(2);
        sc.card(A, Zone::Hand, NAME);
        sc.card(p, Zone::Battlefield, "Test Shortcut");
        let mut s = Script::new(sc.build());
        assert_eq!(s.can_cast_with(NAME), p == A);
        assert!(!s.can_cast(NAME));
        if p == A {
            s.cast_with(NAME).pay().pass_all();
            assert!(chars(&s.st, bird(&s)).has(Keyword::Haste));
            assert_eq!(
                s.st.zones
                    .battlefield
                    .iter()
                    .filter(|id| s.st.object(**id).tapped)
                    .count(),
                1
            );
        }
    }
}

#[test]
fn a_countered_dash_spell_never_creates_a_return() {
    let mut sc = scene(3);
    sc.cards(A, Zone::Hand, &[NAME, "Test Halt"]);
    let mut s = Script::new(sc.build());
    s.cast_with(NAME).pay();
    let spell = s.st.stack.last().unwrap().id;
    s.cast("Test Halt").target_object(spell).pass_all();
    assert!(s.find(A, Zone::Graveyard, NAME).is_some());
    assert!(s.st.delayed.is_empty());
}

#[test]
fn countering_the_end_trigger_leaves_the_haste_ability_in_place() {
    let (mut s, id) = dashing(&["Test Wait"]);
    advance(&mut s, A, Step::End);
    let trigger = s.st.stack.last().unwrap().id;
    s.cast("Test Wait").target_object(trigger).pass_all();
    advance(&mut s, B, Step::End);
    assert!(s.st.stack.is_empty());
    assert!(chars(&s.st, id).has(Keyword::Haste));
}

#[test]
fn removing_abilities_or_stealing_the_creature_does_not_cancel_the_return() {
    let mut sc = scene(3);
    sc.cards(A, Zone::Hand, &[NAME, "Test Blank"]);
    sc.card(B, Zone::Hand, "Test Exchange");
    let mut s = Script::new(sc.build());
    s.cast_with(NAME).pay().pass_all();
    let id = bird(&s);
    s.cast("Test Blank").target_object(id).pass_all();
    assert!(!chars(&s.st, id).has(Keyword::Haste));
    s.pass().cast("Test Exchange").target_object(id).pass_all();
    assert_eq!(chars(&s.st, id).controller, B);
    advance(&mut s, A, Step::End);
    assert_eq!(s.st.stack.last().unwrap().controller, A);
    s.pass_all();
    assert!(s.find(A, Zone::Hand, NAME).is_some());
}

#[test]
fn a_new_object_of_the_same_card_is_never_returned() {
    let mut sc = scene(7);
    sc.cards(A, Zone::Hand, &[NAME, "Test Retreat"]);
    let mut s = Script::new(sc.build());
    s.cast_with(NAME).pay().pass_all();
    let id = bird(&s);
    s.cast("Test Retreat").target_object(id).pass_all();
    s.cast(NAME).pay().pass_all();
    let back = bird(&s);
    assert_ne!(back, id);
    advance(&mut s, A, Step::End);
    if !s.st.stack.is_empty() {
        s.pass_all();
    }
    assert!(s.st.still_there(back));
}

#[test]
fn a_spell_copy_inherits_dash_but_a_permanent_copy_does_not() {
    for spell in [true, false] {
        let mut sc = scene(3);
        sc.cards(A, Zone::Hand, &[NAME, "Test Twin Paths", "Test Portrait"]);
        let mut s = Script::new(sc.build());
        s.cast_with(NAME).pay();
        if spell {
            s.cast("Test Twin Paths").target(NAME).pass_all();
            s.pass_all().pass_all();
        } else {
            s.pass_all();
            let id = bird(&s);
            s.cast("Test Portrait").target_object(id).pass_all();
        }
        let token =
            s.st.zones
                .battlefield
                .iter()
                .copied()
                .find(|id| s.st.object(*id).is_token)
                .unwrap();
        assert_eq!(chars(&s.st, token).has(Keyword::Haste), spell);
        assert_eq!(s.st.delayed.len(), if spell { 2 } else { 1 });
        advance(&mut s, A, Step::End);
        while !s.st.stack.is_empty() {
            s.pass_all();
        }
        assert_eq!(s.st.still_there(token), !spell);
        assert!(s.find(A, Zone::Hand, NAME).is_some());
    }
}

#[test]
fn commander_tax_still_applies_and_the_owner_may_replace_the_return() {
    for mana in [4, 5] {
        let mut sc = scene(mana);
        let cmd = sc.commander(A, Zone::Command, NAME);
        let mut st = sc.build();
        let instance = st.object(cmd).card_instance;
        st.players[0].commander_casts.insert(instance, 1);
        let mut s = Script::new(st);
        assert_eq!(s.can_cast_with(NAME), mana == 5);
        if mana == 5 {
            s.cast_with(NAME).pay().pass_all();
            advance(&mut s, A, Step::End);
            s.pass_all();
            assert_eq!(s.kind(), ChoiceKind::ChooseReplacement);
            s.pick("command", |_, o| *o == OptionDesc::Accept);
            assert!(s.find(A, Zone::Command, NAME).is_some());
        }
    }
}

#[test]
fn entering_during_an_end_step_waits_until_the_next_one() {
    let flash = BIRD.replace("K:Dash:", "K:Flash\nK:Dash:");
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[&flash], &[]),
        199,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 12);
    }
    sc.turn(A, Step::End);
    sc.card(A, Zone::Hand, NAME);
    sc.cards(A, Zone::Battlefield, &["Mountain"; 3]);
    let mut s = Script::new(sc.build());
    s.cast_with(NAME).pay().pass_all();
    let id = bird(&s);
    assert!(s.st.stack.is_empty());
    advance(&mut s, B, Step::End);
    assert!(s.st.still_there(id));
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all();
    assert!(s.find(A, Zone::Hand, NAME).is_some());
}

#[test]
fn incomplete_and_overbroad_dash_forms_stay_blocked() {
    for bad in [
        BIRD.replace("2 R", "2 R:Extra"),
        BIRD.replace("K:Dash:2 R", "K:Dash:T"),
        BIRD.replace("K:Dash:2 R", "K:Dash:X R"),
        BIRD.replace("K:Dash:2 R", "K:Dash:Mystery"),
        DISCOUNT.replace("ValidCard$ Card", "ValidCard$ Creature"),
        DISCOUNT.replace("Activator$ You", "Activator$ Opponent"),
        DISCOUNT.replace("ValidSpell$ Spell.Dash", "ValidSpell$ Spell.Mystery"),
        DISCOUNT.replace("Amount$ 2", "Amount$ 2 | Additional$ Something"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
