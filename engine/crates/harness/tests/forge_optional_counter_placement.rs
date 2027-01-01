//! D-985. See docs/rules-notes/d985-optional-counter-placement.md.
use card_model::{CounterKind as C, Keyword, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, layers::chars, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const RUNNER: &str = "Name:Test Glass Runner\nManaCost:0\nTypes:Creature Scout\nPT:2/4\n\
 T:Mode$ Attacks | ValidCard$ Creature.Self | Execute$ Mark | TriggerDescription$ Text.\n\
 SVar:Mark:DB$ PutCounter | ValidTgts$ Creature | CounterNum$ 1 | CounterType$ CHARGE | Optional$ True | SubAbility$ Grow\n\
 SVar:Grow:DB$ AnimateAll | ValidCards$ Creature.modified+YouCtrl | Power$ 5 | Toughness$ 6\n\
 Oracle:Whenever this creature attacks, you may put a charge counter on target creature. Until end of turn, each modified creature you control has base power and toughness 5/6.";
const FOX: &str = "Name:Test Glass Fox\nManaCost:0\nTypes:Creature Fox\nPT:1/1\nOracle:";
const STOP: &str = "Name:Test Glass Hush\nManaCost:0\nTypes:Artifact\n\
 S:Mode$ CantPutCounter | ValidCard$ Creature | Description$ Text.\nOracle:Text.";
const END: &str = "Name:Test Glass End\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const DUSK: &str = "Name:Test Glass Watch\nManaCost:0\nTypes:Creature Fox\nPT:1/3\n\
 T:Mode$ Phase | Phase$ End of Turn | ValidPlayer$ You | TriggerZones$ Battlefield | Execute$ Fly | TriggerDescription$ Text.\n\
 SVar:Fly:DB$ Pump | Defined$ Valid Fox.YouCtrl | KW$ Flying | Optional$ True | SubAbility$ Mark\n\
 SVar:Mark:DB$ PutCounter | Defined$ Self | CounterNum$ 1 | CounterType$ CHARGE | Optional$ True\nOracle:Text.";
fn game(step: Step) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[RUNNER, FOX, STOP, END, DUSK], &[]),
        985,
    );
    sc.turn(A, step);
    for p in [A, B] {
        sc.library(p, "Forest", 5);
    }
    sc
}
fn attack(stop: bool) -> (Script, ObjectId, ObjectId) {
    let mut sc = game(Step::BeginningOfCombat);
    let runner = sc.card(A, Battlefield, "Test Glass Runner");
    let fox = sc.card(A, Battlefield, "Test Glass Fox");
    sc.tapped(fox);
    sc.counters(runner, C::PlusOne, 1);
    if stop {
        sc.card(B, Battlefield, "Test Glass Hush");
    }
    sc.card(B, Hand, "Test Glass End");
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(runner)).join(" ");
    assert!(
        text.contains("you may put a charge counter on target creature"),
        "{text}"
    );
    s.pass_all().pick("attack", |_, o| {
        *o == OptionDesc::Attack {
            attacker: runner,
            defender: B,
        }
    });
    assert!(matches!(s.kind(), ChoiceKind::ChooseTargets { .. }));
    s.target_object(fox);
    assert_eq!(s.kind(), ChoiceKind::Priority);
    (s, runner, fox)
}
fn answer(s: &mut Script, yes: bool) {
    s.pick("answer", |_, o| {
        *o == if yes {
            OptionDesc::Accept
        } else {
            OptionDesc::Decline
        }
    });
}
#[test]
fn later_instructions_use_the_post_choice_set_of_modified_creatures() {
    for yes in [true, false] {
        let (mut s, runner, fox) = attack(false);
        s.pass_all();
        assert_eq!(s.who(), A);
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut saved] {
            answer(g, yes);
            assert_eq!(g.st.object(fox).counters_of(C::CHARGE), u32::from(yes));
            assert_eq!(chars(&g.st, fox).power, Some(if yes { 5 } else { 1 }));
            assert_eq!(chars(&g.st, runner).power, Some(6));
        }
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
    }
}
#[test]
fn a_prohibition_skips_the_question_but_an_illegal_target_stops_the_whole_trigger() {
    let (mut s, runner, fox) = attack(true);
    s.pass_all();
    assert_eq!(s.kind(), ChoiceKind::Priority);
    assert_eq!(chars(&s.st, runner).power, Some(6));
    assert!(s.st.object(fox).counters.is_empty());
    let (mut s, runner, fox) = attack(false);
    s.pass()
        .cast("Test Glass End")
        .target_object(fox)
        .pay()
        .pass_all()
        .pass_all();
    assert_eq!(chars(&s.st, runner).power, Some(3));
}
#[test]
fn independent_may_instructions_are_two_separate_choices() {
    for fly in [true, false] {
        for mark in [true, false] {
            let mut sc = game(Step::PostcombatMain);
            let watch = sc.card(A, Battlefield, "Test Glass Watch");
            let fox = sc.card(A, Battlefield, "Test Glass Fox");
            let other = sc.card(B, Battlefield, "Test Glass Fox");
            let mut s = Script::new(sc.build());
            let text = rules_text(s.st.card_def(watch)).join(" ");
            assert!(
                text.contains("you may have ") && text.contains(" gain flying until end of turn"),
                "{text}"
            );
            s.pass_all().pass_all();
            answer(&mut s, fly);
            answer(&mut s, mark);
            assert_eq!(chars(&s.st, fox).has(Keyword::Flying), fly);
            assert!(!chars(&s.st, other).has(Keyword::Flying));
            assert_eq!(s.st.object(watch).counters_of(C::CHARGE), u32::from(mark));
        }
    }
}
#[test]
fn malformed_or_multitarget_choices_are_not_local_may_instructions() {
    for bad in [
        RUNNER.replace("Optional$ True", "Optional$ False"),
        RUNNER.replace("Optional$ True", "Optional$ True | TargetMax$ 2"),
        RUNNER.replace("Optional$ True", "Optional$ True | RememberPut$ True"),
        DUSK.replace("Optional$ True", "Optional$ True | OptionQuestion$ Other"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
