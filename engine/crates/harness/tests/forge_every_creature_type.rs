//! D-350. CR 205.3m and 613.1d (2026-11-06).
//! See docs/rules-notes/d350-every-creature-type.md.
use card_model::{CardType, Keyword};
use engine_core::layers::chars;
use engine_core::testing::Scenario;
use engine_core::turn::Step;
use engine_core::zones::Zone::{Battlefield, Graveyard, Hand, Library};
use engine_core::{ChoiceKind, GameConfig, PlayerId, Response, player_view};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const ORB: &str = "Name:Test Vivid Orb\nManaCost:0\nTypes:Artifact\n\
    S:Mode$ Continuous | Affected$ Creature.YouCtrl | AffectedZone$ All | AddAllCreatureTypes$ True | Description$ Text.\nOracle:Text.";
const CRAB: &str = "Name:Test Vivid Crab\nManaCost:0\nTypes:Creature Crab\nPT:1/3\nOracle:";
const FORGE: &str = "Name:Test Vivid Forge\nManaCost:0\nTypes:Enchantment\n\
    S:Mode$ Continuous | Affected$ Creature.Elf+YouCtrl | AddType$ Artifact | Description$ Text.\nOracle:Text.";
const STRIP: &str = "Name:Test Quiet Tide\nManaCost:0\nTypes:Instant\n\
    A:SP$ Animate | ValidTgts$ Creature | RemoveCreatureTypes$ True | Types$ Frog | SpellDescription$ Text.\nOracle:Text.";
const SMASH: &str = "Name:Test Cloud Hammer\nManaCost:0\nTypes:Instant\n\
    A:SP$ Destroy | ValidTgts$ Artifact | SpellDescription$ Text.\nOracle:Text.";
const HILL: &str = "Name:Test Vivid Hill\nManaCost:no cost\nTypes:Land\n\
    A:AB$ Animate | Cost$ 0 | Defined$ Self | Types$ Creature | AddAllCreatureTypes$ True | Power$ 2 | Toughness$ 3 | SpellDescription$ Text.\nOracle:Text.";
const SHIFT: &str = "Name:Test Vivid Wind\nManaCost:0\nTypes:Instant\n\
    A:SP$ AnimateAll | ValidCards$ Creature.YouCtrl | Power$ 3 | Toughness$ 4 | AddAllCreatureTypes$ True | SpellDescription$ Text.\nOracle:Text.";

fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[ORB, CRAB, FORGE, STRIP, SMASH, HILL, SHIFT], &[]),
        350,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 10);
    }
    sc.turn(A, Step::PrecombatMain);
    sc
}

#[test]
fn cr_611_3a_all_zones_and_public_type_information_without_changeling() {
    let mut sc = scene();
    let orb = sc.card(A, Battlefield, "Test Vivid Orb");
    let dead = sc.card(A, Graveyard, "Test Vivid Crab");
    let held = sc.card(A, Hand, "Test Vivid Crab");
    let library = sc.card(A, Library, "Test Vivid Crab");
    let theirs = sc.card(B, Graveyard, "Test Vivid Crab");
    sc.card(A, Hand, "Test Cloud Hammer");
    let mut s = Script::new(sc.build());
    for id in [dead, held, library] {
        let c = chars(&s.st, id);
        assert!(c.has_subtype("Elf") && c.has_subtype("Time Lord") && c.has_subtype("Crab"));
        assert!(!c.has(Keyword::Changeling));
        assert!(!c.has_subtype("Equipment"));
    }
    assert!(!chars(&s.st, theirs).all_creature_types);
    assert!(
        player_view(&s.st, A)
            .hand
            .iter()
            .find(|o| o.id == held)
            .unwrap()
            .all_creature_types
    );
    let v = player_view(&s.st, B);
    assert!(v.players[0].graveyard[0].all_creature_types);
    assert!(v.hand.is_empty());
    s.cast("Test Vivid Crab").pay();
    let spell = s.st.stack.last().unwrap().id;
    assert!(chars(&s.st, spell).has_subtype("Elf"));
    let mut copy = Script::new(load_json(&save_json(&s.st)).unwrap());
    for game in [&mut s, &mut copy] {
        game.pass_all();
        let creature = game.find(A, Battlefield, "Test Vivid Crab").unwrap();
        assert!(chars(&game.st, creature).all_creature_types);
        game.cast("Test Cloud Hammer")
            .target_object(orb)
            .pay()
            .pass_all();
        for id in [dead, creature, library] {
            assert!(!chars(&game.st, id).all_creature_types);
        }
    }
    assert_eq!(s.st.state_hash(), copy.st.state_hash());
}

#[test]
fn cr_613_8a_subtype_dependency_and_later_type_replacement() {
    let mut sc = scene();
    sc.card(A, Battlefield, "Test Vivid Forge");
    sc.card(A, Battlefield, "Test Vivid Orb");
    let creature = sc.card(A, Battlefield, "Test Vivid Crab");
    sc.card(A, Hand, "Test Quiet Tide");
    let mut s = Script::new(sc.build());
    assert!(chars(&s.st, creature).is(CardType::Artifact));
    s.cast("Test Quiet Tide")
        .target_object(creature)
        .pay()
        .pass_all();
    let c = chars(&s.st, creature);
    assert!(c.has_subtype("Frog"));
    assert!(!c.has_subtype("Elf"));
    assert!(!c.is(CardType::Artifact));
}

#[test]
fn cr_205_3d_animated_land_has_all_creature_types_for_one_turn() {
    let mut sc = scene();
    let land = sc.card(A, Battlefield, "Test Vivid Hill");
    let mut s = Script::new(sc.build());
    assert!(!chars(&s.st, land).has_subtype("Elf"));
    s.activate("Test Vivid Hill").pay().pass_all();
    let c = chars(&s.st, land);
    assert!(c.is(CardType::Land) && c.is(CardType::Creature));
    assert!(c.has_subtype("Elf") && !c.has_subtype("Forest"));
    assert_eq!((c.power, c.toughness), (Some(2), Some(3)));
    for _ in 0..60 {
        if s.st.turn.active == B {
            break;
        }
        match s.kind() {
            ChoiceKind::Priority => s.pass(),
            ChoiceKind::DeclareAttackers => s.respond(Response::Pick(vec![])),
            other => panic!("{other:?}"),
        };
    }
    let c = chars(&s.st, land);
    assert!(c.is(CardType::Land));
    assert!(!c.is(CardType::Creature) && !c.all_creature_types);
}

#[test]
fn cr_611_2c_animation_uses_original_set_and_does_not_reach_later_creatures() {
    let mut sc = scene();
    let mine = sc.card(A, Battlefield, "Test Vivid Crab");
    let other = sc.card(B, Battlefield, "Test Vivid Crab");
    sc.cards(A, Hand, &["Test Vivid Wind", "Test Vivid Crab"]);
    let mut s = Script::new(sc.build());
    s.cast("Test Vivid Wind").pay().pass_all();
    s.cast("Test Vivid Crab").pay().pass_all();
    let new = *s.st.zones.battlefield.last().unwrap();
    let c = chars(&s.st, mine);
    assert!(c.all_creature_types);
    assert_eq!((c.power, c.toughness), (Some(3), Some(4)));
    for id in [new, other] {
        assert_ne!(id, mine);
        assert!(!chars(&s.st, id).all_creature_types);
    }
}

#[test]
fn reject_unhandled_values_and_competing_type_changes() {
    for bad in [
        ORB.replace("AddAllCreatureTypes$ True", "AddAllCreatureTypes$ False"),
        HILL.replace("AddAllCreatureTypes$ True", "AddAllCreatureTypes$ Unknown"),
        SHIFT.replace(
            "AddAllCreatureTypes$ True",
            "AddAllCreatureTypes$ True | RemoveCreatureTypes$ True",
        ),
        ORB.replace("AffectedZone$ All", "AffectedZone$ Stack"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

#[test]
fn cr_611_2c_combined_bonus_and_type_use_one_set() {
    let wind = "Name:Test First Wind\nManaCost:0\nTypes:Instant\n\
        A:SP$ PumpAll | ValidCards$ Creature.YouCtrl | NumAtt$ +1 | SubAbility$ Shape | SpellDescription$ Creatures you control get +1/+0 and gain all creature types until end of turn.\n\
        SVar:Shape:DB$ AnimateAll | ValidCards$ Creature.YouCtrl | AddAllCreatureTypes$ True\nOracle:Text.";
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[CRAB, wind], &[]),
        351,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    sc.turn(A, Step::PrecombatMain);
    let crab = sc.card(A, Battlefield, "Test Vivid Crab");
    sc.card(A, Hand, "Test First Wind");
    let mut s = Script::new(sc.build());
    s.cast("Test First Wind").pay().pass_all();
    assert_eq!(
        s.count(|e| matches!(e, engine_core::Event::ContinuousEffectBegan { .. })),
        1
    );
    let c = chars(&s.st, crab);
    assert_eq!(c.power, Some(2));
    assert!(c.all_creature_types);
}
