//! D-997. See docs/rules-notes/d997-adjust-counters.md.
use card_model::{CounterKind as C, describe::rules_text};
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, Response, stack::Target,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const ONE: &str = "Name:Test Pebble Flip\nManaCost:0\nTypes:Instant\n\
 A:SP$ AddOrRemoveCounter | ValidTgts$ Permanent.inZoneBattlefield,Card.suspended | TgtZone$ Battlefield,Exile | CounterNum$ 1 | SpellDescription$ Text.\nOracle:Text.";
const EACH: &str = "Name:Test Pebble Drum\nManaCost:0\nTypes:Artifact\n\
 T:Mode$ ChangesZone | ValidCard$ Card.Self | Origin$ Any | Destination$ Battlefield | Execute$ Tap | TriggerDescription$ Text.\n\
 SVar:Tap:DB$ AddOrRemoveCounter | ValidTgts$ Permanent | EachExistingCounter$ True | CounterNum$ 1\nOracle:Text.";
const GIFT: &str = "Name:Test Pebble Feast\nManaCost:no cost\nTypes:Sorcery\nColors:green\nK:Suspend:2:G\n\
 A:SP$ GainLife | LifeAmount$ 4 | SpellDescription$ Text.\nOracle:Text.";
const ELK: &str = "Name:Test Pebble Elk\nManaCost:0\nTypes:Creature Elk\nPT:2/3\nOracle:";
const LOCK: &str = "Name:Test Pebble Shade\nManaCost:0\nTypes:Artifact\nS:Mode$ CantPutCounter | ValidCard$ Creature.YouCtrl | CounterType$ P1P1 | Description$ Text.\nOracle:Text.";
const DOUBLE: &str = "Name:Test Pebble Crystal\nManaCost:0\nTypes:Enchantment\n\
 R:Event$ AddCounter | ActiveZones$ Battlefield | ValidCard$ Permanent.YouCtrl+inZoneBattlefield | EffectOnly$ True | ReplaceWith$ Each | Description$ Text.\n\
 SVar:Each:DB$ ReplaceCounter | ChooseCounter$ True | Amount$ X\nSVar:X:ReplaceCount$CounterNum/Twice\nOracle:Text.";
const WATCH: &str = "Name:Test Pebble Echo\nManaCost:0\nTypes:Artifact\n\
 T:Mode$ CounterPlayerAddedAll | ValidSource$ You | ValidObject$ Permanent.inRealZoneBattlefield,Player | TriggerZones$ Battlefield | Execute$ Heal | TriggerDescription$ Text.\n\
 SVar:Heal:DB$ GainLife | LifeAmount$ K\nSVar:K:TriggerCount$Amount\nOracle:Text.";
fn setup() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[ONE, EACH, GIFT, ELK, LOCK, DOUBLE, WATCH], &[]),
        997,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 6);
    }
    sc.turn(A, Step::PrecombatMain);
    sc.cards(
        A,
        Hand,
        &["Test Pebble Flip", "Test Pebble Flip", "Test Pebble Drum"],
    );
    sc
}
fn legal(s: &Script, id: ObjectId) -> bool {
    s.has(|_, o| {
        *o == OptionDesc::Target {
            target: Target::Object(id),
        }
    })
}
fn adjust(s: &mut Script, object: ObjectId, kind: C, add: bool) {
    assert_eq!((s.kind(), s.who()), (ChoiceKind::AdjustCounter, A));
    assert_eq!(s.options().len(), 2);
    s.pick("change one", |_, o| {
        *o == OptionDesc::AdjustCounter { object, kind, add }
    });
}
#[test]
fn a_permanent_needs_no_counters_but_an_exiled_card_must_be_suspended() {
    let mut sc = setup();
    let id = sc.card(A, Battlefield, "Test Pebble Elk");
    let plain = sc.card(B, Exile, "Test Pebble Elk");
    let empty = sc.card(B, Exile, "Test Pebble Feast");
    let suspended = sc.card(B, Exile, "Test Pebble Feast");
    for card in [plain, suspended] {
        sc.counters(card, C::TIME, 1);
    }
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(s.find(A, Hand, "Test Pebble Flip").unwrap())).join(" ");
    assert!(
        text.contains("target permanent or suspended card"),
        "{text}"
    );
    s.cast("Test Pebble Flip");
    assert!(legal(&s, id) && legal(&s, suspended));
    assert!(!legal(&s, plain) && !legal(&s, empty));
    s.target_object(id).pass_all();
    assert!(s.st.stack.is_empty());
    assert_eq!(s.count(|e| matches!(e, Event::Fizzled { .. })), 0);
    assert!(s.st.object(id).counters.is_empty());
}
#[test]
fn remove_the_last_counter_triggers_the_owner_and_makes_the_first_target_illegal() {
    let mut sc = setup();
    let id = sc.card(B, Exile, "Test Pebble Feast");
    sc.counters(id, C::TIME, 1);
    let mut s = Script::new(sc.build());
    for _ in 0..2 {
        s.cast("Test Pebble Flip").target_object(id);
    }
    s.pass_all();
    adjust(&mut s, id, C::TIME, false);
    assert_eq!(s.st.object(id).counters_of(C::TIME), 0);
    assert_eq!(s.st.stack.len(), 2);
    s.pass_all();
    assert_eq!(s.who(), B);
    assert!(matches!(s.kind(), ChoiceKind::PlayNow { free: true, .. }));
    s.respond(Response::Pick(vec![])).pass_all();
    assert_eq!(s.count(|e| matches!(e, Event::Fizzled { .. })), 1);
    assert_eq!(s.st.object(id).zone, Exile);
}
#[test]
fn adding_a_counter_in_exile_bypasses_permanent_doublers_and_watchers() {
    let mut sc = setup();
    let id = sc.card(A, Exile, "Test Pebble Feast");
    sc.counters(id, C::TIME, 1);
    sc.cards(A, Battlefield, &["Test Pebble Crystal", "Test Pebble Echo"]);
    let mut s = Script::new(sc.build());
    s.cast("Test Pebble Flip").target_object(id).pass_all();
    adjust(&mut s, id, C::TIME, true);
    assert_eq!(s.st.object(id).counters_of(C::TIME), 2);
    assert!(s.st.stack.is_empty());
}
#[test]
fn choose_one_kind_then_a_direction_even_on_an_opponents_permanent() {
    let mut sc = setup();
    let id = sc.card(B, Battlefield, "Test Pebble Elk");
    sc.counters(id, C::PlusOne, 2);
    sc.counters(id, C::CHARGE, 3);
    let mut s = Script::new(sc.build());
    s.cast("Test Pebble Flip").target_object(id).pass_all();
    assert_eq!(s.kind(), ChoiceKind::ChooseCounter);
    assert_eq!(s.options().len(), 2);
    s.pick("charge", |_, o| {
        matches!(
            o,
            OptionDesc::ExistingCounter {
                kind: C::CHARGE,
                ..
            }
        )
    });
    adjust(&mut s, id, C::CHARGE, false);
    assert_eq!(s.st.object(id).counters_of(C::CHARGE), 2);
    assert_eq!(s.st.object(id).counters_of(C::PlusOne), 2);
}
#[test]
fn choices_for_each_kind_are_made_before_mutation_then_apply_as_one_instruction() {
    let mut sc = setup();
    let id = sc.card(A, Battlefield, "Test Pebble Elk");
    sc.counters(id, C::PlusOne, 1);
    sc.counters(id, C::CHARGE, 2);
    sc.cards(A, Battlefield, &["Test Pebble Crystal", "Test Pebble Echo"]);
    let mut s = Script::new(sc.build());
    s.cast("Test Pebble Drum")
        .pass_all()
        .target_object(id)
        .pass_all();
    adjust(&mut s, id, C::PlusOne, true);
    assert_eq!(s.st.object(id).counters_of(C::PlusOne), 1);
    let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut replay] {
        adjust(g, id, C::CHARGE, false);
        assert_eq!(g.st.object(id).counters_of(C::CHARGE), 1);
        assert_eq!(g.st.object(id).counters_of(C::PlusOne), 3);
        assert_eq!(g.st.stack.len(), 1);
        g.pass_all();
        assert_eq!(g.st.player(A).life, 42);
    }
    assert_eq!(s.st.state_hash(), replay.st.state_hash());
}
#[test]
fn prohibition_forces_removal_and_unimplemented_kinds_stay_blocked() {
    let mut sc = setup();
    let id = sc.card(A, Battlefield, "Test Pebble Elk");
    sc.counters(id, C::PlusOne, 1);
    sc.card(A, Battlefield, "Test Pebble Shade");
    let mut s = Script::new(sc.build());
    s.cast("Test Pebble Flip").target_object(id).pass_all();
    assert_eq!(s.kind(), ChoiceKind::Priority);
    assert_eq!(s.st.object(id).counters_of(C::PlusOne), 0);
    for bad in [
        ONE.replace("Battlefield,Exile", "Battlefield"),
        ONE.replace("CounterNum$ 1", "CounterNum$ 2"),
        ONE.replace("CounterNum$ 1", "CounterType$ TIME"),
        ONE.replace("Card.suspended", "Card"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
