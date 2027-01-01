//! D-2324. CR 122.3, 603.2c, 603.7. See docs/rules-notes/d2324-counter-removal-triggers.md.
use card_model::{
    CounterKind::{MinusOne, PlusOne},
    describe::rules_text,
};
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, PlayerId, Response, testing::Scenario, turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Budding Oak";
const OAK:&str="Name:Test Budding Oak
ManaCost:X G
Types:Creature Treefolk
PT:0/0
K:etbCounter:P1P1:X
SVar:X:Count$xPaid
R:Event$ DamageDone | ActiveZones$ Battlefield | ValidTarget$ Card.Self | ReplaceWith$ Shed | PreventionEffect$ True | AlwaysReplace$ True | Description$ Text.
SVar:Shed:DB$ RemoveCounter | Defined$ ReplacedTarget | CounterType$ P1P1 | CounterNum$ N
SVar:N:ReplaceCount$DamageAmount
T:Mode$ CounterRemoved | ValidCard$ Card.Self | TriggerZones$ Battlefield | CounterType$ P1P1 | Execute$ Wait | TriggerDescription$ Text.
SVar:Wait:DB$ DelayedTrigger | Mode$ Phase | Phase$ End of Turn | Execute$ Grow | RememberObjects$ TriggeredCardLKICopy | TriggerDescription$ Text.
SVar:Grow:DB$ PutCounter | Defined$ DelayTriggerRememberedLKI | CounterType$ P1P1 | CounterNum$ 2
Oracle:Text.";
const LAW: &str = "Name:Test Budding Law\nManaCost:0\nTypes:Enchantment\nS:Mode$ CantPreventDamage | Description$ Text.\nOracle:Text.";
const HIT: &str = "Name:Test Budding Spark\nManaCost:0\nTypes:Instant\nA:SP$ DealDamage | ValidTgts$ Any | NumDmg$ 2 | SpellDescription$ Text.\nOracle:Text.";
const SHRINK: &str = "Name:Test Budding Frost\nManaCost:0\nTypes:Instant\nA:SP$ PutCounter | ValidTgts$ Creature | CounterType$ M1M1 | CounterNum$ 1 | SpellDescription$ Text.\nOracle:Text.";
const BOUNCE: &str = "Name:Test Budding Wind\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Battlefield | Destination$ Hand | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
fn setup(mana: usize) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[OAK, LAW, HIT, SHRINK, BOUNCE], &[]),
        2324,
    );
    for player in [A, B] {
        sc.library(player, "Forest", 6);
    }
    sc.cards(
        A,
        Hand,
        &[
            "Test Budding Spark",
            "Test Budding Frost",
            "Test Budding Wind",
        ],
    );
    for _ in 0..mana {
        sc.card(A, Battlefield, "Forest");
    }
    sc.turn(A, Step::PostcombatMain);
    sc
}
fn scene(count: u32) -> (Script, ObjectId) {
    let mut sc = setup(2);
    let id = sc.card(A, Battlefield, NAME);
    sc.counters(id, PlusOne, count);
    (Script::new(sc.build()), id)
}
fn order(g: &mut Script) {
    assert_eq!(g.kind(), ChoiceKind::OrderTriggers);
    assert_eq!(g.options().len(), 2);
    g.respond(Response::Order(vec![1, 0]));
    assert_eq!(g.st.stack.len(), 2);
}
#[test]
fn one_trigger_per_counter_with_or_without_damage_prevention() {
    for unpreventable in [false, true] {
        let mut sc = setup(6);
        sc.card(A, Hand, NAME);
        if unpreventable {
            sc.card(B, Battlefield, "Test Budding Law");
        }
        let mut s = Script::new(sc.build());
        s.cast(NAME).x(5).pay().pass_all();
        let id = s.find(A, Battlefield, NAME).unwrap();
        let words = rules_text(s.st.card_def(id)).join(" ");
        assert!(
            words.contains("Whenever a +1/+1 counter is removed")
                && words.contains("next end step"),
            "{words}"
        );
        s.cast("Test Budding Spark").target_object(id).pass_all();
        assert_eq!(
            s.st.object(id).damage_marked,
            if unpreventable { 2 } else { 0 }
        );
        assert_eq!(s.st.object(id).counters_of(PlusOne), 3);
        order(&mut s);
        s.pass_all().pass_all();
        assert_eq!(s.st.delayed.len(), 2);
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut saved] {
            g.pass_all();
            assert_eq!(g.st.turn.step, Step::End);
            order(g);
            g.pass_all();
            assert_eq!(g.st.object(id).counters_of(PlusOne), 5);
            g.pass_all();
            assert_eq!(g.st.object(id).counters_of(PlusOne), 7);
        }
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
    }
}
#[test]
fn only_actual_removals_trigger_even_when_damage_exceeds_the_counter_count() {
    let (mut g, id) = scene(1);
    g.cast("Test Budding Spark").target_object(id).pass_all();
    assert!(
        g.events
            .iter()
            .any(|e| matches!(e, Event::DamagePrevented { amount: 2, .. }))
    );
    assert!(g.find(A, Graveyard, NAME).is_some());
    assert_eq!(g.st.stack.len(), 1);
    g.pass_all();
    assert_eq!(g.st.delayed.len(), 1);
    g.pass_all();
    assert_eq!(g.st.stack.len(), 1);
    g.pass_all();
    let old = g.find(A, Graveyard, NAME).unwrap();
    assert_eq!(g.st.object(old).counters_of(PlusOne), 0);
}
#[test]
fn opposing_stat_counters_cancel_during_the_end_step_and_wait_for_the_next_one() {
    let (mut g, id) = scene(4);
    g.pass_all();
    assert_eq!(g.st.turn.step, Step::End);
    g.cast("Test Budding Frost").target_object(id).pass_all();
    assert_eq!(g.st.object(id).counters_of(PlusOne), 3);
    assert_eq!(g.st.object(id).counters_of(MinusOne), 0);
    assert_eq!(g.st.stack.len(), 1);
    g.pass_all();
    assert_eq!(g.st.delayed.len(), 1);
    for _ in 0..60 {
        match g.kind() {
            ChoiceKind::Priority if g.st.turn.active == B && g.st.turn.step == Step::End => break,
            ChoiceKind::Priority => g.pass(),
            ChoiceKind::DeclareAttackers | ChoiceKind::DeclareBlockers => {
                g.respond(Response::Pick(vec![]))
            }
            other => panic!("{other:?}"),
        };
    }
    assert_eq!(g.st.stack.len(), 1);
    g.pass_all();
    assert_eq!(g.st.object(id).counters_of(PlusOne), 5);
}
#[test]
fn a_bounced_and_recast_card_is_a_different_permanent() {
    for respond in [true, false] {
        let (mut g, id) = scene(3);
        g.cast("Test Budding Frost").target_object(id).pass_all();
        if !respond {
            g.pass_all();
        }
        g.cast("Test Budding Wind").target_object(id).pass_all();
        // Removing the permanent itself creates no new counter events.
        assert_eq!(g.st.stack.len(), usize::from(respond));
        if respond {
            g.pass_all();
        }
        g.cast(NAME).x(1).pay().pass_all();
        let new = g.find(A, Battlefield, NAME).unwrap();
        assert_ne!(id, new);
        assert_eq!(g.st.delayed.len(), 1);
        g.pass_all();
        assert_eq!(g.st.stack.len(), 1);
        g.pass_all();
        assert_eq!(g.st.object(new).counters_of(PlusOne), 1);
    }
}
#[test]
fn grouped_or_conditional_events_and_other_subjects_remain_blocked() {
    for (from, to) in [
        ("Mode$ CounterRemoved", "Mode$ CounterRemovedOnce"),
        (
            "Mode$ CounterRemoved",
            "Mode$ CounterRemoved | NewCounterAmount$ 0",
        ),
        ("TriggerZones$ Battlefield", "TriggerZones$ Graveyard"),
        ("ValidCard$ Card.Self", "ValidCard$ Creature"),
        ("CounterNum$ 2", "CounterNum$ X"),
        ("CounterNum$ 2", "CounterNum$ 2 | Extra$ True"),
        ("DB$ PutCounter", "DB$ CopyPermanent"),
    ] {
        assert!(
            !forge_test_blockers(&OAK.replace(from, to)).is_empty(),
            "{to}"
        );
    }
}
