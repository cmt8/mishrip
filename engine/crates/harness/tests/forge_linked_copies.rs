//! D-967. See docs/rules-notes/d967-linked-copies.md.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, Response, testing::Scenario, turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Lantern Archive";
const ROSE: &str = "Test Archive Rose";
const SKY: &str = "Test Archive Sky";
const CAST: &str = "Test Archive Price";
const FLASH: &str = "Test Archive Candle";
const SOURCE: &str = "Name:Test Lantern Archive\nManaCost:0\nTypes:Enchantment\n\
 T:Mode$ SpellCast | ValidCard$ Instant,Sorcery | ValidActivatingPlayer$ You | ActivatorThisTurnCast$ EQ1 | Execute$ Keep | TriggerZones$ Battlefield | OrderDuplicates$ True | TriggerDescription$ Text.\n\
 SVar:Keep:DB$ ChangeZone | DefinedPlayer$ You | Destination$ Exile | ChangeNum$ 1 | ChangeType$ Instant.YouOwn,Sorcery.YouOwn | AtRandom$ True | Origin$ Graveyard | Hidden$ True | Mandatory$ True | SubAbility$ Offer\n\
 SVar:Offer:DB$ Play | Valid$ Card.ExiledWithSource | ValidSA$ Spell | ValidZone$ Exile | Amount$ All | CopyCard$ True | Optional$ True | WithoutManaCost$ True\n\
 Oracle:Choose a page at random. Copy each card exiled with this enchantment. You may cast copies.";
const ONE: &str = "Name:Test Archive Rose\nManaCost:6 W\nTypes:Sorcery\nA:SP$ GainLife | LifeAmount$ 5 | SpellDescription$ Text.\nOracle:Text.";
const TWO: &str = "Name:Test Archive Sky\nManaCost:4 U\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 7 | SpellDescription$ Text.\nOracle:Text.";
const PRICE: &str = "Name:Test Archive Price\nManaCost:0\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";
const LIGHT: &str = "Name:Test Archive Candle\nManaCost:1\nTypes:Instant\nK:Flashback:0\nA:SP$ GainLife | LifeAmount$ 2 | SpellDescription$ Text.\nOracle:Text.";
fn base() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[SOURCE, ONE, TWO, PRICE, LIGHT], &[]),
        967,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    sc.turn(A, Step::PostcombatMain);
    sc.cards(A, Hand, &[CAST, CAST]);
    sc
}
fn next_turn(s: &mut Script) {
    for _ in 0..12 {
        if s.st.turn.active == B && s.who() == A {
            return;
        }
        s.pass();
    }
    panic!("no priority for A on B's turn");
}
fn choose(s: &mut Script, name: &str) {
    assert!(matches!(s.kind(), ChoiceKind::PlayNow { free: true, .. }));
    s.pick("cast copy",|g,o|matches!(o,OptionDesc::Card{card} if g.name(*card)==name && g.st.object(*card).spell_copy));
}
#[test]
fn cr_707_12_copies_each_link_before_the_first_cast_and_keeps_prior_cards() {
    let mut sc = base();
    let id = sc.card(A, Battlefield, NAME);
    sc.cards(A, Graveyard, &["Forest", ROSE]);
    sc.card(B, Graveyard, SKY);
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(id)).join(" ");
    assert!(
        text.contains("first")
            && text.contains("at random")
            && text.contains("copy each card")
            && text.contains("any number"),
        "{text}"
    );
    s.cast(CAST).pass_all();
    assert_eq!(s.options().len(), 1);
    choose(&mut s, ROSE);
    assert_eq!(s.st.stack.len(), 2);
    s.pass_all().pass_all();
    assert_eq!(s.st.player(A).life, 46);
    assert!(s.find(A, Exile, ROSE).is_some());
    assert!(s.find(B, Graveyard, SKY).is_some());
    assert!(s.find(A, Graveyard, "Forest").is_some());
    next_turn(&mut s);
    s.cast(CAST).pass_all();
    assert_eq!(s.options().len(), 2);
    assert_eq!(s.st.zones.exile.len(), 4);
    let mut restored = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut restored] {
        choose(g, CAST);
        choose(g, ROSE);
        assert_eq!(g.st.stack.len(), 3);
        assert_eq!(g.st.player(A).life, 46);
        g.pass_all().pass_all().pass_all();
        assert_eq!(g.st.player(A).life, 53);
        assert_eq!(g.st.zones.exile.len(), 2);
        assert!(g.st.objects.values().all(|o| !o.spell_copy));
    }
    assert_eq!(s.st.state_hash(), restored.st.state_hash());
}
#[test]
fn cr_609_3_empty_graveyard_still_copies_and_declined_copies_cease_to_exist() {
    let mut sc = base();
    sc.card(A, Battlefield, NAME);
    sc.cards(A, Graveyard, &[FLASH, ROSE]);
    let mut s = Script::new(sc.build());
    s.cast_with(FLASH).pass_all();
    assert!(matches!(s.kind(), ChoiceKind::PlayNow { .. }));
    s.respond(Response::Pick(vec![])).pass_all();
    assert!(s.st.zones.graveyards[A.index()].is_empty());
    assert!(s.st.objects.values().all(|o| !o.spell_copy));
    next_turn(&mut s);
    s.cast(CAST).pass_all();
    choose(&mut s, ROSE);
    s.pass_all().pass_all();
    assert_eq!(s.st.player(A).life, 48);
}
#[test]
fn cr_603_3b_the_controller_orders_identical_triggers_and_their_links_remain_distinct() {
    let mut sc = base();
    sc.cards(A, Battlefield, &[NAME, NAME]);
    sc.cards(A, Graveyard, &[ROSE, SKY]);
    let mut s = Script::new(sc.build());
    s.cast(CAST);
    assert_eq!(s.kind(), ChoiceKind::OrderTriggers);
    let mut restored = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut restored] {
        g.respond(Response::Order(vec![1, 0]));
        let mut seen = vec![];
        for _ in 0..2 {
            g.pass_all();
            let [OptionDesc::Card { card }] = g.options() else {
                panic!("expected one card per source")
            };
            seen.push(g.name(*card));
            g.respond(Response::Pick(vec![]));
        }
        seen.sort();
        assert_eq!(seen, [ROSE, SKY]);
        assert_eq!(g.st.zones.exile.len(), 2);
        g.pass_all();
        assert_eq!(g.st.player(A).life, 41);
    }
    assert_eq!(s.st.state_hash(), restored.st.state_hash());
}
#[test]
fn cr_603_2_first_spell_counts_before_the_source_appears() {
    let mut sc = base();
    sc.card(A, Hand, NAME);
    let mut s = Script::new(sc.build());
    s.cast(CAST).pass_all().cast(NAME).pass_all().cast(CAST);
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all();
    assert!(s.st.zones.exile.is_empty());
}
#[test]
fn reject_unlinked_or_mismatched_copy_permissions() {
    for bad in [
        SOURCE.replace("OrderDuplicates$ True", "OrderDuplicates$ False"),
        SOURCE.replace("AtRandom$ True", "AtRandom$ False"),
        SOURCE.replace("ChangeNum$ 1", "ChangeNum$ 2"),
        SOURCE.replace("Valid$ Card.ExiledWithSource", "Valid$ Card"),
        SOURCE.replace("Amount$ All", "Amount$ 1"),
        SOURCE.replace("CopyCard$ True", "CopyCard$ False"),
        SOURCE.replace("Optional$ True", "Optional$ False"),
        SOURCE.replace("WithoutManaCost$ True", "WithoutManaCost$ False"),
        SOURCE.replace("Origin$ Graveyard", "Origin$ Hand"),
        SOURCE.replace("Copy each card", "Copy a card"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
