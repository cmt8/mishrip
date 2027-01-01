//! D-1164. Check each damaged player twice and lose only the current difference.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, Response, testing::Scenario, turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const SEER: &str = "Name:Test Amber Seer\nManaCost:0\nTypes:Legendary Planeswalker Ajani\nLoyalty:3\n\
 A:AB$ Effect | Cost$ SubCounter<3/LOYALTY> | Planeswalker$ True | Ultimate$ True | Name$ Emblem — Test Amber Seer | Triggers$ Stalk | Duration$ Permanent | SpellDescription$ Text.\n\
 SVar:Stalk:Mode$ DamageDoneOnce | ValidSource$ Creature.YouCtrl | ValidTarget$ Player | CombatDamage$ True | CheckSVar$ Total | SVarCompare$ LT5 | Execute$ Suffer | TriggerZones$ Command | TriggerDescription$ Whenever an opponent is dealt combat damage by one or more creatures you control, if that player lost less than 5 life this turn, they lose life equal to the difference.\n\
 SVar:Suffer:DB$ LoseLife | Defined$ TriggeredTarget | LifeAmount$ Gap\n\
 SVar:Total:TriggeredTarget$LifeLostThisTurn\nSVar:Gap:SVar$Total/NMinus.5\n\
 Oracle:−3: You get an emblem with \"Whenever an opponent is dealt combat damage by one or more creatures you control, if that player lost less than 5 life this turn, they lose life equal to the difference.\"";
const FOX: &str = "Name:Test Amber Fox\nManaCost:G\nTypes:Creature Fox\nPT:1/1\nOracle:";
const LOSS: &str = "Name:Test Amber Toll\nManaCost:0\nTypes:Instant\nA:SP$ LoseLife | ValidTgts$ Player | LifeAmount$ 2 | SpellDescription$ Text.\nOracle:Text.";
const HEAL: &str = "Name:Test Amber Dawn\nManaCost:0\nTypes:Instant\nA:SP$ GainLife | ValidTgts$ Player | LifeAmount$ 2 | SpellDescription$ Text.\nOracle:Text.";
const BURN: &str = "Name:Test Amber Flare\nManaCost:0\nTypes:Instant\nA:SP$ DealDamage | ValidTgts$ Any | NumDmg$ 4 | SpellDescription$ Text.\nOracle:Text.";
fn game(opponents: &[PlayerId], prior: bool, infect: bool) -> Script {
    let fox = if infect {
        FOX.replace("PT:1/1", "PT:1/1\nK:Infect")
    } else {
        FOX.to_owned()
    };
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[SEER, &fox, LOSS, HEAL, BURN], &[]),
        1164,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B, C] {
        sc.library(p, "Forest", 10);
    }
    let source = sc.card(A, Hand, "Test Amber Seer");
    sc.cards(
        A,
        Hand,
        &["Test Amber Toll", "Test Amber Dawn", "Test Amber Flare"],
    );
    for p in [B, C] {
        sc.card(p, Battlefield, "Test Amber Fox");
    }
    let ids: Vec<_> = opponents
        .iter()
        .map(|_| sc.card(A, Battlefield, "Test Amber Fox"))
        .collect();
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(source)).join(" ");
    assert!(
        text.contains("deal combat damage to an opponent")
            && text.contains("if that player lost less than 5 life this turn")
            && text.contains("life equal to the difference"),
        "{text}"
    );
    s.cast("Test Amber Seer")
        .pass_all()
        .activate("Test Amber Seer")
        .pay()
        .pass_all();
    assert!(s.find(A, Graveyard, "Test Amber Seer").is_some());
    assert_eq!(
        s.count(|e| matches!(e, Event::EmblemCreated { player: A, .. })),
        1
    );
    if prior {
        s.cast("Test Amber Flare").target_player(B).pass_all();
        assert!(s.st.stack.is_empty());
    }
    s.pass_all().pass_all();
    for (attacker, &defender) in ids.into_iter().zip(opponents) {
        s.pick("attack", |_, o| {
            *o == OptionDesc::Attack { attacker, defender }
        });
    }
    if s.kind() == ChoiceKind::DeclareAttackers {
        s.respond(Response::Pick(vec![]));
    }
    s.pass_all();
    while s.kind() == ChoiceKind::DeclareBlockers {
        s.respond(Response::Pick(vec![]));
    }
    s.pass_all();
    if s.kind() == ChoiceKind::OrderTriggers {
        s.respond(Response::Order((0..s.options().len()).collect()));
    }
    s
}
#[test]
fn one_per_recipient_including_the_ones_dealt_damage_by_multiple_attackers() {
    let mut s = game(&[B, B, C], false, false);
    assert_eq!(s.st.stack.len(), 2);
    assert_eq!(s.st.player(B).life, 38);
    assert_eq!(s.st.player(C).life, 39);
    s.pass_all().pass_all();
    assert_eq!(s.st.player(A).life, 40);
    for p in [B, C] {
        assert_eq!(s.st.player(p).life, 35);
    }
}
#[test]
fn gross_loss_is_checked_again_even_if_the_recipient_has_gained_life() {
    let mut s = game(&[B], false, false);
    s.cast("Test Amber Toll")
        .target_player(B)
        .pass_all()
        .cast("Test Amber Dawn")
        .target_player(B)
        .pass_all();
    assert_eq!(s.st.player(B).life_lost_this_turn, 3);
    let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
    for t in [&mut s, &mut replay] {
        t.pass_all();
        assert_eq!(t.st.player(B).life, 37);
    }
    assert_eq!(save_json(&s.st), save_json(&replay.st));
}
#[test]
fn meeting_the_threshold_suppresses_the_trigger_or_its_resolution() {
    let mut s = game(&[B, C], true, false);
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all();
    for p in [B, C] {
        assert_eq!(s.st.player(p).life, 35);
    }
    let mut s = game(&[B, B], false, false);
    assert_eq!(s.st.stack.len(), 1);
    s.cast("Test Amber Flare")
        .target_player(B)
        .pass_all()
        .pass_all();
    assert_eq!(s.st.player(B).life, 34);
}
#[test]
fn infect_hits_trigger_without_an_initial_loss() {
    let mut s = game(&[B], false, true);
    assert_eq!(s.st.player(B).life, 40);
    assert_eq!(s.st.player(B).counters_of(CounterKind::POISON), 1);
    s.pass_all();
    assert_eq!(s.st.player(B).life, 35);
}
#[test]
fn reject_other_recipients_checks_and_mismatched_operands() {
    for bad in [
        SEER.replace("NMinus.5", "NMinus.6"),
        SEER.replace("LT5", "LE5"),
        SEER.replace("LifeLostThisTurn", "LifeGainedThisTurn"),
        SEER.replace("TriggeredTarget |", "You |"),
        SEER.replace("DamageDoneOnce", "DamageDealtOnce"),
        SEER.replace("an opponent is dealt", "a player is dealt"),
        SEER.replace("CombatDamage$ True", "CombatDamage$ False"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
