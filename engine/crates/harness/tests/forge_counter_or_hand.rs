//! D-762. See docs/rules-notes/d762-counter-or-hand.md.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    GameConfig, ObjectId, OptionDesc, PlayerId, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Puzzle Fox";
const FOX: &str = "Name:Test Puzzle Fox\nManaCost:2 G\nTypes:Creature Fox\nPT:2/3\n\
 T:Mode$ Attacks | ValidCard$ Card.Self | Execute$ Finish | TriggerZones$ Battlefield | TriggerDescription$ Text.\n\
 SVar:Finish:DB$ WinsGame | Defined$ You | ConditionCheckSVar$ Ready | ConditionSVarCompare$ GE4\n\
 SVar:Ready:Count$Compare Marks GE3.4.Pages\n\
 SVar:Marks:Count$CardCounters.ALL\nSVar:Pages:Count$ValidHand Card.YouOwn\n\
 Oracle:Whenever Test Puzzle Fox attacks, you win the game if there are three or more counters on it or you have four or more cards in hand.";
const MARK: &str = "Name:Test Fox Mark\nManaCost:0\nTypes:Instant\nA:SP$ PutCounter | ValidTgts$ Creature | CounterType$ P1P1 | CounterNum$ 1 | SpellDescription$ Text.\nOracle:Put a +1/+1 counter on target creature.";
const DESTROY: &str = "Name:Test Fox Hunt\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Destroy target creature.";
fn attack(plus: u32, charge: u32, cards: usize) -> (Script, ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[FOX, MARK, DESTROY], &[]),
        762,
    );
    sc.turn(A, Step::BeginningOfCombat);
    for p in [A, B] {
        sc.library(p, "Forest", 10);
    }
    let id = sc.card(A, Battlefield, NAME);
    if plus > 0 {
        sc.counters(id, CounterKind::PlusOne, plus);
    }
    if charge > 0 {
        sc.counters(id, CounterKind::CHARGE, charge);
    }
    for _ in 0..cards {
        sc.card(A, Hand, "Test Fox Mark");
    }
    sc.cards(
        B,
        Hand,
        &[
            "Test Fox Hunt",
            "Test Fox Mark",
            "Forest",
            "Forest",
            "Forest",
        ],
    );
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(id)).join(" ");
    assert!(
        text.contains("three or more counters on it or you have four or more cards in hand"),
        "{text}"
    );
    s.pass_all().pick("attack", |_, o| {
        *o == OptionDesc::Attack {
            attacker: id,
            defender: B,
        }
    });
    assert_eq!(s.st.stack.len(), 1);
    (s, id)
}
fn finish(mut s: Script, wins: bool) {
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    let n = s.events.len();
    for g in [&mut s, &mut saved] {
        g.pass_all();
        assert_eq!(
            g.st.result.as_ref().map(|r| r.winner),
            wins.then_some(Some(A))
        );
    }
    assert_eq!(&s.events[n..], saved.events);
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
#[test]
fn count_every_counter_and_evaluate_the_two_alternatives_independently() {
    for (plus, charge, cards, wins) in [
        (1, 1, 3, false),
        (0, 3, 0, true),
        (2, 1, 0, true),
        (0, 0, 4, true),
        (3, 1, 5, true),
    ] {
        finish(attack(plus, charge, cards).0, wins);
    }
}
#[test]
fn only_the_values_at_resolution_determine_whether_you_win() {
    let (mut s, fox) = attack(1, 1, 0);
    s.pass().cast("Test Fox Mark").target_object(fox).pass_all();
    finish(s, true);
    let (mut s, fox) = attack(0, 0, 4);
    s.cast("Test Fox Mark").target_object(fox).pass_all();
    finish(s, false);
}
#[test]
fn a_departed_source_still_supplies_its_last_counters() {
    for plus in [1, 2] {
        let (mut s, fox) = attack(plus, 1, 0);
        s.pass().cast("Test Fox Hunt").target_object(fox).pass_all();
        assert!(!s.st.still_there(fox));
        finish(s, plus == 2);
    }
}
#[test]
fn a_failing_success_branch_or_different_measure_is_not_an_or() {
    for bad in [
        FOX.replace("GE3.4.", "GE3.3."),
        FOX.replace("CardCounters.ALL", "CardCounters.P1P1"),
        FOX.replace("Card.YouOwn", "Card.OppOwn"),
        FOX.replace("ConditionSVarCompare$ GE4", "ConditionSVarCompare$ EQ4"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
