//! D-1841. Compare two signed powers when the entry trigger resolves.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    GameConfig, ObjectId, PlayerId,
    testing::Scenario,
    turn::Step,
    zones::Zone::{Battlefield, Hand},
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const GUIDE: &str = "Name:Test Grove Guide\nManaCost:3\nTypes:Creature Elf\nPT:2/2\n\
 T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Creature.Other+YouCtrl | TriggerZones$ Battlefield | Execute$ Check | TriggerDescription$ Text.\n\
 SVar:Check:DB$ Branch | BranchConditionSVar$ New | BranchConditionSVarCompare$ LTOld | TrueSubAbility$ Teach | FalseSubAbility$ Learn\n\
 SVar:Teach:DB$ PutCounter | Defined$ TriggeredCard | CounterType$ P1P1\n\
 SVar:Learn:DB$ PutCounter | Defined$ Self | CounterType$ P1P1\n\
 SVar:New:TriggeredCard$CardPower\nSVar:Old:Count$CardPower\nOracle:Text.";
const PUPIL: &str = "Name:Test Grove Cub\nManaCost:0\nTypes:Creature Fox\nPT:2/2\nOracle:";
const DIM: &str = "Name:Test Dim\nManaCost:0\nTypes:Instant\nA:SP$ Pump | ValidTgts$ Creature | NumAtt$ -4 | SpellDescription$ Text.\nOracle:Text.";
const LIFT: &str = "Name:Test Lift\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | ValidTgts$ Creature | Origin$ Battlefield | Destination$ Hand | SpellDescription$ Text.\nOracle:Text.";
fn enter(power: u8) -> (Script, ObjectId, ObjectId) {
    let pupil = PUPIL.replace("2/2", &format!("{power}/2"));
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[GUIDE, &pupil, DIM, LIFT], &[]),
        1841,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 10);
    }
    let guide = sc.card(A, Battlefield, "Test Grove Guide");
    sc.cards(
        A,
        Hand,
        &["Test Grove Cub", "Test Lift", "Test Dim", "Test Dim"],
    );
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(guide)).join(" ");
    assert!(
        text.contains("power is less") && text.contains("Otherwise"),
        "{text}"
    );
    s.cast("Test Grove Cub").pass_all();
    assert_eq!(s.st.stack.len(), 1);
    let entrant = s.find(A, Battlefield, "Test Grove Cub").unwrap();
    (s, guide, entrant)
}
fn counters(s: &Script, id: ObjectId) -> u32 {
    s.st.object(id).counters_of(CounterKind::PlusOne)
}
#[test]
fn equal_power_uses_the_otherwise_branch() {
    for power in [1, 2, 3] {
        let (mut s, guide, entrant) = enter(power);
        s.pass_all();
        assert_eq!(counters(&s, guide), u32::from(power >= 2));
        assert_eq!(counters(&s, entrant), u32::from(power < 2));
    }
}
#[test]
fn a_response_can_reverse_either_comparison() {
    for shrink_entrant in [false, true] {
        let (mut s, guide, entrant) = enter(if shrink_entrant { 3 } else { 1 });
        s.cast("Test Dim")
            .target_object(if shrink_entrant { entrant } else { guide })
            .pass_all()
            .pass_all();
        assert_eq!(counters(&s, guide), u32::from(!shrink_entrant));
        assert_eq!(counters(&s, entrant), u32::from(shrink_entrant));
    }
}
#[test]
fn negative_powers_are_compared_at_resolution_even_after_a_zone_change() {
    for leaves in [false, true] {
        let (mut s, guide, entrant) = enter(1);
        s.cast("Test Dim").target_object(guide).pass_all();
        s.cast("Test Dim").target_object(entrant).pass_all();
        if leaves {
            s.cast("Test Lift").target_object(guide).pass_all();
        }
        s.st = load_json(&save_json(&s.st)).unwrap();
        s.pass_all();
        // -3 is strictly less than -2.
        assert_eq!(counters(&s, entrant), 1);
    }
}
#[test]
fn departed_entrants_keep_their_power_but_cannot_receive_a_counter() {
    for power in [1, 3] {
        let (mut s, guide, entrant) = enter(power);
        s.cast("Test Lift")
            .target_object(entrant)
            .pass_all()
            .pass_all();
        assert_eq!(counters(&s, guide), u32::from(power > 2));
        let hand = s.find(A, Hand, "Test Grove Cub").unwrap();
        assert_eq!(counters(&s, hand), 0);
    }
}
#[test]
fn unrelated_comparisons_and_grouped_events_stay_blocked() {
    for bad in [
        GUIDE.replace("LTOld", "LEOld"),
        GUIDE.replace("TriggeredCard$CardPower", "TriggeredCard$CardToughness"),
        GUIDE.replace("Count$CardPower", "Count$CardToughness"),
        GUIDE
            .replace("Mode$ ChangesZone", "Mode$ ChangesZoneAll")
            .replace("ValidCard$", "ValidCards$"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
