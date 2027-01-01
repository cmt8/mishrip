//! D-1283. CR 609.4, 701.46a, 514.2, 400.7.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, PlayerId, player_view, testing::Scenario, turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Growth Mage";
const MAGE: &str = "Name:Test Growth Mage\nManaCost:2\nTypes:Creature Wizard\nPT:2/2\n\
S:Mode$ ReduceCost | ValidCard$ Creature.YouCtrl | Type$ Ability | Amount$ 2 | MinMana$ 1 | AffectedZone$ Battlefield | Description$ Text.\n\
A:AB$ Effect | Cost$ T | ValidTgts$ Creature | RememberObjects$ ThisTargetedCard | StaticAbilities$ Again | Triggers$ Stop | SpellDescription$ Text.\n\
SVar:Again:Mode$ CanAdapt | ValidCard$ Card.IsRemembered | Description$ Text.\n\
SVar:Stop:Mode$ Adapt | ValidCard$ Card.IsRemembered | Execute$ End | Static$ True\n\
SVar:End:DB$ ChangeZone | Defined$ Self | Origin$ Command | Destination$ Exile\nOracle:Text.";
const BEAST: &str = "Name:Test Grower\nManaCost:1\nTypes:Creature Beast\nPT:2/2\nA:AB$ PutCounter | Cost$ 3 | Adapt$ 2 | SpellDescription$ Text.\nOracle:Text.";
const KILL: &str = "Name:Test Growth Ends\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const DENY: &str = "Name:Test Rest\nManaCost:0\nTypes:Instant\nA:SP$ Counter | ValidTgts$ Card | TargetType$ Activated | SpellDescription$ Text.\nOracle:Text.";
const GROW: &str = "Name:Test Extra Seed\nManaCost:0\nTypes:Instant\nA:SP$ PutCounter | ValidTgts$ Creature | CounterType$ P1P1 | CounterNum$ 1 | SpellDescription$ Text.\nOracle:Text.";
fn scene(step: Step) -> (Script, ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(&[MAGE, BEAST, KILL, DENY, GROW], &[]),
        1283,
    );
    for p in [A, B] {
        sc.library(p, "Swamp", 8);
    }
    sc.cards(
        A,
        Hand,
        &["Test Rest", "Test Growth Ends", "Test Extra Seed"],
    );
    sc.cards(A, Battlefield, &["Forest"; 6]);
    sc.card(A, Battlefield, NAME);
    let id = sc.card(A, Battlefield, "Test Grower");
    sc.counters(id, CounterKind::PlusOne, 1);
    sc.turn(A, step);
    (Script::new(sc.build()), id)
}
#[test]
fn permission_is_consumed_only_by_the_first_adapt_to_resolve() {
    let (mut s, id) = scene(Step::PrecombatMain);
    let mage = s.find(A, Battlefield, NAME).unwrap();
    let text = rules_text(s.st.card_def(mage)).join(" ");
    assert!(text.contains("next time target creature adapts"), "{text}");
    s.activate(NAME).target_object(id).pay().pass_all();
    s.cast("Test Extra Seed").target_object(id).pay().pass_all();
    assert!(s.st.object(id).next_adapt);
    assert!(
        player_view(&s.st, B)
            .battlefield
            .iter()
            .any(|o| o.id == id && o.next_adapt)
    );
    s.st = load_json(&save_json(&s.st)).unwrap();
    s.activate("Test Grower").pay();
    let object = s.st.stack[0].id;
    s.cast("Test Rest").target_object(object).pay().pass_all();
    assert!(s.st.object(id).next_adapt);
    s.activate("Test Grower")
        .pay()
        .activate("Test Grower")
        .pay()
        .pass_all();
    assert_eq!(s.st.object(id).counters_of(CounterKind::PlusOne), 4);
    assert!(!s.st.object(id).next_adapt);
    s.pass_all();
    assert_eq!(s.st.object(id).counters_of(CounterKind::PlusOne), 4);
    assert_eq!(
        s.count(|e| matches!(e,Event::ManaPaid{mana,..} if mana.len()==1)),
        3
    );
}
#[test]
fn works_after_grantor_leaves_but_not_after_cleanup() {
    for leave in [false, true] {
        let (mut s, id) = scene(Step::End);
        s.activate(NAME).target_object(id).pay().pass_all();
        assert_eq!(s.st.object(id).counters_of(CounterKind::PlusOne), 1);
        if leave {
            s.cast("Test Growth Ends").target(NAME).pay().pass_all();
            assert!(s.st.object(id).next_adapt);
        } else {
            s.pass_all();
            assert_eq!(s.st.turn.active, B);
            assert!(!s.st.object(id).next_adapt);
            s.pass();
        }
        assert_eq!(s.kind(), ChoiceKind::Priority);
        s.activate("Test Grower").pay().pass_all();
        assert_eq!(
            s.st.object(id).counters_of(CounterKind::PlusOne),
            if leave { 3 } else { 1 }
        );
    }
}
#[test]
fn an_illegal_target_and_a_mismatched_grant_do_nothing() {
    let (mut s, id) = scene(Step::PrecombatMain);
    s.activate(NAME).target_object(id).pay();
    s.cast("Test Growth Ends")
        .target_object(id)
        .pay()
        .pass_all()
        .pass_all();
    assert_eq!(s.count(|e| matches!(e, Event::AdaptPermission { .. })), 0);
    for (old, new) in [
        ("CanAdapt", "CantAdapt"),
        ("Static$ True", "Static$ False"),
        ("Destination$ Exile", "Destination$ Battlefield"),
        ("ThisTargetedCard", "Self"),
    ] {
        assert!(
            !forge_test_blockers(&MAGE.replace(old, new)).is_empty(),
            "{old}"
        );
    }
}
