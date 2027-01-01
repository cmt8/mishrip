//! D-2346. Resolve the upkeep choice before replacing any step or phase.
use card_model::CounterKind;
use engine_core::{
    ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, Response, testing::Scenario, turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const CLOCK:&str="Name:Test Moon Clock
ManaCost:3
Types:Creature Construct
PT:2/3
T:Mode$ Phase | Phase$ Upkeep | ValidPlayer$ Opponent | Execute$ Pick | TriggerZones$ Battlefield | TriggerDescription$ Text.
SVar:Pick:DB$ GenericChoice | Defined$ TriggeredPlayer | Choices$ Morning,Work,Battle | ShowChoice$ ExceptSelf
SVar:Morning:DB$ SkipPhase | Defined$ TriggeredPlayer | Step$ Draw | Duration$ EndOfTurn | SpellDescription$ Text.
SVar:Work:DB$ SkipPhase | Defined$ TriggeredPlayer | Phase$ Main | Duration$ EndOfTurn | SpellDescription$ Text.
SVar:Battle:DB$ SkipPhase | Defined$ TriggeredPlayer | Phase$ BeginCombat | Duration$ EndOfTurn | SpellDescription$ Text.
Oracle:Text.";
const STORY: &str = "Name:Test Clock Story
ManaCost:1
Types:Enchantment Saga
K:Chapter:2:Gain,Gain
SVar:Gain:DB$ GainLife | LifeAmount$ 1 | SpellDescription$ Text.
Oracle:I, II — You gain 1 life.";
const BOUNCE:&str="Name:Test Rewind
ManaCost:0
Types:Instant
A:SP$ ChangeZone | Origin$ Battlefield | Destination$ Hand | ValidTgts$ Creature | SpellDescription$ Text.
Oracle:Text.";
const PAIR: &str = "Name:Test Pair\nManaCost:0\nTypes:Instant\n\
    A:SP$ AddPhase | ExtraPhase$ Combat | FollowedBy$ Main2 | ConditionPhases$ Main1,Main2 | SpellDescription$ Text.\nOracle:Text.";
const SUN: &str = "Name:Test Morning\nManaCost:0\nTypes:Enchantment\n\
    T:Mode$ Phase | Phase$ Main2 | ValidPlayer$ You | TriggerZones$ Battlefield | Execute$ More | TriggerDescription$ Text.\n\
    SVar:More:DB$ AddPhase | ExtraPhase$ Beginning\nOracle:Text.";
const RESERVE:&str="Name:Test Last Rally
ManaCost:0
Types:Instant
A:SP$ AddPhase | ExtraPhase$ Combat | AfterPhase$ Main2 | FollowedBy$ Main2 | BeforeFirstPostCombatMainEnd$ True | ExtraPhaseDelayedTrigger$ Call | ExtraPhaseDelayedTriggerExcute$ Stand | SpellDescription$ Text.
SVar:Call:Mode$ Phase | Phase$ BeginCombat | TriggerDescription$ Text.
SVar:Stand:DB$ UntapAll | ValidCards$ Creature.attackedThisTurn
Oracle:Text.";

fn setup(extra: &[&str]) -> Scenario {
    let mut cards = vec![CLOCK];
    cards.extend_from_slice(extra);
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&cards, &[]),
        2346,
    );
    sc.turn(C, Step::End);
    for p in [A, B, C] {
        sc.library(p, "Forest", 12);
    }
    sc
}
fn choose(s: &mut Script, index: u8) {
    s.pass_all();
    assert_eq!(
        (s.st.turn.active, s.st.turn.step, s.who()),
        (A, Step::Upkeep, A)
    );
    assert!(matches!(s.kind(), ChoiceKind::ChooseOne { .. }));
    let word = ["draw step", "main phase", "combat phase"][usize::from(index)];
    s.pick(
        "skip",
        |_, o| matches!(o,OptionDesc::Instruction{index:i,text} if *i==index&&text.contains(word)),
    );
}
fn until(s: &mut Script, step: Step) {
    for _ in 0..90 {
        assert_eq!(s.st.turn.active, A);
        match s.kind() {
            ChoiceKind::Priority if s.st.turn.step == step => return,
            ChoiceKind::Priority => s.pass(),
            ChoiceKind::DeclareAttackers | ChoiceKind::DeclareBlockers => {
                s.respond(Response::Pick(vec![]))
            }
            kind => panic!("unexpected {kind:?}"),
        };
    }
    panic!("missed {step:?}")
}
fn count(s: &Script, wanted: Step) -> usize {
    s.events
        .iter()
        .filter(|e| matches!(e,Event::StepBegan{step} if *step==wanted))
        .count()
}

#[test]
fn skipped_mains_have_no_priority_triggers_lore_or_reserved_combat() {
    let mut sc = setup(&[SUN, STORY, RESERVE]);
    sc.card(B, Battlefield, "Test Moon Clock");
    sc.card(A, Battlefield, "Test Morning");
    let story = sc.card(A, Battlefield, "Test Clock Story");
    sc.card(A, Hand, "Test Last Rally");
    let mut s = Script::new(sc.build());
    s.pass_all();
    choose(&mut s, 1);
    s.cast("Test Last Rally").pay().pass_all();
    assert_eq!(s.st.turn.phases.after_second_main.len(), 2);
    s.pass_all();
    assert_eq!(s.st.turn.step, Step::Draw);
    s.pass_all();
    assert_eq!(s.st.turn.step, Step::BeginningOfCombat);
    until(&mut s, Step::End);
    assert_eq!(count(&s, Step::BeginningOfCombat), 1);
    assert_eq!(
        count(&s, Step::PrecombatMain) + count(&s, Step::PostcombatMain),
        0
    );
    assert_eq!(s.st.object(story).counters_of(CounterKind::LORE), 0);
    assert!(!s.st.turn.phases.second_main_completed);
    s.pass_all();
    assert_eq!((s.st.turn.active, s.st.turn.step), (B, Step::Upkeep));
    assert!(s.st.stack.is_empty() && s.st.lasting.is_empty() && s.st.delayed.is_empty());
    s.pass_all().pass_all();
    assert_eq!(s.st.turn.step, Step::PrecombatMain);
}

#[test]
fn all_combats_are_skipped_while_their_following_mains_still_begin() {
    let mut sc = setup(&[PAIR, BOUNCE, STORY]);
    let clock = sc.card(C, Battlefield, "Test Moon Clock");
    let story = sc.card(A, Battlefield, "Test Clock Story");
    sc.cards(A, Hand, &["Test Pair", "Test Rewind"]);
    let mut s = Script::new(sc.build());
    s.pass_all();
    choose(&mut s, 2);
    s.cast("Test Rewind").target_object(clock).pass_all();
    until(&mut s, Step::PrecombatMain);
    assert_eq!(s.st.object(story).counters_of(CounterKind::LORE), 1);
    s.pass_all().cast("Test Pair").pay().pass_all();
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        for _ in 0..2 {
            g.pass_all();
            assert_eq!(
                (g.st.turn.step, g.kind()),
                (Step::PostcombatMain, ChoiceKind::Priority)
            );
        }
        g.pass_all();
        assert_eq!(g.st.turn.step, Step::End);
        assert_eq!(g.st.object(story).counters_of(CounterKind::LORE), 1);
        assert_eq!(count(g, Step::PostcombatMain), 2);
        assert_eq!(count(g, Step::BeginningOfCombat), 0);
        assert!(!g.st.turn.phases.combat_completed);
    }
}

#[test]
fn both_the_ordinary_and_a_later_added_draw_step_are_skipped() {
    let mut sc = setup(&[SUN]);
    sc.card(B, Battlefield, "Test Moon Clock");
    sc.card(A, Battlefield, "Test Morning");
    let mut s = Script::new(sc.build());
    s.pass_all();
    choose(&mut s, 0);
    s.pass_all();
    assert_eq!(s.st.turn.step, Step::PrecombatMain);
    until(&mut s, Step::PostcombatMain);
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all().pass_all();
    assert_eq!(s.st.turn.step, Step::Upkeep);
    choose(&mut s, 2);
    until(&mut s, Step::End);
    assert_eq!(count(&s, Step::Draw), 0);
    assert_eq!(s.st.player(A).drawn_this_turn, 0);
}

#[test]
fn two_opponents_allow_the_same_choice_and_an_active_player_replacement_decision() {
    let mut sc = setup(&[]);
    for p in [B, C] {
        sc.card(p, Battlefield, "Test Moon Clock");
    }
    let mut s = Script::new(sc.build());
    s.pass_all();
    choose(&mut s, 2);
    choose(&mut s, 2);
    until(&mut s, Step::PrecombatMain);
    s.pass_all();
    assert_eq!((s.kind(), s.who()), (ChoiceKind::ChooseReplacement, A));
    assert_eq!(s.options().len(), 2);
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for (idx, g) in [&mut s, &mut saved].into_iter().enumerate() {
        g.respond(Response::Pick(vec![idx]));
        assert_eq!(g.st.turn.step, Step::PostcombatMain);
        assert_eq!(count(g, Step::BeginningOfCombat), 0);
    }
}

#[test]
fn wrong_player_duration_or_phase_and_additional_actions_stay_blocked() {
    for (from, to) in [
        ("ValidPlayer$ Opponent", "ValidPlayer$ You"),
        ("Duration$ EndOfTurn", "Duration$ Permanent"),
        ("Defined$ TriggeredPlayer", "Defined$ You"),
        ("Phase$ Main", "Phase$ Main2"),
        ("Step$ Draw", "Step$ Upkeep"),
        (
            "Phase$ BeginCombat",
            "Phase$ BeginCombat | SubAbility$ Morning",
        ),
    ] {
        assert!(
            !forge_test_blockers(&CLOCK.replace(from, to)).is_empty(),
            "{to}"
        );
    }
}

#[test]
fn skipping_all_three_reaches_end_step_without_an_intermediate_priority_window() {
    let d = PlayerId(3);
    let mut sc = Scenario::new(
        GameConfig::commander(4),
        forge_test_catalog(&[CLOCK], &[]),
        2346,
    );
    sc.turn(d, Step::End);
    sc.library(A, "Forest", 6);
    for p in [B, C, d] {
        sc.card(p, Battlefield, "Test Moon Clock");
    }
    let mut s = Script::new(sc.build());
    s.pass_all();
    for i in 0..3 {
        choose(&mut s, i);
    }
    s.pass_all();
    assert_eq!(
        (s.st.turn.active, s.st.turn.step, s.kind()),
        (A, Step::End, ChoiceKind::Priority)
    );
    assert_eq!(s.st.player(A).drawn_this_turn, 0);
    let steps: Vec<_> = s
        .events
        .iter()
        .filter_map(|e| match e {
            Event::StepBegan { step } => Some(*step),
            _ => None,
        })
        .collect();
    assert!(steps.ends_with(&[Step::Upkeep, Step::End]), "{steps:?}");
}
