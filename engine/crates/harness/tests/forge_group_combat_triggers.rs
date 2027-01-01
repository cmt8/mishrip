//! D-2816. CR 107.3a, 115.3, 509.1b, 603.3a, 608.2b, 611.2c and 613.1f.
//! See docs/rules-notes/d2816-evasion-and-trigger-group.md.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, Primitive, Response,
    stack::Target, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Meadow Crossing";
const CROSS:&str="Name:Test Meadow Crossing
ManaCost:X U
Types:Instant
A:SP$ Effect | ValidTgts$ Creature | TargetMin$ X | TargetMax$ X | RememberObjects$ Targeted | StaticAbilities$ Free | SubAbility$ Gift | SpellDescription$ Text.
SVar:Free:Mode$ CantBlockBy | ValidAttacker$ Card.IsRemembered
SVar:Gift:DB$ Animate | Defined$ Targeted | Triggers$ Hit
SVar:Hit:Mode$ DamageDone | ValidSource$ Card.Self | CombatDamage$ True | ValidTarget$ Player | Execute$ Reward
SVar:Reward:DB$ Draw
SVar:X:Count$xPaid
Oracle:Text.";
const UNIT: &str = "Name:Test Meadow Hare\nManaCost:1\nTypes:Creature Rabbit\nPT:1/1\nOracle:";
const HARE: &str = "Test Meadow Hare";
const MUTE: &str = "Name:Test Meadow Silence\nManaCost:0\nTypes:Instant\nA:SP$ Animate | ValidTgts$ Creature | RemoveAllAbilities$ True | SpellDescription$ Text.\nOracle:Text.";
const REMOVE: &str = "Name:Test Meadow Fall\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
fn scene(active: PlayerId) -> (Script, Vec<ObjectId>, ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(&[CROSS, UNIT, MUTE, REMOVE], &[]),
        2816,
    );
    sc.turn(active, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 12);
    }
    sc.cards(A, Battlefield, &["Island"; 4]);
    sc.cards(A, Hand, &[NAME, "Test Meadow Silence", "Test Meadow Fall"]);
    let group = sc.cards(active, Battlefield, &[HARE; 3]);
    let blocker = sc.card(if active == A { B } else { A }, Battlefield, HARE);
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(s.find(A, Hand, NAME).unwrap()))
        .join(" ")
        .to_lowercase();
    assert!(
        text.matches("x target creatures").count() == 1
            && text.contains("blocked")
            && text.contains("combat damage")
            && text.contains("draw a card"),
        "{text}"
    );
    if active == B {
        s.pass();
    }
    (s, group, blocker)
}
fn cast(s: &mut Script, ids: &[ObjectId]) {
    s.cast(NAME).x(ids.len() as u32);
    if !ids.is_empty() {
        let wanted = ids
            .iter()
            .map(|id| {
                s.options()
                    .iter()
                    .position(|o| {
                        *o == OptionDesc::Target {
                            target: Target::Object(*id),
                        }
                    })
                    .unwrap()
            })
            .collect();
        s.respond(Response::Pick(wanted));
    }
    s.pay();
}
fn combat(s: &mut Script, attackers: &[ObjectId], free: &[ObjectId], blocker: ObjectId) -> usize {
    let active = s.st.turn.active;
    let defender = if active == A { B } else { A };
    let before = s.st.zones.list(Hand, active).len();
    let mut checked = false;
    for _ in 0..60 {
        match s.kind() {
            ChoiceKind::Priority if s.st.turn.step == Step::PostcombatMain => {
                assert!(checked);
                return s.st.zones.list(Hand, active).len() - before;
            }
            ChoiceKind::Priority => s.pass(),
            ChoiceKind::DeclareAttackers => {
                let picks = attackers
                    .iter()
                    .filter_map(|&attacker| {
                        s.options()
                            .iter()
                            .position(|o| *o == OptionDesc::Attack { attacker, defender })
                    })
                    .collect();
                s.respond(Response::Pick(picks))
            }
            ChoiceKind::DeclareBlockers => {
                for &attacker in attackers {
                    assert_eq!(
                        s.options()
                            .contains(&OptionDesc::Block { attacker, blocker }),
                        !free.contains(&attacker)
                    );
                }
                checked = true;
                s.respond(Response::Pick(vec![]))
            }
            ChoiceKind::OrderTriggers => {
                s.respond(Response::Order((0..s.options().len()).collect()))
            }
            k => panic!("{k:?}"),
        };
    }
    panic!("missing postcombat main phase");
}
#[test]
fn the_same_distinct_targets_receive_evasion_and_independent_triggers() {
    let (mut s, ids, blocker) = scene(A);
    s.cast(NAME).x(2);
    assert_eq!(s.decision().prim, Primitive::PickN { min: 2, max: 2 });
    for bad in [vec![0], vec![0, 0], vec![0, 1, 2]] {
        let before = s.st.state_hash();
        assert!(engine_core::step(&mut s.st, Response::Pick(bad)).is_err());
        assert_eq!(s.st.state_hash(), before);
    }
    s.respond(Response::Pick(vec![0, 2])).pay();
    let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut replay] {
        g.pass_all();
        assert_eq!(combat(g, &ids, &[ids[0], ids[2]], blocker), 2);
    }
    assert_eq!(s.st.state_hash(), replay.st.state_hash());
}
#[test]
fn ability_loss_removes_the_draw_only() {
    let (mut s, ids, blocker) = scene(A);
    cast(&mut s, &ids[..2]);
    s.pass_all()
        .cast("Test Meadow Silence")
        .target_object(ids[0])
        .pass_all();
    assert_eq!(combat(&mut s, &ids, &ids[..2], blocker), 1);
}
#[test]
fn the_controller_of_each_creature_draws() {
    let (mut s, ids, blocker) = scene(B);
    cast(&mut s, &ids[..2]);
    s.pass_all();
    let before = s.st.zones.list(Hand, A).len();
    assert_eq!(combat(&mut s, &ids, &ids[..2], blocker), 2);
    assert_eq!(s.st.zones.list(Hand, A).len(), before);
}
#[test]
fn zero_one_or_two_targets_and_a_response() {
    for n in 0..=2 {
        let (mut s, ids, blocker) = scene(A);
        cast(&mut s, &ids[..n]);
        if n > 0 {
            s.cast("Test Meadow Fall").target_object(ids[0]).pass_all();
        }
        s.pass_all();
        assert_eq!(
            s.count(|e| matches!(e, Event::Fizzled { .. })),
            usize::from(n == 1)
        );
        let free = if n == 2 { &ids[1..2] } else { &ids[..0] };
        assert_eq!(combat(&mut s, &ids[1..], free, blocker), free.len());
    }
}
#[test]
fn reject_ambiguous_groups_or_extra_instructions() {
    assert!(forge_test_blockers(CROSS).is_empty());
    for bad in [
        CROSS.replace("TargetMin$ X", "TargetMin$ 0"),
        CROSS.replace("Triggers$ Hit", "Triggers$ Hit | Duration$ Permanent"),
        CROSS.replace("Triggers$ Hit", "Triggers$ Hit | Types$ Artifact"),
        CROSS.replace(
            "Triggers$ Hit",
            "Triggers$ Hit | SubAbility$ More\nSVar:More:DB$ Draw",
        ),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
