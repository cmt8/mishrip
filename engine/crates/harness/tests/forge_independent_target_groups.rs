//! CR 107.3m, 115.3, 115.7, 608.2b, 707.10. See D-2196.
use card_model::{CounterKind::PlusOne, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, Response, stack::Target,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const ENTRY:&str="Name:Test Meadow Ward
ManaCost:X
Types:Creature Beast
PT:1/1
K:etbCounter:P1P1:X
T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ Remove | TriggerDescription$ Text.
SVar:Remove:DB$ Destroy | TargetMin$ 0 | TargetMax$ 1 | ValidTgts$ Artifact.cmcLEX,Enchantment.cmcLEX | SubAbility$ Reward
SVar:Reward:DB$ Draw | ConditionCheckSVar$ X | ConditionSVarCompare$ GE2 | SubAbility$ Mark
SVar:Mark:DB$ MultiplyCounter | ConditionCheckSVar$ X | ConditionSVarCompare$ GE4 | ValidTgts$ Creature.Other | CounterType$ P1P1 | TargetMin$ 0 | TargetMax$ Many
SVar:X:Count$xPaid
SVar:Many:Count$Valid Creature.Other
Oracle:This creature enters with X +1/+1 counters on it.\\nWhen this creature enters, destroy up to one target artifact or enchantment with mana value X or less. If X is 2 or more, draw a card. If X is 4 or more, double the number of +1/+1 counters on any number of other target creatures.";
const VESSEL: &str =
    "Name:Test Meadow Vessel\nManaCost:2\nTypes:Artifact Creature Golem\nPT:1/3\nOracle:";
const BEAST: &str = "Name:Test Meadow Calf\nManaCost:1\nTypes:Creature Beast\nPT:1/1\nOracle:";
const GATE: &str = "Name:Test Meadow Gate\nManaCost:5\nTypes:Enchantment\nOracle:";
const SEAL: &str = "Name:Test Meadow Seal\nManaCost:0\nTypes:Artifact\nOracle:";
const REMOVE: &str = "Name:Test Meadow Gust\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const COPY: &str = "Name:Test Meadow Lens\nManaCost:0\nTypes:Artifact\nA:AB$ CopySpellAbility | Cost$ T | TargetType$ Triggered.YouCtrl | ValidTgts$ Card,Emblem | MayChooseTarget$ True | SpellDescription$ Text.\nOracle:Copy target triggered ability you control. You may choose new targets for the copy.";
const MAGNET: &str = "Name:Test Meadow Magnet\nManaCost:0\nTypes:Artifact Creature Golem\nPT:1/3\nA:AB$ ChangeTargets | Cost$ T | TargetType$ Spell,Activated,Triggered | ValidTgts$ Card,Emblem | DefinedMagnet$ Self | ChangeSingleTarget$ True | SpellDescription$ Text.\nOracle:Change a target of target spell or ability to Test Meadow Magnet.";

fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(
            &[ENTRY, VESSEL, BEAST, GATE, SEAL, REMOVE, COPY, MAGNET],
            &[],
        ),
        2196,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 12);
    }
    sc.cards(A, Battlefield, &["Forest"; 6]);
    sc.card(A, Hand, "Test Meadow Ward");
    sc
}
fn cast(sc: Scenario, x: u32) -> Script {
    let mut s = Script::new(sc.build());
    s.cast("Test Meadow Ward").x(x).pay().pass_all();
    s
}
fn offered(s: &Script, id: ObjectId) -> bool {
    s.options().contains(&OptionDesc::Target {
        target: Target::Object(id),
    })
}
fn many(s: &mut Script, ids: &[ObjectId]) {
    assert_eq!(s.kind(), ChoiceKind::ChooseTargets { slot: 1 });
    let picks = ids
        .iter()
        .map(|&id| {
            s.options()
                .iter()
                .position(|o| {
                    *o == OptionDesc::Target {
                        target: Target::Object(id),
                    }
                })
                .unwrap()
        })
        .collect();
    s.respond(Response::Pick(picks));
}
fn marked(sc: &mut Scenario, owner: PlayerId, name: &str) -> ObjectId {
    let id = sc.card(owner, Battlefield, name);
    sc.counters(id, PlusOne, 1);
    id
}

#[test]
fn first_slot_has_its_own_ceiling_and_can_overlap_the_second_group() {
    let mut sc = scene();
    let artifact = marked(&mut sc, B, "Test Meadow Vessel");
    let calf = marked(&mut sc, A, "Test Meadow Calf");
    let gate = sc.card(B, Battlefield, "Test Meadow Gate");
    let mut s = cast(sc, 4);
    let source = s.find(A, Battlefield, "Test Meadow Ward").unwrap();
    let words = rules_text(s.st.card_def(source)).join(" ");
    assert!(
        words.contains("up to one target")
            && words.contains("any number of other target creatures"),
        "{words}"
    );
    assert_eq!(s.kind(), ChoiceKind::ChooseTargets { slot: 0 });
    assert!(offered(&s, artifact) && !offered(&s, calf) && !offered(&s, gate));
    s.target_object(artifact);
    assert!(offered(&s, artifact) && offered(&s, calf) && !offered(&s, source));
    assert!(
        s.st.pending
            .as_ref()
            .unwrap()
            .validate(&Response::Pick(vec![0, 0]))
            .is_err()
    );
    many(&mut s, &[artifact, calf]);
    s.pass_all();
    assert!(!s.st.still_there(artifact));
    assert_eq!(s.st.object(calf).counters_of(PlusOne), 2);
    assert_eq!(s.st.object(source).counters_of(PlusOne), 4);
    assert_eq!(s.st.zones.hands[A.index()].len(), 1);
}

#[test]
fn skip_first_without_shifting_later_targets_even_after_save() {
    let mut sc = scene();
    let artifact = marked(&mut sc, B, "Test Meadow Vessel");
    let calf = marked(&mut sc, A, "Test Meadow Calf");
    let mut s = cast(sc, 4);
    s.respond(Response::Pick(vec![]));
    let mut loaded = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut loaded] {
        many(g, &[artifact, calf]);
        assert_eq!(g.st.stack[0].target_gaps.slot(0, 0), 1);
        g.pass_all();
        for id in [artifact, calf] {
            assert_eq!(g.st.object(id).counters_of(PlusOne), 2);
        }
    }
    assert_eq!(s.st.state_hash(), loaded.st.state_hash());
}

#[test]
fn conditions_gate_the_instructions_and_empty_sets_can_still_draw() {
    for (x, pick) in [(0, false), (2, false), (3, true), (4, true)] {
        let mut sc = scene();
        let seal = sc.card(A, Battlefield, "Test Meadow Seal");
        let artifact = marked(&mut sc, B, "Test Meadow Vessel");
        let mut s = cast(sc, x);
        assert!(offered(&s, seal));
        assert_eq!(offered(&s, artifact), x >= 2);
        s.respond(Response::Pick(vec![]));
        many(
            &mut s,
            if pick {
                std::slice::from_ref(&artifact)
            } else {
                &[]
            },
        );
        s.pass_all();
        assert_eq!(
            s.st.object(artifact).counters_of(PlusOne),
            if x >= 4 { 2 } else { 1 }
        );
        assert_eq!(s.st.zones.hands[A.index()].len(), usize::from(x >= 2));
    }
}

#[test]
fn only_losing_every_chosen_target_prevents_the_draw() {
    for another in [false, true] {
        let mut sc = scene();
        let artifact = marked(&mut sc, B, "Test Meadow Vessel");
        let calf = marked(&mut sc, A, "Test Meadow Calf");
        sc.card(B, Hand, "Test Meadow Gust");
        let mut s = cast(sc, 4);
        s.target_object(artifact);
        many(
            &mut s,
            if another {
                std::slice::from_ref(&calf)
            } else {
                &[]
            },
        );
        s.pass()
            .cast("Test Meadow Gust")
            .target_object(artifact)
            .pay()
            .pass_all()
            .pass_all();
        assert_eq!(s.st.zones.hands[A.index()].len(), usize::from(another));
        assert_eq!(
            s.st.object(calf).counters_of(PlusOne),
            if another { 2 } else { 1 }
        );
    }
}

#[test]
fn copied_trigger_keeps_both_counts_and_checks_each_word_independently() {
    let mut sc = scene();
    sc.card(A, Battlefield, "Test Meadow Lens");
    let seal = sc.card(B, Battlefield, "Test Meadow Seal");
    let gate = sc.card(B, Battlefield, "Test Meadow Gate");
    let vessel = marked(&mut sc, A, "Test Meadow Vessel");
    let first = marked(&mut sc, B, "Test Meadow Calf");
    let second = marked(&mut sc, A, "Test Meadow Calf");
    let mut s = cast(sc, 4);
    s.target_object(seal);
    many(&mut s, &[first, second]);
    let trigger = s.st.stack[0].id;
    s.activate("Test Meadow Lens")
        .target_object(trigger)
        .pay()
        .pass_all();
    assert!(!offered(&s, gate) && !offered(&s, first) && offered(&s, vessel));
    s.target_object(vessel);
    assert!(offered(&s, vessel) && !offered(&s, second) && !offered(&s, seal));
    s.target_object(vessel);
    assert!(!offered(&s, vessel) && offered(&s, first));
    s.target_object(first);
    assert_eq!(
        s.st.stack[1].targets[0],
        [
            Target::Object(vessel),
            Target::Object(vessel),
            Target::Object(first)
        ]
    );
    s.pass_all().pass_all();
    assert_eq!(s.st.object(first).counters_of(PlusOne), 4);
    assert_eq!(s.st.object(second).counters_of(PlusOne), 2);
}

#[test]
fn redirect_can_repeat_the_first_group_but_not_a_member_of_the_second() {
    let mut sc = scene();
    let magnet = marked(&mut sc, A, "Test Meadow Magnet");
    let vessel = marked(&mut sc, B, "Test Meadow Vessel");
    let calf = marked(&mut sc, A, "Test Meadow Calf");
    let mut s = cast(sc, 4);
    s.target_object(vessel);
    many(&mut s, &[magnet, calf]);
    let id = s.st.stack[0].id;
    s.activate("Test Meadow Magnet")
        .target_object(id)
        .pay()
        .pass_all();
    assert_eq!(
        s.st.stack[0].targets[0],
        [
            Target::Object(magnet),
            Target::Object(magnet),
            Target::Object(calf)
        ]
    );
}

#[test]
fn unmatched_counts_filters_and_costs_stay_blocked() {
    for text in [
        ENTRY.replace("Count$Valid Creature.Other", "Count$Valid Creature.YouCtrl"),
        ENTRY.replace("TargetMax$ 1", "TargetMax$ 2"),
        ENTRY.replace("Enchantment.cmcLEX", "Enchantment"),
        ENTRY.replace("Count$xPaid", "Count$CardPower"),
        ENTRY.replace("GE4", "GT4"),
    ] {
        assert!(!forge_test_blockers(&text).is_empty());
    }
}

#[test]
fn copying_after_a_gap_keeps_the_later_group_and_only_legal_members_resolve() {
    let mut sc = scene();
    sc.card(A, Battlefield, "Test Meadow Lens");
    let gate = sc.card(B, Battlefield, "Test Meadow Gate");
    let first = marked(&mut sc, B, "Test Meadow Calf");
    let second = marked(&mut sc, B, "Test Meadow Calf");
    let other = marked(&mut sc, A, "Test Meadow Calf");
    sc.card(B, Hand, "Test Meadow Gust");
    let mut s = cast(sc, 4);
    s.respond(Response::Pick(vec![]));
    many(&mut s, &[first, second]);
    let id = s.st.stack[0].id;
    s.activate("Test Meadow Lens")
        .target_object(id)
        .pay()
        .pass_all();
    assert!(!offered(&s, gate) && !offered(&s, second) && offered(&s, other));
    s.target_object(other);
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        assert!(!offered(g, other) && offered(g, second));
        g.target_object(second);
        assert_eq!(g.st.stack[1].target_gaps.slot(0, 0), 1);
        g.pass()
            .cast("Test Meadow Gust")
            .target_object(other)
            .pay()
            .pass_all()
            .pass_all()
            .pass_all();
        assert_eq!(g.st.object(first).counters_of(PlusOne), 2);
        assert_eq!(g.st.object(second).counters_of(PlusOne), 4);
        assert_eq!(g.st.zones.hands[A.index()].len(), 2);
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}

#[test]
fn no_eligible_first_target_still_offers_the_second_set() {
    let mut sc = scene();
    let calf = marked(&mut sc, A, "Test Meadow Calf");
    let mut s = cast(sc, 4);
    many(&mut s, &[calf]);
    s.pass_all();
    assert_eq!(s.st.object(calf).counters_of(PlusOne), 2);
}
