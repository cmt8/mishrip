//! D-1734. See docs/rules-notes/d1734-ward-count.md.
use card_model::{
    CounterKind,
    describe::{cost_text, rules_text},
};
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, layers::chars,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Shield Apprentice";
const STUDENT: &str = "Name:Test Shield Apprentice
ManaCost:3
Types:Creature Wizard
PT:1/4
S:Mode$ Continuous | AddKeyword$ Ward:X | AffectedDefined$ Self
S:Mode$ Continuous | AddPower$ X | Affected$ Creature.YouCtrl
SVar:X:Count$YourCountersExperience
Oracle:Text.";
const LEARN: &str = "Name:Test Small Lesson\nManaCost:0\nTypes:Instant\nA:SP$ PutCounter | Defined$ You | CounterNum$ 2 | CounterType$ EXPERIENCE\nOracle:Text.";
const REMOVE: &str = "Name:Test Final Exam\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature\nOracle:Text.";
fn scene(text: &str, kind: CounterKind, count: u32, mana: usize) -> (Script, ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[text, LEARN, REMOVE], &[]),
        1734,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    let id = sc.card(B, Battlefield, NAME);
    sc.card(A, Hand, "Test Final Exam");
    sc.cards(B, Hand, &["Test Small Lesson", "Test Final Exam"]);
    for _ in 0..mana {
        sc.card(A, Battlefield, "Island");
    }
    let mut st = sc.build();
    st.players[A.index()].counters.insert(kind, 6);
    if count != 0 {
        st.players[B.index()].counters.insert(kind, count);
    }
    (Script::new(st), id)
}
fn expect_payment(s: &Script, amount: u32) {
    assert_eq!(s.who(), A);
    assert!(
        matches!(s.kind(), ChoiceKind::PayToSave { .. }),
        "{:?}",
        s.decision()
    );
    assert!(
        s.has(
            |_, o| matches!(o,OptionDesc::PayCost{cost}if cost_text(cost)==format!("{{{amount}}}"))
        ),
        "{:?}",
        s.options()
    );
}
#[test]
fn cr_608_2h_increasing_experience_during_the_response_changes_the_cost() {
    let (mut s, id) = scene(STUDENT, CounterKind::EXPERIENCE, 1, 3);
    let words = rules_text(s.st.card_def(id)).join(" ");
    assert!(
        words.to_lowercase().contains("ward {x}") && words.contains("experience counters"),
        "{words}"
    );
    assert_eq!(chars(&s.st, id).power, Some(2));
    s.cast("Test Final Exam").target_object(id).pay().pass();
    s.cast("Test Small Lesson").pay().pass_all();
    assert_eq!(chars(&s.st, id).power, Some(4));
    s.pass_all();
    expect_payment(&s, 3);
    let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut replay] {
        g.pick("pay", |_, o| matches!(o, OptionDesc::PayCost { .. }))
            .pay()
            .pass_all();
        assert!(!g.st.still_there(id));
        assert_eq!(
            g.count(|e| matches!(e, Event::PaidToSave { paid: true, .. })),
            1
        );
    }
    assert_eq!(s.st.state_hash(), replay.st.state_hash());
}
#[test]
fn cr_118_5_zero_is_still_an_explicit_payment_and_unpayable_ward_counters() {
    for counters in [0, 2] {
        let (mut s, id) = scene(STUDENT, CounterKind::EXPERIENCE, counters, 0);
        s.cast("Test Final Exam").target_object(id).pay().pass_all();
        if counters == 0 {
            expect_payment(&s, 0);
            s.pick("decline", |_, o| *o == OptionDesc::Decline);
        }
        assert_eq!(s.count(|e| matches!(e, Event::Countered { .. })), 1);
        assert!(s.st.still_there(id));
    }
}
#[test]
fn the_controller_of_the_trigger_keeps_it_if_the_permanent_leaves() {
    let (mut s, id) = scene(STUDENT, CounterKind::EXPERIENCE, 2, 2);
    s.cast("Test Final Exam").target_object(id).pay().pass();
    s.cast("Test Final Exam").target_object(id).pay().pass_all();
    assert!(!s.st.still_there(id));
    s.pass_all();
    expect_payment(&s, 2);
}
#[test]
fn refuse_other_counter_scopes_and_unknown_definitions() {
    for bad in [
        STUDENT.replace("YourCountersExperience", "YourCountersUnknown"),
        STUDENT.replace("YourCountersExperience", "CardPower"),
        STUDENT.replace("AffectedDefined$ Self", "Affected$ Creature.YouCtrl"),
        STUDENT.replace("Ward:X", "Ward:X X"),
        STUDENT.replace("SVar:X:Count$YourCountersExperience\n", ""),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
