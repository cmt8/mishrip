//! D-722. See docs/rules-notes/d722-graveyard-threshold.md.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{Event, GameConfig, PlayerId, testing::Scenario, turn::Step, zones::Zone::*};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const RETURN: &str = "Name:Test Quiet Garden\nManaCost:2\nTypes:Enchantment\n\
T:Mode$ Phase | Phase$ End of Turn | ValidPlayer$ You | TriggerZones$ Battlefield | Execute$ Field | TriggerDescription$ Text.\n\
SVar:Field:DB$ ChangeZone | ValidTgts$ Creature.YouOwn | Origin$ Graveyard | Destination$ Battlefield | ConditionDefined$ Targeted | ConditionPresent$ Card.cmcLEX | SubAbility$ Hand\n\
SVar:Hand:DB$ ChangeZone | Defined$ Targeted | Origin$ Graveyard | Destination$ Hand | ConditionDefined$ Targeted | ConditionPresent$ Card.cmcGTX\n\
SVar:X:Count$YourCountersExperience\nOracle:At the beginning of your end step, choose target creature card in your graveyard. If its mana value is less than or equal to the number of experience counters you have, return it to the battlefield. Otherwise, return it to your hand.";
const BIRD: &str = "Name:Test Dreambird\nManaCost:X 1 U\nTypes:Creature Bird\nPT:1/2\nOracle:";
const RISE: &str = "Name:Test Practice\nManaCost:0\nTypes:Instant\nA:SP$ PutCounter | Defined$ You | CounterType$ EXPERIENCE | CounterNum$ 1 | SpellDescription$ Text.\nOracle:Text.";
const EXILE: &str = "Name:Test Walking Mist\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | ValidTgts$ Card | Origin$ Graveyard | Destination$ Exile | SpellDescription$ Text.\nOracle:Exile target card from a graveyard.";
fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[RETURN, BIRD, RISE, EXILE], &[]),
        722,
    );
    sc.turn(A, Step::PostcombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 5);
    }
    sc.card(A, Battlefield, "Test Quiet Garden");
    sc.card(B, Graveyard, "Test Dreambird");
    sc.card(A, Graveyard, "Forest");
    sc
}
#[test]
fn cr_608_2h_compare_once_on_resolution_with_x_zero_in_the_graveyard() {
    for (count, respond, to) in [
        (1, false, Hand),
        (1, true, Battlefield),
        (3, false, Battlefield),
    ] {
        let mut sc = scene();
        let bird = sc.card(A, Graveyard, "Test Dreambird");
        sc.card(A, Hand, "Test Practice");
        let mut st = sc.build();
        st.players[A.index()]
            .counters
            .insert(CounterKind::EXPERIENCE, count);
        let mut s = Script::new(st);
        let text = rules_text(s.st.card_def(s.find(A, Battlefield, "Test Quiet Garden").unwrap()))
            .join(" ");
        assert!(
            text.contains("mana value")
                && text.contains("experience counters")
                && text.contains("battlefield instead"),
            "{text}"
        );
        s.pass_all();
        assert_eq!(s.options().len(), 1);
        s.target_object(bird);
        if respond {
            s.cast("Test Practice").pass_all();
        }
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut saved] {
            g.pass_all();
            assert!(g.find(A, to, "Test Dreambird").is_some());
            assert_eq!(
                g.count(|e| matches!(e,Event::ZoneChange{old,..} if *old==bird)),
                1
            );
        }
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
    }
}
#[test]
fn cr_608_2b_an_illegal_card_goes_to_neither_destination() {
    let mut sc = scene();
    let bird = sc.card(A, Graveyard, "Test Dreambird");
    sc.card(B, Hand, "Test Walking Mist");
    let mut s = Script::new(sc.build());
    s.pass_all()
        .target_object(bird)
        .pass()
        .cast("Test Walking Mist")
        .target_object(bird)
        .pass_all()
        .pass_all();
    assert!(s.find(A, Exile, "Test Dreambird").is_some());
}
#[test]
fn require_complementary_tests_and_a_shared_target() {
    for bad in [
        RETURN.replace("Card.cmcGTX", "Card.cmcGTY"),
        RETURN.replace("Card.cmcGTX", "Card.cmcGEX"),
        RETURN.replace(
            "Defined$ Targeted | Origin$ Graveyard",
            "Defined$ Self | Origin$ Graveyard",
        ),
        RETURN.replace("Destination$ Hand", "Destination$ Library"),
        RETURN.replace(
            "ValidTgts$ Creature.YouOwn",
            "ValidTgts$ Creature.YouOwn | TargetMax$ 2",
        ),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
