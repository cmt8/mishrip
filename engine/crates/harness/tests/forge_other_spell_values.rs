//! D-800. CR 202.3e, 601.2i, 608.2h–i, 702.85, 707.10 (2026-11-06).
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, GameConfig, PlayerId, Response, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const WAVE: &str = "Name:Test Sum Wave\nManaCost:3\nTypes:Sorcery\n\
 A:SP$ DamageAll | NumDmg$ Total | ValidCards$ Creature.OppCtrl | SpellDescription$ Text.\n\
 SVar:Total:Count$ThisTurnCast_Card.YouCtrl+!CastSaSource$CardManaCost\nOracle:Text.";
const TWICE: &str = "Name:Test Sum Rush\nManaCost:4\nTypes:Sorcery\nK:Cascade\nK:Cascade\n\
 A:SP$ DamageAll | NumDmg$ Total | ValidCards$ Creature.OppCtrl | SpellDescription$ Text.\n\
 SVar:Total:Count$ThisTurnCast_Card.YouCtrl+!CastSaSource$CardManaCost\nOracle:Cascade, cascade";
const WALL: &str = "Name:Test Clay Wall\nManaCost:3\nTypes:Creature Wall\nPT:0/32\nOracle:";
const FEE: &str = "Name:Test Sum Fee\nManaCost:X X G\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";
const REPLY: &str = "Name:Test Sum Reply\nManaCost:2\nTypes:Instant\nA:SP$ Counter | TargetType$ Spell | ValidTgts$ Card | SpellDescription$ Text.\nOracle:Text.";
const COPY: &str = "Name:Test Sum Copy\nManaCost:1\nTypes:Instant\nA:SP$ CopySpellAbility | TargetType$ Spell | ValidTgts$ Instant,Sorcery | SpellDescription$ Text.\nOracle:Text.";
const GIFT: &str = "Name:Test Sum Gift\nManaCost:2\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 2 | SpellDescription$ Text.\nOracle:Text.";
fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[WAVE, TWICE, WALL, FEE, REPLY, COPY, GIFT], &[]),
        800,
    );
    sc.turn(A, Step::PrecombatMain);
    sc.cards(A, Battlefield, &["Forest"; 10]);
    sc.cards(B, Battlefield, &["Forest"; 2]);
    for p in [A, B] {
        sc.library(p, "Forest", 4);
    }
    sc
}

#[test]
fn cr_202_3e_a_countered_spell_still_counts_with_its_announced_x() {
    let mut sc = scene();
    let wall = sc.card(B, Battlefield, "Test Clay Wall");
    let own = sc.card(A, Battlefield, "Test Clay Wall");
    let spell = sc.card(A, Hand, "Test Sum Wave");
    sc.card(A, Hand, "Test Sum Fee");
    sc.card(B, Hand, "Test Sum Reply");
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(spell)).join(" ");
    assert!(
        text.contains("the total mana value of other spells you've cast this turn"),
        "{text}"
    );
    s.cast("Test Sum Fee")
        .x(2)
        .pay()
        .pass()
        .cast("Test Sum Reply")
        .target("Test Sum Fee")
        .pay()
        .pass_all();
    assert!(s.find(A, Graveyard, "Test Sum Fee").is_some());
    s.cast("Test Sum Wave").pay();
    s.st = load_json(&save_json(&s.st)).unwrap();
    s.pass_all();
    assert_eq!(s.st.object(own).damage_marked, 0);
    assert_eq!(s.st.object(wall).damage_marked, 5);
}

#[test]
fn cr_707_10_the_copy_counts_the_original_but_the_original_does_not_count_the_copy() {
    let mut sc = scene();
    let wall = sc.card(B, Battlefield, "Test Clay Wall");
    sc.cards(A, Hand, &["Test Sum Wave", "Test Sum Copy"]);
    let mut s = Script::new(sc.build());
    s.cast("Test Sum Wave")
        .pay()
        .cast("Test Sum Copy")
        .target("Test Sum Wave")
        .pay()
        .pass_all();
    assert_eq!(s.st.stack.len(), 2);
    s.pass_all();
    assert_eq!(s.st.object(wall).damage_marked, 4);
    s.pass_all();
    assert_eq!(s.st.object(wall).damage_marked, 5);
}

#[test]
fn cr_702_85_count_each_free_cast_and_neither_declined_offer() {
    for plays in [0, 1, 2] {
        let mut sc = scene();
        let wall = sc.card(B, Battlefield, "Test Clay Wall");
        sc.library(A, "Test Sum Gift", 2);
        sc.card(A, Hand, "Test Sum Rush");
        let mut s = Script::new(sc.build());
        s.cast("Test Sum Rush").pay();
        if s.kind() == ChoiceKind::OrderTriggers {
            s.respond(Response::Order(vec![0, 1]));
        }
        assert_eq!(s.st.stack.len(), 3);
        for i in 0..2 {
            s.pass_all();
            assert!(matches!(s.kind(), ChoiceKind::PlayNow { free: true, .. }));
            if i < plays {
                s.respond(Response::Pick(vec![0])).pass_all();
            } else {
                s.respond(Response::Pick(vec![]));
            }
        }
        s.pass_all();
        assert_eq!(s.st.object(wall).damage_marked, 2 * plays);
    }
}

#[test]
fn a_different_spell_set_or_aggregate_stays_blocked() {
    for bad in [
        WAVE.replace("YouCtrl", "OppCtrl"),
        WAVE.replace("!CastSaSource", "CastSaSource"),
        WAVE.replace("CardManaCost", "CardPower"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty());
    }
}
