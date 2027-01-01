//! D-1014. The activation can copy other abilities but cannot be copied.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, Primitive, testing::Scenario, turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const NAME: &str = "Test Coral Lens";
const LENS:&str="Name:Test Coral Lens
ManaCost:2
Types:Artifact
A:AB$ CopySpellAbility | Cost$ XMin1 X X T | CantCopy$ True | ValidTgts$ Card,Emblem | TargetType$ Activated.YouCtrl,Triggered.YouCtrl | Amount$ X | MayChooseTarget$ True | SpellDescription$ Text.
SVar:X:Count$xPaid
Oracle:Copy target ability you control X times. You may choose new targets for the copies. This ability can't be copied.";
const ECHO:&str="Name:Test Pearl Lens
ManaCost:0
Types:Artifact
A:AB$ CopySpellAbility | Cost$ T | ValidTgts$ Card,Emblem | TargetType$ Activated.YouCtrl | SpellDescription$ Text.
Oracle:Copy target activated ability you control.";
const BELL: &str = "Name:Test Brine Bell
ManaCost:2
Types:Artifact
A:AB$ GainLife | Cost$ X T | ValidTgts$ Player | LifeAmount$ X | SpellDescription$ Text.
SVar:X:Count$xPaid
Oracle:Text.";
const PAID:&str="Name:Test Gilt Bell
ManaCost:1
Types:Artifact
T:Mode$ AbilityCast | ValidActivatingPlayer$ You | ValidSA$ SpellAbility.!ManaAbility | TriggerZones$ Battlefield | Execute$ Copy | OptionalDecider$ You | TriggerDescription$ Text.
SVar:Copy:AB$ CopySpellAbility | Cost$ 2 | Defined$ TriggeredSpellAbility | MayChooseTarget$ True
Oracle:Whenever you activate an ability, if it isn't a mana ability, you may pay {2}. If you do, copy that ability. You may choose new targets for the copy.";
const COUNTER: &str = "Name:Test Strain\nManaCost:0\nTypes:Instant\nA:SP$ Counter | TargetType$ Activated | ValidTgts$ Card | SpellDescription$ Text.\nOracle:Counter target activated ability.";
fn scene(lens: &str, lands: usize) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[lens, BELL, ECHO, PAID, COUNTER], &[]),
        1014,
    );
    for p in [A, B, C] {
        sc.library(p, "Island", 8);
    }
    sc.turn(A, Step::PrecombatMain);
    sc.cards(
        A,
        Battlefield,
        &[NAME, "Test Pearl Lens", "Test Brine Bell"],
    );
    sc.cards(A, Battlefield, &vec!["Island"; lands]);
    sc.card(A, Hand, "Test Strain");
    sc
}
#[test]
fn cr_707_10_two_copies_keep_their_own_x_and_receive_separate_targets() {
    let mut s = Script::new(scene(LENS, 5).build());
    let text = rules_text(s.st.card_def(s.find(A, Battlefield, NAME).unwrap())).join(" ");
    assert!(
        text.contains("X times")
            && text.contains("can't be copied")
            && text.contains("X can't be 0"),
        "{text}"
    );
    s.activate("Test Brine Bell").x(1).target_player(B).pay();
    let original = s.st.stack[0].id;
    s.activate(NAME);
    assert_eq!(s.decision().prim, Primitive::PickNumber { min: 1, max: 2 });
    s.x(2).target_object(original).pay().pass_all();
    s.target_player(C);
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.target_player(A);
        assert_eq!(g.st.stack.len(), 3);
        assert!(g.st.stack.iter().all(|so| so.x == 1));
        g.pass_all().pass_all().pass_all();
        for p in [A, B, C] {
            assert_eq!(g.st.player(p).life, 41);
        }
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
#[test]
fn cr_101_2_a_targetable_activation_remains_uncopyable_after_its_source_leaves() {
    let text = LENS.replace("XMin1 X X T", "X X Sac<1/CARDNAME>");
    let mut s = Script::new(scene(&text, 3).build());
    s.activate("Test Brine Bell").x(1).target_player(B).pay();
    let bell = s.st.stack[0].id;
    s.activate(NAME).x(1).target_object(bell).pay();
    assert!(s.find(A, Graveyard, NAME).is_some());
    let lens = s.st.stack[1].id;
    s.activate("Test Pearl Lens")
        .target_object(lens)
        .pay()
        .pass_all();
    assert_eq!(s.st.stack.len(), 2);
    assert_eq!(s.count(|e| matches!(e, Event::CopiedOnStack { .. })), 0);
    s.pass_all().target_player(C).pass_all().pass_all();
    assert_eq!(s.count(|e| matches!(e, Event::CopiedOnStack { .. })), 1);
    assert_eq!((s.st.player(B).life, s.st.player(C).life), (41, 41));
}
#[test]
fn cr_608_2h_countering_the_activation_does_not_enable_a_paid_copy() {
    let mut sc = scene(LENS, 5);
    sc.card(A, Battlefield, "Test Gilt Bell");
    let mut s = Script::new(sc.build());
    s.activate("Test Brine Bell")
        .x(1)
        .target_player(B)
        .pay()
        .pass_all();
    s.pick("decline", |_, o| *o == OptionDesc::Decline);
    let bell = s.st.stack[0].id;
    s.activate(NAME).x(1).target_object(bell).pay();
    let lens = s.st.stack[1].id;
    s.cast("Test Strain")
        .target_object(lens)
        .pay()
        .pass_all()
        .pass_all();
    assert_eq!(s.kind(), ChoiceKind::PayUnlessCost);
    s.pick("accept", |_, o| *o == OptionDesc::Accept).pay();
    assert_eq!(s.st.stack.len(), 1);
    assert_eq!(s.count(|e| matches!(e, Event::CopiedOnStack { .. })), 0);
    s.pass_all();
    assert_eq!(s.st.player(B).life, 41);
}
#[test]
fn unsupported_copy_prohibitions_remain_blocked() {
    for bad in [
        LENS.replace("CantCopy$ True", "CantCopy$ False"),
        LENS.replace("CantCopy$ True", "CantCopy$ True | Optional$ True"),
        LENS.replace("CantCopy$ True", "CantCopy$ True | SubAbility$ More")
            .replace("Oracle:", "SVar:More:DB$ Draw | NumCards$ 1\nOracle:"),
        COUNTER.replace("Counter |", "Counter | CantCopy$ True |"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
