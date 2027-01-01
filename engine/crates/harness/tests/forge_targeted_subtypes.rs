//! D-1077. Targeted permanents with a given subtype.
use card_model::describe::rules_text;
use engine_core::{
    GameConfig, PlayerId, Primitive, Response, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const GUARD: &str = "Name:Test Reef Guard\nManaCost:0\nTypes:Creature Fish\nPT:3/4\n\
T:Mode$ BecomesTarget | ValidTarget$ Fish.YouCtrl+inZoneBattlefield | ValidSource$ SpellAbility.OppCtrl | TriggerZones$ Battlefield | Execute$ Bite | TriggerDescription$ Text.\n\
SVar:Bite:DB$ DealDamage | Defined$ TriggeredSourceController | NumDmg$ 2\nOracle:Text.";
const FIGHT: &str = "Name:Test Reef Wrestler\nManaCost:0\nTypes:Creature Crab\nPT:4/6\n\
T:Mode$ BecomesTarget | ValidTarget$ Creature.inZoneBattlefield+YouCtrl | ValidSource$ Spell | TriggerZones$ Battlefield | Execute$ Duel | TriggerDescription$ Text.\n\
SVar:Duel:DB$ Fight | Defined$ Self | TargetMin$ 0 | TargetMax$ 1 | ValidTgts$ Creature.YouDontCtrl\nOracle:Text.";
const ROCK: &str = "Name:Test Reef Rock\nManaCost:0\nTypes:Kindred Artifact Fish\nOracle:";
const CUB: &str = "Name:Test Reef Cub\nManaCost:0\nTypes:Creature Bear\nPT:1/2\nOracle:";
const TAP: &str = "Name:Test Reef Staff\nManaCost:0\nTypes:Artifact\nA:AB$ Tap | Cost$ T | ValidTgts$ Permanent | SpellDescription$ Text.\nOracle:Text.";
const WAVE: &str = "Name:Test Reef Wave\nManaCost:0\nTypes:Instant\nA:SP$ Tap | ValidTgts$ Permanent | SpellDescription$ Text.\nOracle:Text.";
const COVER: &str = "Name:Test Reef Cloud\nManaCost:0\nTypes:Artifact\nS:Mode$ Continuous | Affected$ You | AddKeyword$ Hexproof | Description$ Text.\nOracle:Text.";
fn board(watch: &str) -> Script {
    let mut sc = Scenario::new(
        GameConfig::free_for_all(3),
        forge_test_catalog(&[GUARD, FIGHT, ROCK, CUB, TAP, WAVE, COVER], &[]),
        1077,
    );
    sc.turn(B, Step::PrecombatMain);
    for p in [A, B, C] {
        sc.library(p, "Island", 8);
        sc.cards(
            p,
            Battlefield,
            &["Test Reef Cub", "Test Reef Rock", "Test Reef Staff"],
        );
        sc.card(p, Hand, "Test Reef Wave");
    }
    sc.card(A, Battlefield, watch);
    sc.card(B, Battlefield, "Test Reef Cloud");
    Script::new(sc.build())
}
#[test]
fn both_a_kindred_permanent_and_the_source_match_and_damage_does_not_target() {
    for ability in [false, true] {
        let mut s = board("Test Reef Guard");
        let guard = s.find(A, Battlefield, "Test Reef Guard").unwrap();
        let text = rules_text(s.st.card_def(guard)).join(" ");
        assert!(
            text.contains("a Fish you control") && text.contains("2 damage to that player"),
            "{text}"
        );
        if ability {
            let rock = s.find(A, Battlefield, "Test Reef Rock").unwrap();
            s.activate("Test Reef Staff").target_object(rock);
        } else {
            s.cast("Test Reef Wave").target_object(guard);
        }
        assert_eq!(s.st.stack.len(), 2);
        s.st = load_json(&save_json(&s.st)).unwrap();
        s.pass_all().pass_all();
        assert_eq!(s.st.player(B).life, 18);
        assert_eq!(s.st.player(C).life, 20);
    }
}
#[test]
fn only_your_fish_and_opponents_targeting_them() {
    for (by, p, name) in [
        (B, C, "Test Reef Rock"),
        (B, A, "Test Reef Cub"),
        (A, A, "Test Reef Guard"),
    ] {
        let mut s = board("Test Reef Guard");
        if by == A {
            s.pass().pass();
        }
        let object = s.find(p, Battlefield, name).unwrap();
        s.cast("Test Reef Wave").target_object(object).pass_all();
        assert!(s.st.stack.is_empty());
    }
}
#[test]
fn alternate_zone_order_preserves_spell_restriction_and_up_to_one_fight() {
    for fight in [true, false] {
        let mut s = board("Test Reef Wrestler");
        let watched = s.find(A, Battlefield, "Test Reef Cub").unwrap();
        let enemy = s.find(C, Battlefield, "Test Reef Cub").unwrap();
        s.activate("Test Reef Staff")
            .target_object(watched)
            .pass_all();
        assert!(s.st.stack.is_empty());
        s.cast("Test Reef Wave").target_object(watched);
        assert_eq!(s.decision().prim, Primitive::PickN { min: 0, max: 1 });
        if fight {
            s.target_object(enemy);
        } else {
            s.respond(Response::Pick(vec![]));
        }
        s.pass_all().pass_all();
        assert_eq!(s.find(C, Graveyard, "Test Reef Cub").is_some(), fight);
    }
}
#[test]
fn guard_the_zone_source_and_controller() {
    for bad in [
        GUARD.replace("Fish.YouCtrl+inZoneBattlefield", "Fish.YouCtrl+inZoneHand"),
        GUARD.replace("SpellAbility.OppCtrl", "SpellAbility.YouCtrl"),
        GUARD.replace("SpellAbility.OppCtrl", "Spell"),
        FIGHT.replace(
            "inZoneBattlefield+YouCtrl",
            "inZoneBattlefield+YouCtrl+Other",
        ),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
