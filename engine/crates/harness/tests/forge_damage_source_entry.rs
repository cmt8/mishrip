//! D-1169. The entry history of the permanent that dealt combat damage.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, Response, testing::Scenario, turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NINJA: &str = "Name:Test River Fox\nManaCost:2 U\nTypes:Creature Fox Ninja\nPT:3/2\nK:Ninjutsu:U\n\
 T:Mode$ DamageDone | ValidSource$ Card.Self | ValidTarget$ Player | CombatDamage$ True | Execute$ Loot | TriggerDescription$ Text.\n\
 SVar:Loot:AB$ Discard | Defined$ You | Mode$ TgtChoose | NumCards$ X | Cost$ Draw<1/You>\n\
 SVar:X:TriggeredSource$Valid Card.!ThisTurnEntered\nOracle:Ninjutsu {U}\\nWhenever Test River Fox deals combat damage to a player, you may draw a card. If you do, discard a card unless Test River Fox entered this turn.";
const RUNNER: &str = "Name:Test River Cat\nManaCost:G\nTypes:Creature Cat\nPT:1/1\nOracle:Text.";
const BREAK: &str = "Name:Test River Cut\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
fn hit(ninja: &str, entered: bool, remove: bool) -> Script {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[ninja, RUNNER, BREAK], &[]),
        1169,
    );
    sc.turn(A, Step::BeginningOfCombat);
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    sc.card(A, Battlefield, "Island");
    sc.card(A, Hand, "Plains");
    let fox = if entered {
        sc.card(A, Battlefield, "Test River Cat");
        sc.card(A, Hand, "Test River Fox")
    } else {
        sc.card(A, Battlefield, "Test River Fox")
    };
    if remove {
        sc.card(B, Hand, "Test River Cut");
    }
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(fox)).join(" ");
    assert!(text.contains("entered this turn"), "{text}");
    s.pass_all()
        .pick("attack", |_, o| {
            matches!(o, OptionDesc::Attack { defender: B, .. })
        })
        .pass_all();
    assert_eq!(s.st.turn.step, Step::DeclareBlockers);
    if entered {
        s.activate("Test River Fox")
            .pay()
            .respond(Response::Pick(vec![0]))
            .pass_all();
    }
    s.pass_all();
    assert_eq!(s.st.player(B).life, 37);
    assert_eq!(s.st.stack.len(), 1);
    if remove {
        s.pass()
            .cast("Test River Cut")
            .target("Test River Fox")
            .pass_all();
        assert!(s.find(A, Graveyard, "Test River Fox").is_some());
    }
    s.pass_all();
    assert_eq!(s.kind(), ChoiceKind::MayAbility);
    s
}
#[test]
fn optional_draw_only_discarding_for_prior_entries_even_after_removal() {
    for entered in [true, false] {
        for remove in [true, false] {
            let mut s = hit(NINJA, entered, remove);
            let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
            for g in [&mut s, &mut saved] {
                g.pick("draw", |_, o| *o == OptionDesc::Accept);
                assert!(g.find(A, Hand, "Forest").is_some());
                if !entered {
                    assert_eq!(g.kind(), ChoiceKind::Discard);
                    g.pick(
                        "discard plains",
                        |g, o| matches!(o,OptionDesc::Card{card}if g.name(*card)=="Plains"),
                    );
                    assert!(g.find(A, Graveyard, "Plains").is_some());
                } else {
                    assert!(g.find(A, Hand, "Plains").is_some());
                }
                assert!(g.st.stack.is_empty());
                assert_eq!(g.kind(), ChoiceKind::Priority);
            }
            assert_eq!(s.st.state_hash(), saved.st.state_hash());
        }
    }
}
#[test]
fn declining_bypasses_both_actions() {
    let mut s = hit(NINJA, false, false);
    s.pick("skip", |_, o| *o == OptionDesc::Decline);
    assert!(s.st.stack.is_empty());
    assert_eq!(s.st.zones.hands[A.index()].len(), 1);
    assert!(s.find(A, Hand, "Plains").is_some());
}
#[test]
fn positive_test_checks_the_same_battlefield_identity() {
    let mut s = hit(
        &NINJA
            .replace("!ThisTurnEntered", "ThisTurnEntered")
            .replace("unless", "if"),
        true,
        true,
    );
    s.pick("draw", |_, o| *o == OptionDesc::Accept);
    assert_eq!(s.kind(), ChoiceKind::Discard);
}
#[test]
fn reject_other_sources_and_extended_properties() {
    for bad in [
        NINJA.replace("Card.Self", "Creature.YouCtrl"),
        NINJA.replace("TriggeredSource", "TriggeredTarget"),
        NINJA.replace("ThisTurnEntered", "ThisTurnEnteredFrom_Graveyard"),
        NINJA.replace("ThisTurnEntered", "ThisTurnEntered+YouCtrl"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
