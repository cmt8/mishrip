//! D-216. Invented scripts. See docs/rules-notes/d216-pump-duration.md.
use card_model::{EffectBoundary, Keyword};
use engine_core::client::{EventView, Seat};
use engine_core::layers::chars;
use engine_core::testing::Scenario;
use engine_core::turn::Step;
use engine_core::zones::Zone::{Battlefield, Hand};
use engine_core::{ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, Response, player_view};
use harness::script::Script;
use harness::{forge_test_blockers, forge_test_catalog};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const UNIT: &str = "Name:Test Dawn Knight\nManaCost:0\nTypes:Creature Knight\nPT:2/3\nOracle:";
const TURN: &str = "Name:Test Dawn Turn\nManaCost:0\nTypes:Instant\nA:SP$ AddTurn | NumTurns$ 1 | SpellDescription$ Text.\nOracle:Text.";
const PHASE: &str = "Name:Test Dawn Assault\nManaCost:0\nTypes:Instant\nA:SP$ AddPhase | ExtraPhase$ Combat | ConditionPhases$ Main1,Main2 | ConditionPlayerTurn$ True | SpellDescription$ Text.\nOracle:Text.";

fn pump(rules: &str) -> String {
    format!(
        "Name:Test Dawn Call\nManaCost:0\nTypes:Instant\nA:SP$ {rules} | SpellDescription$ Text.\nOracle:Text."
    )
}

fn setup(text: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[UNIT, TURN, PHASE, text], &[]),
        216,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 12);
    }
    sc.turn(A, Step::PrecombatMain);
    sc
}

fn until(s: &mut Script, player: PlayerId, step: Step) {
    for _ in 0..120 {
        if s.kind() == ChoiceKind::Priority && s.st.turn.active == player && s.st.turn.step == step
        {
            return;
        }
        match s.kind() {
            ChoiceKind::Priority => s.pass(),
            ChoiceKind::DeclareAttackers | ChoiceKind::DeclareBlockers => {
                s.respond(Response::Pick(vec![]))
            }
            other => panic!("unexpected {other:?}"),
        };
    }
    panic!("never reached {step:?}")
}

#[test]
fn cr_611_2a_the_object_change_outlasts_the_spell_and_cleanup() {
    for (duration, expected) in [(" | Duration$ Permanent", 5), ("", 2)] {
        let mut sc = setup(&pump(&format!(
            "Pump | ValidTgts$ Creature | NumAtt$ 3 | KW$ Flying{duration}"
        )));
        let id = sc.card(A, Battlefield, "Test Dawn Knight");
        sc.card(A, Hand, "Test Dawn Call");
        let mut s = Script::new(sc.build());
        s.cast("Test Dawn Call").target_object(id).pass_all();
        assert_eq!(chars(&s.st, id).power, Some(5));
        until(&mut s, B, Step::Upkeep);
        assert_eq!(chars(&s.st, id).power, Some(expected));
        assert_eq!(chars(&s.st, id).has(Keyword::Flying), expected == 5);
    }
}

#[test]
fn cr_500_4_and_611_2c_freeze_the_set_until_the_casters_turn() {
    let mut sc = setup(&pump(
        "PumpAll | ValidCards$ Creature | NumAtt$ 2 | KW$ Flying | Duration$ UntilYourNextTurn",
    ));
    let first = sc.card(B, Battlefield, "Test Dawn Knight");
    sc.cards(A, Hand, &["Test Dawn Call", "Test Dawn Knight"]);
    let st = sc.build();
    let mut view = EventView::new(&st, Seat::Spectator);
    let mut s = Script::new(st);
    s.cast("Test Dawn Call").pass_all();
    assert!(view.redact(&s.events).iter().any(|e| matches!(
        e,
        Event::EffectEndsAt {
            controller: A,
            until: EffectBoundary::YourNextTurn,
            ..
        }
    )));
    s.cast("Test Dawn Knight").pass_all();
    let later = s.find(A, Battlefield, "Test Dawn Knight").unwrap();
    assert_eq!(chars(&s.st, later).power, Some(2));
    until(&mut s, B, Step::Upkeep);
    assert_eq!(chars(&s.st, first).power, Some(4));
    let mut saved = Script::new(harness::load_json(&harness::save_json(&s.st)).unwrap());
    until(&mut s, A, Step::Upkeep);
    until(&mut saved, A, Step::Upkeep);
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
    assert!(!chars(&s.st, first).has(Keyword::Flying));
    assert_eq!(chars(&s.st, first).power, Some(2));
}

#[test]
fn cr_500_7_expire_as_an_inserted_turn_begins() {
    let mut sc = setup(&pump(
        "Pump | ValidTgts$ Creature | NumAtt$ -2 | Duration$ UntilYourNextTurn",
    ));
    let id = sc.card(B, Battlefield, "Test Dawn Knight");
    sc.cards(A, Hand, &["Test Dawn Call", "Test Dawn Turn"]);
    let mut s = Script::new(sc.build());
    s.cast("Test Dawn Call")
        .target_object(id)
        .pass_all()
        .cast("Test Dawn Turn")
        .pass_all();
    assert_eq!(chars(&s.st, id).power, Some(0));
    until(&mut s, A, Step::Upkeep);
    assert!(s.st.turn.resume_after.is_some());
    assert_eq!(chars(&s.st, id).power, Some(2));
}

#[test]
fn cr_511_3_remove_both_kinds_of_effect_before_the_next_combat() {
    let mut sc = setup(&pump(
        "Pump | ValidTgts$ Creature | NumAtt$ 4 | KW$ HIDDEN CARDNAME can't block. | Duration$ UntilEndOfCombat | ActivationPhases$ BeginCombat->EndCombat",
    ));
    sc.card(A, Battlefield, "Test Dawn Knight");
    let guard = sc.card(B, Battlefield, "Test Dawn Knight");
    sc.cards(A, Hand, &["Test Dawn Call", "Test Dawn Assault"]);
    let mut s = Script::new(sc.build());
    s.cast("Test Dawn Assault").pass_all();
    until(&mut s, A, Step::BeginningOfCombat);
    s.cast("Test Dawn Call").target_object(guard).pass_all();
    s.pass_all().pick("attack", |_, o| {
        matches!(o, OptionDesc::Attack { defender: B, .. })
    });
    s.pass_all();
    assert_ne!(s.kind(), ChoiceKind::DeclareBlockers);
    until(&mut s, A, Step::EndOfCombat);
    assert_eq!(chars(&s.st, guard).power, Some(6));
    assert!(
        player_view(&s.st, B)
            .lasting
            .iter()
            .any(|e| e.until_end_of_combat && e.about == Some(guard))
    );
    until(&mut s, A, Step::BeginningOfCombat);
    assert_eq!(chars(&s.st, guard).power, Some(2));
    assert!(player_view(&s.st, B).lasting.is_empty());
}

#[test]
fn refuse_other_durations_and_guesses_outside_combat() {
    for rules in [
        "Pump | ValidTgts$ Creature | NumAtt$ 1 | Duration$ UntilEndOfCombat",
        "Pump | ValidTgts$ Creature | KW$ Flying | Duration$ PermanentUntil",
        "Pump | ValidTgts$ Creature | NumAtt$ 2 | Duration$ AsLongAsControl",
        "Pump | ValidTgts$ Creature | NumAtt$ 2 | Duration$ UntilYourNextUpkeep",
        "PumpAll | ValidCards$ Creature | NumAtt$ 2 | Duration$ Perpetual",
        "Pump | Defined$ You | KW$ Hexproof | Duration$ Permanent",
    ] {
        assert!(!forge_test_blockers(&pump(rules)).is_empty(), "{rules}");
    }
}

#[test]
fn cr_611_2c_those_creatures_remain_identified_after_the_counter_batch() {
    let spell = "Name:Test Dawn Call\nManaCost:0\nTypes:Instant\n\
        A:SP$ PutCounterAll | ValidCards$ Creature.!HasCounters | CounterType$ P1P1 | CounterNum$ 1 | SubAbility$ Rise | SpellDescription$ Text.\n\
        SVar:Rise:DB$ PumpAll | ValidCards$ Creature.!HasCounters | KW$ Flying | Duration$ UntilYourNextTurn\n\
        Oracle:Put a +1/+1 counter on each creature without counters. Those creatures gain flying until your next turn.";
    let mut sc = setup(spell);
    let first = sc.card(B, Battlefield, "Test Dawn Knight");
    let excluded = sc.card(B, Battlefield, "Test Dawn Knight");
    sc.counters(excluded, card_model::CounterKind::CHARGE, 1);
    sc.card(A, Hand, "Test Dawn Call");
    let mut s = Script::new(sc.build());
    s.cast("Test Dawn Call").pass_all();
    let c = chars(&s.st, first);
    assert_eq!(c.power, Some(3));
    assert!(c.has(Keyword::Flying));
    assert!(!chars(&s.st, excluded).has(Keyword::Flying));
}

#[test]
fn cr_500_4_turn_based_expiry_also_applies_to_rules() {
    let mut sc = setup(&pump(
        "Pump | ValidTgts$ Creature | KW$ HIDDEN CARDNAME can't block. | Duration$ UntilYourNextTurn",
    ));
    let guard = sc.card(B, Battlefield, "Test Dawn Knight");
    sc.card(A, Hand, "Test Dawn Call");
    let mut s = Script::new(sc.build());
    s.cast("Test Dawn Call").target_object(guard).pass_all();
    until(&mut s, B, Step::Upkeep);
    assert!(
        player_view(&s.st, B)
            .lasting
            .iter()
            .any(|e| e.until_your_turn_begins && e.about == Some(guard))
    );
    until(&mut s, A, Step::Upkeep);
    assert!(player_view(&s.st, B).lasting.is_empty());
}
