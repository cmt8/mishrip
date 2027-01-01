//! D-1039. Assign every unit of an announced X to the actual slots.
use card_model::{CounterKind, DivisionKind, describe::rules_text};
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, Primitive, Response,
    player_view, stack::Target, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const BOLT: &str = "Name:Test Split Needle\nManaCost:B\nTypes:Instant\n\
 A:SP$ DealDamage | Cost$ B PayLife<X> | ValidTgts$ Creature | NumDmg$ X | TargetMin$ 0 | TargetMax$ All | DividedAsYouChoose$ X | SpellDescription$ Text.\n\
 SVar:All:Count$Valid Creature\nSVar:X:Count$xPaid\nOracle:Pay X life to divide X damage among target creatures.";
const BEAM: &str = "Name:Test Split Beam\nManaCost:X R\nTypes:Instant\n\
 A:SP$ DealDamage | ValidTgts$ Any | NumDmg$ X | TargetMin$ 0 | TargetMax$ All | DividedAsYouChoose$ X | SpellDescription$ Text.\n\
 SVar:All:PlayerCountPlayers$Amount/Plus.Board\nSVar:Board:Count$Valid Any\nSVar:X:Count$xPaid\nOracle:Text.";
const GROW: &str = "Name:Test Split Branch\nManaCost:X G\nTypes:Instant\n\
 A:SP$ PutCounter | ValidTgts$ Creature.YouCtrl | CounterType$ P1P1 | CounterNum$ X | TargetMin$ 0 | TargetMax$ X | DividedAsYouChoose$ X | SpellDescription$ Text.\n\
 SVar:X:Count$xPaid\nOracle:Divide the counters among target creatures you control.";
const FOX: &str = "Name:Test Needle Fox\nManaCost:1\nTypes:Creature Fox\nPT:1/8\nOracle:";
const LIFT: &str = "Name:Test Needle Lift\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Battlefield | Destination$ Hand | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const COPY: &str = "Name:Test Needle Prism\nManaCost:0\nTypes:Instant\nA:SP$ CopySpellAbility | ValidTgts$ Instant,Sorcery | TargetType$ Spell | MayChooseTarget$ True | SpellDescription$ Text.\nOracle:Copy target spell. You may choose new targets for the copy.";

fn scene(life: i32, n: usize) -> (Script, Vec<ObjectId>) {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[BOLT, BEAM, GROW, FOX, LIFT, COPY], &[]),
        1039,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 6);
    }
    sc.life(A, life);
    sc.cards(
        A,
        Battlefield,
        &["Swamp", "Mountain", "Forest", "Forest", "Forest"],
    );
    sc.cards(
        A,
        Hand,
        &[
            "Test Split Needle",
            "Test Needle Lift",
            "Test Needle Prism",
            "Test Split Beam",
            "Test Split Branch",
        ],
    );
    let ids = (0..n)
        .map(|i| {
            sc.card(
                if i % 2 == 0 { A } else { B },
                Battlefield,
                "Test Needle Fox",
            )
        })
        .collect();
    (Script::new(sc.build()), ids)
}
fn slot(id: ObjectId) -> OptionDesc {
    OptionDesc::Target {
        target: Target::Object(id),
    }
}
#[test]
fn announce_x_before_assignment_and_pay_after_it() {
    let (mut s, ids) = scene(7, 3);
    let card = s.find(A, Hand, "Test Split Needle").unwrap();
    let text = rules_text(s.st.card_def(card)).join(" ");
    assert!(
        text.contains("pay X life")
            && text.contains("X damage divided as you choose among any number of target creatures"),
        "{text}"
    );
    s.cast("Test Split Needle");
    assert_eq!(s.decision().prim, Primitive::PickNumber { min: 0, max: 7 });
    s.x(5);
    assert_eq!(s.options(), [slot(ids[0]), slot(ids[1]), slot(ids[2])]);
    assert!(s.decision().validate(&Response::Pick(vec![1, 1])).is_err());
    s.respond(Response::Pick(vec![0, 1]));
    assert_eq!(
        s.kind(),
        ChoiceKind::Divide {
            kind: DivisionKind::Damage
        }
    );
    assert_eq!(
        s.decision().prim,
        Primitive::Allocate {
            total: 5,
            per_min: vec![1, 1],
            per_max: vec![4, 4]
        }
    );
    for bad in [vec![5, 0], vec![1, 1], vec![4, 3]] {
        assert!(s.decision().validate(&Response::Allocate(bad)).is_err());
    }
    assert_eq!(s.st.player(A).life, 7);
    s.st = load_json(&save_json(&s.st)).unwrap();
    s.respond(Response::Allocate(vec![2, 3])).pay();
    assert_eq!(s.st.player(A).life, 2);
    assert_eq!(player_view(&s.st, B).stack[0].shares, [2, 3]);
    s.cast("Test Needle Lift")
        .target_object(ids[0])
        .pass_all()
        .pass_all();
    assert_eq!(s.st.object(ids[1]).damage_marked, 3);
    assert_eq!(s.st.object(ids[2]).damage_marked, 0);
}
#[test]
fn no_target_spends_life_but_is_not_countered_and_zero_forbids_targets() {
    for x in [0, 2] {
        let (mut s, ids) = scene(5, 3);
        s.cast("Test Split Needle").x(x);
        if x > 0 {
            assert_eq!(s.decision().prim, Primitive::PickN { min: 0, max: 2 });
            s.respond(Response::Pick(vec![]));
        }
        assert_eq!(s.kind(), ChoiceKind::PayMana);
        s.pay().pass_all();
        assert_eq!(s.st.player(A).life, 5 - x as i32);
        assert!(ids.iter().all(|&id| s.st.object(id).damage_marked == 0));
        assert_eq!(s.count(|e| matches!(e, Event::Fizzled { .. })), 0);
    }
}
#[test]
fn damage_shares_do_not_wrap_after_256_targets() {
    let (mut s, ids) = scene(300, 257);
    s.cast("Test Split Needle")
        .x(257)
        .respond(Response::Pick((0..257).collect()))
        .pay()
        .pass_all();
    assert_eq!(s.st.player(A).life, 43);
    assert!(ids.iter().all(|&id| s.st.object(id).damage_marked == 1));
}
#[test]
fn a_copy_can_mix_players_and_creatures_without_changing_the_division() {
    let (mut s, ids) = scene(20, 2);
    s.cast("Test Split Beam").x(4);
    let picks = [
        slot(ids[0]),
        OptionDesc::Target {
            target: Target::Player(B),
        },
    ]
    .iter()
    .map(|o| s.options().iter().position(|v| v == o).unwrap())
    .collect();
    s.respond(Response::Pick(picks))
        .respond(Response::Allocate(vec![3, 1]))
        .pay();
    let id = s.st.stack[0].id;
    s.cast("Test Needle Prism")
        .target_object(id)
        .pass_all()
        .target_player(A)
        .target_object(ids[1]);
    assert_eq!(s.st.stack[0].divisions, s.st.stack[1].divisions);
    s.pass_all().pass_all();
    assert_eq!(s.st.object(ids[0]).damage_marked, 3);
    assert_eq!(s.st.object(ids[1]).damage_marked, 1);
    assert_eq!((s.st.player(A).life, s.st.player(B).life), (17, 39));
}
#[test]
fn x_from_mana_can_also_divide_counters() {
    let (mut s, ids) = scene(20, 3);
    s.cast("Test Split Branch").x(3);
    assert_eq!(s.options(), [slot(ids[0]), slot(ids[2])]);
    s.respond(Response::Pick(vec![0, 1]))
        .respond(Response::Allocate(vec![1, 2]))
        .pay()
        .pass_all();
    assert_eq!(
        ids.iter()
            .map(|&id| s.st.object(id).counters_of(CounterKind::PlusOne))
            .collect::<Vec<_>>(),
        [1, 0, 2]
    );
}
#[test]
fn reject_different_amounts_unproven_target_bounds_and_other_followups() {
    for (script, old, new) in [
        (BOLT, "Count$Valid Creature", "Count$Valid Creature.YouCtrl"),
        (BEAM, "Count$Valid Any", "Count$Valid Creature"),
        (BOLT, "NumDmg$ X", "NumDmg$ 2"),
        (
            BOLT,
            "DividedAsYouChoose$ X",
            "DividedAsYouChoose$ X | DividedUpTo$ True",
        ),
        (GROW, "Creature.YouCtrl", "Player"),
        (GROW, "CounterNum$ X", "CounterNum$ 2"),
        (BOLT, "TargetMin$ 0", "TargetMin$ 1"),
        (BOLT, "Count$xPaid", "Count$LifeYouGainedThisTurn"),
    ] {
        let bad = script.replace(old, new);
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
