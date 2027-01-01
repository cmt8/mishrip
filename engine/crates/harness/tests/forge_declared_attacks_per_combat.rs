//! D-583. See docs/rules-notes/d583-declared-attacks-per-combat.md.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, Response,
    layers::chars,
    player_view,
    testing::Scenario,
    turn::Step,
    zones::Zone::{Battlefield, Hand},
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const WATCH: &str = "Name:Test Storm Day\nManaCost:2\nTypes:Enchantment\n\
 S:Mode$ Continuous | Affected$ Creature.YouCtrl | AddPower$ AffectedX | Description$ Text.\n\
 SVar:AffectedX:Count$CardNumAttacksThisTurn\n\
 T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Land.YouCtrl | TriggerZones$ Battlefield | PlayerTurn$ True | Phase$ Main1,Main2 | Execute$ Add | TriggerDescription$ Text.\n\
 SVar:Add:DB$ AddPhase | ExtraPhase$ Combat | ConditionPhases$ Main1,Main2 | ExtraPhaseDelayedTrigger$ Begin | ExtraPhaseDelayedTriggerExcute$ Reset\n\
 SVar:Begin:Mode$ Phase | Phase$ BeginCombat | ValidPlayer$ You | TriggerDescription$ Text.\n\
 SVar:Reset:DB$ UntapAll | ValidCards$ Creature.YouCtrl\n\
 Oracle:Each creature you control gets +1/+0 for each time it attacked this turn.\\nWhenever a land enters under your control, if it's your main phase, there is an additional combat phase after this phase. At the beginning of that combat, untap all creatures you control.";
const FOX: &str = "Name:Test Storm Fox\nManaCost:1\nTypes:Creature Fox\nPT:2/2\nOracle:";
const EXTRA: &str = "Name:Test Storm Combat\nManaCost:0\nTypes:Instant\nA:SP$ AddPhase | ExtraPhase$ Combat | ConditionPhases$ Main1,Main2 | SpellDescription$ Text.\nOracle:Text.";
const REMOVE: &str = "Name:Test Storm Hush\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Permanent | SpellDescription$ Text.\nOracle:Text.";
const PLANT: &str = "Name:Test Storm Rain\nManaCost:0\nTypes:Instant\nA:SP$ Token | TokenScript$ storm_rain | SpellDescription$ Text.\nOracle:Text.";
const TOKEN: (&str, &str) = (
    "storm_rain",
    "Name:Test Storm Cloud\nManaCost:no cost\nTypes:Land\nOracle:",
);
fn setup() -> (Script, ObjectId, ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[WATCH, FOX, EXTRA, REMOVE, PLANT], &[TOKEN]),
        583,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 12);
    }
    sc.cards(
        A,
        Hand,
        &[
            "Mountain",
            "Test Storm Combat",
            "Test Storm Rain",
            "Test Storm Hush",
        ],
    );
    let source = sc.card(A, Battlefield, "Test Storm Day");
    let fox = sc.card(A, Battlefield, "Test Storm Fox");
    (Script::new(sc.build()), source, fox)
}
fn reach(s: &mut Script, player: PlayerId, step: Step) {
    for _ in 0..120 {
        if s.kind() == ChoiceKind::Priority && (s.st.turn.active, s.st.turn.step) == (player, step)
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
    panic!("never reached {player:?} {step:?}");
}
fn attack(s: &mut Script, fox: ObjectId) {
    assert_eq!(s.st.turn.step, Step::BeginningOfCombat);
    s.pass_all();
    assert_eq!(s.kind(), ChoiceKind::DeclareAttackers);
    s.pick("attack", |_, o| {
        *o == OptionDesc::Attack {
            attacker: fox,
            defender: B,
        }
    });
}
fn play(s: &mut Script) {
    s.pick("land", |_, o| matches!(o, OptionDesc::PlayLand { .. }));
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all();
}
#[test]
fn two_inserted_combats_one_untap_each_and_one_bonus_per_declaration() {
    let (mut s, src, fox) = setup();
    let text = rules_text(s.st.card_def(src)).join(" ");
    assert!(
        text.contains("for each time it attacked this turn")
            && text.contains("if it's your main phase")
            && text.contains("At the beginning of that combat"),
        "{text}"
    );
    reach(&mut s, A, Step::BeginningOfCombat);
    attack(&mut s, fox);
    reach(&mut s, A, Step::PostcombatMain);
    assert_eq!(s.st.player(B).life, 37);
    play(&mut s);
    s.cast("Test Storm Rain").pay().pass_all().pass_all();
    let view = player_view(&s.st, B);
    assert_eq!(view.delayed.len(), 2);
    assert_eq!(view.phases.pending.len(), 2);
    assert_eq!(view.phases.pending[0].delayed, Some(view.delayed[1].id));
    assert_eq!(view.phases.pending[1].delayed, Some(view.delayed[0].id));
    let n = s.events.len();
    let mut loaded = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut loaded] {
        for i in 1..=2 {
            reach(g, A, Step::BeginningOfCombat);
            assert!(g.st.object(fox).tapped);
            assert_eq!(g.st.stack.len(), 1);
            assert_eq!(g.st.delayed.len(), 2 - i);
            g.pass_all();
            assert!(!g.st.object(fox).tapped);
            attack(g, fox);
            let c = chars(&g.st, fox);
            assert_eq!(c.declarations.attacks_this_turn(), (i + 1) as u32);
            assert_eq!(c.power, Some((3 + i) as i32));
            assert_eq!(
                player_view(&g.st, A).players[0].attackers_declared_this_turn,
                1
            );
        }
        reach(g, A, Step::End);
        assert_eq!(g.st.player(B).life, 28);
        reach(g, B, Step::Upkeep);
        assert_eq!(chars(&g.st, fox).power, Some(2));
    }
    assert_eq!(&s.events[n..], loaded.events);
    assert_eq!(s.st.state_hash(), loaded.st.state_hash());
}
#[test]
fn a_newer_combat_cannot_take_the_delayed_trigger_or_destroying_its_source_cancel_it() {
    let (mut s, src, fox) = setup();
    play(&mut s);
    s.cast("Test Storm Combat").pay().pass_all();
    s.cast("Test Storm Hush")
        .target_object(src)
        .pay()
        .pass_all();
    reach(&mut s, A, Step::BeginningOfCombat);
    assert_eq!(s.st.delayed.len(), 1);
    assert!(s.st.stack.is_empty());
    attack(&mut s, fox);
    reach(&mut s, A, Step::BeginningOfCombat);
    assert_eq!(s.st.stack.len(), 1);
    assert!(s.st.object(fox).tapped);
    assert!(s.st.delayed.is_empty());
    s.pass_all();
    assert!(!s.st.object(fox).tapped);
    attack(&mut s, fox);
    reach(&mut s, A, Step::BeginningOfCombat);
    assert!(s.st.stack.is_empty());
    assert!(s.st.object(fox).tapped);
    assert_eq!(
        s.count(|e| matches!(
            e,
            Event::StepBegan {
                step: Step::BeginningOfCombat
            }
        )),
        3
    );
}
#[test]
fn an_entry_during_combat_or_an_opponents_main_phase_grants_nothing() {
    for (player, step) in [(A, Step::BeginningOfCombat), (B, Step::PrecombatMain)] {
        let (mut s, _, _) = setup();
        reach(&mut s, player, step);
        if player == B {
            s.pass();
        }
        s.cast("Test Storm Rain").pay().pass_all();
        assert!(s.st.stack.is_empty());
        assert!(s.st.turn.phases.pending.is_empty());
    }
}
#[test]
fn reject_other_timing_windows_and_different_delayed_instructions() {
    for bad in [
        WATCH.replace("Phase$ Main1,Main2", "Phase$ Main1"),
        WATCH.replace("ValidPlayer$ You", "ValidPlayer$ Opponent"),
        WATCH.replace("UntapAll", "TapAll"),
        WATCH.replace("Creature.YouCtrl\nOracle", "Creature\nOracle"),
        WATCH.replace("CardNumAttacksThisTurn", "CardNumAttacksThisCombat"),
        WATCH.replace("if it's your main phase", "if it's a main phase"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
