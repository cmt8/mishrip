//! D-2175. See docs/rules-notes/d2175-counter-commander-target.md.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, GameConfig, PlayerId, Response, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const TRAP: &str = "Name:Test Guard\nManaCost:0\nTypes:Instant\n\
A:SP$ Counter | ValidTgts$ Card | TargetType$ Spell | SubAbility$ Look | SpellDescription$ Text.\n\
SVar:Look:DB$ Scry | ScryNum$ 2 | ConditionCheckSVar$ Check | SubAbility$ Gift\n\
SVar:Gift:DB$ Draw | ConditionCheckSVar$ Check | ConditionSVarCompare$ GE1\n\
SVar:Check:Count$Compare Count GE1.1.0\n\
SVar:Count:TargetedByTarget$Valid Card.IsCommander+YouCtrl+inZoneBattlefield\nOracle:Text.";
const TAP: &str = "Name:Test Chill\nManaCost:0\nTypes:Instant\nA:SP$ Tap | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const PROTECT: &str = "R:Event$ Counter | ValidCard$ Card.Self | ValidSA$ Spell | Layer$ CantHappen | Description$ Text.";
const TAKE: &str = "Name:Test Borrow\nManaCost:0\nTypes:Instant\nA:SP$ GainControl | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const CAT: &str = "Name:Test Crown Cat\nManaCost:0\nTypes:Legendary Creature Cat\nPT:2/2\nOracle:";
const COUNTER: &str = "Name:Test Dismiss\nManaCost:0\nTypes:Instant\nA:SP$ Counter | ValidTgts$ Card | TargetType$ Spell | SpellDescription$ Text.\nOracle:Text.";
fn board(protected: bool) -> Scenario {
    let tap = if protected {
        TAP.replace("Oracle:", &format!("{PROTECT}\nOracle:"))
    } else {
        TAP.into()
    };
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[TRAP, &tap, TAKE, CAT, COUNTER], &[]),
        2175,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 10);
    }
    sc.card(A, Library, "Island");
    sc.card(A, Library, "Plains");
    sc.turn(A, Step::PrecombatMain);
    sc.card(A, Hand, "Test Guard");
    sc.cards(B, Hand, &["Test Chill", "Test Dismiss"]);
    sc
}
#[test]
fn cr_903_3d_use_current_control_even_when_the_commander_is_owned_by_someone_else() {
    for (owner, borrow, commander, protected, bonus) in [
        (A, false, true, false, true),
        (A, false, true, true, true),
        (A, false, false, false, false),
        (B, false, true, false, false),
        (B, true, true, false, true),
    ] {
        let mut sc = board(protected);
        let cat = if commander {
            sc.commander(owner, Battlefield, "Test Crown Cat")
        } else {
            sc.card(owner, Battlefield, "Test Crown Cat")
        };
        if borrow {
            sc.card(A, Hand, "Test Borrow");
        }
        let mut s = Script::new(sc.build());
        let text = rules_text(s.st.card_def(s.find(A, Hand, "Test Guard").unwrap())).join(" ");
        assert!(
            text.contains("targets a commander you control")
                && text.contains("scry 2, then draw a card"),
            "{text}"
        );
        s.pass()
            .cast("Test Chill")
            .target_object(cat)
            .pass()
            .cast("Test Guard")
            .target("Test Chill");
        if borrow {
            s.cast("Test Borrow").target_object(cat).pass_all();
        }
        s.pass_all();
        assert_eq!(s.kind() == ChoiceKind::ScryBottom, bonus);
        assert_eq!(s.find(B, Graveyard, "Test Chill").is_some(), !protected);
        if bonus {
            assert_eq!(s.who(), A);
            assert_eq!(s.options().len(), 2);
            let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
            for g in [&mut s, &mut saved] {
                g.respond(Response::Pick(vec![]))
                    .respond(Response::Order(vec![0, 1]));
                assert_eq!(g.st.zones.hands[A.index()].len(), 1);
            }
            assert_eq!(s.st.state_hash(), saved.st.state_hash());
        } else {
            assert!(s.st.zones.hands[A.index()].is_empty());
        }
    }
}
#[test]
fn cr_903_3d_a_commander_spell_does_not_qualify() {
    let mut sc = board(false);
    sc.commander(A, Hand, "Test Crown Cat");
    let mut s = Script::new(sc.build());
    s.cast("Test Crown Cat")
        .pass()
        .cast("Test Dismiss")
        .target("Test Crown Cat")
        .pass()
        .cast("Test Guard")
        .target("Test Dismiss")
        .pass_all();
    assert_eq!(s.kind(), ChoiceKind::Priority);
    assert!(s.st.zones.hands[A.index()].is_empty());
    s.pass_all();
    assert!(s.find(A, Battlefield, "Test Crown Cat").is_some());
}
#[test]
fn different_conditions_or_steps_remain_blocked() {
    for bad in [
        TRAP.replace("YouCtrl", "YouOwn"),
        TRAP.replace("GE1.1.0", "GE2.1.0"),
        TRAP.replace("ConditionSVarCompare$ GE1", "ConditionSVarCompare$ LT1"),
        TRAP.replace("ScryNum$ 2", "ScryNum$ X"),
        TRAP.replace("DB$ Draw", "DB$ Draw | SubAbility$ More"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
