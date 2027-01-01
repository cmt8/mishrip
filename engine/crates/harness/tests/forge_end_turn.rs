//! D-1276. Ending a turn follows CR 725.1a–f. Invented cards only.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, Response, events::StackExit,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const STOP: &str = "Name:Test Freeze Time\nManaCost:0\nTypes:Instant\n\
 A:SP$ EndTurn | SpellDescription$ Text.\nOracle:End the turn.";
const DIAL: &str = "Name:Test Hourglass\nManaCost:2\nTypes:Artifact\n\
 A:AB$ EndTurn | Cost$ 1 T | PlayerTurn$ True | SpellDescription$ Text.\nOracle:End the turn. Activate only during your turn.";
const ASK: &str = "Name:Test Clockmaker\nManaCost:2\nTypes:Artifact\n\
 A:AB$ EndTurn | Cost$ T | Defined$ ActivePlayer | Optional$ True | SpellDescription$ Text.\nOracle:The player whose turn it is may end the turn.";
const WISH: &str = "Name:Test Wishing Well\nManaCost:2\nTypes:Artifact\n\
 A:AB$ GainLife | Cost$ T | LifeAmount$ 4 | SpellDescription$ Text.\n\
 T:Mode$ Phase | Phase$ End of Turn | ValidPlayer$ You | TriggerZones$ Battlefield | Execute$ Reward | TriggerDescription$ Text.\n\
 SVar:Reward:DB$ GainLife | LifeAmount$ 3\nOracle:Text.";
const REPLY: &str = "Name:Test Answer\nManaCost:0\nTypes:Instant\n\
 A:SP$ GainLife | LifeAmount$ 5 | SpellDescription$ Text.\nOracle:Text.";
const OVERTIME: &str = "Name:Test Overtime\nManaCost:0\nTypes:Instant\n\
 A:SP$ AddTurn | NumTurns$ 1 | SpellDescription$ Text.\nOracle:Text.";
const WATCH: &str = "Name:Test Empty Hands\nManaCost:2\nTypes:Enchantment\n\
 T:Mode$ Discarded | ValidPlayer$ You | TriggerZones$ Battlefield | Execute$ Reward | TriggerDescription$ Text.\n\
 SVar:Reward:DB$ GainLife | LifeAmount$ 2\nOracle:Text.";
const SWEEP: &str = "Name:Test Final Wave\nManaCost:0\nTypes:Sorcery\n\
 A:SP$ DestroyAll | ValidCards$ Artifact,Creature | SubAbility$ End | SpellDescription$ Text.\n\
 SVar:End:DB$ EndTurn\nOracle:Destroy all artifacts and creatures. End the turn.";
const FALL: &str = "Name:Test Farewell Fox\nManaCost:G\nTypes:Creature Fox\nPT:2/2\n\
 T:Mode$ ChangesZone | Origin$ Battlefield | Destination$ Graveyard | ValidCard$ Card.Self | Execute$ Gain | TriggerDescription$ Text.\n\
 SVar:Gain:DB$ GainLife | LifeAmount$ 6\nOracle:Text.";
const MAYBE: &str = "Name:Test Last Page\nManaCost:0\nTypes:Instant\n\
 A:SP$ Draw | NumCards$ 1 | SubAbility$ Stop | SpellDescription$ Text.\n\
 SVar:Stop:DB$ EndTurn | ConditionPlayerTurn$ True\nOracle:Draw a card. If it's your turn, end the turn.";

fn setup() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(
            &[
                STOP, DIAL, ASK, WISH, REPLY, OVERTIME, WATCH, SWEEP, FALL, MAYBE, LATER,
            ],
            &[],
        ),
        1276,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 16);
    }
    sc
}
fn steps(s: &Script, want: Step) -> usize {
    s.count(|e| matches!(e,Event::StepBegan{step} if *step==want))
}
#[test]
fn exile_every_spell_and_ability_without_countering_or_an_end_step() {
    let mut sc = setup();
    sc.card(A, Battlefield, "Test Wishing Well");
    sc.card(A, Hand, "Test Answer");
    sc.card(B, Hand, "Test Freeze Time");
    let mut s = Script::new(sc.build());
    s.activate("Test Wishing Well").cast("Test Answer").pass();
    s.cast("Test Freeze Time");
    assert_eq!(s.st.stack.len(), 3);
    s.pass_all();
    assert_eq!((s.st.turn.active, s.st.turn.step), (B, Step::Upkeep));
    assert!(s.st.stack.is_empty() && s.st.left_stack.is_empty());
    assert!(s.find(B, Exile, "Test Freeze Time").is_some());
    assert!(s.find(A, Exile, "Test Answer").is_some());
    assert_eq!(s.st.player(A).life, 40);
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
    assert_eq!((steps(&s, Step::End), steps(&s, Step::Cleanup)), (0, 1));
}

#[test]
fn a_resolving_activation_uses_the_mana_and_leaves_its_source() {
    let mut sc = setup();
    let id = sc.card(A, Battlefield, "Test Hourglass");
    sc.cards(A, Battlefield, &["Island", "Island"]);
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(id)).join(" ").to_lowercase();
    assert!(
        text.contains("end the turn") && text.contains("during your turn"),
        "{text}"
    );
    s.tap("Island", engine_core::mana::ManaType::Blue);
    s.tap("Island", engine_core::mana::ManaType::Blue);
    s.activate("Test Hourglass").pay().pass_all();
    assert_eq!(s.st.turn.active, B);
    assert!(s.st.object(id).tapped);
    assert!(s.st.player(A).mana_pool.is_empty());
    let mut sc = setup();
    sc.card(B, Battlefield, "Test Hourglass");
    sc.card(B, Battlefield, "Island");
    let mut s = Script::new(sc.build());
    s.pass();
    assert!(!s.has(|_, o| matches!(o, OptionDesc::ActivateAbility { .. })));
}

#[test]
fn only_the_active_player_decides_if_asked() {
    for yes in [false, true] {
        let mut sc = setup();
        sc.card(B, Battlefield, "Test Clockmaker");
        let mut s = Script::new(sc.build());
        s.pass().activate("Test Clockmaker").pass_all();
        assert_eq!((s.kind(), s.who()), (ChoiceKind::MayAbility, A));
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut saved] {
            g.pick("end turn", |_, o| {
                *o == if yes {
                    OptionDesc::Accept
                } else {
                    OptionDesc::Decline
                }
            });
            assert_eq!(g.st.turn.active, if yes { B } else { A });
            assert_eq!(steps(g, Step::End), 0);
        }
        assert_eq!(save_json(&s.st), save_json(&saved.st));
    }
}

#[test]
fn pending_death_trigger_is_lost_but_a_new_cleanup_trigger_gets_priority() {
    let mut sc = setup();
    sc.card(A, Battlefield, "Test Farewell Fox");
    sc.card(A, Battlefield, "Test Empty Hands");
    sc.card(A, Hand, "Test Final Wave");
    sc.cards(A, Hand, &["Island"; 8]);
    let mut s = Script::new(sc.build());
    s.cast("Test Final Wave").pass_all();
    assert_eq!(
        (s.kind(), s.st.turn.step),
        (ChoiceKind::Discard, Step::Cleanup)
    );
    assert!(s.st.pending_triggers.is_empty());
    assert!(s.find(A, Graveyard, "Test Farewell Fox").is_some());
    assert!(s.find(A, Exile, "Test Final Wave").is_some());
    s.respond(Response::Pick(vec![0]));
    assert_eq!(s.st.stack.len(), 1);
    assert_eq!(s.st.turn.step, Step::Cleanup);
    s.pass_all().pass_all();
    assert_eq!(s.st.player(A).life, 42);
    assert_eq!(s.st.zones.hands[0].len(), 7);
    assert_eq!(s.st.turn.active, B);
    assert_eq!(steps(&s, Step::Cleanup), 2);
}

#[test]
fn ending_during_cleanup_starts_another_cleanup() {
    let mut sc = setup();
    sc.card(A, Battlefield, "Test Empty Hands");
    sc.cards(A, Hand, &["Test Freeze Time"; 2]);
    sc.cards(A, Hand, &["Forest"; 7]);
    let mut s = Script::new(sc.build());
    s.cast("Test Freeze Time").pass_all();
    s.pick(
        "discard",
        |s, o| matches!(o,OptionDesc::Card{card} if s.name(*card)=="Forest"),
    );
    assert_eq!(s.st.turn.step, Step::Cleanup);
    assert_eq!(s.st.stack.len(), 1);
    s.cast("Test Freeze Time").pass_all();
    assert_eq!(s.st.player(A).life, 40);
    assert_eq!(steps(&s, Step::Cleanup), 2);
    assert_eq!(s.st.turn.active, B);
}

#[test]
fn scheduled_extra_turn_survives_and_combat_ends() {
    let mut sc = setup();
    sc.cards(A, Hand, &["Test Overtime", "Test Freeze Time"]);
    sc.card(A, Battlefield, "Test Farewell Fox");
    let mut s = Script::new(sc.build());
    s.cast("Test Overtime").pass_all().pass_all().pass_all();
    assert_eq!(s.kind(), ChoiceKind::DeclareAttackers);
    s.respond(Response::Pick(vec![0]));
    assert!(s.st.combat.is_some());
    s.cast("Test Freeze Time").pass_all();
    assert!(s.st.combat.is_none());
    assert_eq!((s.st.turn.active, s.st.turn.step), (A, Step::Upkeep));
    assert_eq!(s.st.player(B).life, 40);
    assert_eq!(steps(&s, Step::End), 0);
}

#[test]
fn conditional_end_applies_only_to_the_casters_turn() {
    for p in [A, B] {
        let mut sc = setup();
        sc.card(p, Hand, "Test Last Page");
        let mut s = Script::new(sc.build());
        if p == B {
            s.pass();
        }
        s.cast("Test Last Page").pass_all();
        assert_eq!(s.st.zones.hands[p.index()].len(), 1);
        assert_eq!(s.st.turn.active, if p == A { B } else { A });
        assert!(
            s.find(p, if p == A { Exile } else { Graveyard }, "Test Last Page")
                .is_some()
        );
    }
}
#[test]
fn malformed_end_instructions_stay_blocked() {
    for bad in [
        ASK.replace("ActivePlayer", "You"),
        ASK.replace("Optional$ True", "Optional$ False"),
        STOP.replace("EndTurn |", "EndTurn | ValidTgts$ Player |"),
        STOP.replace("EndTurn |", "EndTurn | SubAbility$ Follow |")
            + "\nSVar:Follow:DB$ Draw | NumCards$ 2",
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

#[test]
fn state_checks_can_suspend_before_cleanup_without_restoring_priority() {
    let mut sc = setup();
    sc.commander(A, Hand, "Test Wishing Well");
    sc.cards(A, Battlefield, &["Island"; 2]);
    sc.card(A, Hand, "Test Freeze Time");
    let mut s = Script::new(sc.build());
    s.cast("Test Wishing Well")
        .pay()
        .cast("Test Freeze Time")
        .pass_all();
    assert_eq!(s.kind(), ChoiceKind::CommanderToCommandZone);
    assert!(s.st.stack.is_empty());
    assert_eq!(steps(&s, Step::Cleanup), 0);
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.pick("commander", |_, o| *o == OptionDesc::Accept);
        assert!(g.find(A, Command, "Test Wishing Well").is_some());
        assert_eq!((g.st.turn.active, g.st.turn.step), (B, Step::Upkeep));
    }
    assert_eq!(save_json(&s.st), save_json(&saved.st));
}

const LATER: &str = "Name:Test Fragile Might\nManaCost:0\nTypes:Instant\n\
 A:SP$ Pump | ValidTgts$ Creature | NumAtt$ +1 | SubAbility$ Wait | SpellDescription$ Text.\n\
 SVar:Wait:DB$ DelayedTrigger | Mode$ Phase | Phase$ End of Turn | Execute$ Break | RememberObjects$ Targeted | TriggerDescription$ Text.\n\
 SVar:Break:DB$ Destroy | Defined$ DelayTriggerRemembered\n\
 Oracle:Target creature gets +1/+0 until end of turn. Destroy it at the beginning of the next end step.";

#[test]
fn a_skipped_end_step_preserves_a_waiting_trigger_but_not_one_already_on_the_stack() {
    for before in [true, false] {
        let mut sc = setup();
        sc.turn(A, Step::PostcombatMain);
        let fox = sc.card(A, Battlefield, "Test Farewell Fox");
        sc.cards(A, Hand, &["Test Fragile Might", "Test Freeze Time"]);
        let mut s = Script::new(sc.build());
        s.cast("Test Fragile Might").target_object(fox).pass_all();
        assert_eq!(s.st.delayed.len(), 1);
        if !before {
            s.pass_all();
            assert_eq!(s.st.turn.step, Step::End);
            assert_eq!(s.st.stack.len(), 1);
        }
        s.cast("Test Freeze Time").pass_all();
        assert_eq!(s.st.delayed.len(), usize::from(before));
        assert_eq!(engine_core::layers::chars(&s.st, fox).power, Some(2));
        for _ in 0..60 {
            if s.st.turn.step == Step::End {
                break;
            }
            match s.kind() {
                ChoiceKind::Priority => {
                    s.pass();
                }
                ChoiceKind::DeclareAttackers | ChoiceKind::DeclareBlockers => {
                    s.respond(Response::Pick(vec![]));
                }
                k => panic!("unexpected {k:?}"),
            }
        }
        assert_eq!(s.st.turn.step, Step::End);
        assert_eq!(s.st.stack.len(), usize::from(before));
        s.pass_all();
        assert_eq!(s.st.zones.battlefield.contains(&fox), !before);
    }
}
