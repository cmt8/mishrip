//! D-1595. CR 101.4, 202.3, 400.3 and 608.2d (2026-11-06).
//! See docs/rules-notes/d1595-opponents-return-greatest.md.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId,
    client::Seat,
    seat_view,
    testing::Scenario,
    turn::Step,
    zones::Zone::{Battlefield, Hand},
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const SAGA: &str = "Name:Test Gale\nManaCost:0\nTypes:Enchantment Creature Saga Bird\nPT:3/4\n\
 K:Chapter:3:Lift,Stall,Stall\n\
 SVar:Lift:DB$ RepeatEach | RepeatPlayers$ Player.Opponent | RepeatSubAbility$ Choose | SubAbility$ Return | SpellDescription$ Text.\n\
 SVar:Choose:DB$ ChooseCard | Defined$ Remembered | Choices$ Creature.greatestCMC_CreatureControlledByRemembered | ChoiceTitle$ Pick one. | Mandatory$ True | RememberChosen$ True\n\
 SVar:Return:DB$ ChangeZone | Origin$ Battlefield | Destination$ Hand | Defined$ Remembered | SubAbility$ End\n\
 SVar:End:DB$ Cleanup | ClearRemembered$ True\n\
 SVar:Stall:DB$ Tap | ValidTgts$ Creature | TargetMin$ 0 | TargetMax$ 1 | SubAbility$ Stun | SpellDescription$ Text.\n\
 SVar:Stun:DB$ PutCounter | Defined$ Targeted | CounterType$ STUN | CounterNum$ 1\nOracle:Text.";
const ZERO: &str = "Name:Test Tiny Bird\nManaCost:0\nTypes:Creature Bird\nPT:9/1\nOracle:";
const LARGE: &str =
    "Name:Test Ice Bird\nManaCost:3 U\nTypes:Creature Bird\nPT:2/3\nK:Hexproof\nOracle:Hexproof";
const SMALL: &str = "Name:Test Red Bird\nManaCost:R\nTypes:Creature Bird\nPT:6/1\nOracle:";
const OTHER: &str = "Name:Test Cloud\nManaCost:9\nTypes:Enchantment\nOracle:";
const STEAL: &str = "Name:Test Theft\nManaCost:0\nTypes:Instant\nA:SP$ GainControl | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[SAGA, ZERO, LARGE, SMALL, OTHER, STEAL], &[]),
        1595,
    );
    for p in [A, B, C] {
        sc.library(p, "Forest", 10);
    }
    sc.turn(A, Step::PrecombatMain);
    sc.card(A, Hand, "Test Gale");
    sc
}
#[test]
fn chapter_collects_ties_in_order_then_returns_one_per_opponent_together() {
    let mut sc = scene();
    let safe = sc.card(A, Battlefield, "Test Ice Bird");
    let tower = sc.card(B, Battlefield, "Test Cloud");
    let small = sc.card(B, Battlefield, "Test Red Bird");
    let large = sc.cards(B, Battlefield, &["Test Ice Bird", "Test Ice Bird"]);
    let tiny = sc.card(C, Battlefield, "Test Tiny Bird");
    let chosen = sc.card(C, Battlefield, "Test Red Bird");
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(s.find(A, Hand, "Test Gale").unwrap())).join(" ");
    assert!(
        text.contains("greatest mana value") && text.contains("owners' hands"),
        "{text}"
    );
    s.cast("Test Gale").pass_all().pass_all();
    assert_eq!((s.kind(), s.who()), (ChoiceKind::ChooseCards, B));
    assert_eq!(
        s.options(),
        &[
            OptionDesc::Card { card: large[0] },
            OptionDesc::Card { card: large[1] }
        ]
    );
    s.pick("second", |_, o| *o == OptionDesc::Card { card: large[1] });
    assert_eq!(s.who(), C);
    assert_eq!(s.options(), &[OptionDesc::Card { card: chosen }]);
    assert_eq!(
        seat_view(&s.st, Seat::Spectator).public_choices,
        [(B, vec![large[1]])]
    );
    assert!(s.st.still_there(large[1]));
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.pick("only", |_, o| *o == OptionDesc::Card { card: chosen });
        for id in [safe, tower, small, large[0], tiny] {
            assert!(g.st.still_there(id));
        }
        assert!(g.find(B, Hand, "Test Ice Bird").is_some());
        assert!(g.find(C, Hand, "Test Red Bird").is_some());
        assert!(seat_view(&g.st, Seat::Spectator).public_choices.is_empty());
        g.st.check_invariants().unwrap();
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
#[test]
fn an_empty_opponent_is_skipped_and_a_borrowed_zero_returns_to_the_owner() {
    let mut sc = scene();
    let old = sc.card(A, Battlefield, "Test Tiny Bird");
    sc.card(B, Battlefield, "Test Cloud");
    sc.card(C, Hand, "Test Theft");
    let mut s = Script::new(sc.build());
    s.cast("Test Gale")
        .pass()
        .pass()
        .cast("Test Theft")
        .target_object(old)
        .pass_all()
        .pass_all()
        .pass_all();
    assert_eq!(s.who(), C);
    assert_eq!(s.options(), &[OptionDesc::Card { card: old }]);
    s.pick("borrowed", |_, o| *o == OptionDesc::Card { card: old });
    assert!(s.find(A, Hand, "Test Tiny Bird").is_some());
    assert!(s.find(C, Hand, "Test Tiny Bird").is_none());
}
#[test]
fn reject_mismatched_choosers_conditions_and_returns() {
    for bad in [
        SAGA.replace("Player.Opponent", "Player"),
        SAGA.replace("Mandatory$ True", "Mandatory$ False"),
        SAGA.replace("RememberChosen$ True", "RememberChosen$ False"),
        SAGA.replace("Destination$ Hand", "Destination$ Exile"),
        SAGA.replace("ClearRemembered$ True", "ClearRemembered$ False"),
        SAGA.replace("Origin$ Battlefield", "Origin$ Battlefield | Tapped$ True"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "compiled {bad}");
    }
}
