//! D-2462. CR 701.37, 609.4, 508.1c and 509.1a. Invented scripts.
use card_model::{CounterKind, Keyword, describe::rules_text};
use engine_core::{
    GameConfig, OptionDesc, PlayerId, layers::chars, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);

const GATE: &str = "Name:Test Amber Gate\nManaCost:1\nTypes:Artifact Creature Wall\nPT:2/4\nK:Defender\n\
A:AB$ PutCounter | Cost$ 1 | Monstrosity$ 2\n\
S:Mode$ Continuous | AffectedDefined$ Self | Affected$ Card.IsMonstrous | AddKeyword$ Trample\n\
S:Mode$ CanAttackDefender | ValidCard$ Card.Self+IsMonstrous | Secondary$ True\nOracle:Text.";
const GUARD: &str = "Name:Test Amber Guide\nManaCost:1\nTypes:Creature Giant\nPT:2/4\n\
A:AB$ PutCounter | Cost$ 1 | Monstrosity$ 3\n\
S:Mode$ Continuous | AffectedDefined$ Self | Affected$ Card.IsMonstrous | AddKeyword$ Reach | CanBlockAmount$ 2\nOracle:Text.";
const ELK: &str = "Name:Test Amber Elk\nManaCost:1\nTypes:Creature Elk\nPT:2/2\n\
A:AB$ PutCounter | Cost$ X G | Monstrosity$ X\n\
S:Mode$ Continuous | AffectedDefined$ Self | Affected$ Card.IsMonstrous | AddKeyword$ Hexproof & Indestructible\n\
SVar:X:Count$xPaid\nOracle:Text.";
const CLEAN: &str = "Name:Test Amber Wash\nManaCost:0\nTypes:Instant\n\
A:SP$ RemoveCounter | ValidTgts$ Creature | CounterNum$ All | CounterType$ P1P1\nOracle:Text.";

fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::free_for_all(2),
        forge_test_catalog(&[GATE, GUARD, ELK, CLEAN], &[]),
        2462,
    );
    sc.turn(A, Step::BeginningOfCombat);
    for p in [A, B] {
        sc.card(p, Battlefield, "Forest");
        sc.library(p, "Forest", 8);
    }
    sc
}

#[test]
fn only_a_monstrous_gate_can_attack_and_both_keep_defender() {
    let mut sc = scene();
    let id = sc.card(A, Battlefield, "Test Amber Gate");
    let other = sc.card(A, Battlefield, "Test Amber Gate");
    sc.counters(other, CounterKind::PlusOne, 3);
    sc.card(A, Hand, "Test Amber Wash");
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(id)).join(" ").to_lowercase();
    assert!(
        text.matches("monstrous").count() >= 2
            && text.contains("trample")
            && text.contains("defender"),
        "{text}"
    );
    s.pick(
        "activate the gate without counters",
        |_, o| matches!(o, OptionDesc::ActivateAbility{source,..} if *source==id),
    )
    .pay()
    .pass_all();
    assert_eq!(s.st.object(other).counters_of(CounterKind::PlusOne), 3);
    s.cast("Test Amber Wash").target_object(id).pass_all();
    assert_eq!(s.st.object(id).counters_of(CounterKind::PlusOne), 0);
    assert!(chars(&s.st, id).has(Keyword::Trample));
    assert!(!chars(&s.st, other).has(Keyword::Trample));
    for who in [id, other] {
        assert!(chars(&s.st, who).has(Keyword::Defender));
    }
    s.st = load_json(&save_json(&s.st)).unwrap();
    s.pass_all();
    assert!(s.has(|_, o| matches!(o,OptionDesc::Attack{attacker,..} if *attacker==id)));
    assert!(!s.has(|_, o| matches!(o,OptionDesc::Attack{attacker,..} if *attacker==other)));
}

#[test]
fn zero_is_still_monstrous_and_grants_both_keywords() {
    let mut sc = scene();
    let id = sc.card(A, Battlefield, "Test Amber Elk");
    let mut s = Script::new(sc.build());
    assert!(!chars(&s.st, id).has(Keyword::Hexproof));
    s.activate("Test Amber Elk").x(0).pay().pass_all();
    assert_eq!(s.st.object(id).monstrosity, Some(0));
    let c = chars(&s.st, id);
    assert!(c.has(Keyword::Hexproof) && c.has(Keyword::Indestructible));
}

#[test]
fn reach_and_extra_blocks_have_the_same_requirement() {
    for monstrous in [false, true] {
        let mut sc = scene();
        let attackers = sc.cards(A, Battlefield, &["Test Amber Elk"; 2]);
        let guard = sc.card(B, Battlefield, "Test Amber Guide");
        let mut s = Script::new(sc.build());
        if monstrous {
            s.pass().activate("Test Amber Guide").pay().pass_all();
        }
        assert_eq!(chars(&s.st, guard).has(Keyword::Reach), monstrous);
        s.pass_all();
        for &attacker in &attackers {
            s.pick("attack", |_, o| {
                *o == OptionDesc::Attack {
                    attacker,
                    defender: B,
                }
            });
        }
        s.pass_all().pick("block", |_, o| {
            *o == OptionDesc::Block {
                blocker: guard,
                attacker: attackers[0],
            }
        });
        assert_eq!(
            s.has(|_, o| *o
                == OptionDesc::Block {
                    blocker: guard,
                    attacker: attackers[1]
                }),
            monstrous
        );
    }
}

#[test]
fn malformed_or_unrelated_filters_stay_blocked() {
    for bad in [
        GATE.replace("Secondary$ True", "Secondary$ Sometimes"),
        GATE.replace("Card.Self+IsMonstrous", "Card.Self+IsMonstrous+Other"),
        GATE.replace("AffectedDefined$ Self", "AffectedDefined$ Equipped"),
        GATE.replace(
            "AddKeyword$ Trample",
            "AddKeyword$ Trample | Condition$ Threshold",
        ),
        GUARD.replace("CanBlockAmount$ 2", "CanBlockAmount$ 0"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
