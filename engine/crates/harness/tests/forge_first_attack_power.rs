//! D-2572. The declaration that first meets a threshold is a turn event.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, Response, layers::chars,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers_in, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const PEAK: &str = "Name:Test Peak\nManaCost:no cost\nTypes:Land Mountain\nOracle:Text.";
const WATCH:&str="Name:Test Ridge Wurm
ManaCost:0
Types:Creature Wurm
PT:0/5
S:Mode$ Continuous | AffectedDefined$ Self | AddPower$ Bonus | Description$ Text.
SVar:Bonus:Count$Valid Mountain.YouCtrl/Times.2
T:Mode$ AttackersDeclared | ValidAttackers$ Creature.YouCtrl | TriggerZones$ Battlefield | CheckSVar$ Sum | SVarCompare$ GE6 | NoResolvingCheck$ True | Execute$ Ready | TriggerDescription$ Text.
SVar:Sum:Count$Valid Creature.attacking$CardPower/Times.Enabled
SVar:Ready:DB$ UntapAll | ValidCards$ Creature.YouCtrl+attacking | SubAbility$ Again
SVar:Again:DB$ AddPhase | ExtraPhase$ Combat | AfterPhase$ EndCombat | SubAbility$ Stop
SVar:Stop:DB$ StoreSVar | SVar$ Enabled | Type$ Number | Expression$ 0
T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ Reset | Static$ True
T:Mode$ TurnBegin | Execute$ Reset | Static$ True
SVar:Reset:DB$ StoreSVar | SVar$ Enabled | Type$ Number | Expression$ 1
Oracle:This creature gets +2/+0 for each Mountain you control.\\nWhenever you attack with creatures with total power 6 or greater for the first time each turn, untap all attacking creatures. After this phase, there is an additional combat phase.";
const AGAIN: &str = "Name:Test Sweep\nManaCost:0\nTypes:Instant\nA:SP$ AddPhase | ExtraPhase$ Combat | ConditionPhases$ Main1,Main2 | ConditionPlayerTurn$ True | SpellDescription$ Text.\nOracle:Text.";
const STOP: &str = "Name:Test Quell\nManaCost:0\nTypes:Instant\nA:SP$ Counter | TargetType$ Triggered | ValidTgts$ Card | SpellDescription$ Counter target triggered ability.\nOracle:Counter target triggered ability.";
const SCOUT: &str = "Name:Test Scout\nManaCost:0\nTypes:Creature Scout\nPT:2/1\nOracle:Text.";
const BEAST: &str =
    "Name:Test Bull\nManaCost:0\nTypes:Creature Ox\nPT:6/4\nK:Vigilance\nOracle:Vigilance";
const RETURN: &str = "Name:Test Retreat\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Battlefield | Destination$ Hand | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[PEAK, WATCH, AGAIN, STOP, SCOUT, BEAST, RETURN], &[]),
        2572,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 20);
    }
    sc.turn(A, Step::PrecombatMain);
    sc.cards(A, Battlefield, &["Test Peak", "Test Peak"]);
    sc
}
fn until(g: &mut Script, who: PlayerId, step: Step) {
    for _ in 0..90 {
        if g.kind() == ChoiceKind::Priority && g.st.turn.active == who && g.st.turn.step == step {
            return;
        }
        match g.kind() {
            ChoiceKind::Priority => g.pass_all(),
            ChoiceKind::DeclareAttackers | ChoiceKind::DeclareBlockers => {
                g.respond(Response::Pick(vec![]))
            }
            other => panic!("{other:?}"),
        };
    }
    panic!("missed {step:?}");
}
fn attack(g: &mut Script, ids: &[ObjectId]) {
    until(g, A, Step::BeginningOfCombat);
    g.pass_all();
    assert_eq!(g.kind(), ChoiceKind::DeclareAttackers);
    let mut count = 0;
    while g.kind() == ChoiceKind::DeclareAttackers {
        let pick = g.options().iter().position(
            |o| matches!(o,OptionDesc::Attack{attacker,defender:B} if ids.contains(attacker)),
        );
        count += usize::from(pick.is_some());
        g.respond(Response::Pick(pick.into_iter().collect()));
    }
    assert_eq!(count, ids.len());
    assert_eq!(g.kind(), ChoiceKind::Priority);
}

#[test]
fn a_smaller_attack_can_precede_the_first_qualifying_one() {
    let mut sc = scene();
    let watcher = sc.card(A, Battlefield, "Test Ridge Wurm");
    let team = sc.cards(A, Battlefield, &["Test Scout", "Test Scout"]);
    sc.card(A, Hand, "Test Sweep");
    let mut g = Script::new(sc.build());
    assert_eq!(chars(&g.st, watcher).power, Some(4));
    assert!(
        rules_text(g.st.card_def(watcher))
            .join(" ")
            .contains("power 6 or greater for the first time each turn")
    );
    g.cast("Test Sweep").pass_all();
    attack(&mut g, &[team[0]]);
    assert!(g.st.stack.is_empty());
    attack(&mut g, &[watcher, team[1]]);
    assert_eq!(g.st.stack.len(), 1);
    assert!(g.st.object(watcher).tapped);
    let mut copy = Script::new(load_json(&save_json(&g.st)).unwrap());
    for game in [&mut g, &mut copy] {
        game.pass_all();
        assert!(game.st.object(team[0]).tapped);
        assert!(!game.st.object(team[1]).tapped);
        assert!(!game.st.object(watcher).tapped);
        attack(game, &[watcher, team[1]]);
        assert!(game.st.stack.is_empty());
        until(game, A, Step::PostcombatMain);
        assert_eq!(game.st.player(B).life, 26);
        until(game, B, Step::Upkeep);
        attack(game, &[watcher, team[1]]);
        assert_eq!(game.st.stack.len(), 1);
        game.st.check_invariants().unwrap();
    }
    assert_eq!(copy.st.state_hash(), g.st.state_hash());
}

#[test]
fn the_first_event_counts_even_if_countered_or_before_the_watcher_arrives() {
    for later in [false, true] {
        let mut sc = scene();
        sc.card(A, if later { Hand } else { Battlefield }, "Test Ridge Wurm");
        let bull = sc.card(A, Battlefield, "Test Bull");
        sc.cards(A, Hand, &["Test Sweep", "Test Quell"]);
        let mut g = Script::new(sc.build());
        attack(&mut g, &[bull]);
        if later {
            assert!(g.st.stack.is_empty());
        } else {
            let triggered = g.st.stack.last().unwrap().id;
            g.cast("Test Quell").target_object(triggered).pass_all();
            assert!(g.st.stack.is_empty());
        }
        until(&mut g, A, Step::PostcombatMain);
        g = Script::new(load_json(&save_json(&g.st)).unwrap());
        if later {
            g.cast("Test Ridge Wurm").pass_all();
        }
        g.cast("Test Sweep").pass_all();
        attack(&mut g, &[bull]);
        assert!(g.st.stack.is_empty());
        assert_eq!(g.st.turn.active, A);
    }
}
#[test]
fn power_loss_before_resolution_does_not_cancel_extra_combat() {
    let mut sc = scene();
    let watcher = sc.card(A, Battlefield, "Test Ridge Wurm");
    let scout = sc.card(A, Battlefield, "Test Scout");
    sc.card(A, Hand, "Test Retreat");
    let mut g = Script::new(sc.build());
    attack(&mut g, &[watcher, scout]);
    g.cast("Test Retreat")
        .target_object(watcher)
        .pass_all()
        .pass_all();
    assert!(!g.st.object(scout).tapped);
    attack(&mut g, &[scout]);
    assert_eq!(g.st.player(B).life, 38);
    assert!(g.st.stack.is_empty());
}
#[test]
fn verify_the_linked_switch_and_threshold_as_a_unit() {
    assert!(forge_test_blockers_in(&[WATCH, PEAK], &[]).is_empty());
    for (a, b) in [
        ("GE6", "GE5"),
        ("GE6", "GT6"),
        ("Times.Enabled", "Times.Other"),
        ("Expression$ 0", "Expression$ 1"),
        ("Expression$ 1", "Expression$ 2"),
        (
            "ValidCards$ Creature.YouCtrl+attacking",
            "ValidCards$ Creature.YouCtrl",
        ),
        ("AfterPhase$ EndCombat", "AfterPhase$ Main2"),
        ("Static$ True", "Static$ False"),
        ("TurnBegin", "TurnEnd"),
        ("NoResolvingCheck$ True", "NoResolvingCheck$ False"),
        (
            "for the first time each turn",
            "for the second time each turn",
        ),
        (
            "ValidAttackers$ Creature.YouCtrl",
            "ValidAttackers$ Creature.OppCtrl",
        ),
        ("Type$ Number", "Type$ Number | Optional$ True"),
    ] {
        let changed = WATCH.replace(a, b);
        assert!(
            !forge_test_blockers_in(&[&changed, PEAK], &[]).is_empty(),
            "{a}: {b}"
        );
    }
}
