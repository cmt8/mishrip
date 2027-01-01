//! D-846. Combined value of battlefield targets, using invented scripts.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, Response, layers::chars,
    stack::Target, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const SOURCE: &str = "Test Woodcutter";
const CUT: &str = "Name:Test Woodcutter\nManaCost:X 1\nTypes:Creature Elf\nPT:1/2\nK:etbCounter:P1P1:X\nSVar:X:Count$xPaid\n\
T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ Pick | TriggerDescription$ Text.\n\
SVar:Pick:DB$ Destroy | TargetMin$ 0 | TargetMax$ All | MaxTotalTargetCMC$ X | ValidTgts$ Artifact,Enchantment\n\
SVar:All:Count$Valid Enchantment,Artifact\nOracle:Text.";
const SEND: &str = "Name:Test Woodcutter\nManaCost:0\nTypes:Creature Elf\nPT:1/2\n\
T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ Pick | TriggerDescription$ Text.\n\
SVar:Pick:DB$ ChangeZone | Origin$ Battlefield | Destination$ Hand | TargetMin$ 0 | TargetMax$ All | MaxTotalTargetCMC$ 3 | ValidTgts$ Permanent.nonLand\n\
SVar:All:Count$Valid Permanent.nonLand\nOracle:Text.";
const DUAL: &str = "Name:Test Crystal\nManaCost:0\nTypes:Enchantment Artifact\nOracle:";
const ONE: &str = "Name:Test Replica\nManaCost:1\nTypes:Artifact\nA:AB$ Clone | Cost$ T | ValidTgts$ Artifact | SpellDescription$ Text.\nOracle:Text.";
const TWO: &str = "Name:Test Veil\nManaCost:2\nTypes:Enchantment\nOracle:";
const THREE: &str = "Name:Test Marker\nManaCost:3\nTypes:Artifact\nA:AB$ ChangeTargets | Cost$ T | TargetType$ Spell,Activated,Triggered | ValidTgts$ Card,Emblem | DefinedMagnet$ Self | ChangeSingleTarget$ True | SpellDescription$ Text.\nOracle:Change a target of target spell or ability to Test Marker.";
const FOUR: &str = "Name:Test Box\nManaCost:4\nTypes:Artifact\nOracle:";
const ECHO: &str = "Name:Test Lens\nManaCost:2\nTypes:Artifact\nA:AB$ CopySpellAbility | Cost$ T | TargetType$ Triggered.YouCtrl | ValidTgts$ Card,Emblem | MayChooseTarget$ True | SpellDescription$ Text.\nOracle:Copy target triggered ability you control. You may choose new targets for the copy.";
const ERASE: &str = "Name:Test Erase\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Permanent | SpellDescription$ Text.\nOracle:Text.";
const RAISE: &str = "Name:Test Wake\nManaCost:0\nTypes:Sorcery\nA:SP$ ChangeZone | Origin$ Graveyard | Destination$ Battlefield | ValidTgts$ Creature.YouOwn | SpellDescription$ Text.\nOracle:Text.";

fn scene(source: &str) -> (Script, [ObjectId; 5]) {
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(
            &[source, DUAL, ONE, TWO, THREE, FOUR, ECHO, ERASE, RAISE],
            &[],
        ),
        846,
    );
    sc.turn(A, Step::PrecombatMain);
    sc.cards(A, Battlefield, &["Forest"; 5]);
    sc.cards(A, Hand, &[SOURCE, "Test Erase", "Test Wake"]);
    sc.card(A, Battlefield, "Test Lens");
    let ids = [
        "Test Crystal",
        "Test Replica",
        "Test Veil",
        "Test Marker",
        "Test Box",
    ]
    .map(|name| sc.card(if name == "Test Veil" { B } else { A }, Battlefield, name));
    (Script::new(sc.build()), ids)
}
fn offered(s: &Script, id: ObjectId) -> bool {
    s.has(|_, o| {
        *o == OptionDesc::Target {
            target: Target::Object(id),
        }
    })
}
fn done(s: &mut Script) {
    if matches!(s.kind(), ChoiceKind::ChooseTargets { .. }) {
        s.respond(Response::Pick(vec![]));
    }
}
#[test]
fn x_counts_once_for_both_types_and_survives_a_save_and_source_removal() {
    let (mut s, [free, one, two, three, four]) = scene(CUT);
    s.cast(SOURCE).x(3).pay().pass_all();
    let source = s.find(A, Battlefield, SOURCE).unwrap();
    let text = rules_text(s.st.card_def(source)).join(" ");
    assert!(
        text.contains(
            "any number of target artifacts and/or enchantments with total mana value X or less"
        ),
        "{text}"
    );
    assert_eq!(s.st.object(source).counters_of(CounterKind::PlusOne), 3);
    assert!(offered(&s, three) && !offered(&s, four) && !offered(&s, source));
    s.target_object(two);
    assert!(!offered(&s, three));
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    let mark = s.events.len();
    for g in [&mut s, &mut saved] {
        g.target_object(free);
        assert!(!offered(g, free));
        g.target_object(one);
        assert_eq!(g.st.stack[0].x, 3);
        g.cast("Test Erase")
            .target_object(source)
            .pass_all()
            .pass_all()
            .keep_graveyard_order();
        for (owner, name) in [
            (A, SOURCE),
            (A, "Test Crystal"),
            (A, "Test Replica"),
            (B, "Test Veil"),
        ] {
            assert!(g.find(owner, Graveyard, name).is_some());
        }
        g.cast("Test Wake").target(SOURCE).pass_all();
        assert_eq!(g.st.stack[0].x, 0);
        g.pass_all();
        assert!(g.st.still_there(three));
    }
    assert_eq!(&s.events[mark..], saved.events.as_slice());
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
#[test]
fn zero_allows_the_free_permanent_or_no_targets() {
    for none in [true, false] {
        let (mut s, [free, ..]) = scene(CUT);
        s.cast(SOURCE).x(0).pay().pass_all();
        assert!(offered(&s, free));
        assert_eq!(s.options().len(), 1);
        if !none {
            s.target_object(free);
        }
        done(&mut s);
        s.pass_all();
        assert_eq!(s.st.still_there(free), none);
        assert_eq!(s.count(|e| matches!(e, Event::Fizzled { .. })), 0);
    }
}
#[test]
fn recheck_uses_current_or_departed_mana_values_for_the_group() {
    for grow in [true, false] {
        for leave in [false, true] {
            let (mut s, [free, one, two, _, four]) = scene(CUT);
            s.cast(SOURCE)
                .x(3)
                .pay()
                .pass_all()
                .target_object(free)
                .target_object(one)
                .target_object(two);
            if grow {
                s.activate("Test Replica").target_object(four).pass_all();
                assert_eq!(chars(&s.st, one).mana_value(), 4);
            }
            if leave {
                s.cast("Test Erase").target_object(one).pass_all();
            }
            s.pass_all();
            assert_eq!(s.st.still_there(free), grow);
            assert_eq!(s.st.still_there(two), grow);
            assert_eq!(s.st.still_there(one), grow && !leave);
            assert_eq!(
                s.count(|e| matches!(e, Event::Fizzled { .. })),
                usize::from(grow)
            );
        }
    }
}
#[test]
fn redirect_changes_only_a_slot_that_can_afford_the_new_permanent() {
    for x in [3, 4] {
        let (mut s, [_, one, two, three, ..]) = scene(CUT);
        s.cast(SOURCE)
            .x(x)
            .pay()
            .pass_all()
            .target_object(one)
            .target_object(two);
        done(&mut s);
        let id = s.st.stack[0].id;
        s.activate("Test Marker").target_object(id).pass_all();
        assert_eq!(
            s.st.stack[0].targets[0],
            [
                Target::Object(one),
                Target::Object(if x == 4 { three } else { two })
            ]
        );
        s.pass_all();
        assert_eq!(s.st.still_there(three), x == 3);
        assert_eq!(s.st.still_there(two), x == 4);
    }
}
#[test]
fn copy_retains_x_and_leaves_enough_space_for_later_targets() {
    let (mut s, [free, one, two, three, four]) = scene(CUT);
    s.cast(SOURCE)
        .x(3)
        .pay()
        .pass_all()
        .target_object(one)
        .target_object(two);
    done(&mut s);
    let id = s.st.stack[0].id;
    s.activate("Test Lens").target_object(id).pass_all();
    assert!(offered(&s, three) && !offered(&s, four));
    s.target_object(three);
    assert_eq!(s.st.stack[1].x, 3);
    assert_eq!(
        s.st.stack[1].targets[0],
        [Target::Object(three), Target::Object(free)]
    );
    s.pass_all().keep_graveyard_order().pass_all();
    for id in [free, one, two, three] {
        assert!(!s.st.still_there(id));
    }
}
#[test]
fn fixed_bound_returns_nonlands_to_their_owners_hands() {
    let (mut s, [_, one, two, three, four]) = scene(SEND);
    s.cast(SOURCE).pass_all();
    let source = s.find(A, Battlefield, SOURCE).unwrap();
    let text = rules_text(s.st.card_def(source)).join(" ");
    assert!(
        text.contains("nonland permanents with total mana value 3 or less to their owners' hands"),
        "{text}"
    );
    assert!(!offered(&s, s.find(A, Battlefield, "Forest").unwrap()));
    assert!(offered(&s, three) && !offered(&s, four));
    s.target_object(one).target_object(two);
    done(&mut s);
    s.pass_all();
    assert!(s.find(A, Hand, "Test Replica").is_some());
    assert!(s.find(B, Hand, "Test Veil").is_some());
}
#[test]
fn unmatched_counts_context_and_extra_operations_stay_blocked() {
    for bad in [
        CUT.replace(
            "Count$Valid Enchantment,Artifact",
            "Count$Valid Enchantment",
        ),
        CUT.replace("TargetMin$ 0", "TargetMin$ 1"),
        CUT.replace("SVar:X:Count$xPaid", "SVar:X:Count$Valid Creature"),
        CUT.replace("Card.Self", "Creature"),
        SEND.replace("Destination$ Hand", "Destination$ Library"),
        SEND.replace("MaxTotalTargetCMC$ 3", "MaxTotalTargetCMC$ All"),
        SEND.replace("TargetMax$ All", "TargetMax$ All | Optional$ True"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
