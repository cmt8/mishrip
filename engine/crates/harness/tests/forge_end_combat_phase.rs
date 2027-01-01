//! D-2608. Ending a combat phase and preserving the remaining turn (CR 725.2).
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, Response, events::StackExit,
    mana::ManaType, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const STOP: &str = "Name:Test End Battle\nManaCost:0\nTypes:Instant\n\
 A:SP$ Effect | StaticAbilities$ Bar | ActivationPhases$ BeginCombat->EndCombat | SubAbility$ Stop | SpellDescription$ Text.\n\
 SVar:Bar:Mode$ CantBeCast | ValidCard$ Card | Caster$ Opponent\n\
 SVar:Stop:DB$ EndCombatPhase\nOracle:Text.";
const ALL: &str = "Name:Test Any Time\nManaCost:0\nTypes:Instant\n\
 A:SP$ EndCombatPhase | SpellDescription$ Text.\nOracle:Text.";
const BOOST: &str = "Name:Test Heal\nManaCost:0\nTypes:Instant\n\
 A:SP$ GainLife | LifeAmount$ 5 | SpellDescription$ Text.\n\
 R:Event$ Counter | ValidCard$ Card.Self | ValidSA$ Spell | Layer$ CantHappen | Description$ Text.\nOracle:Text.";
const WELL: &str = "Name:Test Well\nManaCost:2\nTypes:Artifact\n\
 A:AB$ GainLife | Cost$ T | LifeAmount$ 4 | SpellDescription$ Text.\n\
 T:Mode$ Phase | Phase$ EndCombat | ValidPlayer$ You | TriggerZones$ Battlefield | Execute$ Reward | TriggerDescription$ Text.\n\
 SVar:Reward:DB$ GainLife | LifeAmount$ 3\nOracle:Text.";
const FOX: &str = "Name:Test Fox\nManaCost:G\nTypes:Creature Fox\nPT:2/2\n\
 T:Mode$ ChangesZone | Origin$ Battlefield | Destination$ Graveyard | ValidCard$ Card.Self | Execute$ Gain | TriggerDescription$ Text.\n\
 SVar:Gain:DB$ GainLife | LifeAmount$ 6\nOracle:Text.";
const SWEEP: &str = "Name:Test Wave\nManaCost:0\nTypes:Instant\n\
 A:SP$ DestroyAll | ValidCards$ Creature | SubAbility$ Halt | SpellDescription$ Text.\n\
 SVar:Halt:DB$ EndCombatPhase\nOracle:Text.";
const EXTRA: &str = "Name:Test Extra\nManaCost:0\nTypes:Instant\n\
 A:SP$ AddPhase | ExtraPhase$ Combat | FollowedBy$ Main2 | ConditionPhases$ Main1,Main2 | SpellDescription$ Text.\nOracle:Text.";

fn setup(step: Step) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[STOP, ALL, BOOST, WELL, FOX, SWEEP, EXTRA], &[]),
        2608,
    );
    sc.turn(A, step);
    for p in [A, B, C] {
        sc.library(p, "Forest", 16);
    }
    sc
}
fn steps(s: &Script, want: Step) -> usize {
    s.count(|e| matches!(e,Event::StepBegan{step} if *step==want))
}
fn until(s: &mut Script, step: Step) {
    for _ in 0..60 {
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

#[test]
fn response_window_precedes_the_spell_lock_and_stack_exile() {
    let mut sc = setup(Step::BeginningOfCombat);
    sc.cards(A, Battlefield, &["Test Well", "Island"]);
    sc.card(C, Battlefield, "Test Well");
    let land = sc.card(A, Hand, "Forest");
    sc.cards(A, Hand, &["Test Heal", "Test Heal"]);
    sc.cards(C, Hand, &["Test Heal", "Test Heal"]);
    sc.card(B, Hand, "Test Heal");
    let id = sc.card(B, Hand, "Test End Battle");
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(id)).join(" ").to_lowercase();
    assert!(
        text.contains("end the combat phase") && text.contains("during combat"),
        "{text}"
    );
    s.tap("Island", ManaType::Blue)
        .activate("Test Well")
        .cast("Test Heal")
        .pass();
    s.cast("Test End Battle")
        .pass()
        .cast("Test Heal")
        .pass_all();
    assert_eq!(s.st.player(C).life, 45);
    assert_eq!(s.st.stack.len(), 3);
    s.pass_all();
    assert_eq!(
        (s.st.turn.active, s.st.turn.step),
        (A, Step::PostcombatMain)
    );
    assert_eq!(steps(&s, Step::EndOfCombat), 0);
    assert_eq!(s.st.player(A).life, 40);
    assert!(s.st.player(A).mana_pool.is_empty());
    assert!(s.st.stack.is_empty() && s.st.left_stack.is_empty());
    assert!(s.find(A, Exile, "Test Heal").is_some());
    assert!(s.find(B, Exile, "Test End Battle").is_some());
    assert_eq!(s.count(|e| matches!(e, Event::Countered { .. })), 0);
    assert_eq!(
        s.count(|e| matches!(
            e,
            Event::AbilityRemoved {
                reason: StackExit::Exiled,
                ..
            }
        )),
        1
    );
    assert!(!s.can_cast("Test Heal"));
    s.pick("land", |_, o| *o == OptionDesc::PlayLand { card: land })
        .pass();
    assert!(s.can_cast("Test Heal"));
    s.pass();
    assert!(!s.can_cast("Test Heal"));
    s.activate("Test Well").pass_all();
    assert_eq!(s.st.player(C).life, 49);
    until(&mut s, Step::Upkeep);
    assert_eq!(s.st.turn.active, B);
    s.pass();
    assert!(s.can_cast("Test Heal"));
}

#[test]
fn blocked_creatures_leave_combat_without_damage_or_end_triggers() {
    let mut sc = setup(Step::BeginningOfCombat);
    let attacker = sc.card(A, Battlefield, "Test Fox");
    let blocker = sc.card(B, Battlefield, "Test Fox");
    sc.card(A, Battlefield, "Test Well");
    sc.card(A, Hand, "Test End Battle");
    let mut s = Script::new(sc.build());
    s.pass_all()
        .pick("attack", |_, o| {
            *o == OptionDesc::Attack {
                attacker,
                defender: B,
            }
        })
        .pass_all();
    s.pick("block", |_, o| {
        *o == OptionDesc::Block { blocker, attacker }
    });
    s.cast("Test End Battle").pass_all();
    assert_eq!(s.st.turn.step, Step::PostcombatMain);
    assert_eq!(steps(&s, Step::EndOfCombat), 0);
    assert_eq!(steps(&s, Step::CombatDamage), 0);
    assert!(s.st.combat.is_none());
    assert!(s.st.stack.is_empty());
    assert_eq!(s.find(A, Battlefield, "Test Fox"), Some(attacker));
    assert_eq!(s.find(B, Battlefield, "Test Fox"), Some(blocker));
    assert!(s.st.object(attacker).tapped);
}

#[test]
fn state_checks_are_resumable_before_the_next_scheduled_phase() {
    let mut sc = setup(Step::PrecombatMain);
    sc.commander(A, Hand, "Test Heal");
    sc.cards(A, Hand, &["Test Extra", "Test End Battle"]);
    let mut s = Script::new(sc.build());
    assert!(!s.can_cast("Test End Battle"));
    s.cast("Test Extra").pass_all();
    until(&mut s, Step::BeginningOfCombat);
    s.cast("Test Heal").cast("Test End Battle").pass_all();
    assert_eq!(s.kind(), ChoiceKind::CommanderToCommandZone);
    assert!(s.st.stack.is_empty());
    assert_eq!(steps(&s, Step::PostcombatMain), 0);
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        let earlier = steps(g, Step::BeginningOfCombat);
        g.pick("commander", |_, o| *o == OptionDesc::Accept);
        assert!(g.find(A, Command, "Test Heal").is_some());
        assert_eq!(
            (g.st.turn.active, g.st.turn.step),
            (A, Step::PostcombatMain)
        );
        assert!(g.st.turn.phases.combat_completed);
        until(g, Step::BeginningOfCombat);
        assert_eq!(g.st.turn.active, A);
        assert_eq!(steps(g, Step::BeginningOfCombat), earlier + 1);
    }
    assert_eq!(save_json(&s.st), save_json(&saved.st));
}

#[test]
fn waiting_trigger_is_forgotten_before_stack_exile() {
    let mut sc = setup(Step::BeginningOfCombat);
    sc.card(A, Battlefield, "Test Fox");
    sc.card(A, Hand, "Test Wave");
    let mut s = Script::new(sc.build());
    s.cast("Test Wave").pass_all();
    assert!(s.find(A, Graveyard, "Test Fox").is_some());
    assert_eq!(s.st.turn.step, Step::PostcombatMain);
    assert!(s.st.stack.is_empty());
    assert_eq!(s.st.player(A).life, 40);
}

#[test]
fn combat_only_timing_includes_the_end_step_but_other_phases_are_unaffected() {
    let mut sc = setup(Step::EndOfCombat);
    sc.card(A, Hand, "Test End Battle");
    let mut s = Script::new(sc.build());
    s.cast("Test End Battle").pass_all();
    assert_eq!(s.st.turn.step, Step::PostcombatMain);
    for step in [Step::PrecombatMain, Step::PostcombatMain, Step::End] {
        let mut sc = setup(step);
        sc.cards(A, Hand, &["Test End Battle", "Test Any Time", "Test Heal"]);
        let mut s = Script::new(sc.build());
        assert!(!s.can_cast("Test End Battle"));
        s.cast("Test Heal").cast("Test Any Time").pass_all();
        assert_eq!(s.st.turn.step, step);
        assert!(s.find(A, Graveyard, "Test Any Time").is_some());
        assert_eq!(s.st.stack.len(), 1);
        s.pass_all();
        assert_eq!(s.st.player(A).life, 45);
    }
}

#[test]
fn unsupported_continuations_and_payments_block() {
    for suffix in [" | SubAbility$ Other", " | UnlessCost$ 1"] {
        let bad = STOP
            .replace("DB$ EndCombatPhase", &format!("DB$ EndCombatPhase{suffix}"))
            .replace(
                "Oracle:",
                "SVar:Other:DB$ GainLife | LifeAmount$ 4\nOracle:",
            );
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
