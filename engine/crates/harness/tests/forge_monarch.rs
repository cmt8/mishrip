//! D-141. The monarch (CR 726, 2026-11-06) on invented Forge cards.
//! See docs/rules-notes/d141-monarch.md.

use card_model::{AbilityId, CardDefId, ContinuousEffect, Keyword};
use engine_core::actions::{GameAction, execute};
use engine_core::client::{EventView, HIDDEN, Seat};
use engine_core::events::LossReason;
use engine_core::replacement::Proposed;
use engine_core::testing::{Scenario, perform_batch};
use engine_core::turn::Step;
use engine_core::zones::Zone;
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, Response, player_view, seat_view,
};
use harness::script::Script;
use harness::{forge_test_blockers, forge_test_catalog};

const P0: PlayerId = PlayerId(0);
const P1: PlayerId = PlayerId(1);
const P2: PlayerId = PlayerId(2);

const SIGIL: &str = "Name:Test Glowing Sigil\nManaCost:0\nTypes:Enchantment\n\
    T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ Rule | TriggerDescription$ Text.\n\
    SVar:Rule:DB$ BecomeMonarch\n\
    T:Mode$ BecomeMonarch | ValidPlayer$ You | TriggerZones$ Battlefield | Execute$ Gain | TriggerDescription$ Text.\n\
    SVar:Gain:DB$ GainLife | LifeAmount$ 3\nOracle:Text.";
const CROWN: &str = "Name:Test Crown\nManaCost:0\nTypes:Instant\nA:SP$ BecomeMonarch | ValidTgts$ Player | SpellDescription$ Text.\nOracle:Text.";
const BEAST: &str = "Name:Test Royal Beast\nManaCost:G\nTypes:Creature Beast\nPT:2/3\nOracle:";
const BREAK: &str = "Name:Test Crumble\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Permanent | SpellDescription$ Text.\nOracle:Text.";
const SHADE: &str = "Name:Test Shade\nManaCost:0\nTypes:Instant\nA:SP$ Phases | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";

fn scenario(players: u8, extra: &[&str]) -> Scenario {
    let mut cards = vec![SIGIL, CROWN, BEAST, BREAK, SHADE];
    cards.extend_from_slice(extra);
    let mut sc = Scenario::new(
        GameConfig::commander(players),
        forge_test_catalog(&cards, &[]),
        141,
    );
    for p in 0..players {
        sc.library(PlayerId(p), "Forest", 12);
    }
    sc.turn(P0, Step::PostcombatMain);
    sc
}

fn advance(s: &mut Script, done: impl Fn(&Script) -> bool) {
    for _ in 0..160 {
        if done(s) {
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
    panic!("never arrived");
}

fn to_step(s: &mut Script, active: PlayerId, step: Step) {
    advance(s, |g| {
        g.st.turn.active == active && g.st.turn.step == step && g.kind() == ChoiceKind::Priority
    });
}

fn crown(s: &mut Script, target: PlayerId) {
    s.cast("Test Crown").target_player(target).pay().pass_all();
    assert_eq!(s.st.monarch, Some(target));
}

fn combat(s: &mut Script, defender: PlayerId) {
    s.pass_all();
    assert_eq!(s.kind(), ChoiceKind::DeclareAttackers);
    while s.kind() == ChoiceKind::DeclareAttackers {
        s.pick(
            "attack",
            |_, o| matches!(o,OptionDesc::Attack{defender:p,..} if *p==defender),
        );
    }
    advance(s, |g| {
        g.kind() == ChoiceKind::OrderTriggers || g.st.turn.step == Step::CombatDamage
    });
}

fn change_control(s: &mut Script, id: ObjectId, source: ObjectId) {
    let controller = s.st.object(source).controller;
    let card = s.st.object(source).card;
    execute(
        &mut s.st,
        GameAction::AddContinuous {
            source,
            controller,
            affected: vec![id],
            effects: vec![ContinuousEffect::GainControl],
            until_end_of_turn: false,
            card,
        },
    );
    assert_eq!(engine_core::layers::controller_of(&s.st, id), controller);
}

// CR 726.1–3, 603.2e. It is a designation, independent of its original
// grant. Becoming monarch twice doesn't generate a second trigger.
#[test]
fn takes_the_designation_once_and_keeps_it_after_the_grant_is_destroyed() {
    let mut sc = scenario(2, &[]);
    sc.cards(
        P0,
        Zone::Hand,
        &["Test Glowing Sigil", "Test Crown", "Test Crumble"],
    );
    let mut s = Script::new(sc.build());
    assert_eq!(s.st.monarch, None);
    assert_eq!(s.st.catalog.find("The monarch"), None);
    assert!(!s.st.catalog.defs.iter().any(|d| d.name == "The monarch"));
    s.cast("Test Glowing Sigil").pay().pass_all();
    assert_eq!(s.st.monarch, None);
    s.pass_all();
    assert_eq!(s.st.monarch, Some(P0));
    assert_eq!(s.st.player(P0).life, 40);
    s.pass_all();
    assert_eq!(s.st.player(P0).life, 43);
    crown(&mut s, P0);
    assert!(s.st.stack.is_empty());
    assert_eq!(s.count(|e| matches!(e, Event::BecameMonarch { .. })), 1);
    s.cast("Test Crumble")
        .target("Test Glowing Sigil")
        .pay()
        .pass_all();
    assert_eq!(s.st.monarch, Some(P0));
    assert_eq!(s.st.objects.len(), 27);
    s.pass_all();
    let v = player_view(&s.st, P1);
    assert_eq!(v.monarch, Some(P0));
    assert!(harness::text::board(&v).contains("monarch"));
    assert_eq!(v.stack.len(), 1);
    assert_eq!(v.stack[0].ability, Some(AbilityId::MONARCH_DRAW));
    assert_eq!(v.stack[0].card, CardDefId::MONARCH);
    assert_eq!(v.stack[0].ability_of, None);
    assert!(!s.st.objects.contains_key(&ObjectId::NO_SOURCE));
    assert_ne!(ObjectId::NO_SOURCE, HIDDEN);
    s.pass_all();
    assert_eq!(s.st.zones.hands[P0.index()].len(), 1);
    to_step(&mut s, P1, Step::End);
    assert!(s.st.stack.is_empty());
}

// CR 726.2. End step trigger remembers the player even after a response.
// A saved pending draw replays the same decisions and redacted events.
#[test]
fn the_original_monarch_draws_even_when_the_designation_changes_in_response() {
    let mut sc = scenario(2, &[]);
    sc.cards(P0, Zone::Hand, &["Test Crown", "Test Crown"]);
    let initial = sc.build();
    let mut events = EventView::new(&initial, Seat::Spectator);
    let mut narrator = harness::text::Narrator::new(
        initial.catalog.clone(),
        &seat_view(&initial, Seat::Spectator),
    );
    let mut s = Script::new(initial);
    crown(&mut s, P0);
    s.pass_all();
    let initial_view = events.redact(&s.events);
    assert!(initial_view.contains(&Event::BecameMonarch { player: P0 }));
    let labels = narrator.lines(&initial_view).join(" ");
    assert!(labels.contains("monarch"), "{labels}");
    assert!(
        !labels.contains(&ObjectId::NO_SOURCE.0.to_string()),
        "{labels}"
    );
    let mut replay = Script::new(harness::load_json(&harness::save_json(&s.st)).unwrap());
    let start = s.events.len();
    for g in [&mut s, &mut replay] {
        crown(g, P1);
        assert_eq!(g.st.stack[0].controller, P0);
        g.pass_all();
        assert_eq!(g.st.zones.hands[0].len(), 1);
        assert_eq!(g.st.zones.hands[1].len(), 0);
        assert_eq!(seat_view(&g.st, Seat::Spectator).monarch, Some(P1));
    }
    assert_eq!(s.st.state_hash(), replay.st.state_hash());
    assert_eq!(s.events[start..], replay.events);
    let shown = events.clone().redact(&s.events[start..]);
    assert_eq!(shown, events.redact(&replay.events));
    assert!(shown.contains(&Event::BecameMonarch { player: P1 }));
    assert!(shown.contains(&Event::Drew {
        player: P0,
        card: HIDDEN
    }));
}

#[test]
fn a_source_free_trigger_can_be_copied_or_countered_but_is_no_cards_ability() {
    let copy = "Name:Test Mirror\nManaCost:1\nTypes:Artifact\nA:AB$ CopySpellAbility | Cost$ T | TargetType$ Triggered | ValidTgts$ Card,Emblem | SpellDescription$ Text.\nOracle:Text.";
    let counter = "Name:Test Hush\nManaCost:0\nTypes:Instant\nA:SP$ Counter | TargetType$ Triggered | ValidTgts$ Card,Emblem | SpellDescription$ Text.\nOracle:Text.";
    let narrow = counter
        .replace("Hush", "Narrow")
        .replace("Card,Emblem", "Card");
    let mut sc = scenario(2, &[copy, counter, &narrow]);
    sc.card(P0, Zone::Hand, "Test Crown");
    sc.card(P1, Zone::Battlefield, "Test Mirror");
    sc.cards(P1, Zone::Hand, &["Test Narrow", "Test Hush"]);
    let mut s = Script::new(sc.build());
    crown(&mut s, P0);
    s.pass_all().pass();
    assert!(!s.can_cast("Test Narrow"));
    let draw = s.st.stack[0].id;
    s.activate("Test Mirror")
        .target_object(draw)
        .pay()
        .pass_all();
    assert_eq!(s.st.stack.len(), 2);
    assert_eq!(s.st.stack[1].controller, P1);
    assert_eq!(s.st.stack[1].facts.player, Some(P0));
    s.pass_all();
    assert_eq!(s.st.zones.hands[0].len(), 1);
    s.pass()
        .cast("Test Hush")
        .target_object(draw)
        .pay()
        .pass_all();
    assert!(s.st.stack.is_empty());
    assert_eq!(s.st.zones.hands[0].len(), 1);
}

// CR 726.2, 608.2h. The monarch is the trigger's controller. Resolve
// using the attacking creature's current controller or its last one.
#[test]
fn transfer_uses_the_creatures_controller_at_resolution_or_last_known() {
    for removal in [None, Some("Test Crumble"), Some("Test Shade")] {
        let mut sc = scenario(3, &[]);
        sc.turn(P0, Step::BeginningOfCombat);
        let id = sc.card(P0, Zone::Battlefield, "Test Royal Beast");
        let source = sc.card(P2, Zone::Battlefield, "Forest");
        sc.card(P0, Zone::Hand, "Test Crown");
        if let Some(name) = removal {
            sc.card(P0, Zone::Hand, name);
        }
        let mut s = Script::new(sc.build());
        crown(&mut s, P1);
        combat(&mut s, P1);
        assert_eq!(s.st.monarch, Some(P1));
        assert_eq!(s.st.player(P1).life, 38);
        let top = &player_view(&s.st, P0).stack[0];
        assert_eq!(top.ability, Some(AbilityId::MONARCH_TRANSFER));
        assert_eq!(top.ability_of, None);
        assert_eq!(top.controller, P1);
        assert_eq!(top.about, Some(id));
        change_control(&mut s, id, source);
        if let Some(name) = removal {
            s.cast(name).target_object(id).pay().pass_all();
            assert!(!s.st.zones.battlefield.contains(&id));
        }
        let mut replay = Script::new(harness::load_json(&harness::save_json(&s.st)).unwrap());
        for g in [&mut s, &mut replay] {
            g.pass_all();
            assert_eq!(g.st.monarch, Some(P2));
        }
        assert_eq!(s.st.state_hash(), replay.st.state_hash());
    }
}

// CR 603.2c, 603.3b. One source-free ability per creature. The monarch
// orders the abilities. The last to resolve determines who keeps it.
#[test]
fn simultaneous_hits_are_ordered_by_the_defending_monarch() {
    let bird = BEAST
        .replace("Royal Beast", "Royal Bird")
        .replace("Creature Beast", "Creature Bird");
    let mut sc = scenario(3, &[&bird]);
    sc.turn(P0, Step::BeginningOfCombat);
    let ids = sc.cards(
        P0,
        Zone::Battlefield,
        &["Test Royal Bird", "Test Royal Beast"],
    );
    let source = sc.card(P2, Zone::Battlefield, "Forest");
    sc.card(P0, Zone::Hand, "Test Crown");
    let mut s = Script::new(sc.build());
    crown(&mut s, P1);
    combat(&mut s, P1);
    assert_eq!(s.kind(), ChoiceKind::OrderTriggers);
    assert_eq!(s.who(), P1);
    let order: Vec<usize> = ids
        .iter()
        .map(|id| {
            s.options()
                .iter()
                .position(|o| matches!(o,OptionDesc::MonarchTrigger{creature:Some(c)} if c==id))
                .unwrap()
        })
        .collect();
    let view = player_view(&s.st, P1);
    assert!(harness::text::option_line(&view, &s.options()[order[0]]).contains("Bird"));
    assert!(harness::text::option_line(&view, &s.options()[order[1]]).contains("Beast"));
    s.respond(Response::Order(order));
    assert!(s.st.stack.iter().all(|t| t.controller == P1));
    change_control(&mut s, ids[0], source);
    s.pass_all();
    assert_eq!(s.st.monarch, Some(P0));
    s.pass_all();
    assert_eq!(s.st.monarch, Some(P2));
}

// A single point of noncombat damage or combat damage to someone other
// than the monarch never transfers it. The game can also have no monarch.
#[test]
fn there_must_be_a_monarch_and_combat_damage_to_that_player() {
    let ping = "Name:Test Royal Pinger\nManaCost:0\nTypes:Creature Bird\nPT:1/1\nA:AB$ DealDamage | Cost$ T | ValidTgts$ Player | NumDmg$ 1 | SpellDescription$ Text.\nOracle:Text.";
    for designate in [false, true] {
        let mut sc = scenario(3, &[ping]);
        sc.turn(P0, Step::BeginningOfCombat);
        sc.cards(
            P0,
            Zone::Battlefield,
            &["Test Royal Pinger", "Test Royal Beast"],
        );
        sc.card(P0, Zone::Hand, "Test Crown");
        let mut s = Script::new(sc.build());
        if designate {
            crown(&mut s, P2);
        }
        s.activate("Test Royal Pinger")
            .target_player(P2)
            .pay()
            .pass_all();
        assert!(s.st.stack.is_empty());
        combat(&mut s, P1);
        assert!(s.st.stack.is_empty());
        assert_eq!(s.st.monarch, designate.then_some(P2));
        assert_eq!(s.st.player(P1).life, 38);
        assert_eq!(s.st.player(P2).life, 39);
        to_step(&mut s, P0, Step::End);
        assert!(s.st.stack.is_empty());
    }
}

// Lethal combat damage makes the monarch leave before its transfer trigger
// can be stacked. The active player becomes monarch immediately (726.4).
#[test]
fn lethal_damage_skips_stacking_the_departed_players_trigger() {
    let mut sc = scenario(3, &[]);
    sc.turn(P0, Step::BeginningOfCombat);
    sc.life(P1, 1);
    sc.card(P0, Zone::Battlefield, "Test Royal Beast");
    sc.card(P0, Zone::Hand, "Test Crown");
    let mut s = Script::new(sc.build());
    crown(&mut s, P1);
    combat(&mut s, P1);
    assert!(!s.st.in_game(P1));
    assert_eq!(s.st.monarch, Some(P0));
    assert!(s.st.stack.is_empty());
    assert!(s.st.pending_triggers.is_empty());
    assert_eq!(
        s.count(|e| matches!(
            e,
            Event::Triggered {
                controller: P1,
                ability: AbilityId::MONARCH_TRANSFER,
                ..
            }
        )),
        1
    );
    assert_eq!(
        s.count(|e| matches!(
            e,
            Event::AbilityActivated {
                text: AbilityId::MONARCH_TRANSFER,
                ..
            }
        )),
        0
    );
}

// CR 726.4, 800.4j. Losses in a batch are simultaneous and the active
// player can have left in an earlier batch during this same turn.
#[test]
fn losing_an_active_or_nonactive_monarch_in_multiplayer() {
    let lose = |player| Proposed::LoseGame {
        player,
        reason: LossReason::ZeroLife,
    };
    for (holder, lost, expected) in [
        (P1, vec![P1], P0),
        (P0, vec![P0], P1),
        (P1, vec![P1, P0], P2),
        (P0, vec![P1, P0], P2),
    ] {
        let mut sc = scenario(4, &[]);
        sc.card(expected, Zone::Battlefield, "Test Glowing Sigil");
        let mut st = sc.build();
        perform_batch(&mut st, vec![Proposed::BecomeMonarch { player: holder }]);
        assert_eq!(st.monarch, Some(holder));
        perform_batch(&mut st, lost.into_iter().map(lose).collect());
        assert_eq!(st.monarch, Some(expected));
        assert_eq!(st.pending_triggers.len(), 1);
        assert_eq!(st.pending_triggers[0].controller, expected);
    }
    let mut st = scenario(4, &[]).build();
    perform_batch(&mut st, vec![Proposed::BecomeMonarch { player: P1 }]);
    perform_batch(&mut st, vec![lose(P0)]);
    assert_eq!(st.monarch, Some(P1));
    perform_batch(&mut st, vec![lose(P1)]);
    assert_eq!(st.monarch, Some(P2));
}

// CheckDefinedPlayer is an intervening if. It must be satisfied twice.
// By contrast a Branch, or a Count$ expression in an instruction, checks at
// resolution only. Neither you nor an opponent is monarch before the first grant.
#[test]
fn conditional_upkeeps_are_rechecked_and_do_not_trigger_without_a_monarch() {
    let court = "Name:Test Royal Gate\nManaCost:1\nTypes:Artifact\n\
        T:Mode$ Phase | Phase$ Upkeep | ValidPlayer$ You | TriggerZones$ Battlefield | CheckDefinedPlayer$ You.isMonarch | Execute$ TrigGate | TriggerDescription$ Text.\n\
        SVar:TrigGate:DB$ GainLife | LifeAmount$ 2\nOracle:Text.";
    for (check, holder) in [("You", P0), ("Opponent", P1)] {
        let gate = court.replace("You.isMonarch", &format!("{check}.isMonarch"));
        let mut sc = scenario(2, &[&gate]);
        sc.turn(P1, Step::End);
        sc.card(P0, Zone::Battlefield, "Test Royal Gate");
        sc.card(P1, Zone::Hand, "Test Crown");
        sc.card(P0, Zone::Hand, "Test Crown");
        let mut s = Script::new(sc.build());
        to_step(&mut s, P0, Step::Upkeep);
        assert!(s.st.stack.is_empty());
        to_step(&mut s, P1, Step::End);
        crown(&mut s, holder);
        to_step(&mut s, P0, Step::Upkeep);
        assert_eq!(s.st.stack.len(), 1);
        crown(&mut s, if holder == P0 { P1 } else { P0 });
        s.pass_all();
        assert_eq!(s.st.player(P0).life, 40);
        assert!(s.st.stack.is_empty());
    }
}

#[test]
fn token_branch_and_conditional_amount_see_the_designation_on_resolution() {
    let court = "Name:Test Rookery\nManaCost:1\nTypes:Enchantment\n\
        T:Mode$ Phase | Phase$ Upkeep | ValidPlayer$ You | TriggerZones$ Battlefield | Execute$ TrigNest | TriggerDescription$ Text.\n\
        SVar:TrigNest:DB$ Branch | BranchConditionSVar$ X | TrueSubAbility$ Big | FalseSubAbility$ Small\n\
        SVar:Small:DB$ Token | TokenScript$ w_1_1_moth\n\
        SVar:Big:DB$ Token | TokenScript$ w_4_4_eagle\n\
        SVar:X:Count$Monarch.1.0\nOracle:Text.";
    let moth = "Name:Test Moth\nManaCost:no cost\nColors:white\nTypes:Creature Insect\nPT:1/1\nOracle:Text.";
    let eagle = "Name:Test Eagle\nManaCost:no cost\nColors:white\nTypes:Creature Bird\nPT:4/4\nOracle:Text.";
    let blessing = "Name:Test Scepter\nManaCost:0\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ X | SpellDescription$ Text.\nSVar:X:Count$Monarch.7.2\nOracle:Text.";
    for (holder, expected, gain) in [(P0, "Test Eagle", 7), (P1, "Test Moth", 2)] {
        let cat = forge_test_catalog(
            &[court, blessing, CROWN],
            &[("w_1_1_moth", moth), ("w_4_4_eagle", eagle)],
        );
        let mut sc = Scenario::new(GameConfig::commander(2), cat, 141);
        sc.turn(P1, Step::End);
        sc.card(P0, Zone::Battlefield, "Test Rookery");
        sc.cards(P0, Zone::Hand, &["Test Crown", "Test Scepter"]);
        let mut s = Script::new(sc.build());
        to_step(&mut s, P0, Step::Upkeep);
        assert_eq!(s.st.stack.len(), 1);
        s.cast("Test Scepter").pay();
        crown(&mut s, holder);
        s.pass_all().pass_all();
        assert_eq!(s.st.player(P0).life, 40 + gain);
        assert!(s.find(P0, Zone::Battlefield, expected).is_some());
        assert_eq!(s.st.zones.battlefield.len(), 2);
    }
}

// A tap can finance a two-mana spell with a single land only under
// the right designation. The static ability updates in the same action.
#[test]
fn the_designation_updates_the_layer_walk_and_mana_payment_planner() {
    let orchard = "Name:Test Orchard\nManaCost:1\nTypes:Enchantment\n\
        S:Mode$ Continuous | Affected$ Permanent.YouCtrl | AddKeyword$ Hexproof | Condition$ Monarch | Description$ Text.\n\
        T:Mode$ TapsForMana | ValidCard$ Land | Activator$ You | CheckDefinedPlayer$ You.isMonarch | Execute$ TrigMana | TriggerZones$ Battlefield | Static$ True | TriggerDescription$ Text.\n\
        SVar:TrigMana:DB$ Mana | Produced$ Combo Any | Amount$ 1\nOracle:Text.";
    let bear = BEAST
        .replace("ManaCost:G", "ManaCost:G U")
        .replace("Royal", "Blue");
    let mut sc = scenario(2, &[orchard, &bear]);
    let forest = sc.card(P0, Zone::Battlefield, "Forest");
    sc.card(P0, Zone::Battlefield, "Test Orchard");
    sc.cards(
        P0,
        Zone::Hand,
        &["Test Blue Beast", "Test Crown", "Test Crown", "Test Crown"],
    );
    let mut s = Script::new(sc.build());
    for p in [None, Some(P0), Some(P1), Some(P0)] {
        if let Some(p) = p {
            crown(&mut s, p);
        }
        assert_eq!(
            engine_core::layers::chars(&s.st, forest).has(Keyword::Hexproof),
            p == Some(P0)
        );
        assert_eq!(s.can_cast("Test Blue Beast"), p == Some(P0));
    }
    s.cast("Test Blue Beast").pay().pass_all();
    assert!(s.find(P0, Zone::Battlefield, "Test Blue Beast").is_some());
    assert!(s.st.object(forest).tapped);
    assert_eq!(s.st.player(P0).mana_pool.total(), 0);
}

#[test]
fn the_historical_check_and_triggered_player_survive_a_second_change() {
    let witness = "Name:Test Witness\nManaCost:1\nTypes:Artifact\n\
        T:Mode$ BecomeMonarch | ValidPlayer$ Opponent | BeginTurn$ You | TriggerZones$ Battlefield | Execute$ TrigFine | TriggerDescription$ Text.\n\
        SVar:TrigFine:DB$ LoseLife | Defined$ TriggeredPlayer | LifeAmount$ 2\nOracle:Text.";
    let mut sc = scenario(3, &[witness]);
    sc.card(P0, Zone::Battlefield, "Test Witness");
    sc.cards(P0, Zone::Hand, &["Test Crown"; 3]);
    sc.cards(P1, Zone::Hand, &["Test Crown"; 2]);
    let mut s = Script::new(sc.build());
    crown(&mut s, P0);
    crown(&mut s, P2);
    assert!(s.st.stack.is_empty());
    crown(&mut s, P0);
    to_step(&mut s, P1, Step::Upkeep);
    assert_eq!(s.st.monarch_at_turn_start, Some(P0));
    crown(&mut s, P2);
    assert_eq!(s.st.stack.len(), 1);
    crown(&mut s, P1);
    assert_eq!(s.st.stack.len(), 2);
    s.pass_all().pass_all();
    assert_eq!(s.st.player(P1).life, 38);
    assert_eq!(s.st.player(P2).life, 38);
}

fn recovery(amount: &str, low: &str, high: &str) -> String {
    format!(
        "Name:Test Reprise\nManaCost:0\nTypes:Instant\n\
        A:SP$ ChangeZone | Origin$ Graveyard | Destination$ Hand | ValidTgts$ Creature.YouOwn | ConditionCheckSVar$ X | ConditionSVarCompare$ {low} | SubAbility$ Raise | SpellDescription$ Text.\n\
        SVar:Raise:DB$ ChangeZone | Defined$ Targeted | Origin$ Graveyard | Destination$ Battlefield | ConditionCheckSVar$ X | ConditionSVarCompare$ {high}\n\
        SVar:X:{amount}\nOracle:Text."
    )
}

#[test]
fn the_same_graveyard_target_returns_to_exactly_one_destination() {
    let card = recovery("Count$Monarch.1.0", "LT1", "GE1");
    for (who, to) in [(P0, Zone::Battlefield), (P1, Zone::Hand)] {
        let mut sc = scenario(2, &[&card]);
        let id = sc.card(P0, Zone::Graveyard, "Test Royal Beast");
        sc.cards(P0, Zone::Hand, &["Test Reprise", "Test Crown"]);
        let mut s = Script::new(sc.build());
        s.cast("Test Reprise").target_object(id).pay();
        assert_eq!(s.st.stack[0].all_targets().count(), 1);
        crown(&mut s, who);
        s.pass_all();
        assert!(s.find(P0, to, "Test Royal Beast").is_some());
        assert_eq!(
            s.count(|e| matches!(e,Event::ZoneChange{old,..} if *old==id)),
            1
        );
    }
    let card = recovery("Count$ValidGraveyard Card.YouOwn", "LE1", "GE2");
    for (n, to) in [(0, Zone::Hand), (1, Zone::Battlefield)] {
        let mut sc = scenario(2, &[&card]);
        sc.cards(P0, Zone::Graveyard, &vec!["Forest"; n]);
        let id = sc.card(P0, Zone::Graveyard, "Test Royal Beast");
        sc.card(P0, Zone::Hand, "Test Reprise");
        let mut s = Script::new(sc.build());
        s.cast("Test Reprise").target_object(id).pay().pass_all();
        assert!(s.find(P0, to, "Test Royal Beast").is_some());
    }
}

#[test]
fn unsupported_parameters_and_nonexclusive_destinations_stay_blocked() {
    for input in [
        CROWN.replace("ValidTgts$ Player", "Defined$ Player"),
        CROWN.replace("ValidTgts$ Player", "Defined$ Opponent"),
        CROWN.replace("ValidTgts$ Player", "ValidTgts$ Player | TargetMax$ 2"),
        CROWN.replace("ValidTgts$ Player", "ValidTgts$ Creature"),
        CROWN.replace("ValidTgts$ Player", "ValidTgts$ Player | Defined$ You"),
        CROWN.replace(
            "ValidTgts$ Player",
            "ValidTgts$ Player | RememberPlayer$ True",
        ),
        SIGIL.replace("ValidPlayer$ You", "ValidPlayer$ You | BeginTurn$ Invalid"),
        SIGIL.replace(
            "ValidPlayer$ You",
            "ValidPlayer$ You | CheckDefinedPlayer$ You.isMonarch+Other",
        ),
        SIGIL.replace(
            "ValidPlayer$ You",
            "ValidPlayer$ You | CheckDefinedPlayer$ You.isMonarch | NoResolvingCheck$ True",
        ),
        recovery("Count$Monarch.1.0", "LE1", "GE1"),
        recovery("Count$Monarch.1.0", "EQ0", "GE2"),
        recovery("Count$Monarch.1.0.2", "LT1", "GE1"),
        recovery("Count$Monarch.X.0", "LT1", "GE1"),
        recovery("Count$Monarch.1.0", "LT1", "GE1")
            .replace("Defined$ Targeted", "Defined$ Targeted | Tapped$ True"),
    ] {
        assert!(!forge_test_blockers(&input).is_empty(), "{input}");
    }
}

#[test]
fn preventing_combat_damage_prevents_transfer() {
    let screen = "Name:Test Curtain\nManaCost:1\nTypes:Enchantment\n\
        R:Event$ DamageDone | ActiveZones$ Battlefield | ValidTarget$ You | Prevent$ True | Description$ Text.\nOracle:Text.";
    let mut sc = scenario(2, &[screen]);
    sc.turn(P0, Step::BeginningOfCombat);
    sc.card(P1, Zone::Battlefield, "Test Curtain");
    sc.card(P0, Zone::Hand, "Test Crown");
    sc.card(P0, Zone::Battlefield, "Test Royal Beast");
    let mut s = Script::new(sc.build());
    crown(&mut s, P1);
    combat(&mut s, P1);
    assert!(s.st.stack.is_empty());
    assert_eq!(s.st.monarch, Some(P1));
    assert_eq!(s.st.player(P1).life, 40);
    assert_eq!(s.count(|e| matches!(e, Event::DamagePrevented { .. })), 1);
}

#[test]
fn a_departing_active_monarch_takes_the_stacked_draw_with_them() {
    let loss = "Name:Test Abdicate\nManaCost:0\nTypes:Instant\nA:SP$ LoseLife | LifeAmount$ 40 | SpellDescription$ Text.\nOracle:Text.";
    let mut sc = scenario(3, &[loss]);
    sc.cards(P0, Zone::Hand, &["Test Crown", "Test Abdicate"]);
    let mut s = Script::new(sc.build());
    crown(&mut s, P0);
    s.pass_all();
    assert_eq!(s.st.stack.len(), 1);
    s.cast("Test Abdicate").pay().pass_all();
    assert!(!s.st.in_game(P0));
    assert!(s.st.stack.is_empty());
    assert_eq!(s.st.monarch, Some(P1));
    assert_eq!(s.count(|e| matches!(e, Event::Drew { .. })), 0);
    s.st.check_invariants().unwrap();
}

#[test]
fn an_optional_hand_branch_offers_a_single_card_choice() {
    let orchard = "Name:Test Sower\nManaCost:1\nTypes:Enchantment\n\
        T:Mode$ Phase | Phase$ Upkeep | ValidPlayer$ You | TriggerZones$ Battlefield | OptionalDecider$ You | Execute$ Choice | TriggerDescription$ Text.\n\
        SVar:Choice:DB$ Branch | BranchConditionSVar$ X | TrueSubAbility$ Big | FalseSubAbility$ Small\n\
        SVar:Small:DB$ ChangeZone | Origin$ Hand | Destination$ Battlefield | ChangeType$ Land.YouOwn\n\
        SVar:Big:DB$ ChangeZone | Origin$ Hand | Destination$ Battlefield | ChangeType$ Creature.YouOwn,Land.YouOwn\n\
        SVar:X:Count$Monarch.1.0\nOracle:Text.";
    for hero in [true, false] {
        let mut sc = scenario(2, &[orchard]);
        sc.turn(P1, Step::End);
        sc.card(P0, Zone::Battlefield, "Test Sower");
        sc.cards(
            P0,
            Zone::Hand,
            &["Test Royal Beast", "Forest", "Test Crown"],
        );
        let mut s = Script::new(sc.build());
        to_step(&mut s, P0, Step::Upkeep);
        crown(&mut s, if hero { P0 } else { P1 });
        s.pass_all();
        assert_ne!(s.kind(), ChoiceKind::MayAbility);
        let beast = |s: &Script, o: &OptionDesc| matches!(o, OptionDesc::Card{card} if s.name(*card)=="Test Royal Beast");
        assert_eq!(s.has(beast), hero);
        if hero {
            s.pick("beast", beast);
        } else {
            s.respond(Response::Pick(vec![]));
        }
        assert_eq!(
            s.find(P0, Zone::Battlefield, "Test Royal Beast").is_some(),
            hero
        );
    }
}
