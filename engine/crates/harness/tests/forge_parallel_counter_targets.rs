//! D-1443. See docs/rules-notes/d1443-parallel-counter-targets.md.
use ai::HeuristicAgent;
use card_model::{CounterKind as C, describe::rules_text};
use engine_core::{
    Agent, ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, Primitive, Response,
    player_view, stack::Target, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const SOURCE:&str="Name:Test Twin Loom
ManaCost:0
Types:Artifact Creature Spider
PT:2/2
T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ Thread | TriggerDescription$ Text.
SVar:Thread:DB$ Pump | ValidTgts$ Creature | TargetMin$ 0 | TargetMax$ Beasts | RememberTargets$ True | SubAbility$ Weave
SVar:Weave:DB$ Pump | ValidTgts$ Artifact | TargetMin$ 0 | TargetMax$ Tools | ImprintCards$ ThisTargetedCard | SubAbility$ Place
SVar:Place:DB$ PutCounterAll | ValidCards$ Creature.IsRemembered | CounterType$ P1P1 | CounterNum$ 2 | ValidCards2$ Artifact.IsImprinted | CounterType2$ CHARGE | SubAbility$ Tidy
SVar:Tidy:DB$ Cleanup | ClearRemembered$ True | ClearImprinted$ True
SVar:Beasts:Count$Valid Creature
SVar:Tools:Count$Valid Artifact
A:AB$ Proliferate | Cost$ 1 T Sac<1/Artifact.Other/other artifact> | SpellDescription$ Text.
Oracle:Text.";
const CAT: &str = "Name:Test Felt Cat\nManaCost:1\nTypes:Creature Cat\nPT:2/3\nOracle:";
const BELL: &str = "Name:Test Felt Bell\nManaCost:2\nTypes:Artifact\nOracle:";
const MASK: &str = "Name:Test Felt Mask\nManaCost:3\nTypes:Artifact Creature Shapeshifter\nPT:3/3\nA:AB$ Clone | Cost$ 0 | ValidTgts$ Artifact | SpellDescription$ Text.\nOracle:Text.";
const REPEAT: &str = "Name:Test Felt Echo\nManaCost:1\nTypes:Artifact\nA:AB$ CopySpellAbility | Cost$ T | TargetType$ Triggered | ValidTgts$ Card,Emblem | MayChooseTarget$ True | SpellDescription$ Text.\nOracle:Copy target triggered ability. You may choose new targets for the copy.";
const PULL: &str = "Name:Test Felt Pin\nManaCost:1\nTypes:Artifact Creature Golem\nPT:2/5\nA:AB$ ChangeTargets | Cost$ T | TargetType$ Spell,Activated,Triggered | ValidTgts$ Card,Emblem | DefinedMagnet$ Self | ChangeSingleTarget$ True | SpellDescription$ Text.\nOracle:Change a target of target spell or ability to Test Felt Pin.";
const END: &str = "Name:Test Felt Cut\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Permanent | SpellDescription$ Text.\nOracle:Text.";
fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[SOURCE, CAT, BELL, MASK, REPEAT, PULL, END], &[]),
        1443,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    sc.cards(A, Hand, &["Test Twin Loom", "Test Felt Cut"]);
    sc
}
fn target(s: &Script, id: ObjectId) -> Option<usize> {
    s.options().iter().position(|o| {
        *o == OptionDesc::Target {
            target: Target::Object(id),
        }
    })
}
fn pick(s: &mut Script, slot: u8, ids: &[ObjectId]) {
    assert_eq!(s.kind(), ChoiceKind::ChooseTargets { slot });
    assert!(matches!(s.decision().prim, Primitive::PickN { min: 0, .. }));
    let bot = HeuristicAgent::new(1443, s.st.catalog.clone())
        .decide(&player_view(&s.st, A), s.decision());
    assert!(s.decision().validate(&bot).is_ok());
    let selected = ids.iter().map(|&id| target(s, id).unwrap()).collect();
    s.respond(Response::Pick(selected));
}
fn check(s: &Script, id: ObjectId, plus: u32, charge: u32) {
    assert_eq!(s.st.object(id).counters_of(C::PlusOne), plus);
    assert_eq!(s.st.object(id).counters_of(C::CHARGE), charge);
}
#[test]
fn two_any_number_choices_can_overlap_across_the_groups_and_include_the_source() {
    let mut sc = scene();
    let cat = sc.card(B, Battlefield, "Test Felt Cat");
    let bell = sc.card(B, Battlefield, "Test Felt Bell");
    let mask = sc.card(A, Battlefield, "Test Felt Mask");
    let mut s = Script::new(sc.build());
    s.cast("Test Twin Loom").pass_all();
    let loom = s.find(A, Battlefield, "Test Twin Loom").unwrap();
    let text = rules_text(s.st.card_def(loom)).join(" ");
    assert!(text.contains("two +1/+1 counters on each of any number of target creatures and two charge counters on each of any number of target artifacts"),"{text}");
    assert!(target(&s, bell).is_none());
    assert!(s.decision().validate(&Response::Pick(vec![0, 0])).is_err());
    pick(&mut s, 0, &[mask, cat, loom]);
    assert!(target(&s, cat).is_none());
    assert!(s.decision().validate(&Response::Pick(vec![0, 0])).is_err());
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        pick(g, 1, &[bell, mask]);
        assert_eq!(g.st.stack.len(), 1);
        assert_eq!(
            g.st.stack[0]
                .targets
                .iter()
                .map(Vec::len)
                .collect::<Vec<_>>(),
            [3, 2]
        );
        assert_eq!(g.count(|e| matches!(e, Event::ModesChosen { .. })), 0);
        g.pass_all();
        check(g, mask, 2, 2);
        check(g, cat, 2, 0);
        check(g, loom, 2, 0);
        check(g, bell, 0, 2);
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
#[test]
fn recheck_an_artifact_creature_separately_after_it_becomes_a_noncreature() {
    let mut sc = scene();
    let mask = sc.card(A, Battlefield, "Test Felt Mask");
    let bell = sc.card(B, Battlefield, "Test Felt Bell");
    let mut s = Script::new(sc.build());
    s.cast("Test Twin Loom").pass_all();
    pick(&mut s, 0, &[mask]);
    pick(&mut s, 1, &[mask]);
    s.activate("Test Felt Mask")
        .target_object(bell)
        .pay()
        .pass_all()
        .pass_all();
    check(&s, mask, 0, 2);
    assert_eq!(s.count(|e| matches!(e, Event::Fizzled { .. })), 0);
}
#[test]
fn no_targets_is_legal_but_losing_the_only_target_in_either_group_fizzles() {
    for which in [None, Some(0), Some(1)] {
        let mut s = Script::new(scene().build());
        s.cast("Test Twin Loom").pass_all();
        let loom = s.find(A, Battlefield, "Test Twin Loom").unwrap();
        for slot in 0..=1 {
            let ids = [loom];
            pick(&mut s, slot, if which == Some(slot) { &ids } else { &[] });
        }
        assert_eq!(s.st.stack.len(), 1);
        s.cast("Test Felt Cut")
            .target_object(loom)
            .pass_all()
            .pass_all();
        assert_eq!(
            s.count(|e| matches!(e, Event::Fizzled { .. })),
            usize::from(which.is_some())
        );
    }
}
#[test]
fn a_copy_can_reuse_one_target_in_the_other_group_but_never_twice_in_its_own() {
    let mut sc = scene();
    sc.card(A, Battlefield, "Test Felt Echo");
    let cat = sc.card(A, Battlefield, "Test Felt Cat");
    let bell = sc.card(A, Battlefield, "Test Felt Bell");
    let mask = sc.card(B, Battlefield, "Test Felt Mask");
    let mut s = Script::new(sc.build());
    s.cast("Test Twin Loom").pass_all();
    let loom = s.find(A, Battlefield, "Test Twin Loom").unwrap();
    pick(&mut s, 0, &[cat, loom]);
    pick(&mut s, 1, &[bell]);
    let trigger = s.st.stack[0].id;
    s.activate("Test Felt Echo")
        .target_object(trigger)
        .pay()
        .pass_all();
    assert!(target(&s, loom).is_none() && target(&s, bell).is_none());
    s.target_object(mask);
    assert!(target(&s, mask).is_none());
    s.target_object(loom);
    assert!(target(&s, cat).is_none());
    s.target_object(mask).pass_all();
    check(&s, mask, 2, 2);
    check(&s, cat, 0, 0);
    check(&s, loom, 2, 0);
    s.pass_all();
    check(&s, mask, 2, 2);
    check(&s, cat, 2, 0);
    check(&s, loom, 4, 0);
    check(&s, bell, 0, 2);
}
#[test]
fn redirection_changes_only_one_group_and_respects_a_target_chosen_in_the_other() {
    let mut sc = scene();
    let pin = sc.card(A, Battlefield, "Test Felt Pin");
    let bell = sc.card(A, Battlefield, "Test Felt Bell");
    let mut s = Script::new(sc.build());
    s.cast("Test Twin Loom").pass_all();
    pick(&mut s, 0, &[pin]);
    pick(&mut s, 1, &[bell]);
    let trigger = s.st.stack[0].id;
    s.activate("Test Felt Pin")
        .target_object(trigger)
        .pay()
        .pass_all()
        .pass_all();
    check(&s, pin, 2, 2);
    check(&s, bell, 0, 0);
}
#[test]
fn retain_exact_recipients_and_counts() {
    for (from, to) in [
        ("TargetMin$ 0", "TargetMin$ 1"),
        ("Count$Valid Artifact", "Count$Valid Creature"),
        ("Artifact.IsImprinted", "Artifact.IsRemembered"),
        ("CounterNum$ 2", "CounterNum$ 2 | CounterNum2$ 1"),
        ("ClearImprinted$ True", "ClearImprinted$ False"),
        ("ThisTargetedCard", "Self"),
    ] {
        assert!(
            !forge_test_blockers(&SOURCE.replace(from, to)).is_empty(),
            "{to}"
        );
    }
}
