//! D-1809. See docs/rules-notes/d1809-counted-damage-division.md.
use card_model::{CounterKind as C, DivisionKind, describe::rules_text};
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, Primitive, Response,
    player_view, stack::Target, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const CASTER: &str = "Test High Singer";
const BIRD: &str = "Name:Test High Singer\nManaCost:0\nTypes:Creature Bird\nPT:1/3\n\
T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ Divide | TriggerDescription$ Text.\n\
SVar:Divide:DB$ DealDamage | ValidTgts$ Creature.OppCtrl,Planeswalker.OppCtrl | NumDmg$ X | TargetMin$ 0 | TargetMax$ X | DividedAsYouChoose$ X\n\
SVar:X:Count$Valid Land.YouCtrl\nOracle:When this creature enters, it divides damage equal to the number of lands you control among any number of target creatures or planeswalkers your opponents control.";
const PET: &str = "Name:Test Shore Cat\nManaCost:1\nTypes:Creature Cat\nPT:2/8\nOracle:";
const WALKER: &str = "Name:Test Copper Guide\nManaCost:3\nTypes:Legendary Planeswalker Ajani\nLoyalty:6\n\
A:AB$ GainLife | Cost$ AddCounter<1/LOYALTY> | Planeswalker$ True | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";
const BLAST: &str = "Name:Test Silent Gale\nManaCost:0\nTypes:Instant\n\
A:SP$ Destroy | ValidTgts$ Permanent | SpellDescription$ Text.\nOracle:Text.";

fn announce(script: &str, lands: u32) -> (Script, ObjectId, ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(&[script, PET, WALKER, BLAST], &[]),
        1809,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 10);
    }
    sc.cards(A, Hand, &[CASTER, "Test Silent Gale"]);
    sc.card(A, Battlefield, "Test Shore Cat");
    sc.card(B, Battlefield, "Mountain");
    for _ in 0..lands {
        sc.card(A, Battlefield, "Forest");
    }
    let cat = sc.card(B, Battlefield, "Test Shore Cat");
    let walker = sc.card(B, Battlefield, "Test Copper Guide");
    sc.counters(walker, C::LOYALTY, 6);
    let mut s = Script::new(sc.build());
    s.cast(CASTER).pass_all();
    (s, cat, walker)
}
fn target(id: ObjectId) -> OptionDesc {
    OptionDesc::Target {
        target: Target::Object(id),
    }
}

#[test]
fn announce_the_full_division_and_keep_it_after_the_land_count_changes() {
    let (mut s, cat, walker) = announce(BIRD, 5);
    let bird = s.find(A, Battlefield, CASTER).unwrap();
    let text = rules_text(s.st.card_def(bird)).join(" ");
    assert!(
        text.contains("divided as you choose")
            && text.contains("lands you control")
            && text.contains("planeswalkers"),
        "{text}"
    );
    assert_eq!(s.options(), [target(cat), target(walker)]);
    assert_eq!(s.decision().prim, Primitive::PickN { min: 0, max: 2 });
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
    assert!(player_view(&s.st, B).decision.is_none());
    for invalid in [vec![0, 5], vec![2, 2], vec![3, 3]] {
        let hash = s.st.state_hash();
        assert!(engine_core::step(&mut s.st, Response::Allocate(invalid)).is_err());
        assert_eq!(s.st.state_hash(), hash);
    }
    let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut replay] {
        g.respond(Response::Allocate(vec![2, 3]));
        assert_eq!(g.st.stack[0].divided_shares(), [2, 3]);
        let forest = g.find(A, Battlefield, "Forest").unwrap();
        g.cast("Test Silent Gale")
            .target_object(forest)
            .pass_all()
            .pass_all();
        assert_eq!(g.st.object(cat).damage_marked, 2);
        assert_eq!(g.st.object(walker).counters_of(C::LOYALTY), 3);
    }
    assert_eq!(save_json(&s.st), save_json(&replay.st));
}

#[test]
fn an_illegal_target_loses_only_its_assigned_share() {
    let (mut s, cat, walker) = announce(BIRD, 4);
    s.respond(Response::Pick(vec![0, 1]))
        .respond(Response::Allocate(vec![3, 1]));
    s.cast("Test Silent Gale")
        .target_object(cat)
        .pass_all()
        .pass_all();
    assert_eq!(s.st.object(walker).counters_of(C::LOYALTY), 5);
    assert_eq!(s.count(|e| matches!(e, Event::Fizzled { .. })), 0);
}

#[test]
fn any_number_can_be_zero_and_the_count_bounds_the_set_of_targets() {
    for lands in [0, 1, 3] {
        let (mut s, cat, walker) = announce(BIRD, lands);
        if lands != 0 {
            assert_eq!(
                s.decision().prim,
                Primitive::PickN {
                    min: 0,
                    max: (lands as usize).min(2)
                }
            );
            s.respond(Response::Pick(vec![]));
        }
        s.pass_all();
        assert_eq!(s.st.object(cat).damage_marked, 0);
        assert_eq!(s.st.object(walker).counters_of(C::LOYALTY), 6);
        assert_eq!(s.count(|e| matches!(e, Event::Fizzled { .. })), 0);
    }
}

#[test]
fn single_target_gets_the_entire_count_including_the_entering_creature() {
    let (mut s, cat, _) = announce(
        &BIRD
            .replace("Land.YouCtrl", "Creature.YouCtrl")
            .replace("lands you control", "creatures you control"),
        4,
    );
    s.target_object(cat);
    assert_eq!(s.st.stack[0].divided_shares(), [2]);
    s.pass_all();
    assert_eq!(s.st.object(cat).damage_marked, 2);
}

#[test]
fn reject_mismatches_non_damage_targets_and_unknown_counts() {
    for bad in [
        BIRD.replace("NumDmg$ X", "NumDmg$ 1"),
        BIRD.replace("TargetMax$ X", "TargetMax$ 3"),
        BIRD.replace("TargetMin$ 0", "TargetMin$ 1"),
        BIRD.replace("Creature.OppCtrl,Planeswalker.OppCtrl", "Artifact"),
        BIRD.replace("Land.YouCtrl", "Land.OppCtrl"),
        BIRD.replace("Land.YouCtrl", "Land.YouCtrl+tapped"),
        BIRD.replace(
            "DividedAsYouChoose$ X",
            "DividedAsYouChoose$ X | DividedUpTo$ True",
        ),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
