//! D-1450. Triggers refer to one source and one resulting exile.
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Fading Ranger";
const HALT:&str="Name:Test Fading Ranger
ManaCost:0
Types:Legendary Creature Scout
PT:1/3
T:Mode$ SpellCast | ValidCard$ Card | Execute$ Depart | TriggerZones$ Battlefield | TriggerDescription$ Text.
T:Mode$ Attacks | ValidCard$ Creature | Execute$ Depart | TriggerZones$ Battlefield | Secondary$ True | TriggerDescription$ Text.
SVar:Depart:DB$ ChangeZone | Defined$ Self | Origin$ Battlefield | Destination$ Exile | RememberChanged$ True | SubAbility$ Wait
SVar:Wait:DB$ DelayedTrigger | Mode$ Phase | Phase$ End of Turn | Execute$ Home | ConditionDefined$ Remembered | ConditionPresent$ Card | RememberObjects$ Remembered | TriggerDescription$ Text.
SVar:Home:DB$ ChangeZone | Defined$ DelayTriggerRememberedLKI | Origin$ Exile,Command | Destination$ Battlefield
Oracle:When a player casts a spell or a creature attacks, exile Test Fading Ranger. Return it to the battlefield under its owner's control at the beginning of the next end step.";
const GAIN: &str = "Name:Test Whistle\nManaCost:0\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:You gain 1 life.";
const FOX: &str = "Name:Test Day Fox\nManaCost:1\nTypes:Creature Fox\nPT:1/1\nOracle:";
fn setup(step: Step) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[HALT, GAIN, FOX], &[]),
        1450,
    );
    sc.turn(A, step);
    for p in [A, B] {
        sc.library(p, "Forest", 8);
        sc.card(p, Hand, "Test Whistle");
    }
    sc
}
#[test]
fn several_casts_produce_one_delayed_return() {
    let mut sc = setup(Step::PostcombatMain);
    let original = sc.card(B, Battlefield, NAME);
    let mut s = Script::new(sc.build());
    s.cast("Test Whistle")
        .pay()
        .pass()
        .cast("Test Whistle")
        .pay();
    assert_eq!(s.st.stack.len(), 4);
    s.pass_all();
    let ex = s.find(B, Exile, NAME).unwrap();
    assert!(!s.st.still_there(original));
    let mark = s.events.len();
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.pass_all().pass_all().pass_all();
        assert_eq!(g.st.delayed.len(), 1);
        g.pass_all();
        assert_eq!(g.st.turn.step, Step::End);
        assert_eq!(g.st.stack.len(), 1);
        g.pass_all();
        assert!(g.find(B, Battlefield, NAME).is_some());
        assert!(!g.st.still_there(ex));
        assert!(g.st.delayed.is_empty());
    }
    assert_eq!(s.events[mark..], saved.events);
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
#[test]
fn the_command_zone_is_a_new_identity() {
    for accept in [false, true] {
        let mut sc = setup(Step::PostcombatMain);
        sc.commander(A, Battlefield, NAME);
        let mut s = Script::new(sc.build());
        s.cast("Test Whistle").pay().pass_all();
        assert_eq!(s.kind(), ChoiceKind::CommanderToCommandZone);
        if accept {
            s.pick("command", |_, o| *o == OptionDesc::Accept);
        } else {
            s.pick("stay", |_, o| *o == OptionDesc::Decline);
        }
        s.pass_all().pass_all();
        assert_eq!(s.st.turn.step, Step::End);
        if !s.st.stack.is_empty() {
            s.pass_all();
        }
        assert!(
            s.find(A, if accept { Command } else { Battlefield }, NAME)
                .is_some()
        );
    }
}
#[test]
fn declaring_an_attack_triggers_even_without_a_spell() {
    let mut sc = setup(Step::BeginningOfCombat);
    let fox = sc.card(A, Battlefield, "Test Day Fox");
    sc.card(B, Battlefield, NAME);
    let mut s = Script::new(sc.build());
    s.pass_all().pick("attack", |_, o| {
        *o == OptionDesc::Attack {
            attacker: fox,
            defender: B,
        }
    });
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all();
    assert!(s.find(B, Exile, NAME).is_some());
    assert_eq!(s.st.delayed.len(), 1);
}
#[test]
fn unrelated_origins_or_memories_stay_blocked() {
    for (a, b) in [
        ("Exile,Command", "Command"),
        ("Exile,Command", "Exile,Graveyard"),
        ("Defined$ Self", "Defined$ Targeted"),
        ("RememberChanged$ True", "RememberChanged$ False"),
        ("RememberObjects$ Remembered", "RememberObjects$ Self"),
    ] {
        assert!(!forge_test_blockers(&HALT.replace(a, b)).is_empty(), "{b}");
    }
}
