//! D-1025. Counter-dependent type changes are distinct from keyword counters.
use card_model::{CounterKind, EffectBoundary, Keyword, describe::rules_text};
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, PlayerId, layers::chars, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Night Orders";
const BIRD: &str = "Test New Recruit";
const ORDERS:&str="Name:Test Night Orders
ManaCost:0
Types:Artifact
A:AB$ PutCounter | Cost$ PayLife<1> | ValidTgts$ Creature | CounterType$ Shadow | CounterNum$ 1 | SubAbility$ Rank | SpellDescription$ Text.
SVar:Rank:DB$ Effect | RememberObjects$ Targeted | StaticAbilities$ Add | ForgetOnMoved$ Battlefield | ForgetCounter$ Shadow | Duration$ Permanent
SVar:Add:Mode$ Continuous | Affected$ Card.IsRemembered | AddType$ Knight
Oracle:Text.";
const RECRUIT: &str = "Name:Test New Recruit\nManaCost:0\nTypes:Creature Bird\nPT:2/2\nOracle:";
const BREAK: &str = "Name:Test Dismiss\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Artifact | SpellDescription$ Text.\nOracle:Text.";
const REPLACE: &str = "Name:Test Reassign\nManaCost:0\nTypes:Instant\nA:SP$ RemoveCounter | ValidTgts$ Creature | CounterType$ Shadow | CounterNum$ 1 | SubAbility$ Add | SpellDescription$ Text.\nSVar:Add:DB$ PutCounter | Defined$ Targeted | CounterType$ Shadow | CounterNum$ 1\nOracle:Text.";
const PHASE: &str = "Name:Test Leave\nManaCost:0\nTypes:Instant\nA:SP$ Phases | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const STOP: &str = "Name:Test Civil Rule\nManaCost:0\nTypes:Enchantment\nS:Mode$ CantPutCounter | ValidCard$ Creature | Description$ Text.\nOracle:Text.";
fn shadow() -> CounterKind {
    CounterKind::of_keyword(Keyword::Shadow).unwrap()
}
fn scene(prior: bool, prohibited: bool) -> (Script, ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[ORDERS, RECRUIT, BREAK, REPLACE, PHASE, STOP], &[]),
        1025,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    sc.card(A, Battlefield, NAME);
    let id = sc.card(B, Battlefield, BIRD);
    if prior {
        sc.counters(id, shadow(), 1);
    }
    if prohibited {
        sc.card(A, Battlefield, "Test Civil Rule");
    }
    sc.cards(A, Hand, &["Test Dismiss", "Test Reassign", "Test Leave"]);
    (Script::new(sc.build()), id)
}
#[test]
fn an_existing_counter_starts_the_effect_even_if_placement_is_prohibited() {
    for prior in [false, true] {
        let (mut s, id) = scene(prior, true);
        let text = rules_text(s.st.card_def(s.find(A, Battlefield, NAME).unwrap())).join(" ");
        assert!(
            text.contains(
                "a Knight in addition to its other types for as long as it has a shadow counter"
            ),
            "{text}"
        );
        s.activate(NAME).target_object(id).pass_all();
        let c = chars(&s.st, id);
        assert_eq!(c.has_subtype("Knight"), prior);
        assert!(c.has_subtype("Bird"));
        assert_eq!(c.has(Keyword::Shadow), prior);
        assert_eq!(s.count(|e|matches!(e,Event::EffectEndsAt{until:EffectBoundary::WhileCounter(k),..} if *k==shadow())),usize::from(prior));
    }
}
#[test]
fn losing_the_source_is_irrelevant_but_losing_the_last_counter_ends_the_type_change() {
    for prior in [false, true] {
        let (mut s, id) = scene(prior, false);
        s.activate(NAME)
            .target_object(id)
            .cast("Test Dismiss")
            .target(NAME)
            .pass_all()
            .pass_all();
        assert!(chars(&s.st, id).has_subtype("Knight"));
        s.st = load_json(&save_json(&s.st)).unwrap();
        s.cast("Test Reassign").target_object(id).pass_all();
        let c = chars(&s.st, id);
        assert!(c.has(Keyword::Shadow));
        assert!(c.has_subtype("Bird"));
        assert_eq!(c.has_subtype("Knight"), prior);
    }
}
#[test]
fn phasing_out_ends_the_duration_even_though_the_counter_survives() {
    let (mut s, id) = scene(false, false);
    s.activate(NAME).target_object(id).pass_all();
    assert!(chars(&s.st, id).has_subtype("Knight"));
    s.cast("Test Leave").target_object(id).pass_all();
    assert_eq!(s.st.object(id).zone, PhasedOut);
    for _ in 0..12 {
        if s.st.turn.active == B {
            break;
        }
        assert_eq!(s.kind(), ChoiceKind::Priority);
        s.pass_all();
    }
    assert_eq!(s.st.object(id).zone, Battlefield);
    let c = chars(&s.st, id);
    assert!(c.has(Keyword::Shadow));
    assert!(!c.has_subtype("Knight"));
}
#[test]
fn reject_unsupported_expiry_type_or_reference() {
    for bad in [
        ORDERS.replace("ForgetOnMoved$ Battlefield", "ForgetOnMoved$ Hand"),
        ORDERS.replace("Duration$ Permanent", "Duration$ EndOfTurn"),
        ORDERS.replace("ForgetCounter$ Shadow", "ForgetCounter$ Any"),
        ORDERS.replace("RememberObjects$ Targeted", "RememberObjects$ Self"),
        ORDERS.replace("Card.IsRemembered", "Creature"),
        ORDERS.replace("AddType$ Knight", "AddType$ Land"),
        ORDERS.replace("AddType$ Knight", "AddType$ Knight | AddKeyword$ Flying"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
