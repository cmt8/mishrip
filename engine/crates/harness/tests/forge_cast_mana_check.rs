//! D-2152. See docs/rules-notes/d2152-cast-mana-check.md.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, player_view, testing::Scenario, turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NEED: &str = "Test Pale Crown";
const LACK: &str = "Test Pale Band";
const CROWN: &str = "Name:Test Pale Crown\nManaCost:2\nTypes:Creature Giant\nPT:3/2\n\
 T:Mode$ SpellCast | ValidCard$ Card.Self | CheckSVar$ CastSA>Count$Adamant_1.Colorless.1.0 | Execute$ Create | TriggerDescription$ Text.\n\
 SVar:Create:DB$ Token | TokenAmount$ 2 | TokenScript$ test_pale_fish | TokenOwner$ You\nOracle:Text.";
const FISH: (&str, &str) = (
    "test_pale_fish",
    "Name:Test Pale Fish\nManaCost:no cost\nTypes:Creature Fish\nColors:blue\nPT:1/1\nOracle:",
);
const BAND: &str = "Name:Test Pale Band\nManaCost:2\nTypes:Creature Giant\nPT:2/4\n\
 T:Mode$ SpellCast | ValidCard$ Card.Self | CheckSVar$ CastSA>Count$Adamant_1.Colorless.0.1 | Execute$ Free | TriggerDescription$ Text.\n\
 SVar:Free:DB$ ChangeZone | Origin$ Hand | Destination$ Battlefield | ValidTgts$ Opponent | Chooser$ Targeted | ChangeType$ Creature | ChangeNum$ 1 | Optional$ True\nOracle:Text.";
const DENY: &str = "Name:Test Pale Denial\nManaCost:0\nTypes:Instant\nA:SP$ Counter | TargetType$ Spell | ValidTgts$ Card | SpellDescription$ Text.\nOracle:Text.";
const WELL: &str = "Name:Test Pale Well\nManaCost:0\nTypes:Artifact\nA:AB$ Mana | Cost$ T | Produced$ C | SpellDescription$ Text.\nOracle:Text.";
fn setup(colorless: usize) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::free_for_all(2),
        forge_test_catalog(&[CROWN, BAND, DENY, WELL], &[FISH]),
        2152,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 6);
    }
    for i in 0..2 {
        sc.card(
            A,
            Battlefield,
            if i < colorless {
                "Test Pale Well"
            } else {
                "Island"
            },
        );
    }
    sc.cards(A, Hand, &[NEED, LACK, "Test Pale Denial"]);
    sc.cards(B, Hand, &["Island", NEED, LACK]);
    sc
}
#[test]
fn cr_601_2h_use_the_actual_mana_spent_and_resolve_the_trigger_first() {
    for n in 0..=2 {
        let mut s = Script::new(setup(n).build());
        let text = rules_text(s.st.card_def(s.find(A, Hand, NEED).unwrap())).join(" ");
        assert!(
            text.contains("When you cast this spell, if colorless mana"),
            "{text}"
        );
        s.cast(NEED).pay();
        assert_eq!(s.st.stack.len(), if n == 0 { 1 } else { 2 });
        if n > 0 {
            s.pass_all();
            assert!(s.find(A, Battlefield, NEED).is_none());
        }
        let fish =
            s.st.zones
                .battlefield
                .iter()
                .filter(|id| s.name(**id) == "Test Pale Fish")
                .count();
        assert_eq!(fish, if n == 0 { 0 } else { 2 });
        s.pass_all();
        assert!(s.find(A, Battlefield, NEED).is_some());
        assert!(s.st.stack.is_empty());
    }
}
#[test]
fn cr_608_2h_payment_persists_after_the_spell_is_countered() {
    let mut s = Script::new(setup(1).build());
    s.cast(NEED)
        .pay()
        .cast("Test Pale Denial")
        .target(NEED)
        .pass_all();
    assert!(s.find(A, Graveyard, NEED).is_some());
    assert_eq!(s.st.stack.len(), 1);
    let mut t = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut t] {
        g.pass_all();
        assert!(g.st.stack.is_empty());
        assert!(g.find(A, Battlefield, "Test Pale Fish").is_some());
    }
    assert_eq!(s.st.state_hash(), t.st.state_hash());
}
#[test]
fn cr_603_4_inverse_check_precedes_the_opponent_target_and_private_decision() {
    let mut s = Script::new(setup(1).build());
    s.cast(LACK).pay();
    assert_eq!(s.kind(), ChoiceKind::Priority);
    assert_eq!(s.st.stack.len(), 1);
    for accept in [false, true] {
        let mut s = Script::new(setup(0).build());
        let text = rules_text(s.st.card_def(s.find(A, Hand, LACK).unwrap())).join(" ");
        assert!(
            text.contains("if no colorless mana") && text.contains("target opponent"),
            "{text}"
        );
        s.cast(LACK).pay().target_player(B);
        s.cast("Test Pale Denial").target(LACK).pass_all();
        assert!(s.find(A, Graveyard, LACK).is_some());
        s.pass_all();
        assert_eq!(s.who(), B);
        assert_eq!(s.kind(), ChoiceKind::MayAbility);
        assert_eq!(s.options().len(), 2);
        assert!(player_view(&s.st, A).decision.is_none());
        let mut t = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut t] {
            g.pick("answer", |_, o| {
                *o == if accept {
                    OptionDesc::Accept
                } else {
                    OptionDesc::Decline
                }
            });
            if accept {
                assert_eq!(g.kind(), ChoiceKind::ChooseCards);
                assert_eq!(g.who(), B);
                assert_eq!(g.options().len(), 2);
                assert!(player_view(&g.st, A).decision.is_none());
                g.pick(
                    "free",
                    |g, o| matches!(o,OptionDesc::Card{card} if g.name(*card)==NEED),
                );
            }
            assert_eq!(g.find(B, Battlefield, NEED).is_some(), accept);
            assert!(g.st.stack.is_empty());
            assert!(g.find(B, Battlefield, "Test Pale Fish").is_none());
        }
        assert_eq!(s.st.state_hash(), t.st.state_hash());
    }
}
#[test]
fn reject_other_thresholds_comparisons_and_subjects() {
    for bad in [
        CROWN.replace("Adamant_1", "Adamant_2"),
        CROWN.replace(".1.0", ".1.1"),
        CROWN.replace("Card.Self", "Creature.YouCtrl"),
        CROWN.replace("| Execute$", "| SVarCompare$ GE2 | Execute$"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
