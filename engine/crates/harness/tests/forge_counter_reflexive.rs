//! D-982. See docs/rules-notes/d982-counter-reflexive.md.
use card_model::{CounterKind as C, Keyword, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, Response, layers::chars,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const WATCH: &str = "Name:Test Seed Meter\nManaCost:0\nTypes:Enchantment\n\
 T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Land.YouCtrl | TriggerZones$ Battlefield | Execute$ Charge | TriggerDescription$ Text.\n\
 SVar:Charge:DB$ PutCounter | Defined$ Self | CounterType$ CHARGE | CounterNum$ 1 | RememberAmount$ True | SubAbility$ Fire\n\
 SVar:Fire:DB$ ImmediateTrigger | Execute$ Strengthen | TriggerAmount$ Count$RememberedNumber | IsPresent$ Card.Self+counters_GE2_CHARGE | ConditionPresent$ Card.Self+counters_GE2_CHARGE | SubAbility$ Close | TriggerDescription$ Text.\n\
 SVar:Strengthen:DB$ PutCounter | ValidTgts$ Creature.YouCtrl | CounterType$ P1P1 | CounterNum$ 1 | SubAbility$ Wings\n\
 SVar:Wings:DB$ Pump | Defined$ ParentTarget | KW$ Flying\n\
 SVar:Close:DB$ Cleanup | ClearRemembered$ True\nOracle:Whenever a land you control enters, put a charge counter on this enchantment. When you do, if it has two or more charge counters on it, put a +1/+1 counter on target creature you control. It gains flying until end of turn.";
const FOX: &str = "Name:Test Seed Fox\nManaCost:0\nTypes:Creature Fox\nPT:1/1\nOracle:";
const STOP: &str = "Name:Test Seed Stop\nManaCost:0\nTypes:Enchantment\n\
 S:Mode$ CantPutCounter | ValidCard$ Enchantment | Description$ Text.\nOracle:Text.";
const TWICE: &str = "Name:Test Seed Mirror\nManaCost:0\nTypes:Artifact\n\
 R:Event$ AddCounter | ActiveZones$ Battlefield | ValidCard$ Permanent.YouCtrl+inZoneBattlefield | EffectOnly$ True | ReplaceWith$ Twice | Description$ Text.\n\
 SVar:Twice:DB$ ReplaceCounter | ChooseCounter$ True | Amount$ N\n\
 SVar:N:ReplaceCount$CounterNum/Twice\nOracle:Text.";
const REMOVE: &str = "Name:Test Seed Drain\nManaCost:0\nTypes:Instant\n\
 A:SP$ RemoveCounter | ValidTgts$ Permanent | CounterType$ CHARGE | CounterNum$ 1 | SpellDescription$ Text.\nOracle:Text.";
const BOUNCE: &str = "Name:Test Seed Recall\nManaCost:0\nTypes:Instant\n\
 A:SP$ ChangeZone | ValidTgts$ Permanent | Origin$ Battlefield | Destination$ Hand | SpellDescription$ Text.\nOracle:Text.";
fn land(n: u32, other: Option<&str>) -> (Script, ObjectId, ObjectId, ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[WATCH, FOX, STOP, TWICE, REMOVE, BOUNCE], &[]),
        982,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 5);
    }
    let source = sc.card(A, Battlefield, "Test Seed Meter");
    if n > 0 {
        sc.counters(source, C::CHARGE, n);
    }
    if let Some(name) = other {
        sc.card(A, Battlefield, name);
    }
    let x = sc.card(A, Battlefield, "Test Seed Fox");
    let y = sc.card(A, Battlefield, "Test Seed Fox");
    sc.card(B, Battlefield, "Test Seed Fox");
    sc.card(A, Hand, "Forest");
    sc.cards(B, Hand, &["Test Seed Drain", "Test Seed Recall"]);
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(source)).join(" ");
    assert!(
        text.contains("When you do, if this enchantment has two or more charge counters on it")
            && text.contains("target creature you control"),
        "{text}"
    );
    s.pick("land", |_, o| matches!(o, OptionDesc::PlayLand { .. }));
    assert_eq!(s.st.stack.len(), 1);
    assert_eq!(s.kind(), ChoiceKind::Priority);
    (s, source, x, y)
}
#[test]
fn cr_603_12a_each_counter_added_by_a_replacement_creates_a_separate_targeted_trigger() {
    let (mut s, source, x, y) = land(0, Some("Test Seed Mirror"));
    s.pass_all();
    assert_eq!(s.st.object(source).counters_of(C::CHARGE), 2);
    assert_eq!(s.kind(), ChoiceKind::OrderTriggers);
    s.respond(Response::Order(vec![0, 1]));
    assert_eq!(s.who(), A);
    assert!(matches!(s.kind(), ChoiceKind::ChooseTargets { .. }));
    assert_eq!(s.options().len(), 2);
    s.target_object(x);
    let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut replay] {
        g.target_object(y);
        assert_eq!(g.st.stack.len(), 2);
        g.pass_all().pass_all();
        for id in [x, y] {
            assert_eq!(g.st.object(id).counters_of(C::PlusOne), 2);
            assert!(chars(&g.st, id).has(Keyword::Flying));
        }
    }
    assert_eq!(s.st.state_hash(), replay.st.state_hash());
}
#[test]
fn no_trigger_below_threshold_or_without_a_placement() {
    for (start, extra, final_n) in [(0, None, 1), (2, Some("Test Seed Stop"), 2)] {
        let (mut s, src, _, _) = land(start, extra);
        s.pass_all();
        assert_eq!(s.st.object(src).counters_of(C::CHARGE), final_n);
        assert!(s.st.stack.is_empty());
        assert_eq!(s.kind(), ChoiceKind::Priority);
    }
    let (mut s, src, _, _) = land(3, None);
    s.pass()
        .cast("Test Seed Recall")
        .target_object(src)
        .pay()
        .pass_all()
        .pass_all();
    assert!(s.st.stack.is_empty());
}
#[test]
fn cr_603_4_intervening_if_rechecks_the_source_or_its_last_known_counters() {
    for reply in ["Test Seed Drain", "Test Seed Recall"] {
        let (mut s, src, x, _) = land(1, None);
        s.pass_all().target_object(x);
        assert_eq!(s.st.object(src).counters_of(C::CHARGE), 2);
        assert!(s.st.object(x).counters.is_empty());
        s.pass()
            .cast(reply)
            .target_object(src)
            .pay()
            .pass_all()
            .pass_all();
        let fired = reply == "Test Seed Recall";
        assert_eq!(s.st.object(x).counters_of(C::PlusOne), u32::from(fired));
        assert_eq!(chars(&s.st, x).has(Keyword::Flying), fired);
    }
}
#[test]
fn mismatched_guards_and_unsupported_memory_shapes_block() {
    for bad in [
        WATCH.replace(
            "ConditionPresent$ Card.Self+counters_GE2_CHARGE",
            "ConditionPresent$ Card.Self+counters_GE3_CHARGE",
        ),
        WATCH.replace(" | IsPresent$ Card.Self+counters_GE2_CHARGE", ""),
        WATCH.replace("ClearRemembered$ True", "ClearRemembered$ False"),
        WATCH.replace(" | RememberAmount$ True", ""),
        WATCH.replace("Count$RememberedNumber", "Count$RememberedSize"),
        WATCH.replace("Defined$ Self", "Defined$ Remembered"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
