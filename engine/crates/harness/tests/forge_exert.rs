//! D-284. CR 508.1f–k, 607.2h, 701.43. See docs/rules-notes/d284-exert.md.
use card_model::ContinuousEffect;
use engine_core::actions::{GameAction, execute};
use engine_core::client::{EventView, Seat};
use engine_core::events::TapCause;
use engine_core::testing::Scenario;
use engine_core::turn::Step;
use engine_core::zones::Zone;
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, Response, player_view,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const RUNNER: &str = "Test Hill Runner";
const COST: &str = "S:Mode$ OptionalAttackCost | ValidCard$ Card.Self | Cost$ Exert<1/CARDNAME>";
const STRENGTH: &str = "SVar:Grow:DB$ Pump | Defined$ Self | NumAtt$ +2 | NumDef$ +1";
const SLEEP: &str = "Name:Test Quiet Night\nManaCost:0\nTypes:Instant\nA:SP$ SkipPhase | Defined$ You | Step$ Untap | SpellDescription$ Text.\nOracle:Text.";
const TAX: &str = "Name:Test Toll\nManaCost:1\nTypes:Enchantment\nS:Mode$ CantAttackUnless | ValidCard$ Creature | Target$ You | Cost$ 1 | Description$ Text.\nOracle:Text.";
const TARGET: &str = "Name:Test Decoy\nManaCost:1\nTypes:Creature Elf\nPT:1/4\nOracle:";
const SUN: &str = "Name:Test Sunrise\nManaCost:1\nTypes:Artifact\nS:Mode$ UntapOtherPlayer | ValidCard$ Creature.YouCtrl | Description$ Text.\nOracle:Text.";
const WATCHER: &str = "Name:Test Scoreboard\nManaCost:0\nTypes:Enchantment\nT:Mode$ Exerted | ValidCard$ Creature.YouCtrl | TriggerZones$ Battlefield | Execute$ Life | TriggerDescription$ Text.\nSVar:Life:DB$ GainLife | LifeAmount$ 1\nOracle:Text.";

fn runner(body: &str) -> String {
    format!("Name:{RUNNER}\nManaCost:1\nTypes:Creature Scout\nPT:2/3\n{body}\nOracle:Text.")
}
fn scenario(body: &str) -> (Scenario, ObjectId) {
    let cat = forge_test_catalog(&[&runner(body), SLEEP, TAX, TARGET, SUN, WATCHER], &[]);
    let mut sc = Scenario::new(GameConfig::commander(2), cat, 284);
    for p in [A, B] {
        sc.library(p, "Forest", 16);
    }
    sc.turn(A, Step::BeginningOfCombat);
    let attacker = sc.card(A, Zone::Battlefield, RUNNER);
    (sc, attacker)
}
fn attack(s: &mut Script, id: ObjectId) {
    s.pass_all().pick("attack", |_, o| {
        *o == OptionDesc::Attack {
            attacker: id,
            defender: B,
        }
    });
}
fn pay(s: &mut Script, yes: bool) {
    assert!(matches!(s.kind(), ChoiceKind::Exert { .. }));
    s.pick("exert", |_, o| {
        *o == if yes {
            OptionDesc::Accept
        } else {
            OptionDesc::Decline
        }
    });
}
fn step(s: &mut Script, player: PlayerId, step: Step) {
    for _ in 0..160 {
        if s.st.turn.active == player && s.st.turn.step == step && s.kind() == ChoiceKind::Priority
        {
            return;
        }
        match s.kind() {
            ChoiceKind::Priority => s.pass_all(),
            ChoiceKind::DeclareAttackers | ChoiceKind::DeclareBlockers => {
                s.respond(Response::Pick(vec![]))
            }
            k => panic!("unexpected {k:?}"),
        };
    }
    panic!("missed {step:?}");
}
fn resume(s: &Script) -> Script {
    let copy = Script::new(load_json(&save_json(&s.st)).unwrap());
    assert_eq!(copy.st.state_hash(), s.st.state_hash());
    assert_eq!(copy.next, s.next);
    copy
}

#[test]
fn optional_linked_ability_and_next_untap() {
    for yes in [true, false] {
        let (sc, id) = scenario(&format!("{COST} | Trigger$ Grow\n{STRENGTH}"));
        let mut s = Script::new(sc.build());
        let words = card_model::describe::rules_text(s.st.card_def(id)).join(" ");
        assert!(
            words.contains("When you do") && words.contains("+2/+1"),
            "{words}"
        );
        attack(&mut s, id);
        assert!(s.st.object(id).tapped);
        assert!(s.st.combat.as_ref().is_none_or(|c| c.attackers.is_empty()));
        assert!(player_view(&s.st, A).declaration.is_empty());
        assert!(
            harness::text::decision_prompt(&player_view(&s.st, A), s.decision()).contains(RUNNER)
        );
        let mut s = resume(&s);
        if yes {
            let mut bot = harness::Agents::Heuristic.make(284, 0, &s.st.catalog);
            let response = bot.decide(&player_view(&s.st, A), s.decision());
            s.respond(response);
        } else {
            pay(&mut s, false);
        }
        assert_eq!(s.st.stack.len(), usize::from(yes));
        assert_eq!(s.st.player(A).exerted_this_turn.contains(&id), yes);
        let view = player_view(&s.st, B);
        assert_eq!(
            view.battlefield
                .iter()
                .find(|o| o.id == id)
                .unwrap()
                .exerted_by
                .contains(&A),
            yes
        );
        let mut s = resume(&s);
        if yes {
            s.pass_all();
        }
        assert_eq!(
            engine_core::layers::chars(&s.st, id).power,
            Some(if yes { 4 } else { 2 })
        );
        step(&mut s, B, Step::Upkeep);
        assert!(s.st.player(A).exerted_this_turn.is_empty());
        step(&mut s, A, Step::Upkeep);
        assert_eq!(s.st.object(id).tapped, yes);
        assert!(s.st.player(A).exerted_until_untap.is_empty());
        step(&mut s, B, Step::Upkeep);
        step(&mut s, A, Step::Upkeep);
        assert!(!s.st.object(id).tapped);
    }
}

#[test]
fn choose_before_attack_tax_and_target_only_after_both_costs() {
    let (mut sc, id) = scenario(&format!(
        "{COST} | Trigger$ Hit\nSVar:Hit:DB$ DealDamage | ValidTgts$ Creature.OppCtrl | NumDmg$ 2"
    ));
    let victim = sc.card(B, Zone::Battlefield, "Test Decoy");
    sc.card(B, Zone::Battlefield, "Test Toll");
    sc.card(A, Zone::Battlefield, "Forest");
    let start = sc.build();
    let mut s = Script::new(start.clone());
    attack(&mut s, id);
    pay(&mut s, true);
    assert_eq!(s.kind(), ChoiceKind::PayMana);
    assert!(s.st.player(A).exerted_this_turn.is_empty());
    let mut s = resume(&s);
    s.pay();
    assert!(matches!(s.kind(), ChoiceKind::ChooseTargets { .. }));
    assert_eq!(s.st.combat.as_ref().unwrap().attackers[0].attacker, id);
    let public = EventView::new(&start, Seat::Player(B)).redact(&s.events);
    let paid = public
        .iter()
        .position(|e| matches!(e, Event::ManaPaid { .. }))
        .unwrap();
    let exerted = public
        .iter()
        .position(|e| matches!(e,Event::Exerted{object,player} if *object==id && *player==A))
        .unwrap();
    assert!(paid < exerted);
    s.target_object(victim).pass_all();
    assert_eq!(s.st.object(victim).damage_marked, 2);
}

#[test]
fn watchers_count_each_payment_but_the_linked_trigger_needs_its_own() {
    let (mut sc, id) = scenario(&format!("{COST}\n{COST} | Trigger$ Grow\n{STRENGTH}"));
    for p in [A, B] {
        sc.card(p, Zone::Battlefield, "Test Scoreboard");
    }
    let mut s = Script::new(sc.build());
    let a = s.st.player(A).life;
    let b = s.st.player(B).life;
    attack(&mut s, id);
    pay(&mut s, true);
    let mut s = resume(&s);
    pay(&mut s, false);
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all();
    assert_eq!(s.st.player(A).life, a + 1);
    assert_eq!(s.st.player(B).life, b);
    assert_eq!(engine_core::layers::chars(&s.st, id).power, Some(2));
}

#[test]
fn vigilance_allows_exertion_and_first_only_checks_the_first_combat() {
    for first in [true, false] {
        let extra = if first {
            " | IsPresent$ Creature.Self+notExertedThisTurn"
        } else {
            ""
        };
        let (sc, id) = scenario(&format!(
            "K:Vigilance\n{COST}{extra} | Trigger$ Again\nSVar:Again:DB$ AddPhase | ExtraPhase$ Combat | AfterPhase$ EndCombat"
        ));
        let mut s = Script::new(sc.build());
        attack(&mut s, id);
        pay(&mut s, true);
        assert!(!s.st.object(id).tapped);
        step(&mut s, A, Step::BeginningOfCombat);
        assert_eq!(s.st.turn.turn_number, 1);
        attack(&mut s, id);
        if !first {
            pay(&mut s, true);
        }
        assert_eq!(s.kind(), ChoiceKind::Priority);
        assert_eq!(
            s.count(|e| matches!(e, Event::Exerted { .. })),
            if first { 1 } else { 2 }
        );
        execute(
            &mut s.st,
            GameAction::Tap {
                object: id,
                cause: TapCause::Attack,
            },
        );
        step(&mut s, A, Step::Upkeep);
        assert!(s.st.object(id).tapped);
        step(&mut s, B, Step::Upkeep);
        step(&mut s, A, Step::Upkeep);
        assert!(!s.st.object(id).tapped);
    }
}
#[test]
fn skipped_step_does_not_consume_the_restriction() {
    let (mut sc, id) = scenario(COST);
    sc.card(A, Zone::Hand, "Test Quiet Night");
    let mut s = Script::new(sc.build());
    attack(&mut s, id);
    pay(&mut s, true);
    s.cast("Test Quiet Night").pay().pass_all();
    for waiting in [true, false] {
        step(&mut s, B, Step::Upkeep);
        step(&mut s, A, Step::Upkeep);
        assert!(s.st.object(id).tapped);
        assert_eq!(s.st.player(A).exerted_until_untap.contains(&id), waiting);
    }
}
#[test]
fn control_changes_leave_the_prohibition_on_the_paying_players_step() {
    let (mut sc, id) = scenario(COST);
    let source = sc.card(B, Zone::Battlefield, "Test Sunrise");
    let mut s = Script::new(sc.build());
    attack(&mut s, id);
    pay(&mut s, true);
    step(&mut s, A, Step::PostcombatMain);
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
    step(&mut s, B, Step::Upkeep);
    assert!(!s.st.object(id).tapped);
    assert!(s.st.player(A).exerted_until_untap.contains(&id));
    execute(
        &mut s.st,
        GameAction::Tap {
            object: id,
            cause: TapCause::Attack,
        },
    );
    step(&mut s, A, Step::Upkeep);
    assert!(s.st.object(id).tapped, "extra untap forbidden");
    assert!(s.st.player(A).exerted_until_untap.is_empty());
}
#[test]
fn unsupported_subjects_costs_guards_and_trigger_forms_stay_blocked() {
    for bad in [
        COST.replace("Card.Self","Creature.YouCtrl"),
        COST.replace("Exert<1","Exert<2"),
        format!("{COST} | IsPresent$ Creature.Self+tapped"),
        format!("{COST} | Trigger$ Missing"),
        format!("{COST} | Trigger$ Grow\n{STRENGTH} | Unknown$ True"),
        format!("{COST} | Additional$ True"),
        "T:Mode$ Exerted | ValidCard$ Creature | Execute$ Grow\nSVar:Grow:DB$ GainLife | LifeAmount$ 1".into(),
    ]{
        assert!(!forge_test_blockers(&runner(&bad)).is_empty(),"{bad}");
    }
}

// D-1470. An activated ability pays both the tap and exert costs.
const EXERT_ABILITY: &str = "A:AB$ DealDamage | Cost$ W T Exert<1/CARDNAME> | ValidTgts$ Creature | NumDmg$ 1 | SpellDescription$ Text.";

#[test]
fn exerting_an_activated_source_triggers_a_watcher_before_damage_and_skips_one_untap() {
    for name in ["CARDNAME", "NICKNAME"] {
        let (mut sc, source) = scenario(&EXERT_ABILITY.replace("CARDNAME", name));
        let victim = sc.card(B, Zone::Battlefield, "Test Decoy");
        sc.card(A, Zone::Battlefield, "Plains");
        sc.card(A, Zone::Battlefield, "Test Scoreboard");
        let mut s = Script::new(sc.build());
        let words = card_model::describe::rules_text(s.st.card_def(source)).join(" ");
        assert!(
            words.contains("{W}")
                && words.contains("{T}")
                && words.to_lowercase().contains("exert"),
            "{words}"
        );
        s.activate(RUNNER).target_object(victim);
        assert_eq!(s.kind(), ChoiceKind::PayMana);
        assert!(!s.st.object(source).tapped);
        assert!(s.st.player(A).exerted_this_turn.is_empty());
        let mut saved = resume(&s);
        for g in [&mut s, &mut saved] {
            g.pay();
            assert!(g.st.object(source).tapped);
            assert_eq!(
                g.count(|e| matches!(e,Event::Exerted{player:A,object} if *object==source)),
                1
            );
            assert_eq!(g.st.stack.len(), 2);
            g.pass_all();
            assert_eq!(g.st.player(A).life, 41);
            assert_eq!(g.st.object(victim).damage_marked, 0);
            g.pass_all();
            assert_eq!(g.st.object(victim).damage_marked, 1);
            step(g, A, Step::Upkeep);
            assert!(g.st.object(source).tapped);
            assert!(g.st.player(A).exerted_until_untap.is_empty());
            step(g, B, Step::Upkeep);
            step(g, A, Step::Upkeep);
            assert!(!g.st.object(source).tapped);
        }
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
    }
}
#[test]
fn source_must_be_able_to_tap_and_cannot_also_supply_the_mana() {
    for sick in [false, true] {
        let (mut sc, id) = scenario(&format!(
            "{EXERT_ABILITY}\nA:AB$ Mana | Cost$ T | Produced$ W | SpellDescription$ Text."
        ));
        if sick {
            sc.sick(id);
            sc.card(A, Zone::Battlefield, "Plains");
        }
        let s = Script::new(sc.build());
        assert!(!s.has(|_, o| matches!(o,OptionDesc::ActivateAbility{source,..} if *source==id)));
    }
}
#[test]
fn malformed_exert_activations_and_unrelated_costs_stay_blocked() {
    for bad in [
        EXERT_ABILITY.replace("W T ", "W "),
        EXERT_ABILITY.replace("Exert<1", "Exert<2"),
        EXERT_ABILITY.replace("CARDNAME", "Creature.YouCtrl"),
        EXERT_ABILITY.replace("W T", "W T PayLife<1>"),
        EXERT_ABILITY.replace("W T", "X T"),
        EXERT_ABILITY.replace("W T", "W T T"),
        EXERT_ABILITY.replace("ValidTgts$", "ActivationZone$ Graveyard | ValidTgts$"),
    ] {
        assert!(!forge_test_blockers(&runner(&bad)).is_empty(), "{bad}");
    }
}
