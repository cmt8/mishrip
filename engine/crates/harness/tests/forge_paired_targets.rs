//! D-563. See docs/rules-notes/d563-paired-targets.md.
use card_model::describe::rules_text;
use engine_core::{
    Event, GameConfig, ObjectId, OptionDesc, PlayerId, stack::Target, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const BOUNCE:&str="Name:Test Paired Flight
ManaCost:0
Types:Instant
A:SP$ ChangeZone | Origin$ Battlefield | Destination$ Hand | ValidTgts$ Creature | TargetMin$ 2 | TargetMax$ 2 | TargetsWithDifferentControllers$ True | SpellDescription$ Text.
Oracle:Text.";
const FLIGHT: &str = "Test Paired Flight";
const CAVE:&str="Name:Test Paired Gate
ManaCost:no cost
Types:Land Cave
A:AB$ Effect | Cost$ T | ValidTgts$ Creature.YouCtrl | TargetMin$ 2 | TargetMax$ 2 | TargetsWithSameCreatureType$ True | RememberObjects$ Targeted | ExileOnMoved$ Battlefield | StaticAbilities$ Pass | SpellDescription$ Text.
SVar:Pass:Mode$ CantBlockBy | ValidAttacker$ Card.IsRemembered | Description$ Text.
Oracle:{T}: Two target creatures you control that share a creature type can't be blocked this turn.";
const GATE: &str = "Test Paired Gate";
const CAT: &str = "Test Paired Cat";
const DOG: &str = "Test Paired Dog";
const MIST: &str = "Test Paired Mist";
const GUIDE: &str = "Test Paired Guide";
fn scene() -> Scenario {
    let cat = "Name:Test Paired Cat\nManaCost:1\nTypes:Creature Cat\nPT:2/2\nOracle:";
    let dog = "Name:Test Paired Dog\nManaCost:1\nTypes:Creature Dog\nPT:2/2\nOracle:";
    let mist = "Name:Test Paired Mist\nManaCost:1\nTypes:Creature Shapeshifter\nPT:2/2\nK:Changeling\nOracle:Changeling";
    let guide = "Name:Test Paired Guide\nManaCost:1\nTypes:Creature Dog\nPT:2/2\nS:Mode$ RaiseCost | ValidTarget$ Card.Self | Activator$ Player.Opponent | Type$ Spell | Cost$ PayLife<3> | Description$ Text.\nOracle:Text.";
    let steal = "Name:Test Paired Snare\nManaCost:0\nTypes:Instant\nA:SP$ GainControl | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
    let vanish = "Name:Test Paired Escape\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Battlefield | Destination$ Hand | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
    let copy = "Name:Test Paired Echo\nManaCost:0\nTypes:Instant\nA:SP$ CopySpellAbility | ValidTgts$ Instant,Sorcery | TargetType$ Spell | MayChooseTarget$ True | SpellDescription$ Text.\nOracle:Copy target spell. You may choose new targets for the copy.";
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(
            &[BOUNCE, CAVE, cat, dog, mist, guide, steal, vanish, copy],
            &[],
        ),
        563,
    );
    sc.turn(A, Step::BeginningOfCombat);
    for p in [A, B] {
        sc.library(p, "Forest", 10);
    }
    sc.cards(
        A,
        Hand,
        &[
            FLIGHT,
            "Test Paired Snare",
            "Test Paired Escape",
            "Test Paired Echo",
        ],
    );
    sc
}
fn targets(s: &Script) -> Vec<ObjectId> {
    s.options()
        .iter()
        .map(|o| match o {
            OptionDesc::Target {
                target: Target::Object(id),
            } => *id,
            _ => panic!("{o:?}"),
        })
        .collect()
}
#[test]
fn two_creatures_of_one_player_are_insufficient_at_cast_and_resolution() {
    let mut sc = scene();
    sc.card(A, Battlefield, CAT);
    sc.card(A, Battlefield, DOG);
    let mut s = Script::new(sc.build());
    assert!(!s.can_cast(FLIGHT));
    let text = rules_text(s.st.card_def(s.find(A, Hand, FLIGHT).unwrap())).join(" ");
    assert!(text.contains("controlled by different players"), "{text}");
    let mut sc = scene();
    let a = sc.card(A, Battlefield, CAT);
    sc.card(A, Battlefield, DOG);
    let b = sc.card(B, Battlefield, DOG);
    s = Script::new(sc.build());
    s.cast(FLIGHT).target_object(a);
    assert_eq!(targets(&s), [b]);
    s.target_object(b).pay();
    s.cast("Test Paired Snare")
        .target_object(b)
        .pay()
        .pass_all()
        .pass_all();
    assert_eq!(s.count(|e| matches!(e, Event::Fizzled { .. })), 1);
    assert!(s.st.still_there(a) && s.st.still_there(b));
}
#[test]
fn a_departed_target_supplies_just_its_last_controller() {
    for steal in [true, false] {
        let mut sc = scene();
        let a = sc.card(A, Battlefield, CAT);
        let b = sc.card(B, Battlefield, DOG);
        let mut s = Script::new(sc.build());
        s.cast(FLIGHT).target_object(a).target_object(b).pay();
        if steal {
            s.cast("Test Paired Snare")
                .target_object(b)
                .pay()
                .pass_all();
        }
        s.cast("Test Paired Escape")
            .target_object(b)
            .pay()
            .pass_all();
        let mut s = Script::new(load_json(&save_json(&s.st)).unwrap());
        s.pass_all();
        assert_eq!(s.st.still_there(a), steal);
        assert_eq!(
            s.count(|e| matches!(e, Event::Fizzled { .. })),
            usize::from(steal)
        );
    }
}
#[test]
fn copy_may_change_both_controllers_only_as_a_final_pair() {
    let mut sc = scene();
    let a = sc.card(A, Battlefield, CAT);
    let c = sc.card(A, Battlefield, DOG);
    let b = sc.card(B, Battlefield, CAT);
    let d = sc.card(B, Battlefield, DOG);
    let mut s = Script::new(sc.build());
    s.cast(FLIGHT).target_object(a).target_object(b).pay();
    let spell = s.st.stack[0].id;
    s.cast("Test Paired Echo")
        .target_object(spell)
        .pay()
        .pass_all();
    s.target_object(d);
    assert_eq!(targets(&s), [a, c]);
    s.target_object(c).pass_all().pass_all();
    assert!(s.st.zones.battlefield.is_empty());
}
#[test]
fn two_untaxed_allies_do_not_remove_the_cost_of_the_only_opposing_target() {
    for life in [2, 3] {
        let mut sc = scene();
        sc.life(A, life);
        sc.card(A, Battlefield, CAT);
        sc.card(A, Battlefield, DOG);
        sc.card(B, Battlefield, GUIDE);
        let s = Script::new(sc.build());
        assert_eq!(s.can_cast(FLIGHT), life == 3);
    }
}
#[test]
fn a_shared_creature_type_excludes_isolated_creatures_and_only_the_pair_slips_through() {
    let mut sc = scene();
    let gate = sc.card(A, Battlefield, GATE);
    let cat = sc.card(A, Battlefield, CAT);
    let second = sc.card(A, Battlefield, CAT);
    let dog = sc.card(A, Battlefield, DOG);
    let blocker = sc.card(B, Battlefield, DOG);
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(gate)).join(" ");
    assert!(text.contains("that share a creature type"), "{text}");
    s.activate(GATE);
    assert_eq!(targets(&s), [cat, second]);
    s.target_object(cat)
        .target_object(second)
        .pay()
        .pass_all()
        .pass_all();
    for attacker in [cat, second, dog] {
        s.pick("attack", |_, o| {
            *o == OptionDesc::Attack {
                attacker,
                defender: B,
            }
        });
    }
    s.pass_all();
    assert!(s.has(|_, o| *o
        == OptionDesc::Block {
            attacker: dog,
            blocker
        }));
    assert!(!s.has(|_, o| matches!(o,OptionDesc::Block{attacker,..} if *attacker!=dog)));
}
#[test]
fn changeling_shares_the_relevant_type_with_both() {
    let mut sc = scene();
    sc.card(A, Battlefield, GATE);
    let cat = sc.card(A, Battlefield, CAT);
    sc.card(A, Battlefield, DOG);
    let mist = sc.card(A, Battlefield, MIST);
    let mut s = Script::new(sc.build());
    s.activate(GATE).target_object(cat);
    assert_eq!(targets(&s), [mist]);
}
#[test]
fn reject_incompatible_groups() {
    for bad in [
        BOUNCE.replace("TargetMin$ 2", "TargetMin$ 1"),
        BOUNCE.replace("TargetMax$ 2", "TargetMax$ 3"),
        CAVE.replace("Creature.YouCtrl", "Artifact.YouCtrl"),
        CAVE.replace(
            "TargetsWithSameCreatureType$ True",
            "TargetsWithSameCreatureType$ False",
        ),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
