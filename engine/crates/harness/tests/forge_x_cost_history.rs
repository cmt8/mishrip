//! D-2412. CR 107.3a, 118.7, 601.2b,f,i, 707.10.
use card_model::{CounterKind::PlusOne, describe::rules_text};
use engine_core::{GameConfig, PlayerId, Primitive, testing::Scenario, turn::Step, zones::Zone::*};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const SOURCE: &str = "Test Deep Scholar";
const STUDY: &str = "Name:Test Deep Scholar\nManaCost:0\nTypes:Creature Human Wizard\nPT:2/2\n\
 S:Mode$ ReduceCost | ValidCard$ Card.hasXCost | Type$ Spell | Activator$ You | Amount$ Rebate | CheckSVar$ Seen | SVarCompare$ EQ0\n\
 T:Mode$ SpellCast | ValidCard$ Card.hasXCost | ValidActivatingPlayer$ You | ActivatorThisTurnCast$ EQ1 | Execute$ Grow | TriggerZones$ Battlefield | TriggerDescription$ Text.\n\
 SVar:Grow:DB$ PutCounter | Defined$ Self | CounterType$ P1P1 | CounterNum$ 2\n\
 SVar:Seen:Count$ThisTurnCast_Card.YouCtrl+hasXCost\nSVar:Rebate:Count$CardCounters.P1P1\nOracle:Text.";
const VARIABLE: &str = "Name:Test Deep Breath\nManaCost:X\nTypes:Instant\n\
 A:SP$ GainLife | LifeAmount$ X | SpellDescription$ Text.\nSVar:X:Count$xPaid\nOracle:Text.";
const BLUE: &str = "Name:Test Deep Blue\nManaCost:X U\nTypes:Instant\n\
 A:SP$ GainLife | LifeAmount$ X | SpellDescription$ Text.\nSVar:X:Count$xPaid\nOracle:Text.";
const DENY: &str = "Name:Test Deep Silence\nManaCost:0\nTypes:Instant\nA:SP$ Counter | TargetType$ Spell | ValidTgts$ Card | SpellDescription$ Text.\nOracle:Text.";
const COPY: &str = "Name:Test Deep Mirror\nManaCost:0\nTypes:Instant\nA:SP$ CopySpellAbility | TargetType$ Spell | ValidTgts$ Instant,Sorcery | SpellDescription$ Text.\nOracle:Text.";

fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(&[STUDY, VARIABLE, BLUE, DENY, COPY], &[]),
        2412,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Island", 12);
    }
    sc
}

#[test]
fn only_existing_counters_reduce_the_first_payment_and_only_generic_mana() {
    let mut sc = scene();
    let src = sc.card(A, Battlefield, SOURCE);
    sc.counters(src, PlusOne, 3);
    let land = sc.card(A, Battlefield, "Island");
    sc.cards(
        A,
        Hand,
        &["Test Deep Blue", "Test Deep Blue", "Test Deep Breath"],
    );
    let mut s = Script::new(sc.build());
    let words = rules_text(s.st.card_def(src)).join(" ");
    assert!(words.contains("with {X} in"), "{words}");
    s.cast("Test Deep Blue");
    assert_eq!(s.decision().prim, Primitive::PickNumber { min: 0, max: 3 });
    s.x(3).pay();
    assert!(s.st.object(land).tapped);
    assert_eq!(s.st.stack.len(), 2);
    assert_eq!(s.st.object(src).counters_of(PlusOne), 3);
    s.st = load_json(&save_json(&s.st)).unwrap();
    s.pass_all();
    assert_eq!(s.st.object(src).counters_of(PlusOne), 5);
    s.pass_all();
    assert_eq!(s.st.player(A).life, 23);
    assert!(!s.can_cast("Test Deep Blue"));
    s.cast("Test Deep Breath");
    assert_eq!(s.decision().prim, Primitive::PickNumber { min: 0, max: 0 });
    s.x(0);
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all();
    assert_eq!(s.st.object(src).counters_of(PlusOne), 5);
}

#[test]
fn a_countered_zero_before_the_source_entered_counts_until_turn_end() {
    let mut sc = scene();
    sc.cards(
        A,
        Hand,
        &[
            "Test Deep Breath",
            SOURCE,
            "Test Deep Breath",
            "Test Deep Breath",
        ],
    );
    sc.card(B, Hand, "Test Deep Silence");
    let mut s = Script::new(sc.build());
    s.cast("Test Deep Breath")
        .x(0)
        .pass()
        .cast("Test Deep Silence")
        .target("Test Deep Breath")
        .pass_all();
    assert!(s.find(A, Graveyard, "Test Deep Breath").is_some());
    s.cast(SOURCE).pass_all();
    let src = s.find(A, Battlefield, SOURCE).unwrap();
    s.st = load_json(&save_json(&s.st)).unwrap();
    s.cast("Test Deep Breath").x(0);
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all();
    assert_eq!(s.st.object(src).counters_of(PlusOne), 0);
    for _ in 0..80 {
        if s.st.turn.active == B {
            break;
        }
        s.pass();
    }
    assert_eq!(s.st.turn.active, B);
    s.pass().cast("Test Deep Breath").x(0);
    assert_eq!(s.st.stack.len(), 2);
    s.pass_all();
    assert_eq!(s.st.object(src).counters_of(PlusOne), 2);
}

#[test]
fn another_caster_and_my_copy_of_their_spell_leave_my_first_cast_available() {
    let mut sc = scene();
    let src = sc.card(A, Battlefield, SOURCE);
    sc.counters(src, PlusOne, 1);
    sc.card(B, Hand, "Test Deep Breath");
    sc.cards(A, Hand, &["Test Deep Mirror", "Test Deep Breath"]);
    let mut s = Script::new(sc.build());
    s.pass().cast("Test Deep Breath").x(0);
    assert_eq!(s.st.stack.len(), 1);
    s.pass()
        .cast("Test Deep Mirror")
        .target("Test Deep Breath")
        .pass_all();
    assert_eq!(s.st.stack.len(), 2);
    s.pass_all().pass_all();
    s.cast("Test Deep Breath").x(1);
    assert_eq!(s.st.stack.len(), 2);
    s.pass_all().pass_all();
    assert_eq!(s.st.player(A).life, 21);
    assert_eq!(s.st.object(src).counters_of(PlusOne), 3);
}

#[test]
fn the_snapshot_does_not_support_every_mana_test() {
    for filter in ["hasManaAbility", "hasXCost+YouDontCtrl", "hasXCost+tapped"] {
        let bad = STUDY.replace("YouCtrl+hasXCost", &format!("YouCtrl+{filter}"));
        assert!(!forge_test_blockers(&bad).is_empty(), "{filter}");
    }
}

#[test]
fn mismatched_first_cast_filters_extra_restrictions_and_other_counts_are_rejected() {
    for bad in [
        STUDY.replace("YouCtrl+hasXCost", "YouCtrl"),
        STUDY.replace("CardCounters.P1P1", "CardPower"),
        STUDY.replace("SVarCompare$ EQ0", "SVarCompare$ GE1"),
        STUDY.replace("Amount$ Rebate", "Amount$ Rebate | ValidTarget$ Creature"),
        STUDY.replace("Activator$ You", "Activator$ Opponent"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

#[test]
fn first_matching_type_can_use_a_different_counter_kind() {
    use card_model::CounterKind;
    let study = STUDY
        .replace("Card.hasXCost", "Artifact")
        .replace("Card.YouCtrl+hasXCost", "Artifact.YouCtrl")
        .replace("CardCounters.P1P1", "CardCounters.CHARGE");
    let charm = "Name:Test Deep Charm\nManaCost:1\nTypes:Artifact\nOracle:";
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(&[&study, charm, VARIABLE], &[]),
        2412,
    );
    sc.turn(A, Step::PrecombatMain);
    let src = sc.card(A, Battlefield, SOURCE);
    sc.counters(src, CounterKind::CHARGE, 1);
    sc.cards(
        A,
        Hand,
        &["Test Deep Breath", "Test Deep Charm", "Test Deep Charm"],
    );
    let mut s = Script::new(sc.build());
    s.cast("Test Deep Breath").x(0).pass_all();
    assert_eq!(s.st.object(src).counters_of(PlusOne), 0);
    s.cast("Test Deep Charm").pass_all().pass_all();
    assert_eq!(s.st.object(src).counters_of(PlusOne), 2);
    assert!(!s.can_cast("Test Deep Charm"));
}
