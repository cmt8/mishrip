//! D-131. One trigger event with alternatives for its object.
//! Invented cards through the Forge compiler. See docs/rules-notes/d131-trigger-alternatives.md.
use engine_core::testing::Scenario;
use engine_core::turn::Step;
use engine_core::zones::Zone;
use engine_core::{GameConfig, PlayerId, Primitive, Response};
use harness::script::Script;
use harness::{forge_test_blockers, forge_test_catalog};

const P0: PlayerId = PlayerId(0);
const P1: PlayerId = PlayerId(1);
const UNIT: &str = "Name:Test Unit\nManaCost:U\nTypes:Artifact Creature Golem\nPT:1/1\nOracle:";
const STONE: &str = "Name:Test Pebble\nManaCost:U\nTypes:Artifact\nOracle:";
const SCOUT: &str = "Name:Test Surveyor\nManaCost:U\nTypes:Creature Elf Scout\nPT:2/2\nOracle:";
const SWEEP: &str = "Name:Test Clear Field\nManaCost:U\nTypes:Sorcery\n\
    A:SP$ DestroyAll | ValidCards$ Artifact,Creature | SpellDescription$ Text.\nOracle:Text.";

fn watch(filter: &str) -> String {
    format!(
        "Name:Test Outpost\nManaCost:U\nTypes:Artifact Creature Construct\nPT:1/1\n\
        T:Mode$ ChangesZone | Origin$ Battlefield | Destination$ Graveyard | ValidCard$ {filter} | TriggerZones$ Battlefield | Execute$ Record | TriggerDescription$ Text.\n\
        SVar:Record:DB$ GainLife | LifeAmount$ 1\nOracle:Text."
    )
}

fn sweep(filter: &str, expected: usize) {
    let watcher = watch(filter);
    let cat = forge_test_catalog(&[&watcher, UNIT, STONE, SCOUT, SWEEP], &[]);
    let mut sc = Scenario::new(GameConfig::commander(2), cat, 131);
    for p in [P0, P1] {
        sc.library(p, "Island", 12);
        sc.cards(
            p,
            Zone::Battlefield,
            &["Test Unit", "Test Pebble", "Test Surveyor"],
        );
    }
    sc.cards(P0, Zone::Battlefield, &["Island", "Test Outpost"]);
    sc.card(P0, Zone::Hand, "Test Clear Field");
    sc.turn(P0, Step::PrecombatMain);
    let mut s = Script::new(sc.build());
    s.cast("Test Clear Field")
        .pay()
        .pass_all()
        .keep_graveyard_order();
    if matches!(s.decision().prim, Primitive::Order) {
        s.respond(Response::Order((0..s.options().len()).collect()));
    }
    assert_eq!(s.st.stack.len(), expected, "{filter}");
    for _ in 0..expected {
        s.pass_all();
    }
    assert!(s.st.stack.is_empty());
    assert_eq!(s.st.player(P0).life, 40 + expected as i32);
}

// CR 603.2c, 603.10a (2026-11-06). The Construct and Golem each match
// twice but die once. Excluding the watcher reduces four triggers to three.
#[test]
fn cr_603_2c_one_ability_per_qualifying_object() {
    sweep("Artifact.YouCtrl,Creature.YouCtrl", 4);
    sweep("Creature.Other+YouCtrl,Artifact.Other+YouCtrl", 3);
    sweep("Creature.Elf+YouCtrl,Creature.Scout+YouCtrl", 1);
}

// CR 603.2c (2026-11-06). The source always matches once, including
// when it qualifies by both of the other branches too.
#[test]
fn cr_603_2c_this_or_another() {
    sweep("Card.Self,Creature.YouCtrl", 3);
    sweep("Artifact.YouCtrl,Card.Self,Creature.Other+YouCtrl", 4);
    sweep("Card.Self,Card.IsCommander+YouCtrl", 1);
}

#[test]
fn unsupported_alternatives_stay_blocked() {
    for filter in [
        "Creature.YouCtrl,Card.Self+untapped",
        "Artifact.YouCtrl,Creature.UnknownProperty",
    ] {
        let b = forge_test_blockers(&watch(filter));
        assert!(!b.is_empty(), "{filter}");
    }
}

// CR 603.2c. Each branch keeps its own conditions. An artifact creature
// that satisfies both branches still qualifies just once.
#[test]
fn cr_603_2c_distinct_branches() {
    sweep("Artifact.YouCtrl,Creature.OppCtrl", 5);
    sweep("Artifact.YouCtrl,Creature.YouCtrl+powerLE1", 3);
    sweep("Creature.YouCtrl+powerLE1,Creature.YouCtrl+toughnessLE1", 2);
}

// CR 603.2d (2026-11-06). One extra trigger even when the source has both
// of the qualifying subtypes. Self is excluded only from the Scout branch.
#[test]
fn cr_603_2d_source_meeting_two_alternatives() {
    let banner = "Name:Test Trail Badge\nManaCost:U\nTypes:Creature Scout\nPT:2/2\n\
        S:Mode$ Panharmonicon | ValidCard$ Elf.YouCtrl,Scout.Other+YouCtrl | Description$ Text.\n\
        T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ Mark | TriggerDescription$ Text.\n\
        SVar:Mark:DB$ GainLife | LifeAmount$ 1\nOracle:Text.";
    let ranger = "Name:Test Trail Guide\nManaCost:U\nTypes:Creature Elf Scout\nPT:1/1\n\
        T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ Mark | TriggerDescription$ Text.\n\
        SVar:Mark:DB$ GainLife | LifeAmount$ 3\nOracle:Text.";
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[banner, ranger], &[]),
        131,
    );
    for p in [P0, P1] {
        sc.library(p, "Island", 12);
    }
    sc.cards(P0, Zone::Battlefield, &["Island", "Island"]);
    sc.cards(P0, Zone::Hand, &["Test Trail Badge", "Test Trail Guide"]);
    sc.turn(P0, Step::PrecombatMain);
    let mut s = Script::new(sc.build());
    s.cast("Test Trail Badge").pay().pass_all().pass_all();
    assert_eq!(s.st.player(P0).life, 41);
    s.cast("Test Trail Guide").pay().pass_all();
    if matches!(s.decision().prim, Primitive::Order) {
        s.respond(Response::Order((0..s.options().len()).collect()));
    }
    assert_eq!(s.st.stack.len(), 2);
    s.pass_all().pass_all();
    assert_eq!(s.st.player(P0).life, 47);
}

// CR 603.2c, 701.26a (2026-11-06). Tapping a basic land you control
// satisfies both branches and triggers this ability once.
#[test]
fn cr_603_2c_tapped_land_matches_both() {
    let bell = "Name:Test Bell\nManaCost:U\nTypes:Artifact\n\
        T:Mode$ Taps | ValidCard$ Land.YouCtrl,Land.Basic | TriggerZones$ Battlefield | Execute$ Mark | TriggerDescription$ Text.\n\
        SVar:Mark:DB$ GainLife | LifeAmount$ 1\nOracle:Text.";
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[bell, STONE], &[]),
        131,
    );
    sc.cards(P0, Zone::Battlefield, &["Island", "Test Bell"]);
    sc.card(P0, Zone::Hand, "Test Pebble");
    sc.turn(P0, Step::PrecombatMain);
    let mut s = Script::new(sc.build());
    s.cast("Test Pebble").pay();
    assert_eq!(s.st.stack.len(), 2);
    s.pass_all().pass_all();
    assert_eq!(s.st.player(P0).life, 41);
}

// CR 614.5 (2026-11-06). A source matching two colors is one source.
// A replacement can also inspect an instant on the stack.
#[test]
fn cr_614_5_damage_source_matches_once() {
    let plus = "Name:Test Hot Spot\nManaCost:U\nTypes:Enchantment\n\
        R:Event$ DamageDone | ActiveZones$ Battlefield | ValidSource$ Instant.Blue+YouCtrl,Instant.Red+YouCtrl | ValidTarget$ Permanent,Player | ReplaceWith$ More | Description$ Text.\n\
        SVar:More:DB$ ReplaceEffect | VarName$ DamageAmount | VarValue$ X\n\
        SVar:X:ReplaceCount$DamageAmount/Plus.2\nOracle:Text.";
    let ping = "Name:Test Flare\nManaCost:U R\nTypes:Instant\n\
        A:SP$ DealDamage | ValidTgts$ Opponent | NumDmg$ 1 | SpellDescription$ Text.\nOracle:Text.";
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[plus, ping], &[]),
        131,
    );
    sc.cards(
        P0,
        Zone::Battlefield,
        &["Island", "Mountain", "Test Hot Spot"],
    );
    sc.card(P0, Zone::Hand, "Test Flare");
    sc.turn(P0, Step::PrecombatMain);
    let mut s = Script::new(sc.build());
    s.cast("Test Flare").target_player(P1).pay().pass_all();
    assert_eq!(s.st.player(P1).life, 37);
    let triggered = "Name:Test Unknown Heat\nManaCost:U\nTypes:Enchantment\n\
        T:Mode$ DamageDoneOnce | ValidSource$ Instant.YouCtrl,Sorcery.YouCtrl | TriggerZones$ Battlefield | Execute$ Mark | TriggerDescription$ Text.\n\
        SVar:Mark:DB$ GainLife | LifeAmount$ 1\nOracle:Text.";
    assert!(
        forge_test_blockers(triggered)
            .iter()
            .any(|b| b == "trig:damage by a spell")
    );
}

// CR 603.10a, 701.21a. The watcher was itself sacrificed for its
// activated ability. It sees itself exactly once, using its old identity.
#[test]
fn cr_603_10a_sacrificed_source_sees_itself() {
    for (filter, expected) in [
        ("Card.Self", 2),
        ("Card.Self,Artifact.Other", 2),
        ("Card.Self,Artifact", 2),
        ("Artifact.Other", 1),
    ] {
        let lamp = format!(
            "Name:Test Signal Lamp\nManaCost:U\nTypes:Artifact\n\
            T:Mode$ Sacrificed | ValidPlayer$ You | ValidCard$ {filter} | TriggerZones$ Battlefield | Execute$ Mark | TriggerDescription$ Text.\n\
            SVar:Mark:DB$ GainLife | LifeAmount$ 3\n\
            A:AB$ GainLife | Cost$ Sac<1/CARDNAME> | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text."
        );
        let mut sc = Scenario::new(
            GameConfig::commander(2),
            forge_test_catalog(&[&lamp], &[]),
            131,
        );
        sc.card(P0, Zone::Battlefield, "Test Signal Lamp");
        sc.turn(P0, Step::PrecombatMain);
        let mut s = Script::new(sc.build());
        s.activate("Test Signal Lamp").pay();
        assert_eq!(s.st.stack.len(), expected, "{filter}");
        if expected == 2 {
            s.pass_all();
            assert_eq!(s.st.player(P0).life, 43);
        }
        s.pass_all();
        assert_eq!(s.st.player(P0).life, if expected == 2 { 44 } else { 41 });
    }
}
