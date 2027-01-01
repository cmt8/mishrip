//! D-146. CR 702.84a (2026-11-06). Invented scripts.
//! See docs/rules-notes/d146-unearth.md.

use card_model::{CounterKind, Keyword};
use engine_core::layers::chars;
use engine_core::testing::Scenario;
use engine_core::turn::Step;
use engine_core::zones::Zone;
use engine_core::{ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, Response};
use harness::script::Script;
use harness::{forge_test_blockers, forge_test_catalog};

const P0: PlayerId = PlayerId(0);
const P1: PlayerId = PlayerId(1);
const MOTH: &str = "Test Cave Moth";
const MOTH_CARD: &str = "Name:Test Cave Moth\nManaCost:2 G\nTypes:Creature Insect\nPT:2/2\nK:Unearth:1 G\nOracle:Unearth {1}{G}";
const STOP: &str = "Name:Test Stillness\nManaCost:0\nTypes:Instant\n\
    A:SP$ Counter | TargetType$ Activated,Triggered | ValidTgts$ Card,Emblem | SpellDescription$ Text.\nOracle:Text.";
const FLICKER: &str = "Name:Test Glimmer\nManaCost:0\nTypes:Instant\n\
    A:SP$ ChangeZone | ValidTgts$ Creature | Origin$ Battlefield | Destination$ Exile | RememberChanged$ True | SubAbility$ DBReturn | SpellDescription$ Text.\n\
    SVar:DBReturn:DB$ ChangeZone | Defined$ Remembered | Origin$ Exile | Destination$ Battlefield | SubAbility$ DBCleanup\n\
    SVar:DBCleanup:DB$ Cleanup | ClearRemembered$ True\nOracle:Text.";
const BOUNCE: &str = "Name:Test Gust\nManaCost:0\nTypes:Instant\n\
    A:SP$ ChangeZone | ValidTgts$ Creature | Origin$ Battlefield | Destination$ Hand | SpellDescription$ Text.\nOracle:Text.";

fn scenario(extra: &[&str]) -> Scenario {
    let mut cards = vec![MOTH_CARD, STOP, FLICKER, BOUNCE];
    cards.extend_from_slice(extra);
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&cards, &[]),
        146,
    );
    for p in [P0, P1] {
        sc.library(p, "Forest", 12);
    }
    sc.turn(P0, Step::PostcombatMain);
    sc.cards(P0, Zone::Battlefield, &["Forest"; 2]);
    sc
}

fn setup(hand: &[&str], extra: &[&str]) -> (Script, ObjectId) {
    let mut sc = scenario(extra);
    sc.card(P0, Zone::Graveyard, MOTH);
    sc.cards(P0, Zone::Hand, hand);
    let mut s = Script::new(sc.build());
    s.activate(MOTH).pay().pass_all();
    let id = s.find(P0, Zone::Battlefield, MOTH).unwrap();
    (s, id)
}

fn offered(s: &Script, id: ObjectId) -> bool {
    s.has(|_, o| matches!(o, OptionDesc::ActivateAbility { source, .. } if *source == id))
}

fn to_step(s: &mut Script, p: PlayerId, step: Step) {
    for _ in 0..120 {
        if s.st.turn.active == p && s.st.turn.step == step && s.kind() == ChoiceKind::Priority {
            return;
        }
        match s.kind() {
            ChoiceKind::Priority => s.pass(),
            ChoiceKind::DeclareAttackers | ChoiceKind::DeclareBlockers => {
                s.respond(Response::Pick(vec![]))
            }
            kind => panic!("unexpected {kind:?}"),
        };
    }
    panic!("never reached {step:?}");
}

fn counters(s: &mut Script) {
    let top = s.st.stack.last().unwrap().id;
    s.cast("Test Stillness").target_object(top).pay().pass_all();
    assert!(s.st.stack.is_empty());
}

fn haste(s: &Script, id: ObjectId) -> bool {
    chars(&s.st, id).keywords.contains(&Keyword::Haste)
}

// CR 602.5d, 400.7j, 603.7c. No target. The new object can attack at once.
#[test]
fn graveyard_activation_attacks_then_exiles_at_the_next_end_step() {
    let mut sc = scenario(&[]);
    let gy = sc.card(P0, Zone::Graveyard, MOTH);
    let opponent = sc.card(P1, Zone::Graveyard, MOTH);
    let hand = sc.card(P0, Zone::Hand, MOTH);
    sc.turn(P0, Step::Upkeep);
    let mut s = Script::new(sc.build());
    assert!(!offered(&s, gy));
    to_step(&mut s, P0, Step::PrecombatMain);
    let words = card_model::describe::rules_text(s.st.card_def(gy)).join(" ");
    for phrase in [
        "Unearth {1}{G}",
        "your graveyard",
        "haste",
        "next end step",
        "leave the battlefield",
        "only as a sorcery",
    ] {
        assert!(words.contains(phrase), "{words}");
    }
    assert!(!offered(&s, hand));
    assert!(!offered(&s, opponent));
    s.activate(MOTH).pay();
    assert!(s.st.zones.graveyards[0].contains(&gy));
    assert!(s.st.stack.last().unwrap().is_ability());
    assert_eq!(s.count(|e| matches!(e, Event::SpellCast { .. })), 0);
    assert!(!offered(&s, gy));
    s.pass_all();
    assert!(
        s.st.zones
            .battlefield
            .iter()
            .all(|&id| s.st.object(id).tapped || s.name(id) == MOTH)
    );
    let id = s.find(P0, Zone::Battlefield, MOTH).unwrap();
    assert_ne!(id, gy);
    assert!(!offered(&s, id));
    assert!(haste(&s, id));
    let mut saved = Script::new(harness::load_json(&harness::save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.pass_all().pass_all();
        assert_eq!(g.kind(), ChoiceKind::DeclareAttackers);
        g.pick(
            "attack",
            |_, o| matches!(o,OptionDesc::Attack{attacker,defender:P1} if *attacker==id),
        );
        to_step(g, P0, Step::End);
        assert_eq!(g.st.player(P1).life, 38);
        assert_eq!(g.st.stack.len(), 1);
        assert_eq!(g.st.stack[0].remembered, [id]);
        assert!(g.st.zones.battlefield.contains(&id));
        g.pass_all();
        assert!(g.find(P0, Zone::Exile, MOTH).is_some());
        assert!(!g.st.objects.contains_key(&id));
        assert!(g.st.delayed.is_empty());
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}

// CR 400.7, 602.2. Removing the card in response or countering the
// activated ability leaves no trigger or replacement behind.
#[test]
fn gone_or_countered_before_resolution() {
    let exile = "Name:Test Scatter\nManaCost:0\nTypes:Instant\n\
        A:SP$ ChangeZone | ValidTgts$ Card | Origin$ Graveyard | Destination$ Exile | SpellDescription$ Text.\nOracle:Text.";
    for stop in [true, false] {
        let mut sc = scenario(&[exile]);
        let gy = sc.card(P0, Zone::Graveyard, MOTH);
        sc.cards(P0, Zone::Hand, &["Test Scatter", "Test Stillness"]);
        let mut s = Script::new(sc.build());
        s.activate(MOTH).pay();
        if stop {
            counters(&mut s);
            assert_eq!(s.find(P0, Zone::Graveyard, MOTH), Some(gy));
        } else {
            s.cast("Test Scatter")
                .target_object(gy)
                .pay()
                .pass_all()
                .pass_all();
            assert!(s.find(P0, Zone::Exile, MOTH).is_some());
        }
        assert!(s.find(P0, Zone::Battlefield, MOTH).is_none());
        assert!(s.st.delayed.is_empty() && s.st.lasting.is_empty());
        to_step(&mut s, P0, Step::End);
        assert!(s.st.stack.is_empty());
    }
}

// CR 603.7b. Countering the one trigger doesn't end haste or the replacement.
#[test]
fn countered_end_trigger_does_not_repeat() {
    let (mut s, id) = setup(&["Test Stillness", "Test Gust"], &[]);
    s.pass_all();
    counters(&mut s);
    to_step(&mut s, P1, Step::End);
    assert!(s.st.stack.is_empty());
    assert!(haste(&s, id));
    s.pass()
        .cast("Test Gust")
        .target_object(id)
        .pay()
        .pass_all();
    assert!(s.find(P0, Zone::Exile, MOTH).is_some());
    assert!(s.find(P0, Zone::Hand, MOTH).is_none());
}

// CR 400.7j, 614.1a. A direct exile isn't replaced. The return is a new object.
#[test]
fn flicker_in_response_is_outside_both_effects() {
    let (mut s, id) = setup(&["Test Glimmer", "Test Gust"], &[]);
    s.pass_all()
        .cast("Test Glimmer")
        .target_object(id)
        .pay()
        .pass_all();
    let fresh = s.find(P0, Zone::Battlefield, MOTH).unwrap();
    assert_ne!(id, fresh);
    assert!(!haste(&s, fresh));
    assert_eq!(s.count(|e| matches!(e, Event::Replaced { .. })), 0);
    s.pass_all()
        .cast("Test Gust")
        .target_object(fresh)
        .pay()
        .pass_all();
    assert!(s.find(P0, Zone::Hand, MOTH).is_some());
}

// CR 702.26b. An absent object can't be exiled, but the same permanent
// phases back in with its haste and replacement intact.
#[test]
fn phasing_dodges_only_the_delayed_trigger() {
    let phase = "Name:Test Shift\nManaCost:0\nTypes:Instant\n\
        A:SP$ Phases | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
    let (mut s, id) = setup(&["Test Shift", "Test Gust"], &[phase]);
    s.pass_all()
        .cast("Test Shift")
        .target_object(id)
        .pay()
        .pass_all()
        .pass_all();
    assert_eq!(s.st.object(id).zone, Zone::PhasedOut);
    to_step(&mut s, P0, Step::Upkeep);
    assert!(s.st.zones.battlefield.contains(&id));
    assert!(haste(&s, id));
    s.cast("Test Gust").target_object(id).pay().pass_all();
    assert!(s.find(P0, Zone::Exile, MOTH).is_some());
}

// CR 107.14. Pay energy on activation, including for a noncreature.
#[test]
fn unearthed_artifact_gains_haste() {
    let energy = "Name:Test Key\nManaCost:1\nTypes:Artifact\nK:Unearth:PayEnergy<3>\nOracle:Text.";
    for n in [2, 4] {
        let mut sc = scenario(&[energy]);
        let gy = sc.card(P0, Zone::Graveyard, "Test Key");
        sc.st.players[0].counters.insert(CounterKind::ENERGY, n);
        let mut s = Script::new(sc.build());
        assert_eq!(offered(&s, gy), n >= 3);
        if n >= 3 {
            s.activate("Test Key");
            assert_eq!(s.st.player(P0).counters_of(CounterKind::ENERGY), 1);
            s.pass_all();
            let id = s.find(P0, Zone::Battlefield, "Test Key").unwrap();
            assert!(haste(&s, id));
            s.pass_all().pass_all();
            assert!(s.find(P0, Zone::Exile, "Test Key").is_some());
        }
    }
}

#[test]
fn unsupported_costs_and_aura_placement_are_not_ignored() {
    for cost in [
        "",
        "X",
        "T",
        "T 1",
        "PayEnergy<0>",
        "PayEnergy<2/foo>",
        "1:Extra",
        "CardManaCost",
        "no cost",
        "PayLife<2>",
    ] {
        let card = MOTH_CARD.replace("Unearth:1 G", &format!("Unearth:{cost}"));
        assert!(!forge_test_blockers(&card).is_empty(), "{cost:?}");
    }
    assert!(
        !forge_test_blockers(&MOTH_CARD.replace("Creature Insect\nPT:2/2", "Enchantment Aura"))
            .is_empty()
    );
}

const GRANT: &str = "Name:Test Vault Keeper\nManaCost:1\nTypes:Creature Wizard\nPT:2/3\n\
    S:Mode$ Continuous | Affected$ Creature.Wizard+YouCtrl,Creature.Rogue+YouCtrl | AffectedZone$ Graveyard | AddKeyword$ Unearth:G | Description$ Text.\nOracle:Text.";

// CR 113.2c, 113.7a, 603.7e. The card with the granted ability is its
// source, including on the delayed trigger. The grant can end in response.
#[test]
fn static_grant_checks_ownership_and_type_and_survives_losing_its_grantor() {
    let rogue = "Name:Test Locksmith\nManaCost:3\nTypes:Creature Rogue\nPT:2/3\nOracle:Text.";
    let mut sc = scenario(&[GRANT, rogue]);
    let gate = sc.card(P0, Zone::Battlefield, "Test Vault Keeper");
    let gy = sc.card(P0, Zone::Graveyard, "Test Locksmith");
    let wrong = sc.card(P0, Zone::Graveyard, MOTH);
    let foe = sc.card(P1, Zone::Graveyard, "Test Locksmith");
    sc.card(P0, Zone::Hand, "Test Gust");
    let mut s = Script::new(sc.build());
    let granted = |s: &Script, id| chars(&s.st, id).abilities.into_iter().any(|a| a.granted);
    assert!(granted(&s, gy));
    assert!(!granted(&s, wrong));
    assert!(!granted(&s, foe));
    let definition = s.st.object(gate).card;
    s.activate("Test Locksmith").pay();
    s.cast("Test Gust").target_object(gate).pay().pass_all();
    assert!(!granted(&s, gy));
    s.pass_all();
    let id = s.find(P0, Zone::Battlefield, "Test Locksmith").unwrap();
    assert!(haste(&s, id));
    let view = engine_core::player_view(&s.st, P1);
    assert_eq!(view.delayed[0].objects, [id]);
    assert_eq!(view.lasting[0].about, Some(id));
    s.pass_all();
    let stack = engine_core::player_view(&s.st, P1).stack;
    assert_eq!(stack[0].name, "Test Locksmith");
    assert_eq!(stack[0].ability.unwrap().card, definition);
    assert_eq!(stack[0].ability_of, Some(gy));
    s.pass_all();
    assert!(s.find(P0, Zone::Exile, "Test Locksmith").is_some());
}

// CR 113.2c. A printed and a granted instance with different mana costs.
#[test]
fn granted_and_printed_unearth_are_independent() {
    let mut sc = scenario(&[&GRANT.replace(
        "Creature.Wizard+YouCtrl,Creature.Rogue+YouCtrl",
        "Creature.YouCtrl",
    )]);
    sc.card(P0, Zone::Battlefield, "Test Vault Keeper");
    let gy = sc.card(P0, Zone::Graveyard, MOTH);
    let mut s = Script::new(sc.build());
    assert_eq!(
        s.options()
            .iter()
            .filter(|o| matches!(o,OptionDesc::ActivateAbility{source,..} if *source==gy))
            .count(),
        2
    );
    s.pick("granted unearth",|_,o|matches!(o,OptionDesc::ActivateAbility{source,ability} if *source==gy && ability.granted)).pay().pass_all();
    assert_eq!(
        s.st.zones
            .battlefield
            .iter()
            .filter(|id| s.st.object(**id).tapped)
            .count(),
        1
    );
    let id = s.find(P0, Zone::Battlefield, MOTH).unwrap();
    s.pass_all().pass_all();
    assert!(!s.st.objects.contains_key(&id));
}

// CR 614.6. A cost can sacrifice it, but the creature never dies.
#[test]
fn sacrifice_as_a_cost_is_still_paid_but_goes_to_exile() {
    let seed = "Name:Test Dawn Seed\nManaCost:3\nTypes:Creature Plant\nPT:0/2\n\
        K:Unearth:G\nA:AB$ Draw | Cost$ T Sac<1/CARDNAME> | NumCards$ 1 | SpellDescription$ Text.\n\
        T:Mode$ ChangesZone | Origin$ Battlefield | Destination$ Graveyard | ValidCard$ Card.Self | Execute$ TrigLife | TriggerDescription$ Text.\n\
        SVar:TrigLife:DB$ GainLife | LifeAmount$ 2\nOracle:Text.";
    let mut sc = scenario(&[seed]);
    sc.card(P0, Zone::Graveyard, "Test Dawn Seed");
    let mut s = Script::new(sc.build());
    s.activate("Test Dawn Seed").pay().pass_all();
    s.activate("Test Dawn Seed");
    assert!(s.find(P0, Zone::Exile, "Test Dawn Seed").is_some());
    assert_eq!(s.count(|e| matches!(e, Event::Sacrificed { .. })), 1);
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all();
    assert_eq!(s.st.zones.hands[0].len(), 1);
    assert_eq!(s.st.player(P0).life, 40);
    s.pass_all();
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all();
    assert!(s.find(P0, Zone::Exile, "Test Dawn Seed").is_some());
}

// CR 603.7c, 603.7e, 614.1a. Neither exile instruction is granted
// to the creature, and neither depends on its current controller.
#[test]
fn losing_abilities_and_changing_control_dont_end_either_effect() {
    let strip = "Name:Test Blanking\nManaCost:0\nTypes:Instant\n\
        A:SP$ Animate | ValidTgts$ Creature | RemoveAllAbilities$ True | SpellDescription$ Text.\nOracle:Text.";
    let take = "Name:Test Snare\nManaCost:0\nTypes:Instant\n\
        A:SP$ GainControl | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
    for bounce in [true, false] {
        let mut sc = scenario(&[strip, take]);
        sc.card(P0, Zone::Graveyard, MOTH);
        sc.cards(P0, Zone::Hand, &["Test Blanking", "Test Gust"]);
        sc.card(P1, Zone::Hand, "Test Snare");
        let mut s = Script::new(sc.build());
        s.activate(MOTH).pay().pass_all();
        let id = s.find(P0, Zone::Battlefield, MOTH).unwrap();
        s.pass()
            .cast("Test Snare")
            .target_object(id)
            .pay()
            .pass_all();
        s.cast("Test Blanking").target_object(id).pay().pass_all();
        assert_eq!(chars(&s.st, id).controller, P1);
        assert!(!haste(&s, id));
        if bounce {
            s.cast("Test Gust").target_object(id).pay().pass_all();
        } else {
            s.pass_all();
            assert_eq!(s.st.stack[0].controller, P0);
            s.pass_all();
        }
        assert!(s.find(P0, Zone::Exile, MOTH).is_some());
    }
}

#[test]
fn grants_need_a_supported_cost_filter_and_zone() {
    for card in [
        GRANT.replace("Graveyard", "Hand"),
        GRANT.replace("Graveyard", "Graveyard,Battlefield"),
        GRANT.replace("Graveyard", "Battlefield"),
        GRANT.replace("Unearth:G", "Unearth:CardManaCost"),
        GRANT.replace("AddKeyword", "AddHiddenKeyword"),
        GRANT.replace(
            "Creature.Wizard+YouCtrl,Creature.Rogue+YouCtrl",
            "Card.YouCtrl",
        ),
    ] {
        assert!(!forge_test_blockers(&card).is_empty(), "{card}");
    }
}

// CR 616.1e. The controller can choose either replacement. If regeneration
// wins, neither the delayed trigger nor the departure replacement is gone.
#[test]
fn controller_can_choose_regeneration_or_exile() {
    let mend = "Name:Test Rebind\nManaCost:0\nTypes:Instant\n\
        A:SP$ Regenerate | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
    let kill = "Name:Test Sever\nManaCost:0\nTypes:Instant\n\
        A:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
    for save in [true, false] {
        let (mut s, id) = setup(&["Test Rebind", "Test Sever"], &[mend, kill]);
        s.cast("Test Rebind").target_object(id).pay().pass_all();
        s.cast("Test Sever").target_object(id).pay().pass_all();
        assert_eq!(s.kind(), ChoiceKind::ChooseReplacement);
        assert_eq!(s.who(), P0);
        assert_eq!(s.options().len(), 2);
        if save {
            s.pick("regenerate", |_, o| matches!(o, OptionDesc::Shield { .. }));
            assert!(s.st.object(id).tapped);
            assert_eq!(
                engine_core::player_view(&s.st, P1).lasting[0].about,
                Some(id)
            );
            s.pass_all().pass_all();
        } else {
            s.pick("exile", |_, o| matches!(o, OptionDesc::Lasting { .. }));
        }
        assert!(s.find(P0, Zone::Exile, MOTH).is_some());
    }
}
