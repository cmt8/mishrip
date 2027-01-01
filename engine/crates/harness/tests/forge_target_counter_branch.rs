//! D-2611. One targeted attacker and separate counter thresholds for eligibility and effect.
use card_model::{CounterKind, Keyword, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, Response, layers::chars, stack::Target,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const TRAINER: &str = "Name:Test Instructor\nManaCost:1\nTypes:Creature Human Warrior\nPT:1/2\n\
 T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ Grow | TriggerDescription$ Text.\n\
 SVar:Grow:DB$ PutCounter | ValidTgts$ Creature | CounterType$ P1P1\n\
 T:Mode$ AttackersDeclared | AttackingPlayer$ You | Execute$ Watch | TriggerZones$ Battlefield | TriggerDescription$ Text.\n\
 SVar:Watch:DB$ Pump | ValidTgts$ Creature.attacking+counters_GE1_P1P1 | SubAbility$ Compare\n\
 SVar:Compare:DB$ Branch | BranchConditionSVar$ Size | BranchConditionSVarCompare$ GE2 | TrueSubAbility$ Big | FalseSubAbility$ Small\n\
 SVar:Big:DB$ Pump | Defined$ Targeted | KW$ Double Strike\n\
 SVar:Small:DB$ Pump | Defined$ Targeted | KW$ First Strike\n\
 SVar:Size:Targeted$CardCounters.P1P1\nOracle:Text.";
const FOX: &str = "Name:Test Fox\nManaCost:1\nTypes:Creature Fox\nPT:1/1\nOracle:Text.";
const GROW: &str = "Name:Test Summer Training\nManaCost:0\nTypes:Instant\nA:SP$ PutCounter | ValidTgts$ Creature | CounterType$ P1P1 | CounterNum$ 1 | SpellDescription$ Text.\nOracle:Text.";
const SMALL: &str = "Name:Test Winter Training\nManaCost:0\nTypes:Instant\nA:SP$ RemoveCounter | ValidTgts$ Creature | CounterType$ P1P1 | CounterNum$ 1 | SpellDescription$ Text.\nOracle:Text.";
const RETREAT: &str = "Name:Test Leave Formation\nManaCost:0\nTypes:Instant\nA:SP$ RemoveFromCombat | ValidTgts$ Creature.attacking,Creature.blocking | SpellDescription$ Text.\nOracle:Text.";

fn scene(n: u32) -> (Script, ObjectId, ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[TRAINER, FOX, GROW, SMALL, RETREAT], &[]),
        2611,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 5);
    }
    sc.turn(A, Step::BeginningOfCombat);
    let instructor = sc.card(A, Battlefield, "Test Instructor");
    let fox = sc.card(A, Battlefield, "Test Fox");
    if n > 0 {
        sc.counters(fox, CounterKind::PlusOne, n);
    }
    let home = sc.card(A, Battlefield, "Test Fox");
    sc.counters(home, CounterKind::PlusOne, 3);
    sc.cards(
        A,
        Hand,
        &[
            "Test Winter Training",
            "Test Summer Training",
            "Test Leave Formation",
        ],
    );
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(instructor))
        .join(" ")
        .to_lowercase();
    assert!(
        text.contains("choose target attacking")
            && text.contains("if it has two or more")
            && text.contains("double strike")
            && text.contains("first strike"),
        "{text}"
    );
    s.pass_all();
    (s, fox, instructor)
}
fn declare(s: &mut Script, attacker: ObjectId) {
    s.pick("attack", |_, o| {
        *o == OptionDesc::Attack {
            attacker,
            defender: B,
        }
    });
}
fn attack(n: u32) -> (Script, ObjectId) {
    let (mut s, fox, _) = scene(n);
    s.respond(Response::Pick(vec![]));
    declare(&mut s, fox);
    s.respond(Response::Pick(vec![]));
    s.target_object(fox);
    assert_eq!(s.st.stack.len(), 1);
    (s, fox)
}
#[test]
fn compare_on_resolution_then_keep_the_grant_after_the_count_changes() {
    for (initial, before, after, first, double) in [
        (
            1,
            "Test Summer Training",
            "Test Winter Training",
            false,
            true,
        ),
        (
            2,
            "Test Winter Training",
            "Test Summer Training",
            true,
            false,
        ),
    ] {
        let (mut s, fox) = attack(initial);
        s.cast(before).target_object(fox).pass_all();
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut saved] {
            g.pass_all();
            g.cast(after).target_object(fox).pass_all();
            let c = chars(&g.st, fox);
            assert_eq!(c.has(Keyword::FirstStrike), first);
            assert_eq!(c.has(Keyword::DoubleStrike), double);
        }
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
    }
}
#[test]
fn no_fallback_when_the_sole_target_loses_its_last_counter_or_leaves_combat() {
    for spell in ["Test Winter Training", "Test Leave Formation"] {
        let (mut s, id) = attack(1);
        s.cast(spell).target_object(id).pass_all().pass_all();
        let c = chars(&s.st, id);
        assert!(!c.has(Keyword::FirstStrike) && !c.has(Keyword::DoubleStrike));
        assert!(s.st.stack.is_empty());
    }
}
#[test]
fn one_declaration_produces_one_trigger_with_only_eligible_attackers() {
    for n in [0, 1, 2] {
        let (mut s, fox, instructor) = scene(n);
        declare(&mut s, instructor);
        declare(&mut s, fox);
        s.respond(Response::Pick(vec![]));
        if n == 0 {
            assert!(s.st.stack.is_empty() && s.kind() == ChoiceKind::Priority);
        } else {
            assert_eq!(
                s.options(),
                [OptionDesc::Target {
                    target: Target::Object(fox)
                }]
            );
            s.target_object(fox);
            assert_eq!(s.st.stack.len(), 1);
            s.pass_all();
            assert!(s.st.stack.is_empty());
            assert!(!chars(&s.st, instructor).has(Keyword::FirstStrike));
        }
    }
}
#[test]
fn first_and_double_strike_assign_damage_in_different_steps_and_expire() {
    for (n, total) in [(1, 2), (2, 6)] {
        let (mut s, id) = attack(n);
        for _ in 0..30 {
            if s.st.turn.active == B {
                break;
            }
            match s.kind() {
                ChoiceKind::Priority => s.pass_all(),
                ChoiceKind::DeclareBlockers => s.respond(Response::Pick(vec![])),
                other => panic!("unexpected {other:?}"),
            };
        }
        assert_eq!(s.st.turn.active, B);
        assert_eq!(s.st.player(B).life, 40 - total);
        let c = chars(&s.st, id);
        assert!(!c.has(Keyword::DoubleStrike) && !c.has(Keyword::FirstStrike));
    }
}
#[test]
fn invalid_branch_thresholds_and_multiple_targets_stay_blocked() {
    for bad in [
        TRAINER.replace("GE2", "GEZ"),
        TRAINER.replace("CardCounters.P1P1", "CardCounters."),
        TRAINER.replace("SubAbility$ Compare", "TargetMax$ 2 | SubAbility$ Compare"),
        TRAINER.replace(
            "Defined$ Targeted | KW$ Double",
            "ValidTgts$ Creature | KW$ Double",
        ),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
