//! D-1195. See docs/rules-notes/d1195-cleanup-damage.md.
use card_model::describe::rules_text;
use engine_core::{Event, GameConfig, PlayerId, testing::Scenario, turn::Step, zones::Zone::*};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const GUARD:&str="Name:Test Stone Shell
ManaCost:0
Types:Creature Turtle
PT:1/5
S:Mode$ NoCleanupDamage | ValidCard$ Card.Self | Description$ Text.
R:Event$ DamageDone | ActiveZones$ Battlefield | ValidTarget$ You,Permanent.Other+YouCtrl | DamageTarget$ Self | ReplaceWith$ Redirect | Description$ Text.
SVar:Redirect:DB$ ReplaceEffect | VarName$ Affected | VarType$ Card | VarValue$ Self
A:AB$ Regenerate | Cost$ 0 | SpellDescription$ Text.
Oracle:Text.";
const LAW: &str = "Name:Test Scars\nManaCost:1\nTypes:Enchantment\nS:Mode$ NoCleanupDamage | ValidCard$ Creature.OppCtrl | Description$ Text.\nOracle:Text.";
const BODY: &str = "Name:Test Scalding Rock\nManaCost:1\nTypes:Creature Wall\nPT:0/5\nOracle:";
const PING: &str = "Name:Test Scalding Drop\nManaCost:0\nTypes:Instant\nA:SP$ DealDamage | ValidTgts$ Any | NumDmg$ 3 | SpellDescription$ Text.\nOracle:Text.";
const MUTE: &str = "Name:Test Scalding Quiet\nManaCost:0\nTypes:Instant\nA:SP$ Animate | ValidTgts$ Creature | RemoveAllAbilities$ True | SpellDescription$ Text.\nOracle:Text.";
const FADE: &str = "Name:Test Scalding Mist\nManaCost:0\nTypes:Instant\nA:SP$ Phases | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
fn setup(law: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(&[GUARD, law, BODY, PING, MUTE, FADE], &[]),
        1195,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    sc.turn(A, Step::End);
    sc.cards(
        A,
        Hand,
        &[
            "Test Scalding Drop",
            "Test Scalding Drop",
            "Test Scalding Quiet",
            "Test Scalding Mist",
        ],
    );
    sc
}
#[test]
fn redirected_damage_accumulates_but_regeneration_removes_it() {
    for regen in [false, true] {
        let mut sc = setup(LAW);
        let turtle = sc.card(A, Battlefield, "Test Stone Shell");
        let wall = sc.card(A, Battlefield, "Test Scalding Rock");
        let mut s = Script::new(sc.build());
        let text = rules_text(s.st.card_def(turtle)).join(" ");
        assert!(
            text.contains("Damage isn't removed from this creature during cleanup steps"),
            "{text}"
        );
        s.cast("Test Scalding Drop").target_player(A).pass_all();
        assert_eq!(s.st.object(turtle).damage_marked, 3);
        let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut replay] {
            g.pass_all();
            assert_eq!(g.st.turn.step, Step::Upkeep);
            assert_eq!(g.st.player(A).life, 20);
            assert_eq!(g.st.object(turtle).damage_marked, 3);
            assert!(
                !g.events
                    .iter()
                    .any(|e| matches!(e,Event::DamageRemoved{object} if *object==turtle))
            );
            if regen {
                g.pass().activate("Test Stone Shell").pass_all();
            }
            g.pass()
                .cast("Test Scalding Drop")
                .target_object(wall)
                .pass_all();
            assert_eq!(g.st.object(wall).damage_marked, 0);
            assert_eq!(g.st.still_there(turtle), regen);
            if regen {
                assert_eq!(g.st.object(turtle).damage_marked, 0);
                assert!(g.st.object(turtle).tapped);
            }
        }
        assert_eq!(s.st.state_hash(), replay.st.state_hash());
    }
}
#[test]
fn phased_out_or_temporarily_erased_ability_is_absent_at_cleanup() {
    for name in ["Test Scalding Quiet", "Test Scalding Mist"] {
        let mut sc = setup(LAW);
        let turtle = sc.card(A, Battlefield, "Test Stone Shell");
        let mut s = Script::new(sc.build());
        s.cast("Test Scalding Drop")
            .target_object(turtle)
            .pass_all();
        s.cast(name).target_object(turtle).pass_all();
        assert_eq!(s.st.object(turtle).damage_marked, 3);
        s.pass_all();
        assert_eq!(s.st.object(turtle).damage_marked, 0);
        assert_eq!(
            s.count(|e| matches!(e,Event::DamageRemoved{object} if *object==turtle)),
            1
        );
    }
}
#[test]
fn apply_creature_restrictions_by_controller() {
    for (which, own, other) in [
        ("Creature", 3, 3),
        ("Creature.OppCtrl", 0, 3),
        ("Creature.YouCtrl", 3, 0),
    ] {
        let mut sc = setup(&LAW.replace("Creature.OppCtrl", which));
        let a = sc.card(A, Battlefield, "Test Scalding Rock");
        let b = sc.card(B, Battlefield, "Test Scalding Rock");
        sc.card(A, Battlefield, "Test Scars");
        let mut s = Script::new(sc.build());
        for id in [a, b] {
            s.cast("Test Scalding Drop").target_object(id).pass_all();
        }
        s.pass_all();
        assert_eq!(s.st.object(a).damage_marked, own);
        assert_eq!(s.st.object(b).damage_marked, other);
    }
}
#[test]
fn reject_unhandled_filters_and_zones() {
    for bad in [
        LAW.replace("Creature.OppCtrl", "Card.Self"),
        LAW.replace("Creature.OppCtrl", "Creature.OppCtrl+attacking"),
        LAW.replace("NoCleanupDamage", "NoCleanupDamage | EffectZone$ Graveyard"),
        LAW.replace("Creature.OppCtrl", "Permanent"),
        LAW.replace("Enchantment", "Instant"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
