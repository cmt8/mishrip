//! D-1230. Specific symbols, flexible payments and nested activation costs.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, Primitive, Response,
    mana::ManaType::{self, Blue, Colorless, Green, White},
    step,
    testing::Scenario,
    turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const P: PlayerId = PlayerId(0);
const Q: PlayerId = PlayerId(1);
const ROCK: &str = "Test Rune Rock";
const BEAR: &str = "Test Rune Bear";
const SIEVE: &str = "Test Rune Sieve";
const GLASS: &str = "Test Rune Glass";
const SOURCE: &str = "Name:Test Rune Rock\nManaCost:2\nTypes:Artifact\nA:AB$ Mana | Cost$ T | Produced$ W U | RestrictValid$ CantPayGenericCosts | SpellDescription$ Text.\nOracle:Text.";
const CONVERT: &str = "Name:Test Rune Glass\nManaCost:2\nTypes:Artifact\nS:Mode$ ManaConvert | ValidPlayer$ You | ManaConversion$ AnyType->AnyColor | Description$ Text.\nOracle:You may spend mana as though it were mana of any color.";
const FILTER: &str = "Name:Test Rune Sieve\nManaCost:2\nTypes:Artifact\nA:AB$ Mana | Cost$ U T | Produced$ G G | SpellDescription$ Text.\nOracle:Text.";
const ABILITY: &str = "Name:Test Rune Switch\nManaCost:2\nTypes:Artifact\nA:AB$ GainLife | Cost$ U T | LifeAmount$ 2 | SpellDescription$ Text.\nOracle:Text.";
fn setup(spell: &str, units: &str, permanents: &[&str], filter: &str) -> Script {
    let bear = format!("Name:{BEAR}\nManaCost:{spell}\nTypes:Creature Bear\nPT:2/2\nOracle:");
    let rock = SOURCE.replace("Produced$ W U", &format!("Produced$ {units}"));
    let filter = FILTER.replace("Cost$ U T", &format!("Cost$ {filter} T"));
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[&bear, &rock, &filter, CONVERT, ABILITY], &[]),
        1230,
    );
    for p in [P, Q] {
        sc.library(p, "Forest", 8);
    }
    sc.turn(P, Step::PrecombatMain);
    sc.card(P, Hand, BEAR);
    sc.card(P, Battlefield, ROCK);
    sc.cards(P, Battlefield, permanents);
    Script::new(sc.build())
}
fn can_tap(s: &Script, name: &str) -> bool {
    s.has(|g, o| matches!(o,OptionDesc::TapForMana{source,..} if g.name(*source)==name))
}
fn payments(s: &Script) -> Vec<Vec<ManaType>> {
    s.events
        .iter()
        .filter_map(|e| match e {
            Event::ManaPaid {
                player: P, mana, ..
            } => Some(mana.clone()),
            _ => None,
        })
        .collect()
}
fn restricted(s: &Script, t: ManaType) -> u32 {
    s.st.player(P)
        .restricted_mana
        .iter()
        .filter(|r| r.mana == t)
        .map(|r| r.amount)
        .sum()
}
#[test]
fn five_distinct_symbols_before_or_after_floating() {
    for floated in [false, true] {
        let mut s = setup("W U B R G", "W U B R G", &[], "U");
        let text = rules_text(s.st.card_def(s.find(P, Battlefield, ROCK).unwrap())).join(" ");
        assert!(text.contains("generic costs"), "{text}");
        if floated {
            s.tap(ROCK, White);
        }
        assert!(s.can_cast(BEAR));
        s.cast(BEAR).pay().pass_all();
        assert!(s.find(P, Battlefield, BEAR).is_some());
        assert_eq!(payments(&s)[0].len(), 5);
        assert!(s.st.player(P).restricted_mana.is_empty());
    }
}
#[test]
fn generic_and_x_are_not_colorless_symbols() {
    for cost in ["1", "1 U", "1 WU", "C"] {
        let mut s = setup(cost, "W U", &[], "U");
        assert!(!s.can_cast(BEAR), "{cost}");
        s.tap(ROCK, White);
        assert!(!s.can_cast(BEAR), "{cost}");
    }
    let mut s = setup("C", "C", &[], "U");
    s.cast(BEAR).pay().pass_all();
    assert_eq!(payments(&s), [vec![Colorless]]);
    let mut s = setup("X U", "W U", &["Forest"], "U");
    s.cast(BEAR);
    assert_eq!(s.kind(), ChoiceKind::ChooseX);
    assert_eq!(s.decision().prim, Primitive::PickNumber { min: 0, max: 1 });
    s.respond(Response::Number(1)).pay().pass_all();
    assert_eq!(restricted(&s, White), 1);
    assert_eq!(restricted(&s, Blue), 0);
}
#[test]
fn keep_an_ordinary_unit_for_generic_even_of_the_same_type() {
    let mut s = setup("1 W", "W W", &["Plains"], "U");
    s.cast(BEAR).tap(ROCK, White);
    assert_eq!(s.kind(), ChoiceKind::PayMana);
    s.tap("Plains", White).pass_all();
    assert_eq!(payments(&s), [vec![White, White]]);
    assert_eq!(restricted(&s, White), 1);
}
#[test]
fn ordinary_activated_costs_can_use_a_matching_symbol() {
    let mut s = setup("1", "W U", &["Test Rune Switch"], "U");
    s.activate("Test Rune Switch").pay().pass_all();
    assert_eq!(s.st.player(P).life, 42);
    assert_eq!(restricted(&s, White), 1);
    assert!(!s.can_cast(BEAR));
}
#[test]
fn a_filter_can_take_a_specific_unit_but_not_an_excess_one_for_generic() {
    for floated in [false, true] {
        let mut s = setup("G G", "W U", &[SIEVE], "1");
        if floated {
            s.tap(ROCK, White);
        }
        assert!(!s.can_cast(BEAR));
        assert!(!can_tap(&s, SIEVE));
        let mut s = setup("G G", "W U", &[SIEVE], "U");
        if floated {
            s.tap(ROCK, White);
        }
        assert!(s.can_cast(BEAR));
        s.cast(BEAR).pay().pass_all();
        assert_eq!(restricted(&s, White), 1);
        assert_eq!(payments(&s), [vec![Blue], vec![Green, Green]]);
    }
}
#[test]
fn mixed_filter_requires_an_ordinary_unit_too() {
    let mut s = setup("G G", "U U", &[SIEVE, "Island"], "1 U");
    s.tap(ROCK, Blue);
    assert!(!can_tap(&s, SIEVE));
    assert!(s.can_cast(BEAR));
    s.cast(BEAR)
        .tap("Island", Blue)
        .tap(SIEVE, Green)
        .pass_all();
    assert_eq!(restricted(&s, Blue), 1);
    assert_eq!(payments(&s), [vec![Blue, Blue], vec![Green, Green]]);
}
#[test]
fn spending_as_other_colors_preserves_the_generic_floor_and_actual_payment() {
    let s = setup("1 R", "W U", &[GLASS], "U");
    assert!(!s.can_cast(BEAR));
    let mut s = setup("1 R R", "W U", &[GLASS, "Forest"], "U");
    s.cast(BEAR).pay().pass_all();
    assert_eq!(payments(&s), [vec![White, Blue, Green]]);
    assert!(s.st.player(P).restricted_mana.is_empty());
    let mut s = setup("1 R", "W U", &[GLASS, "Forest"], "U");
    s.cast(BEAR).pay();
    assert_eq!(s.kind(), ChoiceKind::SpendMana { mana: White });
    assert!(s.options().contains(&OptionDesc::KeepMana));
    let hash = s.st.state_hash();
    assert!(step(&mut s.st, Response::Allocate(vec![1, 1])).is_err());
    assert_eq!(hash, s.st.state_hash());
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    let mark = s.events.len();
    for g in [&mut s, &mut saved] {
        g.respond(Response::Allocate(vec![0, 1])).pass_all();
        assert_eq!(restricted(g, White), 1);
        assert_eq!(restricted(g, Blue), 0);
        assert_eq!(payments(g), [vec![Blue, Green]]);
    }
    assert_eq!(&s.events[mark..], saved.events);
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
#[test]
fn reject_unknown_unions_and_unmodeled_yields() {
    for bad in [
        SOURCE.replace("CantPayGenericCosts", "CantPayGenericCosts,Spell.Card"),
        SOURCE.replace("CantPayGenericCosts", "CostContainsX,CantPayGenericCosts"),
        SOURCE.replace("Cost$ T", "Cost$ 1 T"),
        SOURCE.replace("Produced$ W U", "Produced$ Any"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
#[test]
fn hybrid_choices_have_to_fit_all_specific_slots() {
    let mut s = setup("WU WU", "W U", &[], "U");
    s.cast(BEAR).pay().pass_all();
    assert_eq!(payments(&s), [vec![White, Blue]]);
}
#[test]
fn flexible_activation_preserves_the_symbol_cost_and_generic_floor() {
    let mut s = setup("G G", "U U", &[SIEVE, GLASS, "Island"], "1 R");
    s.tap(ROCK, Blue);
    assert!(
        !can_tap(&s, SIEVE),
        "the second restricted unit cannot pay the generic symbol"
    );
    s.tap("Island", Blue);
    assert!(can_tap(&s, SIEVE));
    s.tap(SIEVE, Green);
    assert_eq!(restricted(&s, Blue), 1);
    assert_eq!(payments(&s), [vec![Blue, Blue]]);
}
#[test]
fn nested_ability_preserves_plain_mana_for_the_outer_cost() {
    let mut s = setup("1 G G", "U", &[SIEVE, "Island"], "U");
    s.tap(ROCK, Blue).tap("Island", Blue);
    s.cast(BEAR).tap(SIEVE, Green).pass_all();
    assert_eq!(restricted(&s, Blue), 0);
    assert_eq!(payments(&s), [vec![Blue], vec![Blue, Green, Green]]);
}
