//! D-553. See docs/rules-notes/d553-opponent-actions.md.
use card_model::{Keyword, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, Response, layers::chars, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const NAME: &str = "Test Press Gang";
const GANG:&str="Name:Test Press Gang
ManaCost:0
Types:Creature Mercenary
PT:1/1
T:Mode$ SpellCast | ValidCard$ Card.Self | Execute$ Take | TriggerDescription$ Text.
SVar:Take:DB$ GainControl | ValidTgts$ Creature.OppCtrl | TargetMin$ 0 | TargetMax$ Each | TargetsForEachPlayer$ True | LoseControl$ EOT | Untap$ True | AddKWs$ Haste & Trample & Annihilator:1
SVar:Each:PlayerCountOpponents$Amount
Oracle:When you cast this spell, for each opponent, gain control of up to one target creature that player controls until end of turn. Untap those creatures. They gain trample, haste, and annihilator 1 until end of turn.";
const UNIT: &str = "Name:Test Green Cat\nManaCost:1\nTypes:Creature Cat\nPT:1/1\nOracle:";
#[test]
fn cr_608_2b_follow_the_same_targets_after_gaining_control() {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[GANG, UNIT], &[]),
        553,
    );
    for p in [A, B, C] {
        sc.library(p, "Forest", 8);
        sc.cards(p, Battlefield, &["Forest"; 2]);
    }
    sc.turn(A, Step::PrecombatMain);
    let hand = sc.card(A, Hand, NAME);
    let b = sc.card(B, Battlefield, "Test Green Cat");
    let c = sc.card(C, Battlefield, "Test Green Cat");
    for id in [b, c] {
        sc.tapped(id);
    }
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(hand)).join(" ");
    assert!(
        text.contains("each opponent")
            && text.contains("Untap those")
            && text.contains("Annihilator 1"),
        "{text}"
    );
    s.cast(NAME)
        .pay()
        .target_object(b)
        .target_object(c)
        .pass_all()
        .pass_all();
    for id in [b, c] {
        let creature = chars(&s.st, id);
        assert_eq!(creature.controller, A);
        assert!(!s.st.object(id).tapped);
        assert!(
            creature.keywords.contains(&Keyword::Haste)
                && creature.keywords.contains(&Keyword::Trample)
        );
    }
    let mut loaded = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut loaded] {
        g.pass_all().pass_all().pick("attack", |_, o| {
            *o == OptionDesc::Attack {
                attacker: b,
                defender: C,
            }
        });
        assert_eq!(g.kind(), ChoiceKind::DeclareAttackers);
        g.respond(Response::Pick(vec![]));
        assert_eq!(g.st.stack.last().unwrap().controller, A);
        g.pass_all();
        assert_eq!((g.who(), g.kind()), (C, ChoiceKind::Sacrifice));
        g.respond(Response::Pick(vec![0]));
        for _ in 0..15 {
            if g.st.turn.active == B {
                break;
            }
            g.pass_all();
        }
        for (id, owner) in [(b, B), (c, C)] {
            let creature = chars(&g.st, id);
            assert_eq!(creature.controller, owner);
            assert!(creature.keywords.is_empty() && creature.abilities.is_empty());
        }
    }
    assert_eq!(s.st.state_hash(), loaded.st.state_hash());
}
#[test]
fn unknown_grants_and_additional_shapes_remain_blocked() {
    for bad in [
        GANG.replace("Annihilator:1", "Annihilator:X"),
        GANG.replace("Annihilator:1", "Annihilator:1 | SubAbility$ Extra"),
        GANG.replace("Creature.OppCtrl", "Creature"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
