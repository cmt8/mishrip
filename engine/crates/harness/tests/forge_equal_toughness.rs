//! D-1668. The final group of legal targets must still agree.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, Response, stack::Target,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Common Fate";
const SPELL:&str="Name:Test Common Fate\nManaCost:0\nTypes:Instant
A:SP$ Destroy | ValidTgts$ Creature | TargetMin$ 0 | TargetMax$ Count$Valid Creature | TargetsWithEqualToughness$ True | SpellDescription$ Text.\nOracle:Text.";
const FOX: &str = "Name:Test Frost Fox\nManaCost:0\nTypes:Creature Fox\nPT:3/2\nOracle:";
const RAT: &str = "Name:Test Frost Rat\nManaCost:0\nTypes:Creature Rat\nPT:1/2\nOracle:";
const MOTH: &str = "Name:Test Moss Moth\nManaCost:0\nTypes:Creature Insect\nPT:1/4\nOracle:";
const LURE:&str="Name:Test Brave Moth\nManaCost:0\nTypes:Creature Insect\nPT:2/4
A:AB$ ChangeTargets | Cost$ T | TargetType$ Spell,Activated,Triggered | ValidTgts$ Card,Emblem | DefinedMagnet$ Self | ChangeSingleTarget$ True | SpellDescription$ Text.\nOracle:Change a target of target spell or ability to Test Brave Moth.";
const BIRD: &str = "Name:Test Cold Bird\nManaCost:0\nTypes:Creature Bird\nPT:2/1\nOracle:";
const GROW: &str = "Name:Test Thick Coat\nManaCost:0\nTypes:Instant\nA:SP$ Pump | ValidTgts$ Creature | NumDef$ 2 | SpellDescription$ Text.\nOracle:Text.";
const HIDE: &str = "Name:Test Cover\nManaCost:0\nTypes:Instant\nA:SP$ Pump | ValidTgts$ Creature | NumDef$ 1 | KW$ Shroud | SpellDescription$ Text.\nOracle:Text.";
const ECHO: &str = "Name:Test Voice\nManaCost:0\nTypes:Instant\nA:SP$ CopySpellAbility | ValidTgts$ Instant,Sorcery | TargetType$ Spell | MayChooseTarget$ True | SpellDescription$ Text.\nOracle:Copy target instant or sorcery spell. You may choose new targets for the copy.";
fn scene(spell: &str) -> (Script, [ObjectId; 5]) {
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(&[spell, FOX, RAT, MOTH, LURE, BIRD, GROW, HIDE, ECHO], &[]),
        1668,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 6);
    }
    sc.cards(
        A,
        Hand,
        &[NAME, "Test Thick Coat", "Test Cover", "Test Voice"],
    );
    let ids = [
        (A, "Test Frost Fox"),
        (B, "Test Frost Rat"),
        (A, "Test Moss Moth"),
        (A, "Test Brave Moth"),
        (B, "Test Cold Bird"),
    ]
    .map(|(p, name)| sc.card(p, Battlefield, name));
    (Script::new(sc.build()), ids)
}
fn offered(s: &Script, id: ObjectId) -> bool {
    s.has(|_, o| {
        *o == OptionDesc::Target {
            target: Target::Object(id),
        }
    })
}
fn finish(s: &mut Script) {
    if matches!(s.kind(), ChoiceKind::ChooseTargets { .. }) {
        s.respond(Response::Pick(vec![]));
    }
    s.pay();
}
#[test]
fn first_choice_limits_the_next_and_preserves_split_second() {
    let (mut s, [fox, rat, moth, ..]) = scene(&SPELL.replace("A:SP", "K:Split second\nA:SP"));
    let text = rules_text(s.st.card_def(s.find(A, Hand, NAME).unwrap())).join(" ");
    assert!(
        text.contains("any number of target creatures with equal toughness"),
        "{text}"
    );
    s.cast(NAME).target_object(fox);
    assert!(offered(&s, rat) && !offered(&s, fox) && !offered(&s, moth));
    let snapshot = save_json(&s.st);
    assert!(engine_core::step(&mut s.st, Response::Pick(vec![1])).is_err());
    assert_eq!(save_json(&s.st), snapshot);
    let mut saved = Script::new(load_json(&snapshot).unwrap());
    for g in [&mut s, &mut saved] {
        g.target_object(rat);
        finish(g);
        assert!(!g.can_cast("Test Cover"));
        g.pass_all();
        assert!(!g.st.still_there(fox) && !g.st.still_there(rat) && g.st.still_there(moth));
    }
    assert_eq!(save_json(&s.st), save_json(&saved.st));
}
#[test]
fn zero_targets_resolves_and_a_single_legal_target_can_change_toughness() {
    for pick in [false, true] {
        let (mut s, [fox, ..]) = scene(SPELL);
        s.cast(NAME);
        if pick {
            s.target_object(fox);
        }
        finish(&mut s);
        if pick {
            s.cast("Test Thick Coat")
                .target_object(fox)
                .pay()
                .pass_all();
        }
        s.pass_all();
        assert_eq!(s.st.still_there(fox), !pick);
        assert_eq!(s.count(|e| matches!(e, Event::Fizzled { .. })), 0);
    }
}
#[test]
fn disagreement_fizzles_the_group_but_a_now_illegal_creature_drops_out() {
    for shroud in [true, false] {
        let (mut s, [fox, rat, ..]) = scene(SPELL);
        s.cast(NAME).target_object(fox).target_object(rat);
        finish(&mut s);
        s.cast(if shroud {
            "Test Cover"
        } else {
            "Test Thick Coat"
        })
        .target_object(fox)
        .pay()
        .pass_all()
        .pass_all();
        assert!(s.st.still_there(fox));
        assert_eq!(s.st.still_there(rat), !shroud);
        assert_eq!(
            s.count(|e| matches!(e, Event::Fizzled { .. })),
            usize::from(!shroud)
        );
    }
}
#[test]
fn copied_spell_can_change_both_to_a_new_toughness_but_cannot_strand_a_slot() {
    let (mut s, [fox, rat, moth, lure, bird]) = scene(SPELL);
    s.cast(NAME).target_object(fox).target_object(rat);
    finish(&mut s);
    let original = s.st.stack[0].id;
    s.cast("Test Voice")
        .target_object(original)
        .pay()
        .pass_all();
    assert!(offered(&s, fox) && offered(&s, moth) && !offered(&s, bird));
    s.target_object(moth);
    assert_eq!(
        s.st.stack[1].targets[0],
        [Target::Object(moth), Target::Object(lure)]
    );
    s.pass_all().keep_graveyard_order().pass_all();
    for id in [fox, rat, moth, lure] {
        assert!(!s.st.still_there(id));
    }
    assert!(s.st.still_there(bird));
}
#[test]
fn one_slot_redirect_rechecks_the_other_targets() {
    for pair in [false, true] {
        let (mut s, [fox, rat, _, lure, ..]) = scene(SPELL);
        s.cast(NAME).target_object(fox);
        if pair {
            s.target_object(rat);
        }
        finish(&mut s);
        let original = s.st.stack[0].id;
        s.activate("Test Brave Moth")
            .target_object(original)
            .pass_all();
        assert_eq!(
            s.st.stack[0].targets[0][0],
            Target::Object(if pair { fox } else { lure })
        );
    }
}
#[test]
fn other_maxima_filters_and_flags_remain_blocked() {
    for (old, new) in [
        ("Count$Valid Creature", "Count$Valid Creature.YouCtrl"),
        ("ValidTgts$ Creature", "ValidTgts$ Permanent"),
        (
            "TargetsWithEqualToughness$ True",
            "TargetsWithEqualToughness$ False",
        ),
        (
            "TargetsWithEqualToughness$ True",
            "TargetsWithEqualPower$ True",
        ),
        ("SP$ Destroy", "SP$ Tap"),
        ("TargetMin$ 0", "TargetMin$ 1"),
    ] {
        assert!(
            !forge_test_blockers(&SPELL.replace(old, new)).is_empty(),
            "{new}"
        );
    }
}
