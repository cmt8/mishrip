//! D-815. CR 101.1, 603.3d, 608.2b, 701.12 and 701.21 (2026-11-06).
use card_model::describe::rules_text;
use engine_core::{
    Event, GameConfig, PlayerId, Primitive, Response, layers::chars, testing::Scenario, turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const DEAL: &str = "Name:Test Fox Broker\nManaCost:0\nTypes:Creature Fox\nPT:1/1\n\
 T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ Deal | TriggerDescription$ Text.\n\
 SVar:Deal:DB$ ExchangeControl | Defined$ Self | ValidTgts$ Creature.OppCtrl | TargetMin$ 0 | TargetMax$ 1 | CantFizzle$ True | SubAbility$ Leave\n\
 SVar:Leave:DB$ Sacrifice | ConditionDefined$ Self | ConditionPresent$ Card.YouCtrl\nOracle:Text.";
const BEAR: &str = "Name:Test Owlbear\nManaCost:2\nTypes:Creature Bear\nPT:2/2\nOracle:";
const RETURN: &str = "Name:Test Retreat\nManaCost:0\nTypes:Instant\n\
 A:SP$ ChangeZone | ValidTgts$ Creature | Origin$ Battlefield | Destination$ Hand | SpellDescription$ Text.\nOracle:Text.";
const STEAL: &str = "Name:Test Seize\nManaCost:0\nTypes:Instant\n\
 A:SP$ GainControl | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";

fn scene(body: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::free_for_all(2),
        forge_test_catalog(&[body, BEAR, RETURN, STEAL], &[]),
        815,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 5);
    }
    sc.card(A, Hand, "Test Fox Broker");
    sc
}

#[test]
fn cr_603_3d_choose_up_to_one_target_before_resolution() {
    for exchange in [true, false] {
        let mut sc = scene(DEAL);
        let bear = sc.card(B, Battlefield, "Test Owlbear");
        let mut s = Script::new(sc.build());
        s.cast("Test Fox Broker").pass_all();
        let fox = s.find(A, Battlefield, "Test Fox Broker").unwrap();
        let text = rules_text(s.st.card_def(fox)).join(" ");
        assert!(
            text.contains("up to one target creature an opponent controls")
                && text.contains("still resolves"),
            "{text}"
        );
        assert_eq!(s.decision().prim, Primitive::PickN { min: 0, max: 1 });
        if exchange {
            s.target_object(bear);
        } else {
            s.respond(Response::Pick(vec![]));
        }
        s.st = load_json(&save_json(&s.st)).unwrap();
        s.pass_all();
        if exchange {
            assert_eq!(
                (chars(&s.st, bear).controller, chars(&s.st, fox).controller),
                (A, B)
            );
            assert_eq!(s.count(|e| matches!(e, Event::Sacrificed { .. })), 0);
        } else {
            assert_eq!(chars(&s.st, bear).controller, B);
            assert!(s.find(A, Graveyard, "Test Fox Broker").is_some());
            assert_eq!(
                s.count(|e| matches!(e, Event::Sacrificed { player: A, .. })),
                1
            );
        }
    }
}

#[test]
fn cr_101_1_only_the_explicit_exception_resolves_with_an_illegal_target() {
    let ordinary = DEAL
        .replace(" | CantFizzle$ True | SubAbility$ Leave", "")
        .replace(
            "SVar:Leave:DB$ Sacrifice | ConditionDefined$ Self | ConditionPresent$ Card.YouCtrl\n",
            "",
        );
    for (script, resolves) in [(DEAL, true), (ordinary.as_str(), false)] {
        let mut sc = scene(script);
        let bear = sc.card(B, Battlefield, "Test Owlbear");
        sc.card(A, Hand, "Test Retreat");
        let mut s = Script::new(sc.build());
        s.cast("Test Fox Broker")
            .pass_all()
            .target_object(bear)
            .cast("Test Retreat")
            .target_object(bear)
            .pay()
            .pass_all()
            .pass_all();
        assert!(s.find(B, Hand, "Test Owlbear").is_some());
        assert_eq!(
            s.count(|e| matches!(e, Event::Fizzled { .. })),
            usize::from(!resolves)
        );
        assert_eq!(
            s.count(|e| matches!(e, Event::Sacrificed { player: A, .. })),
            usize::from(resolves)
        );
        assert_eq!(s.find(A, Graveyard, "Test Fox Broker").is_some(), resolves);
    }
}

#[test]
fn cr_701_21a_no_sacrifice_of_an_opponents_permanent_when_the_exchange_fails() {
    let mut sc = scene(DEAL);
    let bear = sc.card(B, Battlefield, "Test Owlbear");
    sc.card(B, Hand, "Test Seize");
    let mut s = Script::new(sc.build());
    s.cast("Test Fox Broker").pass_all().target_object(bear);
    let fox = s.find(A, Battlefield, "Test Fox Broker").unwrap();
    s.pass()
        .cast("Test Seize")
        .target_object(fox)
        .pay()
        .pass_all()
        .pass_all();
    assert_eq!(
        (chars(&s.st, bear).controller, chars(&s.st, fox).controller),
        (B, B)
    );
    assert_eq!(
        s.count(|e| matches!(e, Event::Sacrificed { .. } | Event::Fizzled { .. })),
        0
    );
}

#[test]
fn changed_conditions_or_extra_instructions_block() {
    for bad in [
        DEAL.replace("CantFizzle$ True", "CantFizzle$ False"),
        DEAL.replace("TargetMin$ 0", "TargetMin$ 1"),
        DEAL.replace("ConditionDefined$ Self", "ConditionDefined$ Targeted"),
        DEAL.replace("ConditionPresent$ Card.YouCtrl", "ConditionPresent$ Card"),
        DEAL.replace("DB$ Sacrifice", "DB$ Sacrifice | Amount$ 2"),
        DEAL.replace("Creature.OppCtrl", "Opponent"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
