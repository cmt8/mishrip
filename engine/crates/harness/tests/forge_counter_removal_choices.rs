//! D-1007. See docs/rules-notes/d1007-counter-removal-choices.md.
use card_model::{CounterKind as C, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, Primitive, Response, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const SEEKER: &str = "Name:Test Archive Seeker\nManaCost:0\nTypes:Creature Fox\nPT:2/1\n\
 T:Mode$ Attacks | ValidCard$ Card.Self | TriggerZones$ Battlefield | Execute$ Erase | TriggerDescription$ Text.\n\
 SVar:Erase:DB$ RemoveCounter | CounterType$ LORE | CounterNum$ 1 | Choices$ Saga.YouCtrl | ChoiceOptional$ True | RememberAmount$ True | SubAbility$ Grow\n\
 SVar:Grow:DB$ PutCounter | Defined$ Self | CounterType$ P1P1 | CounterNum$ Counted | SubAbility$ Clear\n\
 SVar:Clear:DB$ Cleanup | ClearRemembered$ True\nSVar:Counted:Count$RememberedNumber\nOracle:Whenever this attacks, you may remove counters from Sagas you control to strengthen this Fox.";
const BOOK: &str = "Name:Test Archive Book\nManaCost:1\nTypes:Enchantment Saga\nK:Shroud\n\
 K:Chapter:3:Read,Read,Read\nSVar:Read:DB$ GainLife | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";
const MAP: &str = "Name:Test Archive Map\nManaCost:0\nTypes:Artifact\nOracle:";
const LIFT: &str = "Name:Test Archive Lift\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Battlefield | Destination$ Hand | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
fn attack(lore: [u32; 3]) -> (Script, ObjectId, [ObjectId; 3]) {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[SEEKER, BOOK, MAP, LIFT], &[]),
        1007,
    );
    sc.turn(A, Step::BeginningOfCombat);
    for p in [A, B] {
        sc.library(p, "Forest", 6);
    }
    let seeker = sc.card(A, Battlefield, "Test Archive Seeker");
    let ids = lore.map(|n| {
        let id = sc.card(A, Battlefield, "Test Archive Book");
        if n > 0 {
            sc.counters(id, C::LORE, n);
        }
        sc.counters(id, C::CHARGE, 1);
        id
    });
    let other = sc.card(B, Battlefield, "Test Archive Book");
    let map = sc.card(A, Battlefield, "Test Archive Map");
    sc.counters(other, C::LORE, 1);
    sc.counters(map, C::LORE, 1);
    sc.card(B, Hand, "Test Archive Lift");
    let mut s = Script::new(sc.build());
    s.pass_all().pick("attack", |_, o| {
        matches!(o, OptionDesc::Attack { defender: B, .. })
    });
    assert_eq!(s.kind(), ChoiceKind::Priority);
    assert_eq!(s.st.stack.len(), 1);
    assert!(s.st.stack[0].targets.iter().all(Vec::is_empty));
    (s, seeker, ids)
}
#[test]
fn choose_shrouded_sagas_and_remove_one_from_each_then_use_the_total() {
    let (mut s, seeker, ids) = attack([2, 1, 2]);
    let text = rules_text(s.st.card_def(seeker)).join(" ");
    assert!(
        text.contains("you may remove a lore counter from each of any number of Sagas you control"),
        "{text}"
    );
    s.pass_all();
    assert_eq!(s.kind(), ChoiceKind::ChooseCards);
    assert_eq!(s.decision().prim, Primitive::PickN { min: 0, max: 3 });
    assert_eq!(s.options(), ids.map(|card| OptionDesc::Card { card }));
    let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut replay] {
        g.respond(Response::Pick(vec![0, 2]));
        assert_eq!(g.st.object(seeker).counters_of(C::PlusOne), 2);
        for id in ids {
            assert_eq!(g.st.object(id).counters_of(C::LORE), 1);
            assert_eq!(g.st.object(id).counters_of(C::CHARGE), 1);
        }
        assert!(g.st.stack.is_empty());
    }
    assert_eq!(s.st.state_hash(), replay.st.state_hash());
}
#[test]
fn no_eligible_counters_and_choosing_none_both_leave_the_attacker_unchanged() {
    for n in [0, 1] {
        let (mut s, seeker, ids) = attack([0, n, 0]);
        s.pass_all();
        if n > 0 {
            assert_eq!(s.options(), [OptionDesc::Card { card: ids[1] }]);
            s.respond(Response::Pick(vec![]));
        }
        assert_eq!(s.kind(), ChoiceKind::Priority);
        assert_eq!(s.st.object(seeker).counters_of(C::PlusOne), 0);
        assert_eq!(s.st.object(ids[1]).counters_of(C::LORE), n);
    }
}
#[test]
fn removal_remains_optional_after_the_attacker_returns_to_hand() {
    let (mut s, seeker, ids) = attack([0, 1, 0]);
    s.pass()
        .cast("Test Archive Lift")
        .target_object(seeker)
        .pass_all()
        .pass_all();
    assert_eq!(s.kind(), ChoiceKind::ChooseCards);
    s.respond(Response::Pick(vec![0]));
    assert_eq!(s.st.object(ids[1]).counters_of(C::LORE), 0);
    assert!(s.find(A, Hand, "Test Archive Seeker").is_some());
    assert!(s.st.stack.is_empty());
}
#[test]
fn fixed_choice_counts_other_zones_and_contradictory_orders_stay_blocked() {
    for bad in [
        SEEKER.replace("ChoiceOptional$ True", "ChoiceNum$ 2"),
        SEEKER.replace(
            "ChoiceOptional$ True",
            "ChoiceOptional$ True | ChoiceZone$ Exile",
        ),
        SEEKER.replace("CounterNum$ 1", "CounterNum$ 1 | Defined$ Self"),
        SEEKER.replace("CounterNum$ 1", "CounterNum$ 1 | ValidTgts$ Saga"),
        SEEKER.replace("CounterNum$ 1", "CounterNum$ Any"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
