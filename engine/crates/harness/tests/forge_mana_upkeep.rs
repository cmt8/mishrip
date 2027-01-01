//! D-1590. CR 702.24a, 605.1b. Add mana as the upkeep payment.
use card_model::{CounterKind, CounterName, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, Response, mana::ManaType, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Stream";
const STREAM: &str = "Name:Test Stream\nManaCost:1 U\nTypes:Enchantment\nK:Cumulative upkeep:AddMana<1/U>:Add {U}.\nOracle:Text.";
const DESTROY: &str = "Name:Test Lose Stream\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Enchantment | SpellDescription$ Text.\nOracle:Text.";
const DRAW: &str = "Name:Test Book\nManaCost:U\nTypes:Instant\nA:SP$ Draw | NumCards$ 1 | SpellDescription$ Text.\nOracle:Text.";
const DOUBLE: &str = "Name:Test Flood\nManaCost:G\nTypes:Enchantment\n\
 R:Event$ AddCounter | ActiveZones$ Battlefield | ValidCard$ Permanent.YouCtrl+inZoneBattlefield | EffectOnly$ True | ReplaceWith$ Twice | Description$ Text.\n\
 SVar:Twice:DB$ ReplaceCounter | ChooseCounter$ True | Amount$ N\nSVar:N:ReplaceCount$CounterNum/Twice\nOracle:Text.";
fn age() -> CounterKind {
    CounterKind::Named(CounterName::new("age").unwrap())
}
fn setup(stream: &str, prior: u32, double: bool) -> Script {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[stream, DESTROY, DRAW, DOUBLE], &[]),
        1590,
    );
    sc.turn(B, Step::End);
    for p in [A, B] {
        sc.library(p, "Forest", 10);
    }
    let id = sc.card(A, Battlefield, NAME);
    if prior > 0 {
        sc.counters(id, age(), prior);
    }
    if double {
        sc.card(A, Battlefield, "Test Flood");
    }
    sc.cards(A, Hand, &["Test Lose Stream", "Test Book"]);
    let mut s = Script::new(sc.build());
    s.pass_all();
    assert_eq!(s.st.turn.step, Step::Upkeep);
    assert_eq!(s.st.stack.len(), 1);
    assert_eq!(s.st.object(id).counters_of(age()), prior);
    s
}
#[test]
fn choose_once_after_replacements_then_use_mana_before_the_draw_step() {
    let mut s = setup(STREAM, 1, true);
    let source = s.find(A, Battlefield, NAME).unwrap();
    let text = rules_text(s.st.card_def(source)).join(" ");
    assert!(
        text.contains("add {U} for each age counter") && text.contains("sacrifice"),
        "{text}"
    );
    assert!(!s.can_cast("Test Book"));
    s.pass_all();
    assert!(matches!(s.kind(), ChoiceKind::ChooseOne { .. }));
    assert_eq!(s.st.object(source).counters_of(age()), 3);
    assert_eq!(s.options().len(), 2);
    assert!(matches!(&s.options()[0],OptionDesc::Instruction{text,..} if text.contains("{U}")));
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.respond(Response::Pick(vec![0]));
        assert_eq!(g.st.player(A).mana_pool.amounts[ManaType::Blue.index()], 3);
        assert!(g.st.player(B).mana_pool.is_empty());
        g.cast("Test Book").pay().pass_all();
        assert_eq!(g.st.player(A).mana_pool.total(), 2);
        g.pass_all();
        assert_eq!(g.st.turn.step, Step::Draw);
        assert!(g.st.player(A).mana_pool.is_empty());
        assert!(g.find(A, Battlefield, NAME).is_some());
        g.st.check_invariants().unwrap();
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
#[test]
fn paying_is_optional_and_never_partial() {
    for pay in [true, false] {
        let mut s = setup(
            &STREAM
                .replace("1/U", "2/C")
                .replace("Add {U}", "Add {C}{C}"),
            2,
            false,
        );
        s.pass_all();
        s.respond(Response::Pick(vec![usize::from(!pay)]));
        assert_eq!(
            s.st.player(A).mana_pool.amounts[ManaType::Colorless.index()],
            if pay { 6 } else { 0 }
        );
        assert_eq!(s.find(A, Graveyard, NAME).is_none(), pay);
    }
}
#[test]
fn removing_the_source_in_response_prevents_the_payment() {
    let mut s = setup(STREAM, 3, false);
    s.cast("Test Lose Stream")
        .target(NAME)
        .pass_all()
        .pass_all();
    assert_eq!(s.kind(), ChoiceKind::Priority);
    assert!(s.st.stack.is_empty());
    assert!(s.st.player(A).mana_pool.is_empty());
    assert!(s.find(A, Graveyard, NAME).is_some());
}
#[test]
fn block_dynamic_amounts_mixed_prices_and_unknown_types() {
    for bad in [
        "AddMana<X/U>",
        "AddMana<1/Any>",
        "AddMana<0/R>",
        "AddMana<1/U> 1",
        "AddMana<1/G/U>",
    ] {
        assert!(
            !forge_test_blockers(&STREAM.replace("AddMana<1/U>", bad)).is_empty(),
            "{bad}"
        );
    }
}
