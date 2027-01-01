//! D-1801. See docs/rules-notes/d1801-copy-saga-lore.md.
use card_model::{CounterKind, Keyword, describe::rules_text};
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, Primitive, Response,
    layers::chars, player_view, stack::Target, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const HOST:&str="Name:Test Mirror Tale
ManaCost:0
Types:Legendary Enchantment Saga
K:Chapter:2:Story,Story
SVar:Story:DB$ CopyPermanent | ValidTgts$ Enchantment.nonLegendary+YouCtrl | TgtPrompt$ Select a target | PumpKeywords$ Haste | AtEOT$ YourSacrifice | RememberTokens$ True | SubAbility$ Advance | SpellDescription$ Text.
SVar:Advance:DB$ PutCounter | Defined$ Remembered.Saga | CounterType$ LORE | CounterNum$ 3 | UpTo$ True | SubAbility$ Finish
SVar:Finish:DB$ Cleanup | ClearRemembered$ True
Oracle:Create a token copy of target nonlegendary enchantment you control. It gains haste. If it is a Saga, put up to three lore counters on the copy. Sacrifice the token at the beginning of your next end step.";
const BOOK: &str = "Name:Test White Tale
ManaCost:2
Types:Enchantment Saga
K:Chapter:4:Gain,Gain,Gain,Gain
SVar:Gain:DB$ GainLife | LifeAmount$ 1 | SpellDescription$ Text.
Oracle:Text.";
const DOUBLE:&str="Name:Test Two Tales
ManaCost:1
Types:Enchantment
R:Event$ CreateToken | ActiveZones$ Battlefield | ValidToken$ Card.YouCtrl | ReplaceWith$ More | Description$ Text.
SVar:More:DB$ ReplaceToken | Type$ Amount
Oracle:Text.";
const ECHO: &str =
    "Name:Test Bright Echo\nManaCost:1\nTypes:Enchantment Creature Spirit\nPT:1/1\nOracle:";
const RETURN: &str = "Name:Test Swift Echo\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | ValidTgts$ Enchantment | Origin$ Battlefield | Destination$ Hand | SpellDescription$ Text.\nOracle:Text.";
fn chapter(double: bool, book: bool) -> (Script, ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[HOST, BOOK, DOUBLE, ECHO, RETURN], &[]),
        1801,
    );
    sc.turn(A, Step::PostcombatMain);
    let story = sc.card(A, Battlefield, "Test White Tale");
    let echo = sc.card(A, Battlefield, "Test Bright Echo");
    let theirs = sc.card(B, Battlefield, "Test Bright Echo");
    sc.counters(story, CounterKind::LORE, 2);
    sc.card(A, Hand, "Test Mirror Tale");
    sc.card(B, Hand, "Test Swift Echo");
    if double {
        sc.card(A, Battlefield, "Test Two Tales");
    }
    let mut s = Script::new(sc.build());
    s.cast("Test Mirror Tale").pay().pass_all();
    let host = s.find(A, Battlefield, "Test Mirror Tale").unwrap();
    let text = rules_text(s.st.card_def(host)).join(" ").to_lowercase();
    assert!(
        text.contains("up to three lore counters") && text.contains("your next end step"),
        "{text}"
    );
    for invalid in [host, theirs] {
        assert!(!s.has(|_, o| *o
            == OptionDesc::Target {
                target: Target::Object(invalid)
            }));
    }
    let target = if book { story } else { echo };
    s.target_object(target);
    (s, target)
}
fn copies(s: &Script) -> Vec<ObjectId> {
    s.st.zones
        .battlefield
        .iter()
        .copied()
        .filter(|&o| s.st.object(o).is_token)
        .collect()
}
fn choose(s: &mut Script, n: u32) -> ObjectId {
    let ChoiceKind::ChooseLore { object } = s.kind() else {
        panic!("expected lore choice, got {:?}", s.kind())
    };
    assert_eq!(s.who(), A);
    assert_eq!(s.decision().prim, Primitive::PickNumber { min: 0, max: 3 });
    assert_eq!(s.st.object(object).counters_of(CounterKind::LORE), 1);
    assert!(chars(&s.st, object).has(Keyword::Haste));
    let prompt = harness::text::decision_prompt(&player_view(&s.st, A), s.decision());
    assert!(
        prompt.contains("lore counters") && prompt.contains(&format!("#{}", object.0)),
        "{prompt}"
    );
    s.respond(Response::Number(n));
    object
}
fn chapters(s: &mut Script, n: usize) {
    if s.kind() == ChoiceKind::OrderTriggers {
        s.respond(Response::Order((0..s.options().len()).collect()));
    }
    assert_eq!(s.st.stack.len(), n);
    for _ in 0..n {
        s.pass_all();
    }
    assert_eq!(s.st.player(A).life, 40 + n as i32);
}
#[test]
fn choose_after_intrinsic_lore_before_chapter_triggers_stack() {
    for n in 0..=3 {
        let (mut s, target) = chapter(false, true);
        s.pass_all();
        s.st = load_json(&save_json(&s.st)).unwrap();
        let id = choose(&mut s, n);
        assert_eq!(s.st.object(id).counters_of(CounterKind::LORE), 1 + n);
        assert_eq!(s.st.object(target).counters_of(CounterKind::LORE), 2);
        chapters(&mut s, 1 + n as usize);
        assert_eq!(s.st.still_there(id), n < 3);
        s.pass_all();
        assert_eq!(s.st.turn.step, Step::End);
        s.pass_all();
        assert!(!s.st.still_there(id));
        assert_eq!(
            s.count(|e| matches!(e, Event::Sacrificed { player: A, .. })),
            1
        );
    }
}
#[test]
fn a_replacement_can_make_more_than_one_copy_with_separate_choices() {
    let (mut s, _) = chapter(true, true);
    s.pass_all();
    let first = choose(&mut s, 1);
    s.st = load_json(&save_json(&s.st)).unwrap();
    let second = choose(&mut s, 2);
    assert_ne!(first, second);
    assert_eq!(s.st.object(first).counters_of(CounterKind::LORE), 2);
    assert_eq!(s.st.object(second).counters_of(CounterKind::LORE), 3);
    chapters(&mut s, 5);
    assert_eq!(copies(&s).len(), 2);
    s.pass_all().pass_all();
    assert!(copies(&s).is_empty());
    assert_eq!(
        s.count(|e| matches!(e, Event::Sacrificed { player: A, .. })),
        2
    );
}
#[test]
fn non_sagas_are_still_hasty_and_sacrificed_while_a_lost_target_creates_nothing() {
    let (mut s, _) = chapter(false, false);
    s.pass_all();
    assert_eq!(s.kind(), ChoiceKind::Priority);
    let copy = copies(&s)[0];
    assert_eq!(s.st.object(copy).counters_of(CounterKind::LORE), 0);
    assert!(chars(&s.st, copy).has(Keyword::Haste));
    s.pass_all().pass_all();
    assert!(!s.st.still_there(copy));
    let (mut s, target) = chapter(false, true);
    s.pass()
        .cast("Test Swift Echo")
        .target_object(target)
        .pay()
        .pass_all()
        .pass_all();
    assert!(copies(&s).is_empty());
    s.pass_all();
    assert!(s.st.stack.is_empty());
}
#[test]
fn reject_other_records_and_incomplete_links() {
    for bad in [
        HOST.replace("RememberTokens$ True", "RememberTokens$ False"),
        HOST.replace("Remembered.Saga", "Remembered.Creature"),
        HOST.replace("UpTo$ True", "UpTo$ False"),
        HOST.replace("CounterNum$ 3", "CounterNum$ 0"),
        HOST.replace("CounterType$ LORE", "CounterType$ P1P1"),
        HOST.replace("ClearRemembered$ True", "ClearRemembered$ False"),
        HOST.replace("YourSacrifice", "YourUnknown"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
