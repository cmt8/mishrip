//! D-213. Invented scripts. See docs/rules-notes/d213-event-controller.md.

use engine_core::layers::controller_of;
use engine_core::stack::Target;
use engine_core::testing::Scenario;
use engine_core::turn::Step;
use engine_core::zones::Zone::{Battlefield, Hand};
use engine_core::{ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, Response};
use harness::script::Script;
use harness::{forge_test_blockers, forge_test_catalog};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const UNIT: &str =
    "Name:Test Banner Guard\nManaCost:0\nTypes:Artifact Creature Golem\nPT:1/2\nOracle:";
const TAKE: &str = "Name:Test Banner Transfer\nManaCost:0\nTypes:Instant\nA:SP$ GainControl | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const KILL: &str = "Name:Test Banner Remove\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const TRICK: &str = "Name:Test Banner Rescue\nManaCost:0\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 3 | SpellDescription$ Text.\nOracle:Text.";

fn game(extra: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[UNIT, TAKE, KILL, TRICK, extra], &[]),
        213,
    );
    for p in [A, B, C] {
        sc.library(p, "Forest", 12);
    }
    sc.turn(A, Step::BeginningOfCombat);
    sc
}

fn damage(effect: &str) -> String {
    format!(
        "Name:Test Banner Rider\nManaCost:0\nTypes:Creature Knight\nPT:2/2\nT:Mode$ DamageDone | ValidSource$ Card.Self | ValidTarget$ Player | CombatDamage$ True | Execute$ Trigger\nSVar:Trigger:DB$ {effect}\nOracle:Text."
    )
}

fn phase(condition: &str, effect: &str) -> String {
    format!(
        "Name:Test Banner Tax\nManaCost:0\nTypes:Enchantment\nT:Mode$ Phase | Phase$ End of Turn | ValidPlayer$ Opponent | TriggerZones$ Battlefield {condition} | Execute$ Trigger\nSVar:Trigger:DB$ {effect}\nOracle:Text."
    )
}

fn hit(s: &mut Script) {
    s.pass_all().pick("attack", |_, o| {
        matches!(o, OptionDesc::Attack { defender: C, .. })
    });
    s.pass_all();
    while s.kind() == ChoiceKind::DeclareBlockers {
        s.respond(Response::Pick(vec![]));
    }
    s.pass_all();
    assert_eq!(s.st.player(C).life, 38);
}

fn targets(s: &Script) -> Vec<ObjectId> {
    s.options()
        .iter()
        .filter_map(|o| match o {
            OptionDesc::Target {
                target: Target::Object(id),
            } => Some(*id),
            _ => None,
        })
        .collect()
}

#[test]
fn cr_603_3d_and_608_2b_one_target_from_two_alternatives_and_recheck_control() {
    for transfer in [false, true] {
        let mut sc = game(&damage(
            "Tap | ValidTgts$ Artifact.ControlledBy TriggeredTarget,Creature.ControlledBy TriggeredTarget",
        ));
        let rider = sc.card(A, Battlefield, "Test Banner Rider");
        sc.card(B, Battlefield, "Test Banner Guard");
        let victim = sc.card(C, Battlefield, "Test Banner Guard");
        sc.cards(A, Hand, &["Test Banner Transfer", "Test Banner Remove"]);
        let mut s = Script::new(sc.build());
        hit(&mut s);
        assert_eq!(targets(&s), vec![victim]);
        s.target_object(victim);
        if transfer {
            s.cast("Test Banner Transfer").target_object(victim);
        } else {
            s.cast("Test Banner Remove").target_object(rider);
        }
        s.pass_all().pass_all();
        assert_eq!(s.st.object(victim).tapped, !transfer);
        assert_eq!(controller_of(&s.st, victim), if transfer { A } else { C });
    }
}

#[test]
fn cr_611_2c_gain_control_uses_only_the_damaged_players_current_set() {
    let mut sc = game(&damage(
        "GainControl | AllValid$ Artifact.ControlledBy TriggeredTarget | NewController$ You",
    ));
    sc.card(A, Battlefield, "Test Banner Rider");
    let other = sc.card(B, Battlefield, "Test Banner Guard");
    let victim = sc.card(C, Battlefield, "Test Banner Guard");
    let mut s = Script::new(sc.build());
    hit(&mut s);
    s.pass_all();
    assert_eq!(controller_of(&s.st, other), B);
    assert_eq!(controller_of(&s.st, victim), A);
}

#[test]
fn cr_608_2h_count_the_step_players_permanents_at_resolution() {
    let mut sc = game(&phase(
        "",
        "DealDamage | Defined$ TriggeredPlayer | NumDmg$ X\nSVar:X:Count$Valid Artifact.ControlledBy TriggeredPlayer",
    ));
    sc.turn(B, Step::PostcombatMain);
    sc.card(A, Battlefield, "Test Banner Tax");
    sc.card(A, Battlefield, "Test Banner Guard");
    sc.card(C, Battlefield, "Test Banner Guard");
    sc.card(B, Battlefield, "Test Banner Guard");
    let gone = sc.card(B, Battlefield, "Test Banner Guard");
    sc.card(B, Hand, "Test Banner Remove");
    let mut s = Script::new(sc.build());
    s.pass_all();
    assert_eq!(s.st.turn.step, Step::End);
    s.cast("Test Banner Remove")
        .target_object(gone)
        .pass_all()
        .pass_all();
    assert_eq!(s.st.player(B).life, 39);
    assert_eq!(s.st.player(A).life, 40);
    assert_eq!(s.st.player(C).life, 40);
}

#[test]
fn cr_603_4_hand_count_at_trigger_and_resolution() {
    for spends in [false, true] {
        let mut sc = game(&phase(
            "| IsPresent$ Card.ControlledBy TriggeredPlayer | PresentZone$ Hand | PresentCompare$ GE1",
            "DealDamage | Defined$ TriggeredPlayer | NumDmg$ 2",
        ));
        sc.turn(B, Step::PostcombatMain);
        sc.card(A, Battlefield, "Test Banner Tax");
        sc.card(B, Hand, "Test Banner Rescue");
        sc.cards(C, Hand, &["Test Banner Rescue", "Test Banner Rescue"]);
        let mut s = Script::new(sc.build());
        s.pass_all();
        if spends {
            s.cast("Test Banner Rescue").pass_all();
        }
        s.pass_all();
        assert_eq!(s.st.player(B).life, if spends { 43 } else { 38 });
        assert_eq!(s.st.player(C).life, 40);
    }
}

#[test]
fn cr_603_4_and_608_2c_intervening_and_instruction_conditions_have_distinct_timings() {
    for intervening in [false, true] {
        let tax = "DealDamage | Defined$ TriggeredPlayer | NumDmg$ 2";
        let text = if intervening {
            phase(
                "| IsPresent$ Artifact.ControlledBy TriggeredPlayer | PresentCompare$ EQ0",
                tax,
            )
        } else {
            phase(
                "",
                &format!(
                    "{tax} | ConditionPresent$ Artifact.ControlledBy TriggeredPlayer | ConditionCompare$ EQ0"
                ),
            )
        };
        let mut sc = game(&text);
        sc.turn(B, Step::PostcombatMain);
        sc.card(A, Battlefield, "Test Banner Tax");
        sc.card(C, Battlefield, "Test Banner Guard");
        let gone = sc.card(B, Battlefield, "Test Banner Guard");
        sc.card(B, Hand, "Test Banner Remove");
        let mut s = Script::new(sc.build());
        s.pass_all();
        s.cast("Test Banner Remove").target_object(gone).pass_all();
        if !intervening {
            s.pass_all();
        }
        assert_eq!(s.st.player(B).life, if intervening { 40 } else { 38 });
    }
}

#[test]
fn only_the_right_event_can_name_a_controller() {
    for effect in [
        "Tap | ValidTgts$ Creature.ControlledBy TriggeredPlayer",
        "Tap | ValidTgts$ Creature.YouCtrl+ControlledBy TriggeredTarget",
        "Tap | ValidTgts$ Creature.ControlledBy TriggeredActivator",
        "TapAll | ValidCards$ Artifact,Creature.ControlledBy TriggeredTarget",
        "GainControl | AllValid$ Artifact.ControlledBy TriggeredTarget | AddKWs$ Haste",
    ] {
        assert!(!forge_test_blockers(&damage(effect)).is_empty(), "{effect}");
    }
    for condition in [
        "| IsPresent$ Creature.ControlledBy TriggeredPlayer | PresentZone$ Hand",
        "| IsPresent$ Card.ControlledBy TriggeredPlayer | PresentZone$ Library",
        "| IsPresent$ Artifact.OppCtrl+ControlledBy TriggeredPlayer",
        "| IsPresent$ Artifact.ControlledBy TriggeredTarget",
    ] {
        assert!(
            !forge_test_blockers(&phase(condition, "GainLife | LifeAmount$ 1")).is_empty(),
            "{condition}"
        );
    }
    assert!(!forge_test_blockers("Name:Test Banner Failure\nManaCost:0\nTypes:Instant\nA:SP$ Tap | ValidTgts$ Creature.ControlledBy TriggeredPlayer | SpellDescription$ Text.\nOracle:Text.").is_empty());
}

#[test]
fn cr_608_2h_only_remove_the_step_players_counters() {
    let mut sc = game(&phase(
        "",
        "RemoveCounterAll | CounterType$ P1P1 | AllCounters$ True | ValidCards$ Creature.ControlledBy TriggeredPlayer",
    ));
    sc.turn(B, Step::PostcombatMain);
    sc.card(A, Battlefield, "Test Banner Tax");
    let kept = sc.card(C, Battlefield, "Test Banner Guard");
    let lost = sc.card(B, Battlefield, "Test Banner Guard");
    for card in [kept, lost] {
        sc.counters(card, card_model::CounterKind::PlusOne, 2);
    }
    let mut s = Script::new(sc.build());
    s.pass_all().pass_all();
    assert_eq!(
        s.st.object(kept)
            .counters_of(card_model::CounterKind::PlusOne),
        2
    );
    assert_eq!(
        s.st.object(lost)
            .counters_of(card_model::CounterKind::PlusOne),
        0
    );
}

#[test]
fn cr_603_2_the_event_player_and_damage_amount_can_both_be_used() {
    let mut sc = game(&damage(
        "DamageAll | NumDmg$ X | ValidCards$ Creature.ControlledBy TriggeredTarget\nSVar:X:TriggerCount$DamageAmount",
    ));
    sc.card(A, Battlefield, "Test Banner Rider");
    let other = sc.card(B, Battlefield, "Test Banner Guard");
    let first = sc.card(C, Battlefield, "Test Banner Guard");
    let second = sc.card(C, Battlefield, "Test Banner Guard");
    let mut s = Script::new(sc.build());
    hit(&mut s);
    s.pass_all();
    assert!(s.st.zones.battlefield.contains(&other));
    for id in [first, second] {
        assert!(!s.st.zones.battlefield.contains(&id));
    }
}
