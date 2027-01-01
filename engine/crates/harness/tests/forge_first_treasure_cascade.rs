//! D-510. See docs/rules-notes/d510-first-treasure-cascade.md.
use engine_core::mana::ManaType::Green;
use engine_core::testing::Scenario;
use engine_core::turn::Step;
use engine_core::zones::Zone::{Battlefield, Hand};
use engine_core::{ChoiceKind, GameConfig, PlayerId, Response, player_view};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const HILL: &str = "Name:Test Falls\nManaCost:0\nTypes:Enchantment\n\
S:Mode$ Continuous | Affected$ Card.YouCtrl+CastSa Spell.ManaFromTreasure | AffectedZone$ Stack | CheckSVar$ X | SVarCompare$ EQ0 | AddKeyword$ Cascade | Description$ Text.\n\
SVar:X:Count$ThisTurnCast_Card.YouCtrl+CastSa Spell.ManaFromTreasure\nOracle:Text.";
const TOKEN: &str = "Name:Test Chip\nManaCost:1\nTypes:Artifact Treasure\n\
A:AB$ Mana | Cost$ T Sac<1/CARDNAME/this artifact> | Produced$ G | SpellDescription$ Text.\nOracle:Text.";
const BIRD: &str = "Name:Test Finch\nManaCost:G\nTypes:Creature Bird\nPT:1/1\nOracle:";
const PRIZE: &str = "Name:Test Coin\nManaCost:0\nTypes:Artifact\nOracle:";
fn scene(hill: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(&[hill, TOKEN, BIRD, PRIZE], &[]),
        510,
    );
    sc.library(A, "Test Coin", 5);
    sc.library(B, "Forest", 5);
    sc.cards(A, Battlefield, &["Forest", "Test Chip", "Test Chip"]);
    sc.cards(A, Hand, &["Test Finch"; 3]);
    sc.turn(A, Step::PrecombatMain);
    sc
}
#[test]
fn cr_601_2i_only_the_first_qualifying_cast() {
    let mut sc = scene(HILL);
    sc.card(A, Battlefield, "Test Falls");
    let mut s = Script::new(sc.build());
    s.cast("Test Finch").tap("Forest", Green);
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all().cast("Test Finch").tap("Test Chip", Green);
    assert_eq!(s.st.stack.len(), 2);
    assert_eq!(s.st.stack[1].facts.amount, 1);
    s.pass_all();
    assert!(matches!(s.kind(), ChoiceKind::PlayNow { free: true, .. }));
    assert!(player_view(&s.st, B).decision.is_none());
    let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut replay] {
        g.respond(Response::Pick(vec![0])).pass_all().pass_all();
        assert!(g.find(A, Battlefield, "Test Coin").is_some());
        g.cast("Test Finch").tap("Test Chip", Green);
        assert_eq!(g.st.stack.len(), 1);
    }
    assert_eq!(save_json(&s.st), save_json(&replay.st));
}
#[test]
fn cr_611_3_a_late_grant_does_not_restart_the_count() {
    let mut sc = scene(HILL);
    sc.card(A, Hand, "Test Falls");
    let mut s = Script::new(sc.build());
    s.cast("Test Finch").tap("Test Chip", Green).pass_all();
    s.cast("Test Falls").pass_all();
    s.cast("Test Finch").tap("Test Chip", Green);
    assert_eq!(s.st.stack.len(), 1);
}
#[test]
fn cr_702_85c_each_grant_applies_separately() {
    let mut sc = scene(HILL);
    sc.cards(A, Battlefield, &["Test Falls"; 2]);
    let mut s = Script::new(sc.build());
    s.cast("Test Finch").tap("Test Chip", Green);
    if s.kind() == ChoiceKind::OrderTriggers {
        s.respond(Response::Order(vec![0, 1]));
    }
    assert_eq!(s.st.stack.len(), 3);
    for _ in 0..2 {
        s.pass_all();
        assert!(matches!(s.kind(), ChoiceKind::PlayNow { free: true, .. }));
        s.respond(Response::Pick(vec![]));
    }
    assert_eq!(s.st.stack.len(), 1);
}
#[test]
fn cr_601_2g_a_permanent_sacrificed_for_mana_no_longer_grants_cascade() {
    let hill=HILL.replace("Types:Enchantment","Types:Artifact Treasure\nA:AB$ Mana | Cost$ T Sac<1/CARDNAME/this artifact> | Produced$ G | SpellDescription$ Text.");
    let mut sc = scene(&hill);
    sc.card(A, Battlefield, "Test Falls");
    let mut s = Script::new(sc.build());
    s.cast("Test Finch").tap("Test Falls", Green);
    assert_eq!(s.st.stack.len(), 1);
}
#[test]
fn reject_other_grant_histories() {
    for bad in [
        HILL.replace("EQ0", "GE1"),
        HILL.replace("AffectedZone$ Stack", "AffectedZone$ Hand"),
        HILL.replace("Card.YouCtrl+CastSa", "Card.OppCtrl+CastSa"),
        HILL.replace("ManaFromTreasure", "ManaFromCreature_3"),
        HILL.replace("ThisTurnCast", "ThisGameCast"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
