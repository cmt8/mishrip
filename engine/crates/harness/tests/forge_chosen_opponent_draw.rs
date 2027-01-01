//! D-1183. See docs/rules-notes/d1183-draw-hand-difference.md.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, Event, GameConfig, OptionDesc, PlayerId,
    testing::Scenario,
    turn::Step,
    zones::Zone::{Battlefield, Hand},
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const SAGE: &str = "Name:Test Library Keeper
ManaCost:0
Types:Creature Bird
PT:1/1
T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ Pick | TriggerDescription$ Text.
SVar:Pick:DB$ ChoosePlayer | Defined$ You | Choices$ Player.Opponent | SubAbility$ Learn
SVar:Learn:DB$ Draw | NumCards$ Gap | Defined$ You | ConditionCheckSVar$ Gap | ConditionSVarCompare$ GE1
SVar:Gap:Count$ValidHand Card.ChosenCtrl/Minus.Held
SVar:Held:Count$ValidHand Card.YouOwn
Oracle:Text.";
const TRICK: &str = "Name:Test Small Favor
ManaCost:0
Types:Instant
A:SP$ Draw | NumCards$ 3 | SpellDescription$ Text.
Oracle:Text.";
const MORE: &str = "Name:Test Spare Pages
ManaCost:1
Types:Enchantment
R:Event$ Draw | ActiveZones$ Battlefield | ValidPlayer$ You | NotFirstCardInDrawStep$ True | ReplaceWith$ Double | Description$ Text.
SVar:Double:DB$ Draw | NumCards$ 2 | Defined$ You
Oracle:Text.";

fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::free_for_all(3),
        forge_test_catalog(&[SAGE, TRICK, MORE], &[]),
        1183,
    );
    for p in [A, B, C] {
        sc.library(p, "Forest", 10);
    }
    sc.card(A, Hand, "Test Library Keeper");
    sc.card(A, Hand, "Island");
    sc.card(C, Hand, "Swamp");
    sc.card(C, Hand, "Plains");
    sc.turn(A, Step::PrecombatMain);
    sc
}

fn choose(s: &mut Script, p: PlayerId) {
    assert_eq!((s.kind(), s.who()), (ChoiceKind::ChoosePlayer, A));
    assert_eq!(s.options().len(), 2);
    assert!(!s.has(|_, o| matches!(o, OptionDesc::Player { player: A })));
    s.pick(
        "opponent",
        |_, o| matches!(o,OptionDesc::Player{player} if *player==p),
    );
    assert_eq!(s.kind(), ChoiceKind::Priority);
}

#[test]
fn choose_after_responses_and_read_only_that_hand_size() {
    for (p, draws) in [(B, 2), (C, 1)] {
        let mut sc = scene();
        sc.card(B, Hand, "Test Small Favor");
        let mut s = Script::new(sc.build());
        s.cast("Test Library Keeper").pass_all();
        let host = s.find(A, Battlefield, "Test Library Keeper").unwrap();
        let text = rules_text(s.st.card_def(host)).join(" ");
        assert!(text.contains("choose an opponent. If that player has more cards in hand than you, draw cards equal to the difference"),"{text}");
        s.pass().cast("Test Small Favor").pass_all().pass_all();
        s.st = load_json(&save_json(&s.st)).unwrap();
        choose(&mut s, p);
        assert_eq!(
            s.count(|e| matches!(e, Event::Drew { player: A, .. })),
            draws
        );
        assert_eq!(s.count(|e| matches!(e, Event::Drew { player: B, .. })), 3);
        assert!(s.find(C, Hand, "Plains").is_some());
    }
}
#[test]
fn equal_or_smaller_is_eligible_and_each_draw_is_replaceable() {
    for (size, draws) in [(0, 0), (1, 0), (3, 4)] {
        let mut sc = scene();
        sc.card(A, Battlefield, "Test Spare Pages");
        for _ in 0..size {
            sc.card(B, Hand, "Mountain");
        }
        let mut s = Script::new(sc.build());
        s.cast("Test Library Keeper").pass_all().pass_all();
        choose(&mut s, B);
        assert_eq!(
            s.count(|e| matches!(e, Event::Drew { player: A, .. })),
            draws
        );
    }
}
#[test]
fn reject_other_counts_guards_and_recipients() {
    assert!(
        forge_test_blockers(SAGE).is_empty(),
        "{:?}",
        forge_test_blockers(SAGE)
    );
    for (from, to) in [
        ("ChosenCtrl", "YouOwn"),
        ("Minus.Held", "Plus.Held"),
        ("YouOwn", "OpponentCtrl"),
        ("GE1", "GE2"),
        ("ConditionCheckSVar$ Gap", "ConditionCheckSVar$ Held"),
        ("You | Condition", "ChosenPlayer | Condition"),
        ("GE1", "GE1 | Optional$ True"),
    ] {
        assert!(
            !forge_test_blockers(&SAGE.replace(from, to)).is_empty(),
            "{to}"
        );
    }
}
