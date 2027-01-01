//! D-551. See docs/rules-notes/d551-temporary-annihilator.md.
use card_model::{Keyword, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, Primitive, Response, layers::chars,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Borrower";
const THIEF:&str="Name:Test Borrower
ManaCost:0
Types:Creature Bird
PT:1/1
T:Mode$ SpellCast | ValidCard$ Card.Self | Execute$ Take | TriggerDescription$ Text.
SVar:Take:DB$ GainControl | ValidTgts$ Creature | LoseControl$ EOT | Untap$ True | AddKWs$ Haste & Trample & Annihilator:2 | SubAbility$ Grow
SVar:Grow:DB$ Animate | Defined$ Targeted | Power$ 5 | Toughness$ 6
Oracle:When you cast this spell, gain control of target creature until end of turn. Untap that creature. Until end of turn, it has base power and toughness 5/6 and gains trample, annihilator 2, and haste.";
const BEAR: &str = "Name:Test Bear\nManaCost:1\nTypes:Creature Bear\nPT:2/2\nOracle:";
#[test]
fn cr_613_1_control_keyword_and_base_values_on_the_same_target() {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[THIEF, BEAR], &[]),
        551,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    sc.turn(A, Step::PrecombatMain);
    let hand = sc.card(A, Hand, NAME);
    let attacker = sc.card(B, Battlefield, "Test Bear");
    sc.tapped(attacker);
    sc.cards(B, Battlefield, &["Forest"; 3]);
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(hand)).join(" ");
    assert!(
        text.contains("Annihilator 2") && text.contains("5/6"),
        "{text}"
    );
    s.cast(NAME)
        .pay()
        .target_object(attacker)
        .pass_all()
        .pass_all();
    let c = chars(&s.st, attacker);
    assert_eq!((c.controller, c.power, c.toughness), (A, Some(5), Some(6)));
    assert!(c.keywords.contains(&Keyword::Haste) && c.keywords.contains(&Keyword::Trample));
    assert!(!s.st.object(attacker).tapped);
    let mut loaded = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut loaded] {
        g.pass_all().pass_all().pick("attack", |_, o| {
            *o == OptionDesc::Attack {
                attacker,
                defender: B,
            }
        });
        assert_eq!(g.st.stack.last().unwrap().controller, A);
        g.pass_all();
        assert_eq!((g.who(), g.kind()), (B, ChoiceKind::Sacrifice));
        assert_eq!(g.decision().prim, Primitive::PickN { min: 2, max: 2 });
        g.respond(Response::Pick(vec![0, 1])).keep_graveyard_order();
        for _ in 0..15 {
            if g.st.turn.active == B {
                break;
            }
            g.pass_all();
        }
        let c = chars(&g.st, attacker);
        assert_eq!((c.controller, c.power, c.toughness), (B, Some(2), Some(2)));
        assert!(c.keywords.is_empty() && c.abilities.is_empty());
    }
    assert_eq!(s.st.state_hash(), loaded.st.state_hash());
}
#[test]
fn unknown_grants_counts_and_set_wide_changes_do_not_compile() {
    for bad in [
        THIEF.replace("Annihilator:2", "Annihilator:X"),
        THIEF.replace("Annihilator:2", "Annihilator:0"),
        THIEF.replace("ValidTgts$ Creature", "AllValid$ Creature"),
        THIEF.replace("Annihilator:2", "Unknown"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
