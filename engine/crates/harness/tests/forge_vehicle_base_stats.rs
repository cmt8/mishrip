//! D-1332. Check for the Vehicle subtype after animating the chosen artifact.
use card_model::{CardType, CounterKind, describe::rules_text};
use engine_core::{
    GameConfig, PlayerId, layers::chars, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const WAKE: &str = "Name:Test Wind Up\nManaCost:0\nTypes:Instant\n\
 A:SP$ Animate | ValidTgts$ Artifact | Types$ Creature,Artifact | Duration$ Permanent | SubAbility$ Size | SpellDescription$ Text.\n\
 SVar:Size:DB$ Animate | Defined$ Targeted.nonVehicle | Power$ 4 | Toughness$ 4 | Duration$ Permanent\nOracle:Text.";
const CART: &str =
    "Name:Test Long Cart\nManaCost:1\nTypes:Artifact Vehicle\nPT:2/6\nK:Crew:2\nOracle:Crew 2";
const KEY: &str = "Name:Test Small Key\nManaCost:1\nTypes:Artifact\nA:AB$ GainLife | Cost$ T | LifeAmount$ 2 | SpellDescription$ Text.\nOracle:Text.";
const TOKEN: &str = "Name:Test Key Maker\nManaCost:0\nTypes:Sorcery\n\
 A:SP$ Effect | Name$ Emblem — Test Maker | Triggers$ Watch | Duration$ Permanent | SpellDescription$ Text.\n\
 SVar:Watch:Mode$ Taps | ValidActivatingPlayer$ You | ValidCard$ Artifact.YouCtrl | TriggerZones$ Command | Execute$ Give | TriggerDescription$ Text.\n\
 SVar:Give:DB$ Draw | Defined$ You | NumCards$ 1\nOracle:You get an emblem with an ability.";
const TAP: &str = "Name:Test Key Turn\nManaCost:0\nTypes:Instant\nA:SP$ Tap | ValidTgts$ Artifact | SpellDescription$ Text.\nOracle:Text.";
fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[WAKE, CART, KEY, TOKEN, TAP], &[]),
        1332,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 5);
    }
    sc
}
#[test]
fn vehicles_keep_their_printed_body_and_other_artifacts_get_new_base_values() {
    for (name, pt) in [("Test Small Key", (5, 5)), ("Test Long Cart", (3, 7))] {
        let mut sc = scene();
        let spell = sc.card(A, Hand, "Test Wind Up");
        let artifact = sc.card(B, Battlefield, name);
        sc.counters(artifact, CounterKind::PlusOne, 1);
        let mut s = Script::new(sc.build());
        let text = rules_text(s.st.card_def(spell)).join(" ");
        assert!(text.contains("Vehicle") && text.contains("4/4"), "{text}");
        s.cast("Test Wind Up").target_object(artifact).pass_all();
        s.st = load_json(&save_json(&s.st)).unwrap();
        let c = chars(&s.st, artifact);
        assert!(c.is(CardType::Artifact) && c.is(CardType::Creature));
        assert_eq!((c.power, c.toughness), (Some(pt.0), Some(pt.1)));
        assert_eq!(c.has_subtype("Vehicle"), name == "Test Long Cart");
    }
}
#[test]
fn the_emblem_uses_the_artifact_controller_even_if_an_opponent_taps_it() {
    for owner in [A, B] {
        let mut sc = scene();
        let id = sc.card(owner, Battlefield, "Test Small Key");
        sc.card(A, Hand, "Test Key Maker");
        sc.card(B, Hand, "Test Key Turn");
        let mut s = Script::new(sc.build());
        s.cast("Test Key Maker").pass_all();
        s.pass().cast("Test Key Turn").target_object(id).pass_all();
        assert_eq!(s.st.stack.len(), usize::from(owner == A));
        if owner == A {
            s.pass_all();
        }
        assert_eq!(s.st.zones.list(Hand, A).len(), usize::from(owner == A));
    }
}
#[test]
fn reject_unsupported_type_filters_and_disagreeing_controllers() {
    for changed in [
        WAKE.replace("nonVehicle", "nonVehicle+YouCtrl"),
        WAKE.replace("nonVehicle", "nonVehicle.Other"),
        TOKEN.replace(
            "ValidActivatingPlayer$ You",
            "ValidActivatingPlayer$ Opponent",
        ),
        TOKEN.replace("Artifact.YouCtrl", "Artifact.OppCtrl"),
    ] {
        assert!(!forge_test_blockers(&changed).is_empty(), "{changed}");
    }
}
