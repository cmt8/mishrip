//! D-2380. See docs/rules-notes/d2380-paid-discard-mana.md.
use card_model::{ManaType::Black, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, player_view, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Ink Scribe";
const PAGE: &str = "Test Ink Page";
const SOURCE: &str = "Name:Test Ink Scribe
ManaCost:2 B
Types:Creature Wizard
PT:1/2
A:AB$ Mana | Cost$ B T Discard<1/Card> | Produced$ B | Amount$ 3 | SpellDescription$ Text.
Oracle:Text.";
const SPELL: &str = "Name:Test Ink Page
ManaCost:B B B
Types:Sorcery
A:SP$ GainLife | LifeAmount$ 2 | SpellDescription$ Text.
Oracle:Text.";
const ASH:&str="Name:Test Ink Dust
ManaCost:1
Types:Artifact
R:Event$ Moved | Destination$ Graveyard | ValidCard$ Card.Self | ReplaceWith$ Away | Description$ Text.
SVar:Away:DB$ ChangeZone | Hidden$ True | Origin$ All | Destination$ Exile | Defined$ ReplacedCard
Oracle:Text.";
fn scene(spell: &str, swamp: bool) -> (Scenario, ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[SOURCE, spell, ASH], &[]),
        2380,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 6);
    }
    if swamp {
        sc.card(A, Battlefield, "Swamp");
    }
    let id = sc.card(A, Battlefield, NAME);
    (sc, id)
}
fn pay_discard(s: &mut Script, id: ObjectId) {
    assert_eq!(s.kind(), ChoiceKind::Discard);
    s.pick("discard", |_, o| *o == OptionDesc::Card { card: id });
}
fn available(s: &Script, id: ObjectId) -> bool {
    s.has(|_, o| matches!(o,OptionDesc::TapForMana{source,..} if *source==id))
}
#[test]
fn it_cannot_fund_itself_or_discard_the_spell_being_cast() {
    for (swamp, other, busy, sick, ok) in [
        (false, true, false, false, false),
        (true, false, false, false, false),
        (true, true, true, false, false),
        (true, true, false, true, false),
        (true, true, false, false, true),
    ] {
        let (mut sc, id) = scene(SPELL, swamp);
        if busy {
            sc.tapped(id);
        }
        if sick {
            sc.sick(id);
        }
        if other {
            sc.card(A, Hand, "Forest");
        }
        sc.card(A, Hand, PAGE);
        let s = Script::new(sc.build());
        assert_eq!(s.can_cast(PAGE), ok);
        assert!(!available(&s, id));
    }
}
#[test]
fn priority_requires_the_input_and_floats_the_full_production_without_using_the_stack() {
    let (mut sc, id) = scene(SPELL, true);
    let dust = sc.card(A, Hand, "Test Ink Dust");
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(id)).join(" ");
    assert!(
        text.contains("Discard a card") && text.contains("{B}{B}{B}"),
        "{text}"
    );
    s.tap("Swamp", Black).tap(NAME, Black);
    pay_discard(&mut s, dust);
    assert!(s.st.stack.is_empty());
    assert!(s.st.object(id).tapped);
    assert!(s.find(A, Exile, "Test Ink Dust").is_some());
    assert_eq!(s.st.player(A).mana_pool.amounts[Black.index()], 3);
}
#[test]
fn nested_activation_keeps_the_choice_private_and_replays() {
    let (mut sc, id) = scene(SPELL, true);
    sc.card(A, Hand, PAGE);
    let cost = sc.card(A, Hand, "Forest");
    sc.card(A, Hand, "Test Ink Dust");
    let mut s = Script::new(sc.build());
    s.cast(PAGE).tap("Swamp", Black).tap(NAME, Black);
    assert_eq!(s.options().len(), 2);
    assert!(player_view(&s.st, B).decision.is_none());
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        pay_discard(g, cost);
        g.pay().pass_all();
        assert!(g.st.object(id).tapped);
        assert!(g.find(A, Graveyard, "Forest").is_some());
        assert!(g.find(A, Hand, "Test Ink Dust").is_some());
        assert_eq!(g.st.player(A).life, 42);
    }
    assert_eq!(save_json(&s.st), save_json(&saved.st));
}
#[test]
fn tap_limits_output_even_with_multiple_spare_cards() {
    let (mut sc, _) = scene(&SPELL.replace("B B B", "B B B B"), true);
    sc.cards(A, Hand, &[PAGE, "Forest", "Island", "Swamp"]);
    assert!(!Script::new(sc.build()).can_cast(PAGE));
}
#[test]
fn reserve_the_only_land_for_retrace() {
    for spare in [false, true] {
        let (mut sc, _) = scene(&SPELL.replace("A:SP", "K:Retrace\nA:SP"), true);
        let spell = sc.card(A, Graveyard, PAGE);
        let land = sc.card(A, Hand, "Forest");
        let extra = spare.then(|| sc.card(A, Hand, "Test Ink Dust"));
        let mut s = Script::new(sc.build());
        assert_eq!(
            s.has(|_, o| matches!(o,OptionDesc::CastRetrace{card,..} if *card==spell)),
            spare
        );
        if let Some(extra) = extra {
            s.pick(
                "retrace",
                |_, o| matches!(o,OptionDesc::CastRetrace{card,..} if *card==spell),
            )
            .tap("Swamp", Black)
            .tap(NAME, Black);
            assert_eq!(s.options(), [OptionDesc::Card { card: extra }]);
            pay_discard(&mut s, extra);
            s.pay();
            pay_discard(&mut s, land);
            s.pass_all();
            assert_eq!(s.st.player(A).life, 42);
        }
    }
}
#[test]
fn actual_discard_can_fund_delve() {
    let (mut sc, _) = scene(
        &SPELL
            .replace("B B B", "1 B B B")
            .replace("A:SP", "K:Delve\nA:SP"),
        true,
    );
    sc.card(A, Hand, PAGE);
    let cost = sc.card(A, Hand, "Forest");
    let mut s = Script::new(sc.build());
    s.cast(PAGE).tap("Swamp", Black).tap(NAME, Black);
    pay_discard(&mut s, cost);
    s.pay();
    assert_eq!(s.kind(), ChoiceKind::Delve);
    s.pick("delve", |_, o| matches!(o, OptionDesc::Card { .. }))
        .pass_all();
    assert!(s.find(A, Exile, "Forest").is_some());
    assert_eq!(s.st.player(A).life, 42);
}
#[test]
fn reject_other_costs_and_unbounded_production() {
    for (from, to) in [
        ("1/Card", "2/Card"),
        ("1/Card", "1/Creature"),
        ("B T Discard", "B Discard"),
        ("B T Discard", "X T Discard"),
        ("B T Discard", "B T PayLife<1> Discard"),
        ("Produced$ B", "Produced$ Any"),
    ] {
        let bad = SOURCE.replace(from, to);
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
