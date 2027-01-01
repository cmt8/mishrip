//! D-1024. Invented target designation followed by a delayed death trigger.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    Event, GameConfig, OptionDesc, PlayerId, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Memorial";
const WARD: &str = "Name:Test Memorial
ManaCost:2
Types:Artifact
A:AB$ ChooseCard | Cost$ 1 | ValidTgts$ Creature.HasCounters | SubAbility$ Wait | SpellDescription$ Text.
SVar:Wait:DB$ DelayedTrigger | Mode$ ChangesZone | RememberObjects$ Targeted | ValidCard$ Card.IsTriggerRemembered | Origin$ Battlefield | Destination$ Graveyard | ThisTurn$ True | Execute$ Rescue
SVar:Rescue:DB$ ChangeZone | Origin$ Graveyard | Destination$ Hand | Defined$ TriggeredCard
Oracle:Text.";
const CAT: &str = "Name:Test Club Cat\nManaCost:0\nTypes:Creature Cat\nPT:2/2\nOracle:";
const KILL: &str = "Name:Test Crumble\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Permanent | SpellDescription$ Text.\nOracle:Text.";
const PET: &str = "Test Club Cat";
const BREAK: &str = "Test Crumble";

fn scene(shield: bool) -> Script {
    let mut sc = Scenario::new(
        GameConfig::free_for_all(2),
        forge_test_catalog(&[WARD, CAT, KILL], &[]),
        1024,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 6);
    }
    sc.cards(A, Battlefield, &["Forest", NAME]);
    sc.cards(A, Hand, &[BREAK, BREAK, BREAK]);
    let pet = sc.card(B, Battlefield, PET);
    if shield {
        sc.counters(pet, CounterKind::SHIELD, 1);
    }
    Script::new(sc.build())
}
#[test]
fn no_activation_without_a_matching_target() {
    let s = scene(false);
    assert!(
        !s.options()
            .iter()
            .any(|o| matches!(o, OptionDesc::ActivateAbility { .. }))
    );
}
#[test]
fn losing_the_last_counter_in_response_invalidates_the_target() {
    let mut s = scene(true);
    s.activate(NAME)
        .target(PET)
        .pay()
        .cast(BREAK)
        .target(PET)
        .pass_all()
        .pass_all();
    assert_eq!(s.count(|e| matches!(e, Event::Fizzled { .. })), 1);
    s.cast(BREAK).target(PET).pass_all();
    assert!(s.st.stack.is_empty());
    assert!(s.find(B, Graveyard, PET).is_some());
}
#[test]
fn after_resolution_neither_the_source_nor_the_counter_has_to_stay() {
    let mut s = scene(true);
    let text = rules_text(s.st.card_def(s.find(A, Battlefield, NAME).unwrap())).join(" ");
    assert!(
        text.contains(
            "Choose target creature with a counter on it. When that creature dies this turn"
        ),
        "{text}"
    );
    s.activate(NAME).target(PET).pay().pass_all();
    for object in [NAME, PET, PET] {
        s.cast(BREAK).target(object).pass_all();
    }
    assert!(s.find(B, Graveyard, PET).is_some());
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all();
    assert!(s.find(B, Hand, PET).is_some());
}
#[test]
fn reject_other_choices_durations_and_invalid_links() {
    for bad in [
        WARD.replace("Cost$ 1", "Cost$ 1 | Choices$ Creature"),
        WARD.replace("ValidTgts$ Creature.HasCounters", "ValidTgts$ Player"),
        WARD.replace("SubAbility$ Wait", "SubAbility$ Rescue"),
        WARD.replace("RememberObjects$ Targeted", "RememberObjects$ Self"),
        WARD.replace("ThisTurn$ True", "ThisTurn$ False"),
        WARD.replace("ThisTurn$ True", "ValidTgts$ Creature | ThisTurn$ True"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
