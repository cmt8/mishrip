//! D-849. One trigger for each attacked opponent with more life.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, Response, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const D: PlayerId = PlayerId(3);
const NAME: &str = "Test Tide Clerk";
const CLERK: &str = "Name:Test Tide Clerk\nManaCost:2 U\nTypes:Enchantment\n\
T:Mode$ AttackersDeclaredOneTarget | AttackedTarget$ Opponent.lifeGTX | TriggerZones$ Battlefield | Execute$ Learn | TriggerDescription$ Text.\n\
SVar:Learn:DB$ Draw | Defined$ TriggeredAttackingPlayer | SubAbility$ Grow | ConditionCheckSVar$ PlayerCountDefinedTriggeredAttackedTarget$HasPropertylifeGTX\n\
SVar:Grow:DB$ PutCounter | Choices$ Creature.YouCtrl | CounterType$ P1P1 | CounterNum$ 2 | ConditionCheckSVar$ PlayerCountDefinedTriggeredAttackedTarget$HasPropertylifeGTX\n\
SVar:X:PlayerCountOpponents$LowestLifeTotal\nOracle:Text.";
const FOX: &str =
    "Name:Test Tide Fox\nManaCost:2\nTypes:Creature Fox\nPT:1/1\nK:Shroud\nOracle:Shroud";
const CAT: &str = "Name:Test Tide Cat\nManaCost:2\nTypes:Creature Cat\nPT:1/1\nOracle:";
const MEDIC: &str = "Name:Test Tide Aid\nManaCost:0\nTypes:Instant\nA:SP$ GainLife | ValidTgts$ Player | LifeAmount$ 4 | SpellDescription$ Text.\nOracle:Text.";
const REMOVE: &str = "Name:Test Tide Erase\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const WALKER: &str = "Name:Test Tide Scout\nManaCost:4\nTypes:Legendary Planeswalker Ajani\nLoyalty:3\nA:AB$ GainLife | Cost$ AddCounter<1/LOYALTY> | Planeswalker$ True | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";
fn scene(owner: PlayerId, lives: &[i32]) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(lives.len() as u8),
        forge_test_catalog(&[CLERK, FOX, CAT, MEDIC, REMOVE, WALKER], &[]),
        849,
    );
    sc.turn(A, Step::BeginningOfCombat);
    for (i, &n) in lives.iter().enumerate() {
        let p = PlayerId(i as u8);
        sc.library(p, "Forest", 8);
        sc.life(p, n);
    }
    sc.card(owner, Battlefield, NAME);
    sc
}
fn attack(mut sc: Scenario, to: &[Option<PlayerId>]) -> (Script, Vec<ObjectId>) {
    let walker = sc.card(B, Battlefield, "Test Tide Scout");
    sc.counters(walker, CounterKind::LOYALTY, 3);
    let units: Vec<_> = to
        .iter()
        .map(|_| sc.card(A, Battlefield, "Test Tide Cat"))
        .collect();
    let mut s = Script::new(sc.build());
    s.pass_all();
    for (&attacker, &defender) in units.iter().zip(to) {
        s.pick("attack", |_, o| {
            *o == match defender {
                Some(defender) => OptionDesc::Attack { attacker, defender },
                None => OptionDesc::AttackPlaneswalker {
                    attacker,
                    planeswalker: walker,
                },
            }
        });
    }
    if s.kind() == ChoiceKind::DeclareAttackers {
        s.respond(Response::Pick(vec![]));
    }
    if s.kind() == ChoiceKind::OrderTriggers {
        s.respond(Response::Order((0..s.options().len()).collect()));
    }
    (s, units)
}
#[test]
fn one_trigger_per_opponent_and_the_attacking_player_draws() {
    let mut sc = scene(D, &[30, 40, 32, 20]);
    let fox = sc.card(D, Battlefield, "Test Tide Fox");
    sc.card(D, Battlefield, "Test Tide Cat");
    let (mut s, _) = attack(sc, &[Some(B), Some(B), Some(C), Some(D), None]);
    let text = rules_text(s.st.card_def(s.find(D, Battlefield, NAME).unwrap())).join(" ");
    for part in [
        "a player attacks one of your opponents",
        "if that opponent has more life than another of your opponents",
        "that attacking player draws",
        "a creature you control",
    ] {
        assert!(text.contains(part), "{text}");
    }
    assert_eq!(s.st.stack.len(), 2);
    for (defender, n) in [(B, 2), (C, 1)] {
        assert!(s.st.stack.iter().any(|so| so.controller == D
            && so.facts.player == Some(A)
            && so.facts.attacked_opponent == Some(defender)
            && so.facts.amount == n));
    }
    s.pass_all();
    assert_eq!(s.st.zones.hands[A.index()].len(), 1);
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    let mark = s.events.len();
    for g in [&mut s, &mut saved] {
        for i in 0..2 {
            if i == 1 {
                g.pass_all();
            }
            assert_eq!((g.who(), g.kind()), (D, ChoiceKind::ChooseCards));
            g.pick("the shrouded fox", |_, o| {
                *o == OptionDesc::Card { card: fox }
            });
        }
        assert_eq!(g.st.object(fox).counters_of(CounterKind::PlusOne), 4);
        assert_eq!(g.st.zones.hands[A.index()].len(), 2);
        assert!(g.st.zones.hands[D.index()].is_empty());
    }
    assert_eq!(&s.events[mark..], saved.events.as_slice());
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
#[test]
fn exclude_the_controller_ties_planeswalkers_and_two_player_games() {
    for (owner, lives, to) in [
        (A, vec![10, 30], Some(B)),
        (A, vec![10, 30, 30], Some(B)),
        (A, vec![10, 30, 40], Some(B)),
        (C, vec![10, 30, 40], Some(C)),
        (C, vec![10, 30, 40], None),
    ] {
        let (s, _) = attack(scene(owner, &lives), &[to]);
        assert!(s.st.stack.is_empty());
    }
}
#[test]
fn you_can_attack_and_a_response_can_make_the_intervening_condition_false() {
    for tie in [false, true] {
        let mut sc = scene(A, &[15, 32, 28]);
        sc.card(A, Hand, "Test Tide Aid");
        let (mut s, units) = attack(sc, &[Some(B)]);
        assert_eq!(s.st.stack.len(), 1);
        s.cast("Test Tide Aid")
            .target_player(if tie { C } else { A })
            .pass_all()
            .pass_all();
        assert_eq!(s.st.zones.hands[A.index()].len(), usize::from(!tie));
        assert_eq!(
            s.st.object(units[0]).counters_of(CounterKind::PlusOne),
            if tie { 0 } else { 2 }
        );
    }
}
#[test]
fn removing_the_only_attacker_does_not_change_the_declaration() {
    let mut sc = scene(C, &[20, 21, 25]);
    sc.card(A, Hand, "Test Tide Erase");
    let (mut s, units) = attack(sc, &[Some(B)]);
    s.cast("Test Tide Erase")
        .target_object(units[0])
        .pass_all()
        .pass_all();
    assert_eq!(s.st.zones.hands[A.index()].len(), 1);
    assert!(s.st.stack.is_empty());
}
#[test]
fn mismatched_operator_population_and_repeated_checks_stay_closed() {
    for bad in [
        CLERK.replace("Opponent.lifeGTX", "Opponent.lifeGEX"),
        CLERK.replace("PlayerCountOpponents", "PlayerCountPlayers"),
        CLERK.replace("LowestLifeTotal", "HighestLifeTotal"),
        CLERK.replacen("HasPropertylifeGTX", "HasPropertylifeGEX", 1),
        CLERK.replacen(
            " | ConditionCheckSVar$ PlayerCountDefinedTriggeredAttackedTarget$HasPropertylifeGTX",
            "",
            1,
        ),
        CLERK.replace("TriggeredAttackingPlayer", "TriggeredAttackedTarget"),
        CLERK.replace(
            "TriggerZones$ Battlefield",
            "TriggerZones$ Battlefield | ValidAttackers$ Creature.token",
        ),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
