//! D-805. CR 603.4, 608.2a–c, 608.2h (2026-11-06).
use card_model::describe::rules_text;
use engine_core::{GameConfig, PlayerId, testing::Scenario, turn::Step, zones::Zone::*};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const CASTER: &str = "Name:Test Notebook Owl\nManaCost:0\nTypes:Creature Bird\nPT:1/2\n\
 T:Mode$ SpellCast | ValidCard$ Card.Self | Execute$ Draw | CheckSVar$ Size | SVarCompare$ LT4 | TriggerDescription$ Text.\n\
 SVar:Draw:DB$ Draw | Defined$ You | NumCards$ Gap\nSVar:Size:Count$ValidHand Card.YouOwn\nSVar:Gap:Number$4/Minus.Size\nOracle:Text.";
const ENTRY: &str = "Name:Test Notebook Stand\nManaCost:0\nTypes:Artifact\n\
 T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ First | TriggerDescription$ Text.\n\
 SVar:First:DB$ Draw | SubAbility$ More\n\
 SVar:More:DB$ Draw | ConditionCheckSVar$ Size | ConditionSVarCompare$ LT4 | NumCards$ Gap\n\
 SVar:Size:Count$ValidHand Card.YouOwn\nSVar:Gap:Number$4/Minus.Size\nOracle:Text.";
const DRAW: &str = "Name:Test Notebook Note\nManaCost:0\nTypes:Instant\nA:SP$ Draw | NumCards$ 3 | SpellDescription$ Text.\nOracle:Text.";
const BLANK: &str = "Name:Test Notebook Ink\nManaCost:0\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";
fn scene(name: &str, n: usize) -> Script {
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(&[CASTER, ENTRY, DRAW, BLANK], &[]),
        805,
    );
    sc.turn(A, Step::PrecombatMain);
    sc.library(A, "Forest", 12);
    sc.library(B, "Forest", 12);
    let id = sc.card(A, Hand, name);
    sc.cards(A, Hand, &["Test Notebook Ink", "Test Notebook Note"]);
    sc.cards(A, Hand, &vec!["Island"; n - 2]);
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(id)).join(" ");
    assert!(
        text.contains("minus the number of cards in your hand"),
        "{text}"
    );
    s.cast(name);
    s
}
#[test]
fn cr_603_4_the_cast_trigger_rechecks_the_condition_and_amount() {
    for (n, respond, want) in [
        (2, None, 4),
        (3, None, 4),
        (4, None, 4),
        (5, None, 5),
        (3, Some("Test Notebook Ink"), 4),
        (3, Some("Test Notebook Note"), 5),
    ] {
        let mut s = scene("Test Notebook Owl", n);
        assert_eq!(s.st.stack.len(), 1 + usize::from(n < 4));
        if let Some(reply) = respond {
            s.cast(reply).pass_all();
        }
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        for game in [&mut s, &mut saved] {
            if n < 4 {
                game.pass_all();
            }
            assert_eq!(game.st.zones.list(Hand, A).len(), want);
            assert_eq!(game.st.stack.len(), 1);
            assert_eq!(game.st.zones.list(Hand, B).len(), 0);
        }
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
    }
}
#[test]
fn cr_608_2c_only_the_second_draw_checks_the_new_hand_size() {
    for (n, want) in [(2, 4), (3, 4), (4, 5)] {
        let mut s = scene("Test Notebook Stand", n);
        s.pass_all().pass_all();
        assert_eq!(s.st.zones.list(Hand, A).len(), want);
    }
}
#[test]
fn reject_unknown_operands_and_subsets() {
    for bad in [
        CASTER.replace("/Minus.Size", "/Minus.Other"),
        CASTER.replace("Card.YouOwn", "Land.YouOwn"),
        CASTER.replace("Card.YouOwn", "Card.OppOwn"),
        CASTER.replace("Number$4", "Number$Bound"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty());
    }
}
