//! D-211. Invented Forge scripts. See docs/rules-notes/d211-warp.md.

use card_model::ContinuousEffect;
use engine_core::actions::{GameAction, execute};
use engine_core::events::Until;
use engine_core::testing::Scenario;
use engine_core::turn::Step;
use engine_core::zones::Zone;
use engine_core::{ChoiceKind, Event, GameConfig, ObjectId, PlayerId, Response, player_view};
use harness::script::Script;
use harness::{forge_test_blockers, forge_test_catalog};

const P0: PlayerId = PlayerId(0);
const P1: PlayerId = PlayerId(1);
const NAME: &str = "Test Wind Pup";
const PUP: &str = "Name:Test Wind Pup\nManaCost:2 G\nTypes:Creature Dog\nPT:2/2\nK:Flash\nK:Warp:G\nOracle:Flash\\nWarp {G}";
const STOP: &str = "Name:Test Warp Silence\nManaCost:0\nTypes:Instant\nA:SP$ Counter | TargetType$ Triggered | ValidTgts$ Card,Emblem | SpellDescription$ Text.\nOracle:Text.";
const NEGATE: &str = "Name:Test Warp Forbid\nManaCost:0\nTypes:Instant\nA:SP$ Counter | TargetType$ Spell | ValidTgts$ Card | SpellDescription$ Text.\nOracle:Text.";
const MIRROR: &str = "Name:Test Warp Mirror\nManaCost:1\nTypes:Artifact\nA:AB$ CopySpellAbility | Cost$ T | ValidTgts$ Permanent.YouCtrl | TargetType$ Spell | SpellDescription$ Text.\nOracle:Copy target permanent spell you control.";
const BLINK: &str = "Name:Test Warp Blink\nManaCost:0\nTypes:Instant\n\
        A:SP$ ChangeZone | ValidTgts$ Creature.YouCtrl | Origin$ Battlefield | Destination$ Exile | RememberTargets$ True | SubAbility$ DBReturn | SpellDescription$ Text.\n\
        SVar:DBReturn:DB$ ChangeZone | Defined$ Remembered | Origin$ Exile | Destination$ Battlefield | SubAbility$ DBCleanup\n\
        SVar:DBCleanup:DB$ Cleanup | ClearRemembered$ True\nOracle:Exile target creature you control, then return that card to the battlefield under its owner's control.";
fn scenario() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[PUP, STOP, NEGATE, MIRROR, BLINK], &[]),
        211,
    );
    for p in [P0, P1] {
        sc.library(p, "Forest", 12);
    }
    sc.turn(P0, Step::PrecombatMain);
    sc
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

fn warp(s: &mut Script) -> ObjectId {
    s.cast_with(NAME).pay();
    let spell = s.st.stack[0].id;
    assert!(s.st.delayed.is_empty());
    s.pass_all();
    let id = s.find(P0, Zone::Battlefield, NAME).unwrap();
    let [d] = s.st.delayed.as_slice() else {
        panic!("missing delayed trigger")
    };
    assert_eq!(d.source, spell);
    assert_eq!(d.controller, P0);
    assert_eq!(d.objects, [id]);
    assert_eq!(player_view(&s.st, P1).delayed[0].objects, [id]);
    id
}

// CR 702.185a. The ordinary cast is also legal. Warp uses one
// mana now. Only the ordinary cost is offered from exile later.
#[test]
fn alternative_cost_then_one_shot_trigger_then_cast_from_exile() {
    let mut sc = scenario();
    let lands = sc.cards(P0, Zone::Battlefield, &["Forest"; 4]);
    let id = sc.card(P0, Zone::Hand, NAME);
    let mut s = Script::new(sc.build());
    let words = card_model::describe::rules_text(s.st.card_def(id)).join(" ");
    assert!(
        words.contains("Warp {G}") && words.contains("next end step"),
        "{words}"
    );
    assert!(s.can_cast(NAME) && s.can_cast_with(NAME));
    let id = warp(&mut s);
    assert_eq!(lands.iter().filter(|l| s.st.object(**l).tapped).count(), 1);
    to_step(&mut s, P0, Step::End);
    assert_eq!(s.st.stack[0].remembered, [id]);
    assert!(s.st.delayed.is_empty());
    s.pass_all();
    let exiled = s.find(P0, Zone::Exile, NAME).unwrap();
    assert_eq!(s.count(|e|matches!(e,Event::MayPlay{player:P0,cards,until:Until::AfterThisTurn,..} if cards==&[exiled])),1);
    assert!(!s.can_cast(NAME) && !s.can_cast_with(NAME));
    let mut saved = Script::new(harness::load_json(&harness::save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        to_step(g, P1, Step::Upkeep);
        assert!(!g.can_cast(NAME));
        g.pass();
        assert!(g.can_cast(NAME) && !g.can_cast_with(NAME));
        g.cast(NAME).pay();
        let spell = g.st.stack[0].id;
        assert_eq!(g.st.object(spell).arrived.cast.unwrap().from, Zone::Exile);
        assert!(lands.iter().all(|l| g.st.object(*l).tapped));
        g.pass_all();
        assert!(g.st.delayed.is_empty());
        to_step(g, P1, Step::End);
        assert!(g.st.stack.is_empty());
        assert!(g.find(P0, Zone::Battlefield, NAME).is_some());
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}

#[test]
fn the_next_end_step_can_belong_to_a_different_player() {
    let mut sc = scenario();
    sc.turn(P0, Step::End);
    sc.cards(P0, Zone::Battlefield, &["Forest"; 4]);
    sc.card(P0, Zone::Hand, NAME);
    let mut s = Script::new(sc.build());
    let id = warp(&mut s);
    to_step(&mut s, P1, Step::End);
    assert_eq!(s.st.stack[0].remembered, [id]);
    s.pass_all().pass();
    assert_eq!(s.who(), P0);
    assert!(!s.can_cast(NAME));
    to_step(&mut s, P0, Step::Upkeep);
    assert!(s.can_cast(NAME));
}

// CR 603.7c, 400.7, 702.26. Losing the permanent, blinking it,
// and phasing it out all stop the delayed ability from exiling it.
#[test]
fn no_warp_permission_when_either_stack_item_is_countered_or_object_is_absent() {
    for path in 0..4 {
        let mut sc = scenario();
        sc.cards(P0, Zone::Battlefield, &["Forest"; 4]);
        sc.cards(
            P0,
            Zone::Hand,
            &[
                NAME,
                "Test Warp Forbid",
                "Test Warp Silence",
                "Test Warp Blink",
            ],
        );
        let mut s = Script::new(sc.build());
        if path == 0 {
            s.cast_with(NAME).pay();
            let spell = s.st.stack[0].id;
            s.cast("Test Warp Forbid")
                .target_object(spell)
                .pay()
                .pass_all();
            assert!(s.st.delayed.is_empty());
            assert!(s.find(P0, Zone::Graveyard, NAME).is_some());
        } else {
            let pup = warp(&mut s);
            to_step(&mut s, P0, Step::End);
            let trigger = s.st.stack[0].id;
            match path {
                1 => {
                    s.cast("Test Warp Silence")
                        .target_object(trigger)
                        .pay()
                        .pass_all();
                }
                2 => {
                    s.cast("Test Warp Blink")
                        .target_object(pup)
                        .pay()
                        .pass_all()
                        .pass_all();
                }
                _ => {
                    execute(&mut s.st, GameAction::PhaseOut { objects: vec![pup] });
                    s.pass_all();
                    execute(&mut s.st, GameAction::PhaseIn { objects: vec![pup] });
                }
            }
            assert!(s.find(P0, Zone::Battlefield, NAME).is_some());
        }
        to_step(&mut s, P1, Step::End);
        assert!(s.st.stack.is_empty());
        assert_eq!(s.count(|e| matches!(e, Event::MayPlay { .. })), 0);
    }
}

#[test]
fn the_owner_can_recast_even_after_a_control_change() {
    let mut sc = scenario();
    sc.cards(P0, Zone::Battlefield, &["Forest"; 4]);
    let theirs = sc.cards(P1, Zone::Battlefield, &["Forest"; 4])[0];
    sc.card(P0, Zone::Hand, NAME);
    let mut s = Script::new(sc.build());
    let id = warp(&mut s);
    let card = s.st.object(theirs).card;
    execute(
        &mut s.st,
        GameAction::AddContinuous {
            source: theirs,
            controller: P1,
            card,
            affected: vec![id],
            effects: vec![ContinuousEffect::GainControl],
            until_end_of_turn: false,
        },
    );
    to_step(&mut s, P0, Step::End);
    assert_eq!(s.st.stack[0].controller, P0);
    assert_eq!(engine_core::layers::controller_of(&s.st, id), P1);
    s.pass_all();
    to_step(&mut s, P1, Step::Upkeep);
    assert!(!s.can_cast(NAME));
    s.pass();
    assert!(s.can_cast(NAME));
}

// CR 707.10f. A copy carries the alternative cost. The token
// it becomes can be exiled, but can never be cast from there.
#[test]
fn copied_permanent_spell_creates_its_own_trigger() {
    let mut sc = scenario();
    sc.cards(P0, Zone::Battlefield, &["Forest", "Test Warp Mirror"]);
    sc.card(P0, Zone::Hand, NAME);
    let mut s = Script::new(sc.build());
    s.cast_with(NAME).pay();
    let spell = s.st.stack[0].id;
    s.activate("Test Warp Mirror")
        .target_object(spell)
        .pay()
        .pass_all()
        .pass_all()
        .pass_all();
    assert_eq!(s.st.delayed.len(), 2);
    let token = s.st.delayed[0].objects[0];
    assert!(s.st.object(token).is_token);
    to_step_order(&mut s);
    s.pass_all().pass_all();
    assert!(!s.st.objects.contains_key(&token));
    assert_eq!(s.st.zones.exile.len(), 1);
    assert_eq!(s.count(|e| matches!(e, Event::MayPlay { .. })), 1);
}
fn to_step_order(s: &mut Script) {
    for _ in 0..60 {
        if s.st.turn.step == Step::End && s.kind() != ChoiceKind::Priority {
            assert_eq!(s.options().len(), 2);
            s.respond(Response::Order(vec![0, 1]));
            return;
        }
        if s.kind() == ChoiceKind::Priority {
            s.pass();
        } else {
            s.respond(Response::Pick(vec![]));
        }
    }
    panic!("never reached trigger ordering");
}

#[test]
fn rejects_nonpermanents_and_unsupported_costs() {
    for text in [
        PUP.replace("Warp:G", "Warp:X G"),
        PUP.replace("Warp:G", "Warp:G:other"),
        PUP.replace("Warp:G", "Warp:T"),
        PUP.replace("Warp:G", "Warp:"),
        PUP.replace("Warp:G", "Warp:no cost"),
        NEGATE.replace("Types:Instant", "Types:Instant\nK:Warp:U"),
        "Name:Test Warp Land\nManaCost:no cost\nTypes:Land\nK:Warp:1\nOracle:Text.".to_string(),
    ] {
        assert!(!forge_test_blockers(&text).is_empty(), "{text}");
    }
}

// CR 118.6, 118.9a. A no-cost card with both keywords can be
// offered three different ways. None grants the benefits of another.
#[test]
fn free_cast_suspend_and_warp_do_not_stack_alternative_costs() {
    let mixed = "Name:Test Warp Shuttle\nManaCost:no cost\nColors:green\nTypes:Creature Dog\nPT:1/1\nK:Suspend:1:G\nK:Warp:G\nOracle:Text.";
    let free = "Name:Test Warp Opening\nManaCost:0\nTypes:Instant\n\
        A:SP$ Draw | NumCards$ 1 | SubAbility$ DBPlay | SpellDescription$ Text.\n\
        SVar:DBPlay:DB$ Play | Valid$ Card.nonLand+YouOwn | ValidSA$ Spell.cmcLE2 | ValidZone$ Hand | WithoutManaCost$ True | Amount$ 1 | Controller$ You | Optional$ True\n\
        Oracle:Draw a card. You may cast a spell with mana value 2 or less from your hand without paying its mana cost.";
    for route in 0..3 {
        let mut sc = Scenario::new(
            GameConfig::commander(2),
            forge_test_catalog(&[mixed, free], &[]),
            211,
        );
        for p in [P0, P1] {
            sc.library(p, "Forest", 12);
        }
        sc.turn(P0, Step::PrecombatMain);
        let land = sc.card(P0, Zone::Battlefield, "Forest");
        let hand = sc.card(P0, Zone::Hand, "Test Warp Shuttle");
        sc.card(P0, Zone::Hand, "Test Warp Opening");
        let mut s = Script::new(sc.build());
        assert!(!s.can_cast("Test Warp Shuttle") && s.can_cast_with("Test Warp Shuttle"));
        match route {
            0 => {
                s.cast("Test Warp Opening").pay().pass_all();
            }
            1 => {
                s.pick(
                    "suspend",
                    |_, o| matches!(o,engine_core::OptionDesc::Suspend{card,..} if *card==hand),
                )
                .pay();
                to_step(&mut s, P0, Step::Upkeep);
                s.pass_all().pass_all();
            }
            _ => {
                s.cast_with("Test Warp Shuttle").pay();
            }
        }
        if route != 2 {
            assert!(matches!(s.kind(), ChoiceKind::PlayNow { free: true, .. }));
            s.respond(Response::Pick(vec![0]));
        }
        let spell = s.st.stack[0].id;
        assert_eq!(s.st.stack[0].alt.is_some(), route == 2);
        assert_eq!(s.st.object(land).tapped, route == 2);
        assert_eq!(
            engine_core::layers::chars(&s.st, spell).has(card_model::Keyword::Haste),
            route == 1
        );
        s.pass_all();
        assert_eq!(!s.st.delayed.is_empty(), route == 2);
        if route == 2 {
            to_step(&mut s, P0, Step::End);
            s.pass_all();
            to_step(&mut s, P0, Step::PrecombatMain);
            // The Warp permission grants neither a free cast nor
            // a way to pay the hand-only Warp cost.
            assert!(!s.can_cast("Test Warp Shuttle") && !s.can_cast_with("Test Warp Shuttle"));
        }
    }
}

#[test]
fn hand_only_hybrid_and_life_payments() {
    let hybrid = "Name:Test Split Gate\nManaCost:4\nTypes:Artifact\nK:Warp:UR\nOracle:Text.";
    let toll = "Name:Test Toll Gate\nManaCost:4\nTypes:Artifact\nK:Warp:B PayLife<2>\nOracle:Text.";
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[PUP, hybrid, toll], &[]),
        211,
    );
    sc.turn(P0, Step::PrecombatMain);
    sc.commander(P0, Zone::Command, NAME);
    sc.cards(P0, Zone::Hand, &["Test Split Gate", "Test Toll Gate"]);
    sc.cards(
        P0,
        Zone::Battlefield,
        &["Forest", "Island", "Mountain", "Swamp"],
    );
    let mut s = Script::new(sc.build());
    assert!(s.can_cast(NAME) && !s.can_cast_with(NAME));
    s.cast_with("Test Split Gate");
    assert_eq!(s.kind(), ChoiceKind::ChooseHybrid);
    assert_eq!(s.options().len(), 2);
    s.respond(Response::Pick(vec![0])).pay().pass_all();
    s.cast_with("Test Toll Gate").pay().pass_all();
    assert_eq!(s.st.player(P0).life, 38);
    assert_eq!(s.st.delayed.len(), 2);
}

// D-2399. CR 107.3, 122.8, 702.185. Casting from exile is
// independent of the earlier choice of X and of its counters.
const DRONE: &str = "Test Wind Drone";
const VARIABLE:&str="Name:Test Wind Drone
ManaCost:X G G
Types:Creature Insect
PT:0/0
K:etbCounter:P1P1:X
K:Warp:X G
T:Mode$ ChangesZone | Origin$ Battlefield | Destination$ Any | ValidCard$ Card.Self | Execute$ Give | TriggerDescription$ Text.
SVar:Give:DB$ PutCounter | ValidTgts$ Creature.YouCtrl | CounterType$ EachFromSource | EachFromSource$ TriggeredCardLKICopy
A:AB$ PutCounter | Cost$ 0 | Defined$ Self | CounterType$ CHARGE | CounterNum$ 1 | ActivationLimit$ 1 | SpellDescription$ Text.
SVar:X:Count$xPaid
Oracle:Put matching counters on target creature you control.";
fn variable_scene() -> (Script, ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[PUP, VARIABLE], &[]),
        2399,
    );
    for p in [P0, P1] {
        sc.library(p, "Forest", 12);
    }
    sc.turn(P0, Step::PrecombatMain);
    sc.cards(P0, Zone::Battlefield, &["Forest"; 3]);
    let pup = sc.card(P0, Zone::Battlefield, NAME);
    sc.card(P0, Zone::Hand, DRONE);
    (Script::new(sc.build()), pup)
}
#[test]
fn variable_warp_uses_the_announced_x_and_the_recast_chooses_again() {
    use card_model::CounterKind::{self, PlusOne};
    let (mut s, pup) = variable_scene();
    s.cast_with(DRONE).x(2).pay();
    let spell = &s.st.stack[0];
    assert_eq!(spell.x, 2);
    assert_eq!(engine_core::layers::chars(&s.st, spell.id).mana_value(), 4);
    s.pass_all();
    let drone = s.find(P0, Zone::Battlefield, DRONE).unwrap();
    assert_eq!(s.st.object(drone).counters_of(PlusOne), 2);
    s.activate(DRONE).pass_all();
    assert_eq!(s.st.object(drone).counters_of(CounterKind::CHARGE), 1);
    to_step(&mut s, P0, Step::End);
    s.pass_all().target_object(pup);
    let exile = s.find(P0, Zone::Exile, DRONE).unwrap();
    assert_eq!(s.st.object(exile).counters_of(PlusOne), 0);
    let mut saved = Script::new(harness::load_json(&harness::save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.pass_all();
        assert_eq!(g.st.object(pup).counters_of(PlusOne), 2);
        assert_eq!(g.st.object(pup).counters_of(CounterKind::CHARGE), 1);
        to_step(g, P0, Step::PrecombatMain);
        assert!(!g.can_cast_with(DRONE));
        g.cast(DRONE).x(1).pay().pass_all();
        let fresh = g.find(P0, Zone::Battlefield, DRONE).unwrap();
        assert_ne!(fresh, drone);
        assert_eq!(g.st.object(fresh).counters_of(PlusOne), 1);
        assert_eq!(g.st.object(fresh).counters_of(CounterKind::CHARGE), 0);
        assert!(g.st.delayed.is_empty());
    }
    assert_eq!(saved.st.state_hash(), s.st.state_hash());
}
#[test]
fn warping_for_zero_does_not_exile_the_card_after_it_dies() {
    let (mut s, pup) = variable_scene();
    s.cast_with(DRONE)
        .x(0)
        .pay()
        .pass_all()
        .target_object(pup)
        .pass_all();
    assert!(s.find(P0, Zone::Graveyard, DRONE).is_some());
    to_step(&mut s, P0, Step::End);
    s.pass_all();
    assert!(s.find(P0, Zone::Graveyard, DRONE).is_some());
    assert!(s.st.zones.exile.is_empty());
    assert_eq!(s.count(|e| matches!(e, Event::MayPlay { .. })), 0);
}
#[test]
fn a_warp_x_must_be_declared_and_mana_only() {
    for bad in [
        VARIABLE.replace("X:Count$xPaid", "X:Count$YourLife"),
        VARIABLE.replace("Warp:X G", "Warp:X G PayLife<2>"),
        VARIABLE.replace("ManaCost:X G G", "ManaCost:2 G G"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
