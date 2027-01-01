//! CR 602.2b, 118.11. The source can be a cost even when it does not die.
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId,
    testing::Scenario,
    turn::Step,
    zones::Zone::{Battlefield, Command, Hand, Library},
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Twilight Crier";
const CRIER:&str="Name:Test Twilight Crier
ManaCost:0
Types:Legendary Creature Bird
PT:2/1
K:Ascend
A:AB$ AddTurn | Cost$ G T PutCardToLibFromBattlefield<1/-1/CARDNAME> | Activation$ Blessing | NumTurns$ 1 | SpellDescription$ Text.
Oracle:Text.";
const BELL:&str="Name:Test Twilight Bell
ManaCost:0
Types:Artifact
A:AB$ Mana | Cost$ Sac<1/CARDNAME> | Produced$ G | SpellDescription$ Text.
A:AB$ GainLife | Cost$ G PutCardToLibFromBattlefield<1/-1/NICKNAME> | LifeAmount$ 3 | SpellDescription$ Text.
Oracle:Text.";
const TAKE: &str = "Name:Test Twilight Borrow\nManaCost:0\nTypes:Instant\nA:SP$ GainControl | ValidTgts$ Artifact | SpellDescription$ Text.\nOracle:Text.";
const STOP: &str = "Name:Test Twilight Stop\nManaCost:0\nTypes:Instant\nA:SP$ Counter | TargetType$ Activated,Triggered | ValidTgts$ Card,Emblem | SpellDescription$ Text.\nOracle:Text.";

fn setup(n: usize) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[CRIER, BELL, TAKE, STOP], &[]),
        1748,
    );
    for p in [A, B] {
        sc.library(p, "Island", 6);
    }
    sc.turn(A, Step::PrecombatMain);
    sc.cards(A, Battlefield, &vec!["Forest"; n]);
    sc
}
fn available(s: &Script, id: ObjectId) -> bool {
    s.has(|_, o| matches!(o,OptionDesc::ActivateAbility{source,..} if *source==id))
}
#[test]
fn cr_602_2b_must_have_the_blessing_and_be_able_to_tap_before_paying() {
    for (n, sick, can_activate) in [(8, false, false), (9, true, false), (9, false, true)] {
        let mut sc = setup(n);
        let id = sc.card(A, Battlefield, NAME);
        if sick {
            sc.sick(id);
        }
        let s = Script::new(sc.build());
        assert_eq!(available(&s, id), can_activate);
        let text = card_model::describe::rules_text(s.st.card_def(id)).join(" ");
        assert!(
            text.contains("Put this creature on the bottom of its owner's library")
                && text.contains("city's blessing"),
            "{text}"
        );
    }
}
#[test]
fn cr_113_7a_cost_paid_before_responses_and_not_refunded() {
    for counter in [false, true] {
        let mut sc = setup(9);
        sc.card(A, Battlefield, NAME);
        sc.card(A, Hand, "Test Twilight Stop");
        let mut s = Script::new(sc.build());
        s.activate(NAME).pay();
        assert_eq!(s.kind(), ChoiceKind::Priority);
        assert!(s.st.player(A).citys_blessing);
        assert_eq!(s.st.zones.battlefield.len(), 9);
        let paid = s.st.zones.libraries[0][0];
        assert_eq!(s.find(A, Library, NAME), Some(paid));
        let mut s = Script::new(load_json(&save_json(&s.st)).unwrap());
        if counter {
            let id = s.st.stack.last().unwrap().id;
            s.cast("Test Twilight Stop").target_object(id);
        }
        s.pass_all();
        assert_eq!(s.st.turn.extra_turns.len(), usize::from(!counter));
        assert_eq!(s.st.zones.libraries[0][0], paid);
    }
}
#[test]
fn cr_903_9b_redirecting_the_move_does_not_undo_payment() {
    let mut sc = setup(9);
    sc.commander(A, Battlefield, NAME);
    let mut s = Script::new(sc.build());
    s.activate(NAME).pay();
    assert_eq!(s.kind(), ChoiceKind::ChooseReplacement);
    s.pick("redirect", |_, o| *o == OptionDesc::Accept)
        .pass_all();
    assert!(s.find(A, Command, NAME).is_some());
    assert_eq!(s.st.turn.extra_turns[0].player, A);
}
#[test]
fn cr_400_3_a_borrowed_source_goes_to_its_owner_and_cannot_fund_its_own_payment() {
    let name = "Test Twilight Bell";
    for lands in 0..=1 {
        let mut sc = setup(lands);
        sc.card(A, Hand, "Test Twilight Borrow");
        let id = sc.card(B, Battlefield, name);
        let mut s = Script::new(sc.build());
        s.cast("Test Twilight Borrow").target(name).pass_all();
        assert_eq!(available(&s, id), lands == 1);
        if lands == 1 {
            let before = s.st.player(A).life;
            s.activate(name).pay().pass_all();
            assert_eq!(s.find(B, Library, name), Some(s.st.zones.libraries[1][0]));
            assert_eq!(s.st.player(A).life, before + 3);
        }
    }
}
#[test]
fn require_exact_single_source_bottom_move() {
    for bad in [
        "1/0/CARDNAME",
        "2/-1/CARDNAME",
        "1/-1/Creature",
        "1/-1/CARDNAME/extra",
        "1/-1/CARDNAME> Sac<1/CARDNAME",
        "1/-1/CARDNAME> PutCardToLibFromBattlefield<1/-1/CARDNAME",
    ] {
        let script = CRIER.replace("1/-1/CARDNAME", bad);
        assert!(!forge_test_blockers(&script).is_empty(), "{script}");
    }
}
