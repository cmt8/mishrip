//! D-795. CR 608.2b,h. One spell target, one resolution-time power check.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, testing::Scenario, turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Wild Toll";
const TOLL:&str="Name:Test Wild Toll
ManaCost:0
Types:Instant
A:SP$ Counter | TargetType$ Spell | ValidTgts$ Card.nonCreature | UnlessCost$ 1 | ConditionPresent$ Creature.YouCtrl+powerGE4 | ConditionCompare$ EQ0 | SubAbility$ Stop | SpellDescription$ Text.
SVar:Stop:DB$ Counter | Defined$ Targeted | ConditionPresent$ Creature.YouCtrl+powerGE4 | ConditionCompare$ GE1
Oracle:Text.";
const FOX: &str = "Name:Test Forest Scout\nManaCost:0\nTypes:Creature Fox\nPT:3/3\nOracle:";
const FLASK: &str = "Name:Test Forest Flask\nManaCost:0\nTypes:Artifact\nOracle:";
const GROW: &str = "Name:Test Forest Strength\nManaCost:0\nTypes:Instant\nA:SP$ Pump | ValidTgts$ Creature | NumAtt$ +1 | NumDef$ +1 | SpellDescription$ Text.\nOracle:Text.";
const LIFT: &str = "Name:Test Forest Lift\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | ValidTgts$ Creature | Origin$ Battlefield | Destination$ Hand | SpellDescription$ Text.\nOracle:Text.";
fn setup(four: bool, spell: &str) -> (Script, ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[TOLL, FOX, FLASK, GROW, LIFT], &[]),
        795,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 5);
    }
    sc.card(A, Battlefield, "Forest");
    let theirs = sc.card(A, Battlefield, "Test Forest Scout");
    sc.counters(theirs, CounterKind::PlusOne, 2);
    let fox = sc.card(B, Battlefield, "Test Forest Scout");
    if four {
        sc.counters(fox, CounterKind::PlusOne, 1);
    }
    sc.card(A, Hand, spell);
    sc.cards(B, Hand, &[NAME, "Test Forest Strength", "Test Forest Lift"]);
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(s.find(B, Hand, NAME).unwrap())).join(" ");
    assert!(
        text.contains("target noncreature spell unless its controller pays {1}")
            && text.contains("power 4 or greater")
            && text.contains("counter that spell instead"),
        "{text}"
    );
    s.cast(spell).pass();
    (s, fox)
}
#[test]
fn payment_belongs_to_the_target_controller_and_survives_reload() {
    for pay in [false, true] {
        let (mut s, _) = setup(false, "Test Forest Flask");
        s.cast(NAME).target("Test Forest Flask").pass_all();
        assert_eq!(s.kind(), ChoiceKind::PayUnlessCost);
        assert_eq!(s.who(), A);
        let mut loaded = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut loaded] {
            if pay {
                g.pick("pay", |_, o| *o == OptionDesc::Accept)
                    .pay()
                    .pass_all();
            } else {
                g.pick("decline", |_, o| *o == OptionDesc::Decline);
            }
            assert!(
                g.find(
                    A,
                    if pay { Battlefield } else { Graveyard },
                    "Test Forest Flask"
                )
                .is_some()
            );
        }
        assert_eq!(s.st.state_hash(), loaded.st.state_hash());
    }
}
#[test]
fn the_threshold_is_decided_after_responses() {
    for four in [false, true] {
        let (mut s, fox) = setup(four, "Test Forest Flask");
        s.cast(NAME).target("Test Forest Flask");
        s.cast(if four {
            "Test Forest Lift"
        } else {
            "Test Forest Strength"
        })
        .target_object(fox)
        .pass_all()
        .pass_all();
        if four {
            assert_eq!(s.kind(), ChoiceKind::PayUnlessCost);
        } else {
            assert!(s.find(A, Graveyard, "Test Forest Flask").is_some());
            assert!(s.st.stack.is_empty());
        }
    }
}
#[test]
fn a_powerful_creature_does_not_change_target_legality() {
    let (s, _) = setup(true, "Test Forest Scout");
    assert!(!s.can_cast(NAME));
}
#[test]
fn only_complementary_links_for_the_same_target_are_supported() {
    assert!(forge_test_blockers(TOLL).is_empty());
    for bad in [
        TOLL.replace("GE1", "GE2"),
        TOLL.replacen("powerGE4", "powerGE5", 1),
        TOLL.replace("Defined$ Targeted", "Defined$ Self"),
        TOLL.replace("UnlessCost$ 1", "UnlessCost$ 1 | UnlessPayer$ You"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
