//! D-2313. CR 107.3m, 608.2b–c. See docs/rules-notes/d2313-cast-x-tap-targets.md.
use card_model::{CounterKind, Keyword, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, Primitive, Response, layers::chars,
    stack::Target, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const NAME: &str = "Test Ice Grotto";
const TAP:&str="Name:Test Ice Grotto
ManaCost:X U
Types:Enchantment
T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ Ice | TriggerDescription$ Text.
SVar:Ice:DB$ Tap | ValidTgts$ Creature | TargetMin$ X | TargetMax$ X | SubAbility$ Frost
SVar:Frost:DB$ PutCounter | Defined$ Targeted.YouDontCtrl | CounterType$ STUN | CounterNum$ 1
S:Mode$ Continuous | Affected$ Creature.YouCtrl+tapped | AddKeyword$ Hexproof | Description$ Text.
SVar:X:Count$xPaid
Oracle:Text.";
const PET: &str = "Test Shy Rat";
const RAT: &str = "Name:Test Shy Rat\nManaCost:B\nTypes:Creature Rat\nPT:1/2\nOracle:";
const BOUNCE: &str = "Name:Test Escape\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Battlefield | Destination$ Hand | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const TAKE: &str = "Name:Test Rescue\nManaCost:0\nTypes:Instant\nA:SP$ GainControl | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
fn scene(card: &str) -> (Script, [ObjectId; 3]) {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[card, RAT, BOUNCE, TAKE], &[]),
        2313,
    );
    sc.turn(A, Step::PrecombatMain);
    sc.cards(A, Hand, &[NAME, "Test Rescue", "Test Escape"]);
    sc.cards(A, Battlefield, &["Island"; 6]);
    let ids = [A, B, C].map(|p| {
        sc.library(p, "Island", 4);
        sc.card(p, Battlefield, PET)
    });
    sc.tapped(ids[2]);
    (Script::new(sc.build()), ids)
}
fn choose(g: &mut Script, ids: &[ObjectId]) {
    let picks = ids
        .iter()
        .map(|&id| {
            g.options()
                .iter()
                .position(|o| {
                    *o == OptionDesc::Target {
                        target: Target::Object(id),
                    }
                })
                .unwrap()
        })
        .collect();
    g.respond(Response::Pick(picks));
}
#[test]
fn target_as_trigger_goes_on_stack_and_stun_only_the_others() {
    let (mut s, ids) = scene(TAP);
    s.cast(NAME).x(3).pay();
    assert_eq!(s.kind(), ChoiceKind::Priority);
    s.pass_all();
    assert_eq!(s.decision().prim, Primitive::PickN { min: 3, max: 3 });
    let id = s.find(A, Battlefield, NAME).unwrap();
    let text = rules_text(s.st.card_def(id)).join(" ");
    assert!(
        text.contains("tap X target creatures")
            && text.contains("stun counter on each of those creatures you don't control"),
        "{text}"
    );
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        choose(g, &[ids[2], ids[0], ids[1]]);
        g.pass_all();
        for (i, id) in ids.iter().copied().enumerate() {
            assert!(g.st.object(id).tapped);
            assert_eq!(
                g.st.object(id).counters_of(CounterKind::STUN),
                u32::from(i != 0)
            );
            assert_eq!(chars(&g.st, id).has(Keyword::Hexproof), i == 0);
        }
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
#[test]
fn resolution_filters_current_control_and_skips_illegal_targets() {
    let (mut s, [our, them, other]) = scene(TAP);
    s.cast(NAME).x(3).pay().pass_all();
    choose(&mut s, &[our, them, other]);
    s.cast("Test Escape").target_object(our).pass_all();
    s.cast("Test Rescue")
        .target_object(them)
        .pass_all()
        .pass_all();
    assert!(s.find(A, Hand, PET).is_some());
    assert!(s.st.object(them).tapped);
    assert!(chars(&s.st, them).has(Keyword::Hexproof));
    assert_eq!(s.st.object(them).counters_of(CounterKind::STUN), 0);
    assert_eq!(s.st.object(other).counters_of(CounterKind::STUN), 1);
}
#[test]
fn zero_and_too_few_targets_are_distinct_and_neither_caps_the_spell() {
    for x in [0, 4] {
        let (mut s, ids) = scene(TAP);
        s.cast(NAME).x(x).pay().pass_all();
        assert!(s.find(A, Battlefield, NAME).is_some());
        assert_eq!(s.kind(), ChoiceKind::Priority);
        assert_eq!(s.st.stack.len(), usize::from(x == 0));
        if x == 0 {
            s.pass_all();
        }
        assert!(!s.st.object(ids[0]).tapped);
        assert!(!s.st.object(ids[1]).tapped);
        assert_eq!(s.st.object(ids[2]).counters_of(CounterKind::STUN), 0);
    }
}
#[test]
fn another_control_filter_can_select_your_own_creatures() {
    let (mut s, ids) = scene(&TAP.replace("Targeted.YouDontCtrl", "Targeted.YouCtrl"));
    s.cast(NAME).x(2).pay().pass_all();
    choose(&mut s, &ids[..2]);
    s.pass_all();
    assert_eq!(s.st.object(ids[0]).counters_of(CounterKind::STUN), 1);
    assert_eq!(s.st.object(ids[1]).counters_of(CounterKind::STUN), 0);
}
#[test]
fn foreign_entry_or_changed_selector_stays_blocked() {
    for bad in [
        TAP.replace("Card.Self", "Creature.Other"),
        TAP.replace("YouDontCtrl", "tapped"),
        TAP.replace("Count$xPaid", "Number$3"),
        TAP.replace("Creature | TargetMin", "Creature.YouCtrl | TargetMin"),
        TAP.replace("CounterNum$ 1", "CounterNum$ 1 | RememberCounters$ True"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
