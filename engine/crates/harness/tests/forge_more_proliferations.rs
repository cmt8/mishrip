//! D-716. See docs/rules-notes/d716-proliferation-count.md.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, Response, testing::Scenario, turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const DOUBLE: &str = "Name:Test Echoes\nManaCost:0\nTypes:Enchantment\n\
R:Event$ Proliferate | ActiveZones$ Battlefield | ValidPlayer$ You | ReplaceWith$ More | AILogic$ DoubleLife | Description$ Text.\n\
SVar:More:DB$ ReplaceEffect | VarName$ Num | VarValue$ ReplaceCount$Num/Twice\nOracle:If you would proliferate, proliferate twice instead.";
const SPELL: &str = "Name:Test Blooms\nManaCost:0\nTypes:Instant\nA:SP$ Proliferate | SpellDescription$ Text.\nOracle:Proliferate.";
const VANISH: &str = "Name:Test Veil\nManaCost:0\nTypes:Instant\nA:SP$ Proliferate | RememberPut$ True | SubAbility$ Hide | SpellDescription$ Text.\n\
SVar:Hide:DB$ Phases | Defined$ Valid Permanent.IsRemembered+YouCtrl | AnyNumber$ True | SubAbility$ Done\n\
SVar:Done:DB$ Cleanup | ClearRemembered$ True\nOracle:Text.";
fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[DOUBLE, SPELL, VANISH], &[]),
        716,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 6);
    }
    sc.cards(A, Hand, &["Test Blooms", "Test Veil"]);
    sc
}
#[test]
fn cr_701_34a_second_selection_sees_completed_first_placement() {
    let mut sc = scene();
    let source = sc.card(A, Battlefield, "Test Echoes");
    let id = sc.card(B, Battlefield, "Forest");
    sc.counters(id, CounterKind::PlusOne, 1);
    sc.counters(id, CounterKind::STUN, 2);
    let mut st = sc.build();
    st.players[B.index()]
        .counters
        .insert(CounterKind::POISON, 1);
    let mut s = Script::new(st);
    let words = rules_text(s.st.card_def(source)).join(" ");
    assert!(
        words.contains("If you would proliferate, proliferate twice instead."),
        "{words}"
    );
    s.cast("Test Blooms").pass_all();
    assert_eq!(s.kind(), ChoiceKind::Proliferate);
    s.respond(Response::Pick(vec![0, 1]));
    assert_eq!(s.kind(), ChoiceKind::Proliferate);
    assert_eq!(s.st.object(id).counters_of(CounterKind::PlusOne), 2);
    assert_eq!(s.st.object(id).counters_of(CounterKind::STUN), 3);
    assert_eq!(s.st.player(B).counters_of(CounterKind::POISON), 2);
    let mut loaded = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut loaded] {
        g.respond(Response::Pick(vec![1]));
        assert_eq!(g.kind(), ChoiceKind::Priority);
        assert_eq!(g.st.object(id).counters_of(CounterKind::STUN), 3);
        assert_eq!(g.st.player(B).counters_of(CounterKind::POISON), 3);
    }
    assert_eq!(s.st.state_hash(), loaded.st.state_hash());
}
#[test]
fn cr_614_5_each_matching_source_applies_once_to_the_count() {
    for n in 0..=2 {
        let mut sc = scene();
        for _ in 0..n {
            sc.card(A, Battlefield, "Test Echoes");
        }
        sc.card(B, Battlefield, "Test Echoes");
        let id = sc.card(A, Battlefield, "Forest");
        sc.counters(id, CounterKind::PlusOne, 1);
        let mut s = Script::new(sc.build());
        s.cast("Test Blooms").pass_all();
        if n == 2 {
            assert_eq!(s.kind(), ChoiceKind::ChooseReplacement);
            assert_eq!(s.options().len(), 2);
            s.respond(Response::Pick(vec![1]));
        }
        for i in 0..(1 << n) {
            assert_eq!(s.kind(), ChoiceKind::Proliferate);
            s.respond(Response::Pick(if i == 0 { vec![] } else { vec![0] }));
        }
        assert_eq!(s.st.object(id).counters_of(CounterKind::PlusOne), 1 << n);
        assert_eq!(s.kind(), ChoiceKind::Priority);
    }
}
#[test]
fn cr_614_6_follow_up_is_one_choice_among_all_distinct_recipients() {
    let mut sc = scene();
    sc.card(A, Battlefield, "Test Echoes");
    let ids = sc.cards(A, Battlefield, &["Forest"; 3]);
    for &id in &ids {
        sc.counters(id, CounterKind::PlusOne, 1);
    }
    let mut s = Script::new(sc.build());
    s.cast("Test Veil")
        .pass_all()
        .respond(Response::Pick(vec![1]))
        .respond(Response::Pick(vec![0, 1]));
    assert_eq!(s.kind(), ChoiceKind::PhaseOut);
    assert_eq!(
        s.options(),
        [
            OptionDesc::Card { card: ids[0] },
            OptionDesc::Card { card: ids[1] }
        ]
    );
    s.respond(Response::Pick(vec![0, 1]));
    assert_eq!(s.st.object(ids[0]).zone, PhasedOut);
    assert_eq!(s.st.object(ids[1]).counters_of(CounterKind::PlusOne), 3);
    assert_eq!(s.st.object(ids[2]).zone, Battlefield);
    assert_eq!(s.kind(), ChoiceKind::Priority);
}
#[test]
fn no_eligible_objects_and_malformed_scripts() {
    let mut sc = scene();
    sc.card(A, Battlefield, "Test Echoes");
    let mut s = Script::new(sc.build());
    s.cast("Test Blooms").pass_all();
    assert_eq!(s.kind(), ChoiceKind::Priority);
    for bad in [
        DOUBLE.replace("Num/Twice", "Num/Plus.1"),
        DOUBLE.replace("ValidPlayer$ You", "ValidPlayer$ Player"),
        DOUBLE.replace("Num |", "Amount |"),
        DOUBLE.replace("Battlefield", "Graveyard"),
        DOUBLE.replace("Num/Twice", "Num/Twice | SubAbility$ Other"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
