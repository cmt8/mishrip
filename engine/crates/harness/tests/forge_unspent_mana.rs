//! D-502. See docs/rules-notes/d502-unspent-mana.md.
use engine_core::mana::ManaType::{Blue, Green};
use engine_core::testing::Scenario;
use engine_core::turn::Step;
use engine_core::zones::Zone::{Battlefield, Hand};
use engine_core::{ChoiceKind, Event, GameConfig, PlayerId, Response, player_view};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Grove Seal";
const SEAL: &str = "Name:Test Grove Seal\nManaCost:2\nTypes:Enchantment\n\
S:Mode$ UnspentMana | ValidPlayer$ You | ManaType$ Green | Description$ Text.\nOracle:Text.";
const SURGE: &str = "Name:Test Vine Surge\nManaCost:2\nTypes:Creature Plant\nPT:1/1\n\
S:Mode$ Continuous | AffectedDefined$ Self | AddPower$ X | AddToughness$ X | Description$ Text.\n\
SVar:X:Count$ManaPool:green\nOracle:Text.";
const DRIP: &str = "Name:Test Drip\nManaCost:1\nTypes:Artifact\nA:AB$ Mana | Cost$ T | Produced$ G | RestrictValid$ Spell.Creature | SpellDescription$ Text.\nOracle:Text.";
const EGG: &str = "Name:Test Egg\nManaCost:G\nTypes:Creature Bird\nPT:1/1\nOracle:";
const HEAL: &str = "Name:Test Gleam Balm\nManaCost:G\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";
const BANISH: &str = "Name:Test Wash\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Enchantment | SpellDescription$ Text.\nOracle:Text.";
const WELL: &str = "Name:Test Amber Well\nManaCost:2\nTypes:Artifact\n\
T:Mode$ SpellCast | ValidCard$ Card | ValidActivatingPlayer$ You | TriggerZones$ Battlefield | Execute$ Glow | TriggerDescription$ Text.\n\
SVar:Glow:DB$ Mana | Produced$ G | PersistentMana$ True\nOracle:Text.";
fn scene(seal: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(&[seal, SURGE, DRIP, EGG, HEAL, BANISH, WELL], &[]),
        502,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 10);
    }
    sc.card(A, Battlefield, NAME);
    sc.turn(A, Step::PrecombatMain);
    sc
}
fn advance(s: &mut Script, p: PlayerId, step: Step) {
    for _ in 0..80 {
        if s.st.turn.active == p && s.st.turn.step == step && s.kind() == ChoiceKind::Priority {
            return;
        }
        match s.kind() {
            ChoiceKind::Priority => s.pass_all(),
            ChoiceKind::DeclareAttackers | ChoiceKind::DeclareBlockers => {
                s.respond(Response::Pick(Vec::new()))
            }
            k => panic!("{k:?}"),
        };
    }
    panic!("missed {step:?}");
}
#[test]
fn cr_500_5_only_the_current_static_rule_applies_at_each_boundary() {
    let mut sc = scene(SEAL);
    sc.cards(A, Battlefield, &["Forest", "Island"]);
    sc.card(B, Battlefield, "Forest");
    sc.card(B, Hand, "Test Wash");
    let mut s = Script::new(sc.build());
    s.tap("Forest", Green)
        .tap("Island", Blue)
        .pass()
        .tap("Forest", Green);
    advance(&mut s, B, Step::Upkeep);
    assert_eq!(s.st.player(A).mana_pool.amounts[Green.index()], 1);
    assert_eq!(s.st.player(A).mana_pool.total(), 1);
    assert_eq!(s.st.player(B).mana_pool.total(), 0);
    assert_eq!(
        s.count(|e| matches!(e, Event::ManaEmptied { amount: 1, .. })),
        2
    );
    let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut replay] {
        g.cast("Test Wash").target(NAME).pass_all();
        assert_eq!(g.st.player(A).mana_pool.total(), 1);
        g.pass_all();
        assert_eq!(g.st.player(A).mana_pool.total(), 0);
    }
    assert_eq!(save_json(&s.st), save_json(&replay.st));
}
#[test]
fn cr_106_6_count_restricted_mana_but_keep_its_spending_rule() {
    let mut sc = scene(SEAL);
    let plant = sc.card(A, Battlefield, "Test Vine Surge");
    sc.card(A, Battlefield, "Test Drip");
    sc.cards(A, Hand, &["Test Egg", "Test Gleam Balm"]);
    let mut s = Script::new(sc.build());
    assert_eq!(engine_core::layers::chars(&s.st, plant).power, Some(1));
    s.tap("Test Drip", Green);
    assert_eq!(engine_core::layers::chars(&s.st, plant).power, Some(2));
    advance(&mut s, A, Step::PostcombatMain);
    assert_eq!(player_view(&s.st, B).players[0].carried_mana.len(), 1);
    assert!(!s.can_cast("Test Gleam Balm") && s.can_cast("Test Egg"));
    s.cast("Test Egg").pay().pass_all();
    assert_eq!(engine_core::layers::chars(&s.st, plant).power, Some(1));
}
#[test]
fn cr_514_2_retaining_all_mana_overlaps_an_individual_persistent_unit() {
    let all = SEAL.replace("ValidPlayer$ You | ManaType$ Green | ", "");
    let mut sc = scene(&all);
    let plant = sc.card(A, Battlefield, "Test Vine Surge");
    sc.cards(A, Battlefield, &["Forest", "Test Amber Well", "Forest"]);
    sc.card(A, Hand, "Test Gleam Balm");
    sc.card(B, Battlefield, "Island");
    sc.card(B, Hand, "Test Wash");
    let mut s = Script::new(sc.build());
    s.cast("Test Gleam Balm").pay().pass_all().pass_all();
    s.tap("Forest", Green).pass().tap("Island", Blue);
    advance(&mut s, B, Step::Upkeep);
    assert_eq!(s.st.player(A).mana_pool.total(), 2);
    assert_eq!(engine_core::layers::chars(&s.st, plant).power, Some(3));
    assert_eq!(s.st.player(B).mana_pool.total(), 1);
    s.cast("Test Wash").target(NAME).pass_all().pass_all();
    assert_eq!(s.st.player(A).mana_pool.total(), 0);
    assert_eq!(s.st.player(B).mana_pool.total(), 0);
    assert_eq!(engine_core::layers::chars(&s.st, plant).power, Some(1));
}
#[test]
fn reject_unhandled_types_players_and_static_conditions() {
    for bad in [
        SEAL.replace("Green", "ChosenColor"),
        SEAL.replace("ValidPlayer$ You", "ValidPlayer$ Opponent"),
        SEAL.replace("Description$", "Condition$ PlayerTurn | Description$"),
        SURGE.replace("ManaPool:green", "ManaPool:invalid"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
