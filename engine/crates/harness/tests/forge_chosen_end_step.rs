//! D-1677. See docs/rules-notes/d1677-chosen-end-step.md.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, Response, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const SOURCE:&str="Name:Test Evening Scout\nManaCost:1\nTypes:Creature Scout\nPT:1/1
T:Mode$ Phase | ValidPlayer$ You | Phase$ End of Turn | TriggerZones$ Battlefield | Execute$ Select | TriggerDescription$ Text.
SVar:Select:DB$ ChoosePlayer | Defined$ You | Choices$ Opponent | SubAbility$ Wait
SVar:Wait:DB$ DelayedTrigger | Mode$ Phase | Phase$ End of Turn | RememberObjects$ ChosenPlayer | ValidPlayer$ Player.IsTriggerRemembered | Execute$ Check | SubAbility$ Clear
SVar:Check:DB$ Branch | BranchConditionSVar$ Attacked | BranchConditionSVarCompare$ GE1 | TrueSubAbility$ Eggs | FalseSubAbility$ Study
SVar:Eggs:DB$ Token | TokenScript$ test_shell | TokenAmount$ 2
SVar:Study:DB$ Draw
SVar:Clear:DB$ Cleanup | ClearChosenPlayer$ True
SVar:Attacked:PlayerCountDefinedTriggeredPlayer$HasPropertyattackedYouTheirCurrentTurn
Oracle:Text.";
const EGG: &str = "Name:Test Shell\nManaCost:no cost\nTypes:Artifact\nOracle:";
const BEAR: &str = "Name:Test Fuzzy Claw\nManaCost:1\nTypes:Creature Bear\nPT:2/2\nOracle:";
const WALKER: &str = "Name:Test Wise Owl\nManaCost:4\nTypes:Legendary Planeswalker Ajani\nLoyalty:4\nA:AB$ Draw | Cost$ AddCounter<1/LOYALTY> | Planeswalker$ True | SpellDescription$ Text.\nOracle:Text.";
const KILL: &str = "Name:Test Dismiss\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";

fn scene(n: u8) -> (Script, ObjectId, ObjectId, ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::commander(n),
        forge_test_catalog(&[SOURCE, BEAR, WALKER, KILL], &[("test_shell", EGG)]),
        1677,
    );
    sc.turn(A, Step::PostcombatMain);
    for i in 0..n {
        sc.library(PlayerId(i), "Forest", 10);
    }
    let src = sc.card(A, Battlefield, "Test Evening Scout");
    let pw = sc.card(A, Battlefield, "Test Wise Owl");
    sc.counters(pw, CounterKind::LOYALTY, 4);
    let bear = sc.card(B, Battlefield, "Test Fuzzy Claw");
    sc.card(A, Hand, "Test Dismiss");
    (Script::new(sc.build()), src, pw, bear)
}
fn until(s: &mut Script, player: PlayerId, step: Step) {
    for _ in 0..80 {
        if s.st.turn.active == player && s.st.turn.step == step && s.kind() == ChoiceKind::Priority
        {
            return;
        }
        match s.kind() {
            ChoiceKind::Priority => s.pass_all(),
            ChoiceKind::DeclareAttackers | ChoiceKind::DeclareBlockers => {
                s.respond(Response::Pick(vec![]))
            }
            choice => panic!("unexpected {choice:?}"),
        };
    }
    panic!("expected {player:?} {step:?}");
}
fn choose(s: &mut Script, player: PlayerId) {
    assert_eq!(s.kind(), ChoiceKind::ChoosePlayer);
    assert!(!s.options().contains(&OptionDesc::Player { player: A }));
    s.pick("watch", |_, o| *o == OptionDesc::Player { player });
}
#[test]
fn cr_603_7_choose_on_resolution_skip_an_intervening_end_step_and_trigger_once() {
    let (mut s, src, _, _) = scene(3);
    let text = rules_text(s.st.card_def(src)).join(" ");
    assert!(
        text.contains("choose an opponent. At the beginning of that player's next end step")
            && text.contains("if that player attacked you this turn"),
        "{text}"
    );
    until(&mut s, A, Step::End);
    assert_eq!(s.st.stack.len(), 1);
    s.cast("Test Dismiss").target_object(src).pay().pass_all();
    assert!(s.st.delayed.is_empty());
    s.pass_all();
    let mut s = Script::new(load_json(&save_json(&s.st)).unwrap());
    choose(&mut s, C);
    assert_eq!(s.st.delayed.len(), 1);
    assert_eq!(s.st.delayed[0].facts.player, Some(C));
    until(&mut s, B, Step::End);
    assert!(s.st.stack.is_empty());
    let mut s = Script::new(load_json(&save_json(&s.st)).unwrap());
    until(&mut s, C, Step::End);
    assert!(s.st.delayed.is_empty());
    assert_eq!(s.st.stack.len(), 1);
    assert_eq!(s.st.zones.hands[A.index()].len(), 0);
    s.pass_all();
    assert_eq!(s.st.zones.hands[A.index()].len(), 1);
    until(&mut s, A, Step::End);
    until(&mut s, C, Step::End);
    assert!(s.st.stack.is_empty());
}
#[test]
fn cr_508_1_count_only_direct_declarations_even_after_the_attacker_leaves() {
    for who in [Some(A), Some(C), None] {
        let (mut s, _, walker, bear) = scene(3);
        until(&mut s, A, Step::End);
        s.pass_all();
        choose(&mut s, B);
        until(&mut s, B, Step::BeginningOfCombat);
        s.pass_all();
        s.pick("attack", |_, o| {
            *o == match who {
                Some(defender) => OptionDesc::Attack {
                    attacker: bear,
                    defender,
                },
                None => OptionDesc::AttackPlaneswalker {
                    attacker: bear,
                    planeswalker: walker,
                },
            }
        });
        s.pass()
            .pass()
            .cast("Test Dismiss")
            .target_object(bear)
            .pay()
            .pass_all();
        until(&mut s, B, Step::End);
        assert_eq!(s.st.stack.len(), 1);
        s.pass_all();
        let direct = who == Some(A);
        assert_eq!(s.st.zones.hands[A.index()].len(), usize::from(!direct));
        assert_eq!(
            s.st.zones
                .battlefield
                .iter()
                .filter(|id| s.st.object(**id).is_token && s.st.object(**id).owner == A)
                .count(),
            if direct { 2 } else { 0 }
        );
    }
}
#[test]
fn cr_608_2d_a_single_legal_opponent_needs_no_prompt() {
    let (mut s, _, _, _) = scene(2);
    until(&mut s, A, Step::End);
    s.pass_all();
    assert_eq!(s.st.delayed[0].facts.player, Some(B));
    until(&mut s, B, Step::End);
    assert_eq!(s.st.stack.len(), 1);
}
#[test]
fn refuse_inconsistent_choice_memory_and_branch_inputs() {
    for bad in [
        SOURCE.replace("Defined$ You", "Defined$ Opponent"),
        SOURCE.replace(
            "ValidPlayer$ Player.IsTriggerRemembered",
            "ValidPlayer$ Opponent",
        ),
        SOURCE.replace(
            "RememberObjects$ ChosenPlayer",
            "RememberObjects$ Remembered",
        ),
        SOURCE.replace("ClearChosenPlayer$ True", "ClearChosenPlayer$ False"),
        SOURCE.replace("attackedYouTheirCurrentTurn", "attackedYouLastTurn"),
        SOURCE.replace(
            "SVar:Wait:DB$ DelayedTrigger",
            "SVar:Wait:DB$ DelayedTrigger | ThisTurn$ True",
        ),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
