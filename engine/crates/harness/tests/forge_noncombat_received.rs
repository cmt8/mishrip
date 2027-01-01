//! D-923. CR 120.4, 601.2f, 608.2b and 800.4i.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, Response, player_view, stack::Target,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const NAME: &str = "Test Furnace Hound";
const HOUND: &str = "Name:Test Furnace Hound\nManaCost:5 R\nTypes:Creature Dog\nPT:4/6\n\
 S:Mode$ ReduceCost | ValidCard$ Card.Self | Type$ Spell | Amount$ Total | EffectZone$ All | Description$ Text.\n\
 SVar:Total:PlayerCountRegisteredOpponents$NonCombatDamageDealtThisTurn\n\
 T:Mode$ DamageDone | ValidSource$ Card.YouCtrl,Emblem.YouCtrl | ValidTarget$ Opponent | CombatDamage$ False | TriggerZones$ Battlefield | Execute$ Lash | TriggerDescription$ Text.\n\
 SVar:Lash:DB$ DealDamage | ValidTgts$ Creature,Planeswalker | TargetsWithDefinedController$ TriggeredTarget | NumDmg$ N\nSVar:N:TriggerCount$DamageAmount\nOracle:Text.";
const HIT: &str = "Name:Test Forge Spark\nManaCost:0\nTypes:Instant\nA:SP$ DealDamage | ValidTgts$ Any | NumDmg$ 3 | SpellDescription$ Text.\nOracle:Text.";
const VENOM: &str = "Name:Test Forge Venom\nManaCost:0\nTypes:Instant\nK:Infect\nA:SP$ DealDamage | ValidTgts$ Any | NumDmg$ 2 | SpellDescription$ Text.\nOracle:Text.";
const WARD: &str = "Name:Test Forge Ice\nManaCost:0\nTypes:Instant\nA:SP$ PreventDamage | ValidTgts$ Any | Amount$ 1 | SpellDescription$ Text.\nOracle:Text.";
const DRAIN: &str = "Name:Test Forge Price\nManaCost:0\nTypes:Instant\nA:SP$ LoseLife | ValidTgts$ Player | LifeAmount$ 7 | SpellDescription$ Text.\nOracle:Text.";
const TAKE: &str = "Name:Test Forge Theft\nManaCost:0\nTypes:Instant\nA:SP$ GainControl | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const FOX: &str = "Name:Test Forge Fox\nManaCost:0\nTypes:Creature Fox\nPT:6/5\nOracle:";
const WALKER: &str = "Name:Test Forge Master\nManaCost:1\nTypes:Legendary Planeswalker Toy\nLoyalty:5\n\
 A:AB$ Draw | Cost$ AddCounter<0/LOYALTY> | Planeswalker$ True | NumCards$ 1 | SpellDescription$ Text.\nOracle:Text.";
fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[HOUND, HIT, VENOM, WARD, DRAIN, TAKE, FOX, WALKER], &[]),
        923,
    );
    for p in [A, B, C] {
        sc.library(p, "Mountain", 10);
    }
    sc.turn(A, Step::PrecombatMain);
    sc.card(A, Battlefield, "Mountain");
    sc.cards(A, Hand, &[NAME, "Test Forge Spark", "Test Forge Spark"]);
    sc
}
#[test]
fn count_damage_to_all_opponents_even_when_the_source_belongs_to_another_player() {
    let mut sc = scene();
    sc.card(B, Hand, "Test Forge Venom");
    let mut s = Script::new(sc.build());
    let id = s.find(A, Hand, NAME).unwrap();
    assert!(
        rules_text(s.st.card_def(id))
            .join(" ")
            .contains("total noncombat damage")
    );
    s.cast("Test Forge Spark").target_player(B).pass_all();
    assert!(!s.can_cast(NAME));
    s.pass()
        .cast("Test Forge Venom")
        .target_player(C)
        .pass_all();
    assert_eq!(s.st.player(C).life, 40);
    let view = player_view(&s.st, A);
    assert_eq!(
        view.players[B.index()].noncombat_damage_received_this_turn,
        3
    );
    assert_eq!(
        view.players[C.index()].noncombat_damage_received_this_turn,
        2
    );
    let mut restored = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut restored] {
        assert!(g.can_cast(NAME));
        g.cast(NAME).pay().pass_all();
        assert!(g.find(A, Battlefield, NAME).is_some());
    }
    assert_eq!(s.st.state_hash(), restored.st.state_hash());
}
#[test]
fn prevented_self_and_direct_life_loss_are_excluded() {
    let mut sc = scene();
    sc.cards(
        A,
        Hand,
        &["Test Forge Price", "Test Forge Ice", "Test Forge Venom"],
    );
    let mut s = Script::new(sc.build());
    s.cast("Test Forge Price").target_player(B).pass_all();
    s.cast("Test Forge Spark").target_player(A).pass_all();
    s.cast("Test Forge Ice").target_player(C).pass_all();
    s.cast("Test Forge Spark").target_player(C).pass_all();
    s.cast("Test Forge Venom").target_player(B).pass_all();
    assert_eq!(s.st.player(A).noncombat_damage_received_this_turn, 3);
    assert_eq!(s.st.player(B).noncombat_damage_received_this_turn, 2);
    assert_eq!(s.st.player(C).noncombat_damage_received_this_turn, 2);
    assert!(!s.can_cast(NAME));
}
#[test]
fn combat_is_separate_and_a_new_turn_clears_both_totals() {
    let mut sc = scene();
    sc.card(A, Battlefield, "Test Forge Fox");
    let mut s = Script::new(sc.build());
    s.cast("Test Forge Spark").target_player(B).pass_all();
    let mut checked = false;
    for _ in 0..120 {
        match s.kind() {
            ChoiceKind::Priority if s.st.turn.active == B => {
                assert!(checked);
                assert_eq!(s.st.player(B).noncombat_damage_received_this_turn, 0);
                return;
            }
            ChoiceKind::Priority if s.st.turn.step == Step::PostcombatMain => {
                checked = true;
                assert_eq!(s.st.player(B).damage_received_this_turn, 9);
                assert_eq!(s.st.player(B).noncombat_damage_received_this_turn, 3);
                assert!(!s.can_cast(NAME));
                s.pass()
            }
            ChoiceKind::Priority => s.pass(),
            ChoiceKind::DeclareAttackers => s.pick("attack", |_, o| {
                matches!(o, OptionDesc::Attack { defender: B, .. })
            }),
            ChoiceKind::DeclareBlockers => s.respond(Response::Pick(vec![])),
            k => panic!("{k:?}"),
        };
    }
    panic!("next turn did not start")
}
#[test]
fn damage_to_an_eliminated_opponent_still_counts_this_turn() {
    let mut sc = scene();
    sc.life(B, 2);
    let mut s = Script::new(sc.build());
    s.cast("Test Forge Spark").target_player(B).pass_all();
    assert!(s.st.player(B).has_lost);
    s.cast("Test Forge Spark").target_player(C).pass_all();
    assert!(s.can_cast(NAME));
    s.cast(NAME).pay().pass_all();
    assert!(s.find(A, Battlefield, NAME).is_some());
}
#[test]
fn the_damaged_opponent_must_control_the_target_at_selection_and_resolution() {
    let mut sc = scene();
    sc.card(A, Battlefield, NAME);
    sc.cards(B, Battlefield, &["Test Forge Fox", "Test Forge Master"]);
    let fox = sc.card(C, Battlefield, "Test Forge Fox");
    let walker = sc.card(C, Battlefield, "Test Forge Master");
    sc.counters(walker, CounterKind::LOYALTY, 5);
    sc.card(A, Hand, "Test Forge Theft");
    let mut s = Script::new(sc.build());
    s.cast("Test Forge Spark").target_player(C).pass_all();
    assert_eq!(s.options().len(), 2);
    for id in [fox, walker] {
        assert!(s.has(|_, o| matches!(o,OptionDesc::Target{target:Target::Object(t)} if *t==id)));
    }
    let mut other = Script::new(load_json(&save_json(&s.st)).unwrap());
    other.target_object(walker).pass_all();
    assert_eq!(other.st.object(walker).counters_of(CounterKind::LOYALTY), 2);
    s.target_object(fox)
        .cast("Test Forge Theft")
        .target_object(fox)
        .pay()
        .pass_all()
        .pass_all();
    assert_eq!(s.st.object(fox).damage_marked, 0);
}
#[test]
fn reject_other_totals_and_unbound_or_qualified_targets() {
    for card in [
        HOUND.replace(
            "NonCombatDamageDealtThisTurn",
            "NonCombatDamageDealtThisTurn/Twice",
        ),
        HOUND.replace("PlayerCountRegisteredOpponents", "PlayerCountPlayers"),
        HOUND.replace("TriggeredTarget", "TriggeredActivator"),
        HOUND.replace("Creature,Planeswalker", "Creature.YouCtrl,Planeswalker"),
        HOUND.replace("Creature,Planeswalker", "Player"),
    ] {
        assert!(!forge_test_blockers(&card).is_empty(), "{card}");
    }
}
