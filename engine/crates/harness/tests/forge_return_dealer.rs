//! D-1193. See docs/rules-notes/d1193-return-dealer.md.
use card_model::describe::rules_text;
use engine_core::{
    GameConfig, PlayerId, layers::chars, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const WALL:&str="Name:Test Cloud Gate
ManaCost:1
Types:Enchantment
T:Mode$ DamageDone | ValidSource$ Permanent.inZoneBattlefield | ValidTarget$ You | TriggerZones$ Battlefield | Execute$ Lift | TriggerDescription$ Text.
SVar:Lift:DB$ ChangeZone | Defined$ TriggeredSourceLKICopy | Origin$ Battlefield | Destination$ Hand
Oracle:Whenever a permanent deals damage to you, return it to its owner's hand.";
const JAR: &str = "Name:Test Storm Jar\nManaCost:0\nTypes:Artifact\nA:AB$ DealDamage | Cost$ 0 | ValidTgts$ Player | NumDmg$ 2 | SpellDescription$ Text.\nOracle:Text.";
const BOLT: &str = "Name:Test Storm Bolt\nManaCost:0\nTypes:Instant\nA:SP$ DealDamage | ValidTgts$ Any | NumDmg$ 2 | SpellDescription$ Text.\nOracle:Text.";
const CLAIM: &str = "Name:Test Claim\nManaCost:0\nTypes:Instant\nA:SP$ GainControl | ValidTgts$ Artifact | SpellDescription$ Text.\nOracle:Text.";
const BLINK: &str = "Name:Test Mirror Fog\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | ValidTgts$ Artifact | Origin$ Battlefield | Destination$ Exile | RememberTargets$ True | SubAbility$ Back | SpellDescription$ Text.\nSVar:Back:DB$ ChangeZone | Defined$ Remembered | Origin$ All | Destination$ Battlefield | SubAbility$ Clear\nSVar:Clear:DB$ Cleanup | ClearRemembered$ True\nOracle:Exile target artifact, then return that card to the battlefield under its owner's control.";
fn setup(jar: &str) -> Script {
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(&[WALL, jar, BOLT, CLAIM, BLINK], &[]),
        1193,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    sc.card(B, Battlefield, "Test Cloud Gate");
    sc.card(A, Battlefield, "Test Storm Jar");
    sc.cards(A, Hand, &["Test Storm Bolt", "Test Mirror Fog"]);
    sc.card(B, Hand, "Test Claim");
    Script::new(sc.build())
}
#[test]
fn a_permanent_returns_to_its_owner_even_if_control_changes_but_a_new_object_stays() {
    for blink in [false, true] {
        let mut s = setup(JAR);
        let wall = s.find(B, Battlefield, "Test Cloud Gate").unwrap();
        let text = rules_text(s.st.card_def(wall)).join(" ");
        assert!(
            text.contains("a permanent deals damage to you")
                && text.contains("owner's hand")
                && !text.contains("target"),
            "{text}"
        );
        let id = s.find(A, Battlefield, "Test Storm Jar").unwrap();
        s.cast("Test Storm Bolt").target_player(B).pass_all();
        assert!(s.st.stack.is_empty());
        s.activate("Test Storm Jar").target_player(A).pass_all();
        assert!(s.st.stack.is_empty());
        s.activate("Test Storm Jar").target_player(B).pass_all();
        assert_eq!(s.st.stack.len(), 1);
        assert_eq!(s.st.stack[0].subject, Some(id));
        if blink {
            s.cast("Test Mirror Fog").target_object(id).pass_all();
            assert_ne!(s.find(A, Battlefield, "Test Storm Jar").unwrap(), id);
        } else {
            s.pass().cast("Test Claim").target_object(id).pass_all();
            assert_eq!(chars(&s.st, id).controller, B);
        }
        let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut replay] {
            g.pass_all();
            assert_eq!(g.find(A, Battlefield, "Test Storm Jar").is_some(), blink);
            assert_eq!(g.find(A, Hand, "Test Storm Jar").is_some(), !blink);
            assert!(g.find(B, Hand, "Test Storm Jar").is_none());
        }
        assert_eq!(s.st.state_hash(), replay.st.state_hash());
    }
}
#[test]
fn a_departed_noncreature_still_triggers_but_does_not_leave_the_graveyard() {
    let mut s = setup(&JAR.replace("Cost$ 0", "Cost$ Sac<1/CARDNAME>"));
    let old = s.find(A, Battlefield, "Test Storm Jar").unwrap();
    s.activate("Test Storm Jar").target_player(B).pass_all();
    assert_eq!(s.st.stack.len(), 1);
    assert_eq!(s.st.stack[0].subject, Some(old));
    let now = s.find(A, Graveyard, "Test Storm Jar").unwrap();
    s.pass_all();
    assert_eq!(s.find(A, Graveyard, "Test Storm Jar"), Some(now));
}
#[test]
fn do_not_assume_other_source_zones_or_trigger_subjects() {
    for bad in [
        WALL.replace("inZoneBattlefield", "inZoneStack"),
        WALL.replace("TriggeredSourceLKICopy", "TriggeredTargetLKICopy"),
        WALL.replace("Origin$ Battlefield", "Origin$ Graveyard"),
        WALL.replace("DamageDone", "DamageDoneOnce"),
        WALL.replace("ValidTarget$ You", "ValidTarget$ Opponent"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
