//! D-1009. See docs/rules-notes/d1009-divide-life-gained.md.
use ai::{HeuristicAgent, RandomAgent};
use card_model::{CounterKind as C, DivisionKind, describe::rules_text};
use engine_core::{
    Agent, ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, Primitive, Response,
    player_view, stack::Target, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const KEEPER: &str = "Name:Test Meadow Keeper\nManaCost:2\nTypes:Creature Elf\nPT:2/4\n\
 T:Mode$ Phase | Phase$ End of Turn | TriggerZones$ Battlefield | CheckSVar$ Gifts | Execute$ Grow | TriggerDescription$ Text.\n\
 SVar:Grow:DB$ PutCounter | ValidTgts$ Creature.Other | TargetMin$ 0 | TargetMax$ Gifts | CounterType$ P1P1 | DividedAsYouChoose$ Gifts | DividedUpTo$ True\n\
 SVar:Gifts:Count$LifeYouGainedThisTurn\nOracle:At each end step, if you gained life, distribute up to that many counters among any number of other target creatures.";
const FOX: &str = "Name:Test Meadow Fox\nManaCost:1\nTypes:Creature Fox\nPT:2/2\nOracle:";
const GAIN: &str = "Name:Test Meadow Balm\nManaCost:0\nTypes:Instant\nA:SP$ GainLife | Defined$ You | LifeAmount$ 5 | SpellDescription$ Text.\nOracle:Text.";
const LOSE: &str = "Name:Test Meadow Cold\nManaCost:0\nTypes:Instant\nA:SP$ LoseLife | Defined$ You | LifeAmount$ 3 | SpellDescription$ Text.\nOracle:Text.";
const LIFT: &str = "Name:Test Meadow Lift\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Battlefield | Destination$ Hand | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
fn announce(active: PlayerId, life: u32, creatures: usize) -> (Script, Vec<ObjectId>) {
    let gain = GAIN.replace("LifeAmount$ 5", &format!("LifeAmount$ {}", life.max(1)));
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[KEEPER, FOX, &gain, LOSE, LIFT], &[]),
        1009,
    );
    sc.turn(active, Step::PostcombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 6);
    }
    sc.card(A, Battlefield, "Test Meadow Keeper");
    sc.cards(
        A,
        Hand,
        &[
            "Test Meadow Balm",
            "Test Meadow Balm",
            "Test Meadow Cold",
            "Test Meadow Lift",
        ],
    );
    let ids = (0..creatures)
        .map(|i| {
            sc.card(
                if i % 2 == 0 { A } else { B },
                Battlefield,
                "Test Meadow Fox",
            )
        })
        .collect();
    let mut s = Script::new(sc.build());
    if active == B {
        s.pass();
    }
    if life > 0 {
        s.cast("Test Meadow Balm").pass_all();
    }
    if s.who() != A {
        s.pass();
    }
    s.cast("Test Meadow Cold").pass_all().pass_all();
    assert_eq!(s.st.turn.step, Step::End);
    (s, ids)
}
fn target(id: ObjectId) -> OptionDesc {
    OptionDesc::Target {
        target: Target::Object(id),
    }
}
fn counters(s: &Script, id: ObjectId) -> u32 {
    s.st.object(id).counters_of(C::PlusOne)
}
#[test]
fn gross_life_on_another_turn_and_a_public_partial_allocation() {
    let (mut s, ids) = announce(B, 5, 2);
    let keeper = s.find(A, Battlefield, "Test Meadow Keeper").unwrap();
    let text = rules_text(s.st.card_def(keeper)).join(" ");
    assert!(
        text.contains("among any number of other target creatures"),
        "{text}"
    );
    assert_eq!(s.who(), A);
    assert_eq!(s.options(), [target(ids[0]), target(ids[1])]);
    assert_eq!(s.decision().prim, Primitive::PickN { min: 0, max: 2 });
    s.respond(Response::Pick(vec![0, 1]));
    assert_eq!(
        s.kind(),
        ChoiceKind::Divide {
            kind: DivisionKind::Counters(C::PlusOne)
        }
    );
    assert_eq!(
        s.options(),
        [target(ids[0]), target(ids[1]), OptionDesc::UnusedShare]
    );
    assert_eq!(
        s.decision().prim,
        Primitive::Allocate {
            total: 5,
            per_min: vec![1, 1, 0],
            per_max: vec![4, 4, 3]
        }
    );
    for invalid in [vec![0, 3, 2], vec![4, 2, 0], vec![1, 1, 0]] {
        let hash = s.st.state_hash();
        assert!(engine_core::step(&mut s.st, Response::Allocate(invalid)).is_err());
        assert_eq!(hash, s.st.state_hash());
    }
    let view = player_view(&s.st, A);
    let bot = HeuristicAgent::new(1, s.st.catalog.clone()).decide(&view, s.decision());
    assert!(s.decision().validate(&bot).is_ok());
    for seed in 0..8 {
        let choice = RandomAgent::new(seed).decide(&view, s.decision());
        assert!(s.decision().validate(&choice).is_ok());
    }
    let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut replay] {
        g.respond(Response::Allocate(vec![2, 1, 2]));
        assert_eq!(g.kind(), ChoiceKind::Priority);
        assert_eq!(player_view(&g.st, B).stack[0].shares, [2, 1]);
        g.pass().cast("Test Meadow Balm").pass_all().pass_all();
        assert_eq!(g.st.player(A).life_gained_this_turn, 10);
        assert_eq!(counters(g, ids[0]), 2);
        assert_eq!(counters(g, ids[1]), 1);
        assert_eq!(counters(g, keeper), 0);
    }
    assert_eq!(s.st.state_hash(), replay.st.state_hash());
}
#[test]
fn a_single_target_can_receive_less_and_an_illegal_targets_share_is_lost() {
    for both in [false, true] {
        let (mut s, ids) = announce(A, 5, 2);
        s.respond(Response::Pick(if both { vec![0, 1] } else { vec![0] }));
        s.respond(Response::Allocate(if both {
            vec![1, 3, 1]
        } else {
            vec![2, 3]
        }));
        assert_eq!(
            s.st.stack[0].divided_shares(),
            if both { vec![1, 3] } else { vec![2] }
        );
        s.cast("Test Meadow Lift")
            .target_object(ids[0])
            .pass_all()
            .pass_all();
        assert_eq!(counters(&s, ids[1]), if both { 3 } else { 0 });
        assert_eq!(
            s.count(|e| matches!(e, Event::Fizzled { .. })),
            usize::from(!both)
        );
    }
}
#[test]
fn no_gain_no_trigger_but_zero_targets_is_a_valid_announcement() {
    let (s, _) = announce(A, 0, 2);
    assert!(s.st.stack.is_empty());
    for creatures in [0, 2] {
        let (mut s, _) = announce(A, 3, creatures);
        if creatures > 0 {
            s.respond(Response::Pick(vec![]));
        }
        assert_eq!(s.kind(), ChoiceKind::Priority);
        assert_eq!(s.st.stack.len(), 1);
        assert_eq!(s.st.stack[0].all_targets().count(), 0);
        s.pass_all();
        assert!(s.st.stack.is_empty());
        assert_eq!(s.count(|e| matches!(e, Event::Fizzled { .. })), 0);
    }
}
#[test]
fn target_limit_is_the_gain_and_unit_allocations_are_automatic() {
    let (mut s, ids) = announce(A, 2, 3);
    assert_eq!(s.decision().prim, Primitive::PickN { min: 0, max: 2 });
    for invalid in [vec![0, 1, 2], vec![0, 0]] {
        assert!(s.decision().validate(&Response::Pick(invalid)).is_err());
    }
    s.respond(Response::Pick(vec![0, 1]));
    assert_eq!(s.kind(), ChoiceKind::Priority);
    assert_eq!(s.st.stack[0].divided_shares(), [1, 1]);
    s.pass_all();
    assert_eq!(
        ids.iter().map(|id| counters(&s, *id)).collect::<Vec<_>>(),
        [1, 1, 0]
    );
}
#[test]
fn all_recipients_get_their_share_beyond_the_printed_slot_range() {
    let (mut s, ids) = announce(A, 257, 257);
    s.respond(Response::Pick((0..257).collect())).pass_all();
    assert!(ids.iter().all(|&id| counters(&s, id) == 1));
}
#[test]
fn invalid_division_limits_and_target_kinds_stay_blocked() {
    for bad in [
        KEEPER.replace("TargetMax$ Gifts", "TargetMax$ 3"),
        KEEPER.replace("DividedUpTo$ True", "DividedUpTo$ False"),
        KEEPER.replace("Creature.Other", "Player"),
        KEEPER.replace("DividedAsYouChoose$ Gifts", "DividedAsYouChoose$ 5"),
        KEEPER.replace("TargetMin$ 0", "TargetMin$ 1"),
        KEEPER.replace("LifeYouGainedThisTurn", "LifeYouLostThisTurn"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
