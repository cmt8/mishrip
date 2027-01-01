//! D-1638. See docs/rules-notes/d1638-transfer-counter-kinds.md.
use card_model::{CounterKind as K, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, Response, stack::Target,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const TAKE: &str = "Name:Test Pearl Keeper\nManaCost:2\nTypes:Creature Human\nPT:2/3\n\
A:AB$ MoveCounter | Cost$ T | Defined$ Self | ValidTgts$ Permanent.YouCtrl+Other | CounterNum$ 1 | CounterType$ EachNotOn | SpellDescription$ Text.\nOracle:{T}: Move a counter of each kind not on this creature from another target permanent you control onto this creature.";
const GIVE: &str = "Name:Test Pearl Keeper\nManaCost:2\nTypes:Creature Human\nPT:2/3\n\
A:AB$ MoveCounter | Cost$ T | Source$ Self | ValidTgts$ Permanent.YouCtrl+Other | RememberPut$ True | CounterNum$ Any | CounterType$ Any | NonZero$ True | SubAbility$ Check | SpellDescription$ Text.\n\
SVar:Check:DB$ Draw | ConditionCheckSVar$ N | SubAbility$ Done\nSVar:Done:DB$ Cleanup | ClearRemembered$ True\nSVar:N:Remembered$Amount\nOracle:{T}: Move one or more counters from this creature onto another target permanent you control. If you do, draw a card.";
const CRAB: &str = "Name:Test Pearl Crab\nManaCost:1\nTypes:Creature Crab\nPT:2/2\nOracle:";
const LOCK: &str = "Name:Test Pearl Shell\nManaCost:0\nTypes:Artifact\nS:Mode$ CantPutCounter | ValidCard$ Creature.YouCtrl | CounterType$ P1P1 | Description$ Text.\nOracle:Text.";
const MIST: &str = "Name:Test Pearl Fog\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | ValidTgts$ Creature | Origin$ Battlefield | Destination$ Hand | SpellDescription$ Text.\nOracle:Text.";
const DOUBLE: &str = "Name:Test Pearl Echo\nManaCost:2\nTypes:Enchantment\n\
R:Event$ AddCounter | ActiveZones$ Battlefield | ValidCard$ Creature.YouCtrl+inZoneBattlefield | EffectOnly$ True | ValidCounterType$ P1P1 | ReplaceWith$ Double | Description$ Text.\n\
SVar:Double:DB$ ReplaceCounter | ChooseCounter$ True | Amount$ M\nSVar:M:ReplaceCount$CounterNum/Twice\nOracle:Text.";
fn setup(action: &str) -> (Scenario, ObjectId, ObjectId, ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[action, CRAB, LOCK, MIST, DOUBLE], &[]),
        1638,
    );
    sc.turn(A, Step::PostcombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    let source = sc.card(A, Battlefield, "Test Pearl Keeper");
    let own = sc.card(A, Battlefield, "Test Pearl Crab");
    let other = sc.card(B, Battlefield, "Test Pearl Crab");
    (sc, source, own, other)
}
#[test]
fn take_one_of_each_missing_kind_except_the_prohibited_kinds() {
    for locked in [false, true] {
        let (mut sc, source, own, other) = setup(TAKE);
        sc.counters(source, K::CHARGE, 1);
        for k in [K::CHARGE, K::SHIELD, K::PlusOne] {
            sc.counters(own, k, 3);
        }
        if locked {
            sc.card(A, Battlefield, "Test Pearl Shell");
        } else {
            sc.card(A, Battlefield, "Test Pearl Echo");
        }
        let mut s = Script::new(sc.build());
        let words = rules_text(s.st.card_def(source)).join(" ");
        assert!(
            words.contains("a counter of each kind not on this creature"),
            "{words}"
        );
        s.activate("Test Pearl Keeper");
        for id in [source, other] {
            assert!(!s.options().contains(&OptionDesc::Target {
                target: Target::Object(id)
            }));
        }
        s.target_object(own).pass_all();
        assert_eq!(s.st.object(source).counters_of(K::CHARGE), 1);
        assert_eq!(s.st.object(own).counters_of(K::CHARGE), 3);
        assert_eq!(s.st.object(source).counters_of(K::SHIELD), 1);
        assert_eq!(s.st.object(own).counters_of(K::SHIELD), 2);
        assert_eq!(
            s.st.object(source).counters_of(K::PlusOne),
            if locked { 0 } else { 2 }
        );
        assert_eq!(
            s.st.object(own).counters_of(K::PlusOne),
            if locked { 3 } else { 2 }
        );
    }
}
#[test]
fn only_the_last_kind_is_required_if_no_previous_counter_was_moved() {
    for send in [0, 1, 2] {
        let (mut sc, source, own, _) = setup(GIVE);
        for k in [K::CHARGE, K::PlusOne] {
            sc.counters(source, k, 2);
        }
        let mut s = Script::new(sc.build());
        let words = rules_text(s.st.card_def(source)).join(" ");
        assert!(
            words.contains("one or more counters") && words.contains("If you do, draw a card"),
            "{words}"
        );
        s.activate("Test Pearl Keeper")
            .target_object(own)
            .pass_all();
        assert_eq!(s.kind(), ChoiceKind::MoveCounters);
        assert_eq!(
            s.options()[0],
            OptionDesc::CounterMove {
                from: source,
                to: Some(own),
                kind: K::PlusOne
            }
        );
        s.respond(Response::Allocate(vec![send, 2 - send]));
        assert_eq!(s.kind(), ChoiceKind::MoveCounters);
        assert_eq!(s.st.object(own).counters_of(K::PlusOne), 0);
        assert_eq!(
            s.decision()
                .validate(&Response::Allocate(vec![0, 2]))
                .is_err(),
            send == 0
        );
        let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
        let mark = s.events.len();
        for g in [&mut s, &mut replay] {
            let more = if send == 1 { 0 } else { 1 };
            g.respond(Response::Allocate(vec![more, 2 - more]));
            assert_eq!(g.st.object(own).counters_of(K::PlusOne), send);
            assert_eq!(g.st.object(own).counters_of(K::CHARGE), more);
            assert_eq!(g.st.zones.hands[A.index()].len(), 1);
        }
        assert_eq!(s.st.state_hash(), replay.st.state_hash());
        assert_eq!(&s.events[mark..], replay.events);
    }
}
#[test]
fn no_draw_without_a_movable_counter_or_both_objects() {
    for case in 0..4 {
        let (mut sc, source, own, _) = setup(GIVE);
        if case != 0 {
            sc.counters(source, K::PlusOne, 1);
        }
        if case == 1 {
            sc.card(A, Battlefield, "Test Pearl Shell");
        }
        if case >= 2 {
            sc.card(B, Hand, "Test Pearl Fog");
        }
        let mut s = Script::new(sc.build());
        s.activate("Test Pearl Keeper").target_object(own);
        if case >= 2 {
            s.pass()
                .cast("Test Pearl Fog")
                .target_object(if case == 2 { source } else { own })
                .pass_all();
        }
        s.pass_all();
        assert_eq!(s.kind(), ChoiceKind::Priority);
        assert_eq!(s.st.player(A).drawn_this_turn, 0);
        if case == 1 {
            assert_eq!(s.st.object(source).counters_of(K::PlusOne), 1);
        }
    }
}
#[test]
fn require_consistent_direction_quantity_and_result() {
    for bad in [
        TAKE.replace("CounterNum$ 1", "CounterNum$ 2"),
        TAKE.replace("Defined$ Self", "Source$ Self"),
        GIVE.replace("NonZero$ True", "NonZero$ False"),
        GIVE.replace("RememberPut$ True | ", ""),
        GIVE.replace("Remembered$Amount", "Count$Valid Creature"),
        GIVE.replace("DB$ Draw", "DB$ Draw | Defined$ Opponent"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
