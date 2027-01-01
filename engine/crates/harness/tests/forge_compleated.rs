//! D-728. See docs/rules-notes/d728-compleated.md.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, player_view, testing::Scenario, turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Iron Sage";
const SAGE: &str = "Name:Test Iron Sage\nManaCost:GP GP\nTypes:Planeswalker Ajani\nLoyalty:5\nK:Compleated\nA:AB$ Draw | Cost$ AddCounter<1/LOYALTY> | Planeswalker$ True | NumCards$ 1 | SpellDescription$ Text.\nOracle:Compleated\\n[+1]: Draw a card.";
const COPY: &str = "Name:Test Iron Copy\nManaCost:0\nTypes:Instant\nA:SP$ CopySpellAbility | ValidTgts$ Permanent.YouCtrl | TargetType$ Spell | SpellDescription$ Text.\nOracle:Copy target permanent spell you control.";
const DOUBLE: &str = "Name:Test Iron Season\nManaCost:3\nTypes:Enchantment\n\
R:Event$ AddCounter | ActiveZones$ Battlefield | ValidCard$ Permanent.YouCtrl+inZoneBattlefield | EffectOnly$ True | ReplaceWith$ Twice | Description$ Text.\n\
SVar:Twice:DB$ ReplaceCounter | ChooseCounter$ True | Amount$ X\nSVar:X:ReplaceCount$CounterNum/Twice\nOracle:Text.";
fn scene(sage: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[sage, COPY, DOUBLE], &[]),
        728,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 7);
    }
    sc.card(A, Hand, NAME);
    sc.cards(A, Battlefield, &["Forest", "Forest"]);
    sc
}
fn cast(sc: Scenario, life: u32) -> Script {
    let mut s = Script::new(sc.build());
    s.cast(NAME)
        .pick(
            "choose Phyrexian payment",
            |_, o| matches!(o,OptionDesc::PhyrexianMana{choice} if choice.life==life),
        )
        .pay();
    assert_eq!(s.st.player(A).life, 40 - life as i32);
    assert_eq!(player_view(&s.st, B).stack[0].phyrexian_life, life);
    s
}
fn loyalty(s: &Script) -> u32 {
    s.st.object(s.find(A, Battlefield, NAME).unwrap())
        .counters_of(CounterKind::LOYALTY)
}
#[test]
fn apply_once_for_each_symbol_paid_with_life_and_only_to_entry() {
    for life in [0, 2, 4] {
        let s = cast(scene(SAGE), life);
        let words = rules_text(s.st.card_def(s.st.stack[0].id)).join(" ");
        assert!(
            words.contains("Compleated") && words.contains("two fewer loyalty"),
            "{words}"
        );
        let mut s = Script::new(load_json(&save_json(&s.st)).unwrap());
        s.pass_all();
        assert_eq!(loyalty(&s), 5 - life);
        s.activate(NAME).pass_all();
        assert_eq!(loyalty(&s), 6 - life);
    }
}
#[test]
fn the_controller_orders_both_replacements_after_the_printed_loyalty() {
    let mut sc = scene(SAGE);
    let season = sc.card(A, Battlefield, "Test Iron Season");
    let mut s = cast(sc, 2);
    let spell = s.st.stack[0].id;
    s.pass_all();
    assert_eq!(s.kind(), ChoiceKind::ChooseReplacement);
    assert_eq!(s.options().len(), 2);
    for (source, expected) in [(season, 8), (spell, 6)] {
        let mut g = Script::new(load_json(&save_json(&s.st)).unwrap());
        g.pick(
            "replacement",
            |_, o| matches!(o,OptionDesc::Replacement{source:id,..} if *id==source),
        );
        assert_eq!(loyalty(&g), expected);
    }
}
#[test]
fn copy_was_never_cast_and_its_controller_spent_no_life_on_it() {
    let mut sc = scene(SAGE);
    sc.card(A, Hand, "Test Iron Copy");
    let mut s = cast(sc, 4);
    let spell = s.st.stack[0].id;
    s.cast("Test Iron Copy")
        .target_object(spell)
        .pay()
        .pass_all();
    assert_eq!(s.st.stack[1].phyrexian_life, 0);
    s.pass_all().pass_all();
    let mut amounts: Vec<_> =
        s.st.zones
            .battlefield
            .iter()
            .filter_map(|id| {
                (s.name(*id) == NAME).then_some(s.st.object(*id).counters_of(CounterKind::LOYALTY))
            })
            .collect();
    amounts.sort();
    assert_eq!(amounts, [1, 5]);
}
#[test]
fn a_reduction_to_zero_causes_the_walker_to_die() {
    let mut s = cast(scene(&SAGE.replace("Loyalty:5", "Loyalty:3")), 4);
    s.pass_all();
    assert!(s.find(A, Graveyard, NAME).is_some());
    assert!(s.find(A, Battlefield, NAME).is_none());
    assert!(!forge_test_blockers(&SAGE.replace("K:Compleated", "K:Compleated:1")).is_empty());
}
