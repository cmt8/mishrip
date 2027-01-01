//! D-1613. See docs/rules-notes/d1613-divide-greatest-power.md.
use card_model::{CounterKind, DivisionKind, describe::rules_text};
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, Primitive, Response,
    player_view, stack::Target, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const SPELL: &str = "Name:Test Broken Peaks\nManaCost:G\nTypes:Sorcery\n\
 A:SP$ DealDamage | ValidTgts$ Creature | NumDmg$ Summit | TargetMin$ 0 | TargetMax$ Summit | DividedAsYouChoose$ Summit | SpellDescription$ Text.\n\
 SVar:Summit:Count$Valid Creature.YouCtrl$GreatestCardPower\nOracle:Use the greatest power among creatures you control to divide damage.";
const FOX: &str = "Name:Test Boulder Fox\nManaCost:2 G\nTypes:Creature Fox\nPT:2/6\nOracle:";
const GIANT: &str = "Name:Test Pillar Giant\nManaCost:7 G\nTypes:Creature Giant\nPT:8/9\nOracle:";
const LIFT: &str = "Name:Test Summit Lift\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Battlefield | Destination$ Hand | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const COPY: &str = "Name:Test Summit Shard\nManaCost:0\nTypes:Instant\nA:SP$ CopySpellAbility | ValidTgts$ Instant,Sorcery | TargetType$ Spell | MayChooseTarget$ True | SpellDescription$ Text.\nOracle:Copy target spell. You may choose new targets for the copy.";
fn scene(power: Option<i32>) -> (Script, Option<ObjectId>, Vec<ObjectId>) {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[SPELL, FOX, GIANT, LIFT, COPY], &[]),
        1613,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    sc.cards(
        A,
        Hand,
        &["Test Broken Peaks", "Test Summit Lift", "Test Summit Shard"],
    );
    sc.card(A, Battlefield, "Forest");
    let ours = power.map(|n| {
        let id = sc.card(A, Battlefield, "Test Boulder Fox");
        if n < 2 {
            sc.counters(id, CounterKind::MinusOne, (2 - n) as u32);
        }
        if n > 2 {
            sc.counters(id, CounterKind::PlusOne, (n - 2) as u32);
        }
        id
    });
    let theirs = sc.cards(B, Battlefield, &["Test Pillar Giant"; 4]);
    (Script::new(sc.build()), ours, theirs)
}
fn slot(s: &Script, id: ObjectId) -> usize {
    s.options()
        .iter()
        .position(|o| {
            *o == OptionDesc::Target {
                target: Target::Object(id),
            }
        })
        .unwrap()
}
fn divide(s: &mut Script, ids: &[ObjectId]) {
    s.cast("Test Broken Peaks");
    assert_eq!(s.decision().prim, Primitive::PickN { min: 0, max: 4 });
    let targets = ids[..2].iter().map(|&id| slot(s, id)).collect();
    s.respond(Response::Pick(targets));
    assert_eq!(
        s.kind(),
        ChoiceKind::Divide {
            kind: DivisionKind::Damage
        }
    );
    for bad in [vec![0, 4], vec![1, 2], vec![3, 2]] {
        assert!(s.decision().validate(&Response::Allocate(bad)).is_err());
    }
}
#[test]
fn power_is_fixed_at_announcement_and_each_share_stays_with_its_target() {
    let (mut s, ours, ids) = scene(Some(4));
    let text = rules_text(s.st.card_def(s.find(A, Hand, "Test Broken Peaks").unwrap())).join(" ");
    assert!(
        text.contains("greatest power among creatures you control as you cast this spell"),
        "{text}"
    );
    divide(&mut s, &ids);
    let mut restored = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut restored] {
        g.respond(Response::Allocate(vec![1, 3])).pay();
        assert_eq!(player_view(&g.st, B).stack[0].shares, [1, 3]);
        g.cast("Test Summit Lift")
            .target_object(ours.unwrap())
            .pass_all()
            .pass_all();
        assert_eq!(g.st.object(ids[0]).damage_marked, 1);
        assert_eq!(g.st.object(ids[1]).damage_marked, 3);
    }
    assert_eq!(s.st.state_hash(), restored.st.state_hash());
}
#[test]
fn a_lost_share_is_not_reassigned() {
    let (mut s, _, ids) = scene(Some(4));
    divide(&mut s, &ids);
    s.respond(Response::Allocate(vec![1, 3]))
        .pay()
        .cast("Test Summit Lift")
        .target_object(ids[1])
        .pass_all()
        .pass_all();
    assert_eq!(s.st.object(ids[0]).damage_marked, 1);
}
#[test]
fn changed_targets_on_a_copy_keep_their_original_assignments() {
    let (mut s, _, ids) = scene(Some(4));
    divide(&mut s, &ids);
    s.respond(Response::Allocate(vec![1, 3])).pay();
    let spell = s.st.stack[0].id;
    s.cast("Test Summit Shard")
        .target_object(spell)
        .pass_all()
        .target_object(ids[2])
        .target_object(ids[3]);
    assert_eq!(s.st.stack[0].divisions, s.st.stack[1].divisions);
    s.pass_all().pass_all();
    assert_eq!(
        ids.iter()
            .map(|&id| s.st.object(id).damage_marked)
            .collect::<Vec<_>>(),
        [1, 3, 1, 3]
    );
}
#[test]
fn no_targets_is_legal_and_nonpositive_or_absent_power_allows_nothing_else() {
    for n in [None, Some(-1), Some(0), Some(2)] {
        let (mut s, _, ids) = scene(n);
        s.cast("Test Broken Peaks");
        if n == Some(2) {
            assert_eq!(s.decision().prim, Primitive::PickN { min: 0, max: 2 });
            assert!(
                s.decision()
                    .validate(&Response::Pick(vec![0, 1, 2]))
                    .is_err()
            );
            s.respond(Response::Pick(vec![]));
        }
        assert_eq!(s.kind(), ChoiceKind::PayMana);
        s.pay().pass_all();
        assert_eq!(s.count(|e| matches!(e, Event::Fizzled { .. })), 0);
        assert!(ids.iter().all(|&id| s.st.object(id).damage_marked == 0));
    }
}
#[test]
fn require_the_same_power_for_target_limit_damage_and_division() {
    for bad in [
        SPELL.replace("TargetMax$ Summit", "TargetMax$ 2"),
        SPELL.replace("NumDmg$ Summit", "NumDmg$ 3"),
        SPELL.replace("Creature.YouCtrl", "Creature.OppCtrl"),
        SPELL.replace("ValidTgts$ Creature", "ValidTgts$ Player"),
        SPELL.replace("TargetMin$ 0", "TargetMin$ 1"),
        SPELL.replace("ManaCost:G", "ManaCost:X G"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
