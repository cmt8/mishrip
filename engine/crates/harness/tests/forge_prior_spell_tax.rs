//! D-1435. See docs/rules-notes/d1435-prior-spell-tax.md.
use card_model::describe::rules_text;
use engine_core::{GameConfig, PlayerId, testing::Scenario, turn::Step, zones::Zone::*};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const TAX: &str = "Name:Test Violet Haze\nManaCost:0\nTypes:Enchantment\n\
S:Mode$ RaiseCost | Activator$ Player | Type$ Spell | Amount$ N | Relative$ True | Description$ Text.\n\
SVar:N:Count$ThisTurnCast_Card.YouCtrl\nOracle:Text.";
const ONE: &str = "Name:Test Violet Sip\nManaCost:0\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";
const NO: &str = "Name:Test Violet Stop\nManaCost:0\nTypes:Instant\nA:SP$ Counter | ValidTgts$ Card | TargetType$ Spell | SpellDescription$ Text.\nOracle:Text.";
const COPY: &str = "Name:Test Violet Copy\nManaCost:0\nTypes:Artifact\nA:AB$ CopySpellAbility | Cost$ T | TargetType$ Spell | ValidTgts$ Instant.YouCtrl | SpellDescription$ Text.\nOracle:Copy target instant spell you control.";
fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(&[TAX, ONE, NO, COPY], &[]),
        1435,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 10);
        sc.cards(p, Hand, &["Test Violet Sip"; 3]);
    }
    sc
}
#[test]
fn count_prior_casts_by_this_player_even_before_the_source_arrived() {
    let mut sc = scene();
    sc.cards(A, Battlefield, &["Forest"; 2]);
    let haze = sc.card(A, Hand, "Test Violet Haze");
    sc.card(B, Hand, "Test Violet Stop");
    let mut s = Script::new(sc.build());
    assert!(
        rules_text(s.st.card_def(haze))
            .join(" ")
            .contains("other spell")
    );
    s.cast("Test Violet Sip").pass();
    let spell = s.st.stack[0].id;
    s.cast("Test Violet Stop").target_object(spell).pass_all();
    s.cast("Test Violet Haze").pass_all();
    s.pass();
    assert!(!s.can_cast("Test Violet Sip"), "B has cast one spell");
    s.pass();
    assert!(s.can_cast("Test Violet Sip"));
    s.cast("Test Violet Sip");
    let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut replay] {
        g.pay();
        assert_eq!(g.st.object(g.st.stack[0].id).spent_to_cast.total(), 2);
        g.pass_all();
        assert!(!g.can_cast("Test Violet Sip"));
    }
    assert_eq!(s.st.state_hash(), replay.st.state_hash());
}
#[test]
fn copies_are_not_cast_and_each_tax_counts_independently() {
    for n in [1, 2] {
        let mut sc = scene();
        sc.cards(A, Battlefield, &["Test Violet Copy", "Forest"]);
        sc.cards(B, Battlefield, &vec!["Test Violet Haze"; n]);
        let mut s = Script::new(sc.build());
        s.cast("Test Violet Sip");
        let spell = s.st.stack[0].id;
        s.activate("Test Violet Copy")
            .target_object(spell)
            .pass_all()
            .pass_all()
            .pass_all();
        assert_eq!(s.st.player(A).life, 22);
        assert_eq!(s.can_cast("Test Violet Sip"), n == 1);
        s.pass();
        assert!(s.can_cast("Test Violet Sip"), "B has not cast a spell");
    }
}
#[test]
fn reject_other_cast_counts_and_scopes() {
    for bad in [
        TAX.replace("Card.YouCtrl", "Card.OppCtrl"),
        TAX.replace("Activator$ Player", "Activator$ Opponent"),
        TAX.replace("Relative$ True", "Relative$ False"),
        TAX.replace("Type$ Spell", "Type$ Spell | ValidCard$ Artifact"),
        TAX.replace("Amount$ N | ", ""),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
