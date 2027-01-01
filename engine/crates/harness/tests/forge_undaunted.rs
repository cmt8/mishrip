//! D-1197. Undaunted, opponents and the timing of counts.
//! Invented scripts. See docs/rules-notes/d1197-opponent-count.md.
use card_model::describe::rules_text;
use engine_core::{
    GameConfig, PlayerId,
    testing::Scenario,
    turn::Step,
    zones::Zone::{Battlefield, Hand},
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const SPELL: &str = "Name:Test Long Rally\nManaCost:2 G\nTypes:Instant\n\
    K:Undaunted\n\
    A:SP$ GainLife | Defined$ You | LifeAmount$ Count | SpellDescription$ Text.\n\
    SVar:Count:PlayerCountOpponents$Amount\nOracle:Text.";
const TAX: &str = "Name:Test Surcharge\nManaCost:1\nTypes:Artifact\n\
    S:Mode$ RaiseCost | Activator$ Opponent | Type$ Spell | Amount$ 1 | Description$ Text.\nOracle:Text.";
const BOLT: &str = "Name:Test Small Spark\nManaCost:0\nTypes:Instant\n\
    A:SP$ DealDamage | ValidTgts$ Player | NumDmg$ 1 | SpellDescription$ Text.\nOracle:Text.";

fn setup(spell: &str, lands: &[&str]) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[spell, TAX, BOLT], &[]),
        1197,
    );
    for p in [A, B, C] {
        sc.library(p, "Forest", 10);
    }
    sc.cards(A, Battlefield, lands);
    sc.card(A, Hand, "Test Long Rally");
    sc.turn(A, Step::PrecombatMain);
    sc
}

#[test]
fn generic_cost_only_after_increases_and_each_reduction() {
    let twice = SPELL.replace("K:Undaunted", "K:Undaunted\nK:Undaunted");
    let ordinary=SPELL.replace("K:Undaunted","S:Mode$ ReduceCost | ValidCard$ Card.Self | Type$ Spell | Amount$ Count | EffectZone$ All | Description$ Text.");
    for (card, lands, tax, cost) in [
        (SPELL, vec!["Forest"], false, 1),
        (SPELL, vec!["Island", "Island", "Island"], false, 0),
        (SPELL, vec!["Forest"], true, 0),
        (SPELL, vec!["Forest", "Island"], true, 2),
        (&twice, vec!["Forest"], true, 1),
        (&ordinary, vec!["Forest"], false, 1),
    ] {
        let mut sc = setup(card, &lands);
        if tax {
            sc.card(B, Battlefield, "Test Surcharge");
        }
        let mut s = Script::new(sc.build());
        let spell = s.find(A, Hand, "Test Long Rally").unwrap();
        let text = rules_text(s.st.card_def(spell)).join(" ");
        assert!(
            text.contains("{1} less to cast for each opponent"),
            "{text}"
        );
        assert_eq!(
            s.can_cast("Test Long Rally"),
            cost > 0,
            "{card} {lands:?} {tax}"
        );
        if cost > 0 {
            s.cast("Test Long Rally").pay();
            assert_eq!(s.st.object(s.st.stack[0].id).spent_to_cast.total(), cost);
            s.pass_all();
            assert_eq!(s.st.player(A).life, 42);
        }
    }
}
#[test]
fn an_opponent_leaving_changes_resolution_and_future_costs() {
    let mut sc = setup(SPELL, &["Forest", "Forest"]);
    sc.cards(A, Hand, &["Test Small Spark", "Test Long Rally"]);
    sc.life(C, 1);
    let mut s = Script::new(sc.build());
    s.cast("Test Long Rally").pay();
    s.cast("Test Small Spark").target_player(C).pass_all();
    assert!(!s.st.in_game(C));
    s.st = load_json(&save_json(&s.st)).unwrap();
    assert_eq!(s.st.object(s.st.stack[0].id).spent_to_cast.total(), 1);
    s.pass_all();
    assert_eq!(s.st.player(A).life, 41);
    assert!(!s.can_cast("Test Long Rally"));
}
#[test]
fn malformed_keyword_and_different_player_counts_are_blocked() {
    for bad in [
        SPELL.replace("Undaunted", "Undaunted:2"),
        SPELL.replace(
            "PlayerCountOpponents$Amount",
            "PlayerCountRegisteredOpponents$Amount",
        ),
        SPELL.replace(
            "PlayerCountOpponents$Amount",
            "PlayerCountOpponents$Amount.Unknown",
        ),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
