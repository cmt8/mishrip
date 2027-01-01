//! D-194. Invented cards. See docs/rules-notes/d194-extra-phases.md.
use card_model::AddedPhase;
use engine_core::testing::Scenario;
use engine_core::turn::Step;
use engine_core::zones::Zone;
use engine_core::{ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, Response, player_view};
use harness::script::Script;
use harness::{forge_test_blockers, forge_test_catalog};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);

const PAIR: &str = "Name:Test Pair\nManaCost:0\nTypes:Instant\n\
    A:SP$ AddPhase | ExtraPhase$ Combat | FollowedBy$ Main2 | ConditionPhases$ Main1,Main2 | SpellDescription$ Text.\nOracle:Text.";
const SINGLE: &str = "Name:Test Charge\nManaCost:0\nTypes:Instant\n\
    A:SP$ AddPhase | ExtraPhase$ Combat | ConditionPhases$ Main1,Main2 | ConditionPlayerTurn$ True | SpellDescription$ Text.\nOracle:Text.";
const EARLY: &str = "Name:Test Scout\nManaCost:0\nTypes:Creature Human\nPT:2/2\n\
    T:Mode$ Attacks | ValidCard$ Card.Self | FirstAttack$ True | TriggerZones$ Battlefield | Execute$ Ready | TriggerDescription$ Text.\n\
    SVar:Ready:DB$ UntapAll | ValidCards$ Creature.YouCtrl | SubAbility$ Again\n\
    SVar:Again:DB$ AddPhase | ExtraPhase$ Combat | AfterPhase$ EndCombat\nOracle:Text.";
const UPKEEPS: &str = "Name:Test Keeper\nManaCost:0\nTypes:Creature Human\nPT:2/2\n\
    T:Mode$ DamageDone | ValidSource$ Card.Self | ValidTarget$ Player | CombatDamage$ True | Execute$ More | TriggerDescription$ Text.\n\
    SVar:More:DB$ AddPhase | ConditionPlayerTurn$ True | NumPhases$ TriggerCount$DamageAmount | ExtraPhase$ Upkeep | AfterPhase$ EndCombat\nOracle:Text.";
const SKIP: &str = "Name:Test Stasis\nManaCost:0\nTypes:Enchantment\n\
    R:Event$ BeginPhase | ActiveZones$ Battlefield | Phase$ Upkeep | Skip$ True | Description$ Text.\nOracle:Text.";
const SUN: &str = "Name:Test Morning\nManaCost:0\nTypes:Enchantment\n\
    T:Mode$ Phase | Phase$ Main2 | ValidPlayer$ You | TriggerZones$ Battlefield | Execute$ More | TriggerDescription$ Text.\n\
    SVar:More:DB$ AddPhase | ExtraPhase$ Beginning\nOracle:Text.";

fn setup(extra: &[&str]) -> Scenario {
    let mut cards = vec![PAIR, SINGLE];
    cards.extend_from_slice(extra);
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&cards, &[]),
        311,
    );
    for seat in [A, B] {
        sc.library(seat, "Forest", 20);
    }
    sc
}

fn until(s: &mut Script, step: Step) {
    for _ in 0..120 {
        if s.kind() == ChoiceKind::Priority && s.st.turn.step == step {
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
    panic!("missed {step:?}")
}

fn attack(s: &mut Script) {
    until(s, Step::BeginningOfCombat);
    s.pass_all();
    assert_eq!(s.kind(), ChoiceKind::DeclareAttackers);
    s.pick("attack", |_, o| {
        matches!(o, OptionDesc::Attack { defender: B, .. })
    });
}

fn steps(s: &Script) -> Vec<Step> {
    s.events
        .iter()
        .filter_map(|e| match e {
            Event::StepBegan { step } => Some(*step),
            _ => None,
        })
        .collect()
}

#[test]
fn cr_500_8_newer_grants_go_first_and_nested_grants_preserve_the_return_point() {
    use AddedPhase::{Combat, Main};
    use Step::{BeginningOfCombat as Fight, End, PostcombatMain as Main2};
    let mut sc = setup(&[]);
    sc.cards(A, Zone::Hand, &["Test Pair", "Test Charge", "Test Pair"]);
    let mut s = Script::new(sc.build());
    s.cast("Test Pair").pay().pass_all();
    s.cast("Test Charge").pay().pass_all();
    let view = player_view(&s.st, B);
    assert_eq!(
        view.phases
            .pending
            .iter()
            .map(|g| g.phase)
            .collect::<Vec<_>>(),
        [Combat, Combat, Main]
    );
    assert!(s.events.contains(&Event::ExtraPhasesGranted {
        phase: Combat,
        count: 1,
        followed_by_main: true
    }));
    until(&mut s, Main2);
    assert_eq!(s.st.turn.phases.resume, Some(Fight));
    assert_eq!(steps(&s).iter().filter(|&&step| step == Fight).count(), 2);
    s.cast("Test Pair").pay().pass_all();
    let mut restored = Script::new(harness::load_json(&harness::save_json(&s.st)).unwrap());
    until(&mut s, End);
    until(&mut restored, End);
    assert_eq!(s.st.state_hash(), restored.st.state_hash());
    let order = steps(&s)
        .into_iter()
        .filter(|step| matches!(step, Fight | Main2 | End))
        .collect::<Vec<_>>();
    assert_eq!(
        order,
        [Fight, Fight, Main2, Fight, Main2, Fight, Main2, End]
    );
    assert!(s.st.turn.phases.pending.is_empty() && s.st.turn.phases.resume.is_none());
}

#[test]
fn main_phase_and_controller_conditions_are_checked_during_resolution() {
    let mut sc = setup(&[]);
    sc.card(B, Zone::Hand, "Test Charge");
    sc.card(A, Zone::Hand, "Test Charge");
    let mut s = Script::new(sc.build());
    s.pass().cast("Test Charge").pay().pass_all();
    assert!(s.st.turn.phases.pending.is_empty());
    until(&mut s, Step::BeginningOfCombat);
    s.cast("Test Charge").pay().pass_all();
    assert!(s.st.turn.phases.pending.is_empty());
}

#[test]
fn cr_508_1k_first_attack_is_distinct_from_the_first_combat() {
    for first_attack in [false, true] {
        let scout = if first_attack {
            EARLY.into()
        } else {
            EARLY.replace("FirstAttack$ True", "FirstCombat$ True | Alone$ True")
        };
        let mut sc = setup(&[&scout]);
        sc.card(A, Zone::Battlefield, "Test Scout");
        sc.card(A, Zone::Hand, "Test Charge");
        let mut s = Script::new(sc.build());
        s.cast("Test Charge").pay().pass_all();
        // Pass the entire first combat without declaring an attacker.
        until(&mut s, Step::EndOfCombat);
        attack(&mut s);
        assert_eq!(s.st.stack.len(), usize::from(first_attack));
        if first_attack {
            s.pass_all();
            attack(&mut s);
            assert!(s.st.stack.is_empty());
        }
        until(&mut s, Step::PostcombatMain);
        assert_eq!(s.st.player(B).life, if first_attack { 36 } else { 38 });
        assert_eq!(
            player_view(&s.st, B).players[0].attackers_declared_this_turn,
            1
        );
        assert!(s.st.combat.is_none());
        until(&mut s, Step::Upkeep);
        assert!(!s.st.turn.phases.combat_completed);
    }
}

#[test]
fn first_combat_on_an_instruction_does_not_suppress_other_instructions() {
    let scout = EARLY.replace("FirstAttack$ True", "Alone$ True").replace(
        "AfterPhase$ EndCombat",
        "AfterPhase$ EndCombat | ConditionFirstCombat$ True",
    );
    let mut sc = setup(&[&scout]);
    let id = sc.card(A, Zone::Battlefield, "Test Scout");
    let mut s = Script::new(sc.build());
    for i in 0..2 {
        attack(&mut s);
        assert_eq!(s.st.stack.len(), 1);
        assert!(s.st.object(id).tapped);
        s.pass_all();
        assert!(!s.st.object(id).tapped);
        assert_eq!(s.st.turn.phases.pending.len(), 1 - i);
    }
    until(&mut s, Step::PostcombatMain);
    assert_eq!(s.st.player(B).life, 36);
}

#[test]
fn cr_500_10_only_upkeep_steps_are_inserted_and_each_can_be_skipped() {
    for skip in [false, true] {
        let mut sc = setup(&[UPKEEPS, SKIP]);
        let id = sc.card(A, Zone::Battlefield, "Test Keeper");
        if skip {
            sc.card(A, Zone::Battlefield, "Test Stasis");
        }
        let mut s = Script::new(sc.build());
        attack(&mut s);
        until(&mut s, Step::EndOfCombat);
        assert_eq!(s.st.turn.phases.pending[0].phase, AddedPhase::Upkeep);
        assert_eq!(s.st.turn.phases.pending[0].count, 2);
        until(&mut s, Step::PostcombatMain);
        assert_eq!(
            steps(&s)
                .iter()
                .filter(|&&step| step == Step::Upkeep)
                .count(),
            if skip { 0 } else { 2 }
        );
        assert!(
            !steps(&s)
                .iter()
                .any(|step| matches!(step, Step::Untap | Step::Draw))
        );
        assert!(s.st.object(id).tapped);
        assert!(s.st.turn.phases.resume.is_none());
    }
}

#[test]
fn additional_beginning_phase_untaps_and_draws_even_on_the_starting_turn() {
    use Step::*;
    let mut sc = setup(&[SUN]);
    sc.card(A, Zone::Battlefield, "Test Morning");
    let land = sc.card(A, Zone::Battlefield, "Island");
    sc.tapped(land);
    let mut s = Script::new(sc.build());
    until(&mut s, End);
    assert!(steps(&s).ends_with(&[PostcombatMain, Untap, Upkeep, Draw, End]));
    assert!(!s.st.object(land).tapped);
    assert!(s.find(A, Zone::Hand, "Forest").is_some());
}

#[test]
fn unsupported_boundaries_and_partial_phase_modifiers_are_blocked() {
    for bad in [
        PAIR.replace("Main1,Main2", "Combat"),
        PAIR.replace("FollowedBy$ Main2", "FollowedBy$ Untap"),
        PAIR.replace("FollowedBy$ Main2", "NumPhases$ X"),
        PAIR.replace("FollowedBy$ Main2", "ExtraPhaseDelayedTrigger$ Unknown"),
        PAIR.replace("ConditionPhases$ Main1,Main2", "AfterPhase$ EndCombat"),
        PAIR.replace("ExtraPhase$ Combat", "ExtraPhase$ Beginning"),
        EARLY.replace("FirstAttack$ True", "FirstAttack$ False"),
        EARLY.replace("FirstAttack$ True", "FirstAttack$ True | FirstCombat$ True"),
        EARLY.replace(
            "AfterPhase$ EndCombat",
            "AfterPhase$ Main2 | BeforeFirstPostCombatMainEnd$ True",
        ),
        UPKEEPS.replace("ConditionPlayerTurn$ True | ", ""),
        UPKEEPS.replace("CombatDamage$ True", "CombatDamage$ False"),
        SUN.replace("Phase$ Main2", "Phase$ Upkeep"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

#[test]
fn optional_attack_payment_controls_both_the_untap_and_the_additional_phase() {
    let knight = EARLY.replace("FirstAttack$ True | ", "").replace(
        "DB$ UntapAll | ValidCards$ Creature.YouCtrl",
        "AB$ UntapAll | Cost$ 1 | ValidCards$ Creature.attacking",
    );
    for pay in [false, true] {
        let mut sc = setup(&[&knight]);
        let id = sc.card(A, Zone::Battlefield, "Test Scout");
        sc.card(A, Zone::Battlefield, "Forest");
        let mut s = Script::new(sc.build());
        attack(&mut s);
        s.pass_all();
        assert_eq!(s.kind(), ChoiceKind::PayUnlessCost);
        let answer = if pay {
            OptionDesc::Accept
        } else {
            OptionDesc::Decline
        };
        s.pick("price", |_, o| *o == answer).pay();
        assert_eq!(s.st.object(id).tapped, !pay);
        assert_eq!(s.st.turn.phases.pending.len(), usize::from(pay));
        until(&mut s, Step::PostcombatMain);
        assert_eq!(
            steps(&s)
                .iter()
                .filter(|&&st| st == Step::BeginningOfCombat)
                .count(),
            1 + usize::from(pay)
        );
    }
}

#[test]
fn untapping_declared_attackers_in_a_later_main_phase_skips_nonattackers() {
    let wave = "Name:Test Wave\nManaCost:0\nTypes:Sorcery\n\
        A:SP$ UntapAll | ValidCards$ Creature.attackedThisTurn | SubAbility$ More | SpellDescription$ Text.\n\
        SVar:More:DB$ AddPhase | ExtraPhase$ Combat | FollowedBy$ Main2 | ConditionPhases$ Main1,Main2\nOracle:Text.";
    let body = "Name:Test Body\nManaCost:0\nTypes:Creature Human\nPT:3/3\nOracle:";
    let mut sc = setup(&[wave, body]);
    let attacker = sc.card(A, Zone::Battlefield, "Test Body");
    let idle = sc.card(A, Zone::Battlefield, "Test Body");
    sc.tapped(idle);
    sc.card(A, Zone::Hand, "Test Wave");
    let mut s = Script::new(sc.build());
    attack(&mut s);
    until(&mut s, Step::PostcombatMain);
    assert!(s.st.object(attacker).tapped && s.st.object(idle).tapped);
    s.cast("Test Wave").pay().pass_all();
    assert!(!s.st.object(attacker).tapped && s.st.object(idle).tapped);
    attack(&mut s);
    until(&mut s, Step::End);
    assert_eq!(s.st.player(B).life, 34);
    assert_eq!(
        steps(&s)
            .iter()
            .filter(|&&st| st == Step::PostcombatMain)
            .count(),
        2
    );
}

#[test]
fn the_source_and_a_matching_creature_set_untap_each_permanent_once() {
    for class in ["Human", "Warrior"] {
        let scout = EARLY
            .replace("Creature.YouCtrl", "Card.Self,Human.YouCtrl")
            .replace("Creature Human", &format!("Creature {class}"));
        let human = "Name:Test Fellow\nManaCost:0\nTypes:Creature Human\nPT:1/1\nOracle:";
        let mut sc = setup(&[&scout, human]);
        let source = sc.card(A, Zone::Battlefield, "Test Scout");
        let other = sc.card(A, Zone::Battlefield, "Test Fellow");
        sc.tapped(other);
        let mut s = Script::new(sc.build());
        attack(&mut s);
        s.pass_all();
        assert!(!s.st.object(source).tapped && !s.st.object(other).tapped);
        assert_eq!(s.count(|e| matches!(e, Event::Untapped { .. })), 2);
    }
}

#[test]
fn repeated_combat_grants_let_beginning_triggers_see_prior_declarations() {
    let wave = "Name:Test Wave\nManaCost:0\nTypes:Sorcery\n\
        A:SP$ AddPhase | ExtraPhase$ Combat | NumPhases$ 2 | ConditionPhases$ Main1,Main2 | SubAbility$ Boost | SpellDescription$ Text.\n\
        SVar:Boost:DB$ Effect | Triggers$ Start\n\
        SVar:Start:Mode$ Phase | Phase$ BeginCombat | Execute$ Ready | TriggerDescription$ Text.\n\
        SVar:Ready:DB$ UntapAll | ValidCards$ Creature.attackedThisTurn\nOracle:Text.";
    let body = "Name:Test Body\nManaCost:0\nTypes:Creature Human\nPT:2/2\nOracle:";
    let mut sc = setup(&[wave, body]);
    let id = sc.card(A, Zone::Battlefield, "Test Body");
    sc.card(A, Zone::Hand, "Test Wave");
    let mut s = Script::new(sc.build());
    s.cast("Test Wave").pay().pass_all();
    assert_eq!(s.st.turn.phases.pending[0].count, 2);
    for i in 0..3 {
        until(&mut s, Step::BeginningOfCombat);
        assert_eq!(s.st.stack.len(), 1);
        assert_eq!(s.st.object(id).tapped, i > 0);
        s.pass_all();
        assert!(!s.st.object(id).tapped);
        attack(&mut s);
    }
    until(&mut s, Step::PostcombatMain);
    assert_eq!(s.st.player(B).life, 34);
    assert_eq!(
        s.count(|e| matches!(e,Event::Untapped { object,.. } if *object==id)),
        2
    );
}

#[test]
fn second_main_is_only_the_first_of_several_postcombat_mains() {
    const SECOND: &str = "Name:Test Second Bell\nManaCost:1\nTypes:Artifact\n\
        T:Mode$ Phase | Phase$ Main | PhaseCount$ 2 | ValidPlayer$ You | TriggerZones$ Battlefield | Execute$ Ring | TriggerDescription$ Text.\n\
        SVar:Ring:DB$ GainLife | LifeAmount$ 1\nOracle:Text.";
    const EACH: &str = "Name:Test Later Bell\nManaCost:1\nTypes:Artifact\n\
        T:Mode$ Phase | Phase$ Main2 | ValidPlayer$ Opponent | TriggerZones$ Battlefield | Execute$ Ring | TriggerDescription$ Text.\n\
        SVar:Ring:DB$ GainLife | LifeAmount$ 1\nOracle:Text.";
    let mut sc = setup(&[SECOND, EACH]);
    sc.card(A, Zone::Battlefield, "Test Second Bell");
    sc.card(B, Zone::Battlefield, "Test Later Bell");
    sc.card(A, Zone::Hand, "Test Pair");
    let mut s = Script::new(sc.build());
    s.cast("Test Pair").pay().pass_all();
    until(&mut s, Step::PostcombatMain);
    assert_eq!(s.st.stack.len(), 2);
    until(&mut s, Step::BeginningOfCombat);
    assert!(s.st.turn.phases.second_main_completed);
    let mut loaded = Script::new(harness::load_json(&harness::save_json(&s.st)).unwrap());
    for game in [&mut s, &mut loaded] {
        until(game, Step::PostcombatMain);
        assert_eq!(game.st.stack.len(), 1);
        until(game, Step::End);
        assert_eq!(game.st.player(A).life, 41);
        assert_eq!(game.st.player(B).life, 42);
    }
    assert_eq!(s.st.state_hash(), loaded.st.state_hash());
    until(&mut s, Step::PrecombatMain);
    assert_eq!(s.st.turn.active, B);
    assert!(!s.st.turn.phases.second_main_completed);
}

// D-1296. A named future boundary, unlike "after this main phase".
const RESERVE:&str="Name:Test Last Rally
ManaCost:0
Types:Sorcery
A:SP$ AddPhase | ExtraPhase$ Combat | AfterPhase$ Main2 | FollowedBy$ Main2 | BeforeFirstPostCombatMainEnd$ True | ExtraPhaseDelayedTrigger$ Call | ExtraPhaseDelayedTriggerExcute$ Stand | SpellDescription$ Text.
SVar:Call:Mode$ Phase | Phase$ BeginCombat | TriggerDescription$ Text.
SVar:Stand:DB$ UntapAll | ValidCards$ Creature.attackedThisTurn
Oracle:Text.";
const RALLY: &str = "Test Last Rally";

#[test]
fn the_reserved_combat_untaps_only_previous_attackers_even_if_control_changed() {
    let bear = "Name:Test Bear\nManaCost:0\nTypes:Creature Bear\nPT:2/2\nOracle:";
    let theft = "Name:Test Borrow\nManaCost:0\nTypes:Instant\nA:SP$ GainControl | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
    let mut sc = setup(&[RESERVE, bear, theft]);
    let spell = sc.card(A, Zone::Hand, RALLY);
    sc.card(B, Zone::Hand, "Test Borrow");
    let bear = sc.card(A, Zone::Battlefield, "Test Bear");
    let idle = sc.card(A, Zone::Battlefield, "Test Bear");
    sc.tapped(idle);
    let mut s = Script::new(sc.build());
    let text = card_model::describe::rules_text(s.st.card_def(spell)).join(" ");
    assert!(
        text.contains("second main phase this turn")
            && text.contains("all creatures that attacked this turn"),
        "{text}"
    );
    s.cast(RALLY).pay().pass_all();
    let view = player_view(&s.st, B);
    assert!(view.phases.pending.is_empty());
    assert_eq!(view.phases.after_second_main.len(), 2);
    assert_eq!(
        view.phases.after_second_main[0].delayed,
        Some(view.delayed[0].id)
    );
    let mut saved = Script::new(harness::load_json(&harness::save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        until(g, Step::BeginningOfCombat);
        assert!(g.st.stack.is_empty());
        attack(g);
        until(g, Step::PostcombatMain);
        assert!(g.st.turn.phases.after_second_main.is_empty());
        assert_eq!(g.st.turn.phases.pending.len(), 2);
        g.pass().cast("Test Borrow").target_object(bear).pass_all();
        assert_eq!(engine_core::layers::chars(&g.st, bear).controller, B);
        until(g, Step::BeginningOfCombat);
        assert!(g.st.object(bear).tapped);
        assert_eq!(g.st.stack.len(), 1);
        assert!(g.st.delayed.is_empty());
        g.pass_all();
        assert!(!g.st.object(bear).tapped);
        assert!(g.st.object(idle).tapped);
        until(g, Step::End);
        assert_eq!(g.st.player(B).life, 38);
        g.st.check_invariants().unwrap();
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
#[test]
fn the_second_main_can_be_inserted_and_the_third_is_too_late() {
    let mut sc = setup(&[RESERVE]);
    sc.cards(A, Zone::Hand, &[RALLY, "Test Pair", RALLY, RALLY]);
    let mut s = Script::new(sc.build());
    s.cast(RALLY)
        .pay()
        .pass_all()
        .cast("Test Pair")
        .pay()
        .pass_all();
    until(&mut s, Step::BeginningOfCombat);
    assert!(s.st.stack.is_empty());
    until(&mut s, Step::PostcombatMain);
    assert_eq!(s.st.turn.phases.resume, Some(Step::BeginningOfCombat));
    s.cast(RALLY).pay().pass_all();
    let v = player_view(&s.st, B);
    assert_eq!(v.phases.pending.len(), 4);
    assert_eq!(v.phases.pending[0].delayed, Some(v.delayed[1].id));
    assert_eq!(v.phases.pending[2].delayed, Some(v.delayed[0].id));
    for left in [1, 0] {
        until(&mut s, Step::BeginningOfCombat);
        assert_eq!(s.st.stack.len(), 1);
        assert_eq!(s.st.delayed.len(), left);
        s.pass_all();
        until(&mut s, Step::PostcombatMain);
        if left == 1 {
            assert!(s.st.turn.phases.second_main_completed);
            s.cast(RALLY).pay().pass_all();
            assert_eq!(s.st.turn.phases.pending.len(), 2);
            assert_eq!(s.st.delayed.len(), 1);
        }
    }
    until(&mut s, Step::BeginningOfCombat);
    assert!(s.st.stack.is_empty());
    until(&mut s, Step::End);
    assert_eq!(
        steps(&s)
            .iter()
            .filter(|&&x| x == Step::BeginningOfCombat)
            .count(),
        4
    );
    assert_eq!(
        s.count(|e| matches!(e, Event::ExtraPhasesGranted { .. })),
        3
    );
}
#[test]
fn rebound_during_upkeep_reserves_a_fresh_combat_for_that_turn() {
    let mut sc = setup(&[&RESERVE.replace("Types:Sorcery", "Types:Sorcery\nK:Rebound")]);
    sc.card(A, Zone::Hand, RALLY);
    let mut s = Script::new(sc.build());
    s.cast(RALLY).pay().pass_all();
    let card = s.find(A, Zone::Exile, RALLY).unwrap();
    assert_eq!(s.st.delayed.len(), 2);
    until(&mut s, Step::Upkeep);
    assert_eq!(s.st.turn.active, B);
    assert_eq!(s.st.delayed.len(), 1);
    s.pass_all();
    until(&mut s, Step::Upkeep);
    assert_eq!(s.st.turn.active, A);
    s.pass_all();
    assert_eq!(s.options(), [OptionDesc::Card { card }]);
    s.respond(Response::Pick(vec![0])).pass_all();
    assert!(s.find(A, Zone::Graveyard, RALLY).is_some());
    assert_eq!(s.st.turn.phases.after_second_main.len(), 2);
    until(&mut s, Step::BeginningOfCombat);
    assert!(s.st.stack.is_empty());
    until(&mut s, Step::PostcombatMain);
    until(&mut s, Step::BeginningOfCombat);
    assert_eq!(s.st.stack.len(), 1);
    assert!(s.st.delayed.is_empty());
}
#[test]
fn reject_unsupported_future_boundaries_or_other_delayed_actions() {
    for bad in [
        RESERVE.replace(
            "BeforeFirstPostCombatMainEnd$ True",
            "BeforeFirstPostCombatMainEnd$ False",
        ),
        RESERVE.replace("Creature.attackedThisTurn", "Creature.YouCtrl"),
        RESERVE.replace(" | FollowedBy$ Main2", ""),
        RESERVE.replace("BeginCombat", "EndCombat"),
        RESERVE.replace("DB$ UntapAll", "DB$ TapAll"),
        RESERVE.replace("AfterPhase$ Main2", "AfterPhase$ Main1"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

// D-1313. Each insertion owns its restriction, including after restoring a save.
const RIDGE: &str =
    "Name:Test Living Ridge\nManaCost:no cost\nTypes:Land Creature Beast\nPT:2/2\nOracle:";
const STAG: &str = "Name:Test Hill Stag\nManaCost:1\nTypes:Creature Elk\nPT:1/1\nOracle:";
const SCOUT:&str="Name:Test Ridge Guide
ManaCost:2
Types:Creature Scout
PT:2/2
T:Mode$ DamageDone | ValidSource$ Card.Self | ValidTarget$ Player | Execute$ Wake | CombatDamage$ True | TriggerDescription$ Text.
SVar:Wake:DB$ UntapAll | ValidCards$ Land.YouCtrl | SubAbility$ Another
SVar:Another:DB$ AddPhase | ExtraPhase$ Combat | AfterPhase$ EndCombat | ExtraPhaseDelayedTrigger$ Gate | ExtraPhaseDelayedTriggerExcute$ Restrict
SVar:Gate:Mode$ Phase | Static$ True | Phase$ BeginCombat | TriggerDescription$ Text.
SVar:Restrict:DB$ Effect | StaticAbilities$ Rule | Duration$ UntilEndOfCombat
SVar:Rule:Mode$ CantAttack | ValidCard$ Creature.nonLand
Oracle:Text.";
#[test]
fn only_land_creatures_attack_in_the_specific_added_combat() {
    let mut sc = setup(&[RIDGE, STAG, SCOUT]);
    sc.turn(A, Step::PrecombatMain);
    let guide = sc.card(A, Zone::Battlefield, "Test Ridge Guide");
    let stag = sc.card(A, Zone::Battlefield, "Test Hill Stag");
    let ridge = sc.card(A, Zone::Battlefield, "Test Living Ridge");
    sc.tapped(ridge);
    sc.card(A, Zone::Hand, "Test Charge");
    let mut s = Script::new(sc.build());
    s.cast("Test Charge").pass_all();
    until(&mut s, Step::BeginningOfCombat);
    s.pass_all().pick("guide", |_, o| {
        *o == OptionDesc::Attack {
            attacker: guide,
            defender: B,
        }
    });
    until(&mut s, Step::EndOfCombat);
    assert!(!s.st.object(ridge).tapped);
    assert!(!s.st.turn.phases.land_combat);
    until(&mut s, Step::BeginningOfCombat);
    assert!(s.st.turn.phases.land_combat);
    assert!(s.st.stack.is_empty());
    let mut saved = Script::new(harness::load_json(&harness::save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.pass_all();
        assert_eq!(g.kind(), ChoiceKind::DeclareAttackers);
        assert!(!g.has(|_, o| *o
            == OptionDesc::Attack {
                attacker: stag,
                defender: B
            }));
        g.pick("ridge", |_, o| {
            *o == OptionDesc::Attack {
                attacker: ridge,
                defender: B,
            }
        });
        until(g, Step::BeginningOfCombat);
        assert!(!g.st.turn.phases.land_combat);
        g.pass_all().pick("stag", |_, o| {
            *o == OptionDesc::Attack {
                attacker: stag,
                defender: B,
            }
        });
        until(g, Step::PostcombatMain);
        assert_eq!(g.st.player(B).life, 35);
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
#[test]
fn other_delayed_rules_do_not_become_land_restrictions() {
    for (a, b) in [
        ("Static$ True", "Static$ False"),
        ("Creature.nonLand", "Creature.Land"),
        ("UntilEndOfCombat", "UntilEndOfTurn"),
        ("Mode$ CantAttack", "Mode$ CantBlock"),
        ("Phase$ BeginCombat", "Phase$ EndCombat"),
        ("DB$ Effect", "DB$ Effect | SubAbility$ Wake"),
    ] {
        assert!(!forge_test_blockers(&SCOUT.replace(a, b)).is_empty(), "{a}");
    }
}
const BANNER: &str = "Name:Test Dawn Banner\nManaCost:0\nTypes:Enchantment\nK:Flash\n\
T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | PlayerTurn$ True | Phase$ Main1,Main2 | Execute$ Again | TriggerDescription$ Text.\n\
SVar:Again:DB$ AddPhase | ExtraPhase$ Combat | FollowedBy$ Main2 | SubAbility$ Rally\n\
SVar:Rally:DB$ DelayedTrigger | Mode$ AttackersDeclared | Execute$ Ready | TriggerZones$ Battlefield | AttackingPlayer$ You | ThisTurn$ True | TriggerDescription$ Text.\n\
SVar:Ready:DB$ UntapAll | ValidCards$ Creature.YouCtrl\n\
Oracle:When this enters, if it's your main phase, add phases. When you next attack this turn, untap creatures.";
const MARCHER: &str = "Name:Test Marcher\nManaCost:2\nTypes:Creature Scout\nPT:1/2\nOracle:";
const BREAK: &str = "Name:Test Break Banner\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Enchantment | SpellDescription$ Text.\nOracle:Text.";

#[test]
fn the_next_attack_triggers_once_even_without_the_original_permanent() {
    let mut sc = setup(&[BANNER, MARCHER, BREAK]);
    let squad = sc.cards(A, Zone::Battlefield, &["Test Marcher"; 3]);
    sc.tapped(squad[2]);
    let theirs = sc.card(B, Zone::Battlefield, "Test Marcher");
    sc.tapped(theirs);
    sc.cards(A, Zone::Hand, &["Test Dawn Banner", "Test Break Banner"]);
    let mut s = Script::new(sc.build());
    s.cast("Test Dawn Banner").pay().pass_all().pass_all();
    assert_eq!(s.st.turn.phases.pending.len(), 2);
    assert_eq!(s.st.delayed.len(), 1);
    let banner = s.find(A, Zone::Battlefield, "Test Dawn Banner").unwrap();
    s.cast("Test Break Banner")
        .target_object(banner)
        .pay()
        .pass_all();
    assert!(s.find(A, Zone::Graveyard, "Test Dawn Banner").is_some());
    let mut replay = Script::new(harness::load_json(&harness::save_json(&s.st)).unwrap());
    for g in [&mut s, &mut replay] {
        attack(g);
        g.pick("other marcher", |_, o| {
            matches!(o, OptionDesc::Attack { defender: B, .. })
        });
        until(g, Step::DeclareAttackers);
        assert_eq!(g.st.stack.len(), 1);
        assert!(g.st.delayed.is_empty());
        assert!(squad.iter().all(|&id| g.st.object(id).tapped));
        g.pass_all();
        assert!(squad.iter().all(|&id| !g.st.object(id).tapped));
        assert!(g.st.object(theirs).tapped);
        attack(g);
        until(g, Step::DeclareAttackers);
        assert!(g.st.stack.is_empty());
        assert_eq!(
            squad.iter().filter(|&&id| g.st.object(id).tapped).count(),
            1
        );
    }
    assert_eq!(harness::save_json(&s.st), harness::save_json(&replay.st));
}
#[test]
fn an_empty_extra_combat_does_not_use_the_trigger_and_cleanup_expires_it() {
    for use_it in [false, true] {
        let mut sc = setup(&[BANNER, MARCHER]);
        let marcher = sc.card(A, Zone::Battlefield, "Test Marcher");
        sc.card(A, Zone::Hand, "Test Dawn Banner");
        let mut s = Script::new(sc.build());
        s.cast("Test Dawn Banner").pay().pass_all().pass_all();
        until(&mut s, Step::PostcombatMain);
        assert_eq!(s.st.delayed.len(), 1);
        if use_it {
            attack(&mut s);
            until(&mut s, Step::DeclareAttackers);
            assert!(s.st.delayed.is_empty());
            s.pass_all();
            assert!(!s.st.object(marcher).tapped);
        } else {
            until(&mut s, Step::End);
            assert_eq!(s.st.delayed.len(), 1);
            until(&mut s, Step::Upkeep);
            assert_eq!(s.st.turn.active, B);
            assert!(s.st.delayed.is_empty());
        }
    }
}
#[test]
fn the_trigger_needs_your_own_main_phase_and_a_supported_attack_window() {
    let mut sc = setup(&[BANNER]);
    sc.card(A, Zone::Hand, "Test Dawn Banner");
    let mut s = Script::new(sc.build());
    until(&mut s, Step::BeginningOfCombat);
    s.cast("Test Dawn Banner").pay().pass_all();
    assert!(
        s.st.stack.is_empty() && s.st.delayed.is_empty() && s.st.turn.phases.pending.is_empty()
    );
    for bad in [
        BANNER.replace("AttackingPlayer$ You", "AttackingPlayer$ Opponent"),
        BANNER.replace("ThisTurn$ True", "ThisTurn$ False"),
        BANNER.replace("When you next attack", "Whenever you attack"),
        BANNER.replace("if it's your main phase", "if it's a turn"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty());
    }
}

// D-2161. The *event* is restricted to the first combat.
const FIRST_END: &str = "Name:Test Road Emblem\nManaCost:0\nTypes:Sorcery\n\
A:SP$ Effect | Name$ Emblem — Test Road | Triggers$ Watch | Duration$ Permanent | SpellDescription$ Text.\n\
SVar:Watch:Mode$ Phase | ValidPlayer$ You | Phase$ EndCombat | FirstCombat$ True | Execute$ Wake | TriggerDescription$ Text.\n\
SVar:Wake:DB$ Untap | ValidTgts$ Creature.YouCtrl | SubAbility$ Repeat\n\
SVar:Repeat:DB$ AddPhase | AfterPhase$ EndCombat | ExtraPhase$ Combat\n\
Oracle:You get an emblem. At the end of your first combat, untap target creature you control. Add a combat phase.";
const BREAK_ROAD: &str = "Name:Test Road Break\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";

fn first_combat_target(s: &mut Script) {
    for _ in 0..32 {
        if matches!(s.kind(), ChoiceKind::ChooseTargets { .. }) {
            assert_eq!(s.st.turn.step, Step::EndOfCombat);
            assert_eq!(s.who(), A);
            return;
        }
        match s.kind() {
            ChoiceKind::Priority => s.pass(),
            ChoiceKind::DeclareAttackers | ChoiceKind::DeclareBlockers => {
                s.respond(Response::Pick(vec![]))
            }
            other => panic!("{other:?}"),
        };
    }
    panic!("no trigger");
}
#[test]
fn cr_511_2_the_first_combat_can_have_no_attack_or_be_an_added_phase() {
    for inserted in [false, true] {
        let mut sc = setup(&[FIRST_END]);
        let golem = sc.card(A, Zone::Battlefield, "Test Golem");
        sc.card(B, Zone::Battlefield, "Test Golem");
        sc.tapped(golem);
        sc.card(A, Zone::Hand, "Test Road Emblem");
        if inserted {
            sc.card(A, Zone::Hand, "Test Charge");
        }
        let mut s = Script::new(sc.build());
        let text = card_model::describe::rules_text(
            s.st.card_def(s.find(A, Zone::Hand, "Test Road Emblem").unwrap()),
        )
        .join(" ");
        assert!(text.contains("end of the first combat phase"), "{text}");
        s.cast("Test Road Emblem").pass_all();
        if inserted {
            s.cast("Test Charge").pass_all();
        }
        first_combat_target(&mut s);
        assert_eq!(s.options().len(), 1);
        let mut saved = Script::new(harness::load_json(&harness::save_json(&s.st)).unwrap());
        for g in [&mut s, &mut saved] {
            g.events.clear();
            g.target_object(golem).pass_all();
            assert!(!g.st.object(golem).tapped);
            until(g, Step::PostcombatMain);
            // No further target prompt in either extra combat.
            assert_eq!(
                g.count(|e| matches!(
                    e,
                    Event::StepBegan {
                        step: Step::BeginningOfCombat
                    }
                )),
                1 + usize::from(inserted)
            );
            until(g, Step::EndOfCombat);
            assert_eq!(g.st.turn.active, B);
            assert!(g.st.stack.is_empty());
        }
        assert_eq!(saved.st.state_hash(), s.st.state_hash());
    }
}
#[test]
fn cr_608_2b_target_lost_or_missing_gives_no_combat_but_already_untapped_works() {
    for (present, removed) in [(false, false), (true, true), (true, false)] {
        let mut sc = setup(&[FIRST_END, BREAK_ROAD]);
        let golem = present.then(|| sc.card(A, Zone::Battlefield, "Test Golem"));
        sc.card(A, Zone::Hand, "Test Road Emblem");
        sc.card(B, Zone::Hand, "Test Road Break");
        let mut s = Script::new(sc.build());
        s.cast("Test Road Emblem").pass_all();
        if let Some(golem) = golem {
            first_combat_target(&mut s);
            s.target_object(golem);
            if removed {
                s.pass()
                    .cast("Test Road Break")
                    .target_object(golem)
                    .pay()
                    .pass_all();
            }
            s.pass_all();
        }
        until(&mut s, Step::PostcombatMain);
        assert_eq!(
            s.count(|e| matches!(
                e,
                Event::StepBegan {
                    step: Step::BeginningOfCombat
                }
            )),
            1 + usize::from(present && !removed)
        );
    }
}
#[test]
fn first_combat_event_is_distinct_from_a_condition_on_an_extra_phase() {
    for bad in [
        FIRST_END.replace("Phase$ EndCombat", "Phase$ Upkeep"),
        FIRST_END.replace("FirstCombat$ True", "FirstCombat$ False"),
        FIRST_END.replace("FirstCombat$ True", "FirstCombat$ True | PhaseCount$ 2"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
#[test]
fn an_emblem_granted_by_a_loyalty_ability_uses_the_same_event() {
    let walker = FIRST_END
        .replace(
            "Types:Sorcery",
            "Types:Legendary Planeswalker Ava\nLoyalty:4",
        )
        .replace(
            "A:SP$ Effect",
            "A:AB$ Effect | Cost$ SubCounter<4/LOYALTY> | Planeswalker$ True | Ultimate$ True",
        );
    let mut sc = setup(&[&walker]);
    sc.card(A, Zone::Hand, "Test Road Emblem");
    let golem = sc.card(A, Zone::Battlefield, "Test Golem");
    let mut s = Script::new(sc.build());
    s.cast("Test Road Emblem")
        .pass_all()
        .activate("Test Road Emblem")
        .pay()
        .pass_all();
    assert!(s.find(A, Zone::Graveyard, "Test Road Emblem").is_some());
    first_combat_target(&mut s);
    s.target_object(golem).pass_all();
    assert_eq!(s.st.turn.phases.pending.len(), 1);
}

#[test]
fn token_ability_is_checked_against_its_token_and_other_quotes_still_need_their_grants() {
    const TOKEN: &str = "Name:Phoenix Token\nManaCost:no cost\nColors:red\nTypes:Creature Phoenix\nPT:2/1\n\
T:Mode$ ChangesZone | ValidCard$ Card.Self | Origin$ Battlefield | Destination$ Graveyard | Execute$ Burn | TriggerDescription$ Text.\n\
SVar:Burn:DB$ DealDamage | ValidTgts$ Any | NumDmg$ 2\nOracle:When this creature dies, it deals 2 damage to any target.";
    let walker=FIRST_END
        .replace("Types:Sorcery","Types:Legendary Planeswalker Ava\nLoyalty:4")
        .replace("A:SP$ Effect","A:AB$ Token | Cost$ AddCounter<1/LOYALTY> | Planeswalker$ True | TokenScript$ test_road_phoenix | TokenOwner$ You | SpellDescription$ Text.\nA:AB$ Effect | Cost$ SubCounter<4/LOYALTY> | Planeswalker$ True | Ultimate$ True")
        .replace("Oracle:You get an emblem.", "Oracle:[+1]: Create a 2/1 red Phoenix creature token with \"When this token dies, it deals 2 damage to any target.\"\\n[-4]: You get an emblem with \"") + "\"";
    let check = |card: &str, token: &str| {
        card_db::forge::Library::build(
            &[("test".into(), card.into())],
            &[("test_road_phoenix".into(), token.into())],
            None,
        )
    };
    let taps = walker.replace(
        "When this token dies, it deals 2 damage to any target.",
        "{T}: Add {R}.",
    );
    let producer = "Name:Phoenix Token\nManaCost:no cost\nColors:red\nTypes:Creature Phoenix\nPT:2/1\nA:AB$ Mana | Cost$ T | Produced$ R | SpellDescription$ Text.\nOracle:{T}: Add {R}.";
    assert!(
        check(&taps, producer)
            .cards
            .contains_key("Test Road Emblem")
    );
    let drift = taps.replace("Add a combat phase.", "{T}: Add {R}.");
    assert!(
        check(&drift, producer)
            .blocked
            .values()
            .any(|b| b.contains("oracle:{T}"))
    );
    let lib = check(&walker, TOKEN);
    assert!(
        lib.cards.contains_key("Test Road Emblem"),
        "{:?} {:?}",
        lib.blocked,
        lib.blocked_tokens
    );
    for (bad, token) in [
        (
            walker.replace("it deals 2", "it deals 3"),
            TOKEN.to_string(),
        ),
        (
            walker.replace(
                "Add a combat phase.",
                "This emblem deals 2 damage to any target.",
            ),
            TOKEN.to_string(),
        ),
        (walker.clone(), TOKEN.replace("NumDmg$ 2", "NumDmg$ 1")),
        (
            walker.replace("2/1 red Phoenix", "3/1 red Phoenix"),
            TOKEN.to_string(),
        ),
    ] {
        let lib = check(&bad, &token);
        assert!(
            lib.blocked
                .values()
                .any(|b| b.contains("oracle:says damage")),
            "{:?}",
            lib.blocked
        );
    }
}
