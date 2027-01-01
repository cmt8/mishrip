//! D-168. Two target clauses within one zone-change instruction.
//! See docs/rules-notes/d168-paired-moves.md.
use engine_core::events::Event;
use engine_core::testing::Scenario;
use engine_core::turn::Step;
use engine_core::zones::Zone;
use engine_core::{GameConfig, PlayerId};
use harness::{forge_test_catalog, script::Script};

const P0: PlayerId = PlayerId(0);
const P1: PlayerId = PlayerId(1);

fn paired(action: &str, text: &str) -> Script {
    let spell = format!(
        "Name:Test Paired Sweep\nManaCost:U\nTypes:Instant\n\
         A:SP$ {action} | ValidTgts$ Creature | SubAbility$ Second | SpellDescription$ {text}\n\
         SVar:Second:DB$ {action} | ValidTgts$ Artifact\nOracle:{text}"
    );
    let watcher = "Name:Test Paired Sentinel\nManaCost:1\nTypes:Artifact Creature Construct\nPT:1/1\n\
         T:Mode$ ChangesZone | Origin$ Battlefield | Destination$ Any | ValidCard$ Creature.Other | TriggerZones$ Battlefield | Execute$ Gain | TriggerDescription$ Text.\n\
         SVar:Gain:DB$ GainLife | LifeAmount$ 1\nOracle:Text.";
    let other = "Name:Test Paired Bell\nManaCost:2\nTypes:Artifact Creature Construct\nPT:1/1\nOracle:Text.";
    let save = "Name:Test Paired Rescue\nManaCost:U\nTypes:Instant\n\
                A:SP$ ChangeZone | Origin$ Battlefield | Destination$ Hand | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
    let db = forge_test_catalog(&[&spell, watcher, other, save], &[]);
    let mut sc = Scenario::new(GameConfig::commander(2), db, 23);
    for p in [P0, P1] {
        sc.library(p, "Forest", 20);
    }
    sc.turn(P0, Step::PrecombatMain);
    sc.cards(
        P0,
        Zone::Battlefield,
        &["Island", "Island", "Test Paired Sentinel"],
    );
    sc.card(P1, Zone::Battlefield, "Test Paired Bell");
    sc.cards(P0, Zone::Hand, &["Test Paired Sweep", "Test Paired Rescue"]);
    Script::new(sc.build())
}

const RETURN: &str = "ChangeZone | Origin$ Battlefield | Destination$ Hand";
const EXILE: &str = "ChangeZone | Origin$ Battlefield | Destination$ Exile";

#[test]
fn a_departing_creature_sees_the_other_leave_only_if_it_is_one_instruction() {
    for (action, text, zone, together) in [
        (
            RETURN,
            "Return target creature and target artifact to their owners' hands.",
            Zone::Hand,
            true,
        ),
        (
            EXILE,
            "Exile target creature and target artifact.",
            Zone::Exile,
            true,
        ),
        (
            "Destroy",
            "Destroy target creature and target artifact.",
            Zone::Graveyard,
            true,
        ),
        (
            "Destroy",
            "Destroy target creature. Then destroy target artifact.",
            Zone::Graveyard,
            false,
        ),
    ] {
        let mut s = paired(action, text);
        s.cast("Test Paired Sweep")
            .target("Test Paired Sentinel")
            .target("Test Paired Bell")
            .pay()
            .pass_all();
        assert!(s.find(P0, zone, "Test Paired Sentinel").is_some());
        assert!(s.find(P1, zone, "Test Paired Bell").is_some());
        assert_eq!(
            s.count(|e| matches!(e, Event::Triggered { .. })),
            usize::from(together),
            "{text}"
        );
    }
}

#[test]
fn one_artifact_creature_can_fill_both_slots_but_leaves_only_once() {
    let mut s = paired(EXILE, "Exile target creature and target artifact.");
    s.cast("Test Paired Sweep")
        .target("Test Paired Bell")
        .target("Test Paired Bell")
        .pay()
        .pass_all();
    assert!(s.find(P1, Zone::Exile, "Test Paired Bell").is_some());
    assert_eq!(
        s.count(|e| matches!(
            e,
            Event::ZoneChange {
                from: Zone::Battlefield,
                ..
            }
        )),
        1
    );
    assert_eq!(s.count(|e| matches!(e, Event::Triggered { .. })), 1);
}

#[test]
fn a_remaining_legal_target_is_still_affected() {
    let mut s = paired(EXILE, "Exile target creature and target artifact.");
    s.cast("Test Paired Sweep")
        .target("Test Paired Sentinel")
        .target("Test Paired Bell")
        .pay();
    s.cast("Test Paired Rescue")
        .target("Test Paired Sentinel")
        .pay()
        .pass_all()
        .pass_all();
    assert!(s.find(P0, Zone::Hand, "Test Paired Sentinel").is_some());
    assert!(s.find(P1, Zone::Exile, "Test Paired Bell").is_some());
}

#[test]
fn a_single_target_group_keeps_its_optional_second_slot_in_the_text() {
    let spell = "Name:Test Paired Group\nManaCost:2 G\nTypes:Instant\n\
                 A:SP$ Destroy | ValidTgts$ Artifact | TargetMin$ 1 | TargetMax$ 2 | SpellDescription$ Text.\nOracle:Text.";
    let db = forge_test_catalog(&[spell], &[]);
    let text = card_model::describe::rules_text(db.get(db.find("Test Paired Group").unwrap()));
    assert!(text[0].contains("one to two"), "{text:?}");
}
