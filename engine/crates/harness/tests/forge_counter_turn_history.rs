//! D-1006. See docs/rules-notes/d1006-counter-turn-history.md.
use card_model::{CounterKind as C, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, PlayerId, Response, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const GUIDE: &str = "Name:Test Hillside Guide\nManaCost:0\nTypes:Creature Elf\nPT:2/2\n\
 T:Mode$ Phase | Phase$ End of Turn | ValidPlayer$ You | TriggerZones$ Battlefield | CheckSVar$ Counted | Execute$ Lift | TriggerDescription$ Text.\n\
 SVar:Lift:DB$ PutCounterAll | ValidCards$ Creature.YouCtrl+StrictlyOther | CounterType$ P1P1 | CounterNum$ 1\n\
 SVar:Counted:Count$CountersAddedThisTurn Any Player Card.Self\nOracle:At your end step, if this received a counter this turn, put counters on your other creatures.";
const FOX: &str = "Name:Test Hillside Fox\nManaCost:1\nTypes:Creature Fox\nPT:1/2\nOracle:";
const MARK: &str = "Name:Test Hillside Mark\nManaCost:0\nTypes:Instant\nA:SP$ PutCounter | CounterType$ CHARGE | CounterNum$ 1 | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const CLEAR: &str = "Name:Test Hillside Rinse\nManaCost:0\nTypes:Instant\nA:SP$ RemoveCounter | CounterType$ CHARGE | CounterNum$ All | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const BACK: &str = "Name:Test Hillside Lift\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Battlefield | Destination$ Hand | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
fn scene(entering: bool) -> Scenario {
    let card = if entering {
        GUIDE.replace("PT:2/2", "PT:2/2\nK:etbCounter:P1P1:1")
    } else {
        GUIDE.into()
    };
    let mut sc = Scenario::new(
        GameConfig::free_for_all(2),
        forge_test_catalog(&[&card, FOX, MARK, CLEAR, BACK], &[]),
        1006,
    );
    sc.turn(A, Step::PostcombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    sc.card(A, Battlefield, "Test Hillside Fox");
    sc.card(B, Hand, "Test Hillside Mark");
    sc.cards(A, Hand, &["Test Hillside Lift", "Test Hillside Rinse"]);
    sc
}
#[test]
fn an_opponents_counter_counts_after_removal_and_even_after_the_source_leaves() {
    let mut sc = scene(false);
    let guide = sc.card(A, Battlefield, "Test Hillside Guide");
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(guide)).join(" ");
    assert!(
        text.contains("if a counter was put on this creature this turn"),
        "{text}"
    );
    s.pass()
        .cast("Test Hillside Mark")
        .target_object(guide)
        .pass_all();
    s.cast("Test Hillside Rinse")
        .target_object(guide)
        .pass_all();
    assert!(s.st.object(guide).counters.is_empty());
    s.pass_all();
    assert_eq!(s.st.stack.len(), 1);
    let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut replay] {
        g.cast("Test Hillside Lift")
            .target_object(guide)
            .pass_all()
            .pass_all();
        assert!(g.find(A, Hand, "Test Hillside Guide").is_some());
        let fox = g.find(A, Battlefield, "Test Hillside Fox").unwrap();
        assert_eq!(g.st.object(fox).counters_of(C::PlusOne), 1);
    }
    assert_eq!(s.st.state_hash(), replay.st.state_hash());
}
#[test]
fn another_recipient_or_an_earlier_incarnation_does_not_qualify() {
    for recast in [false, true] {
        let mut sc = scene(false);
        let guide = sc.card(A, Battlefield, "Test Hillside Guide");
        sc.counters(guide, C::PlusOne, 3);
        let mut s = Script::new(sc.build());
        let fox = s.find(A, Battlefield, "Test Hillside Fox").unwrap();
        s.pass()
            .cast("Test Hillside Mark")
            .target_object(if recast { guide } else { fox })
            .pass_all();
        if recast {
            s.cast("Test Hillside Lift")
                .target_object(guide)
                .pass_all()
                .cast("Test Hillside Guide")
                .pass_all();
        }
        s.pass_all();
        assert_eq!(s.st.turn.step, Step::End);
        assert!(s.st.stack.is_empty());
    }
}
#[test]
fn entering_with_a_counter_counts_for_the_turn_of_entry_only() {
    let mut sc = scene(true);
    sc.card(A, Hand, "Test Hillside Guide");
    let mut s = Script::new(sc.build());
    s.cast("Test Hillside Guide").pass_all().pass_all();
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all();
    let guide = s.find(A, Battlefield, "Test Hillside Guide").unwrap();
    let fox = s.find(A, Battlefield, "Test Hillside Fox").unwrap();
    assert_eq!(s.st.object(guide).counters_of(C::PlusOne), 1);
    assert_eq!(s.st.object(fox).counters_of(C::PlusOne), 1);
    let turn = s.st.turn.turn_number;
    for _ in 0..120 {
        if s.st.turn.active == A && s.st.turn.turn_number > turn && s.st.turn.step == Step::End {
            assert!(s.st.stack.is_empty());
            return;
        }
        match s.kind() {
            ChoiceKind::Priority => s.pass(),
            ChoiceKind::DeclareAttackers | ChoiceKind::DeclareBlockers => {
                s.respond(Response::Pick(vec![]))
            }
            kind => panic!("{kind:?}"),
        };
    }
    panic!("missing next end step");
}
#[test]
fn an_amount_or_a_specific_player_requires_a_different_history() {
    for bad in [
        GUIDE.replace("Any Player", "Any You"),
        GUIDE.replace(
            "CheckSVar$ Counted",
            "CheckSVar$ Counted | SVarCompare$ GE2",
        ),
        GUIDE.replace("Any Player Card.Self", "Any Player Creature"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
