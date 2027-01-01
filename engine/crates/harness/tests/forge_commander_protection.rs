//! D-312. See docs/rules-notes/d312-commander-protection.md.
use card_model::{Color, Keyword, Quality};
use engine_core::layers::chars;
use engine_core::testing::Scenario;
use engine_core::turn::Step;
use engine_core::zones::Zone::*;
use engine_core::{GameConfig, ObjectId, PlayerId};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const GLASS: &str = "Name:Test Dawn Glass\nManaCost:0\nTypes:Artifact Equipment\n\
    S:Mode$ Continuous | AffectedDefined$ Equipped | Affected$ Creature | AddPower$ 1 | AddKeyword$ Flying & Protection from NotCommanderColorID | Description$ Text.\nOracle:Text.";
const CRAB: &str = "Name:Test Shore Walker\nManaCost:0\nTypes:Creature Crab\nPT:2/2\nOracle:Text.";
const USURP: &str = "Name:Test Lift Glass\nManaCost:0\nTypes:Instant\n\
    A:SP$ GainControl | ValidTgts$ Artifact | SpellDescription$ Text.\nOracle:Text.";
const FIRST: &str =
    "Name:Test Dawn Singer\nManaCost:W R\nTypes:Legendary Creature Human\nPT:2/2\nOracle:Text.";
const SECOND: &str =
    "Name:Test Dusk Singer\nManaCost:U R\nTypes:Legendary Creature Human\nPT:2/2\nOracle:Text.";
const CLEAR: &str =
    "Name:Test Plain Singer\nManaCost:2\nTypes:Legendary Creature Human\nPT:2/2\nOracle:Text.";

fn scene() -> (Scenario, ObjectId, ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[GLASS, CRAB, USURP, FIRST, SECOND, CLEAR], &[]),
        312,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 10);
    }
    let glass = sc.card(B, Battlefield, "Test Dawn Glass");
    let crab = sc.card(A, Battlefield, "Test Shore Walker");
    sc.attach(glass, crab);
    (sc, glass, crab)
}
fn check(s: &Script, id: ObjectId, outside: &[Color]) {
    let c = chars(&s.st, id);
    assert_eq!(c.power, Some(3));
    assert!(c.has(Keyword::Flying));
    assert!(!c.has(Keyword::Protection(Quality::Colorless)));
    for color in Color::ALL {
        assert_eq!(
            c.has(Keyword::Protection(Quality::Color(color))),
            outside.contains(&color),
            "{color:?}"
        );
    }
}

#[test]
fn absent_identity_and_colorless_commander_give_different_results() {
    let (sc, _, crab) = scene();
    check(&Script::new(sc.build()), crab, &[]);
    let (mut sc, _, crab) = scene();
    sc.commander(B, Command, "Test Plain Singer");
    check(&Script::new(sc.build()), crab, &Color::ALL);
}

#[test]
fn use_the_union_across_zones_and_the_equipment_controller_after_control_changes() {
    let (mut sc, glass, crab) = scene();
    sc.commander(B, Command, "Test Dawn Singer");
    sc.commander(B, Hand, "Test Dusk Singer");
    sc.commander(A, Command, "Test Dawn Singer");
    sc.card(A, Hand, "Test Lift Glass");
    let mut s = Script::new(sc.build());
    check(&s, crab, &[Color::Green, Color::Black]);
    s.cast("Test Lift Glass").target_object(glass).pay();
    let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
    for play in [&mut s, &mut replay] {
        play.pass_all();
        assert_eq!(chars(&play.st, glass).controller, A);
        check(play, crab, &[Color::Green, Color::Black, Color::Blue]);
    }
    assert_eq!(s.st.state_hash(), replay.st.state_hash());
}

#[test]
fn unresolved_quality_is_confined_to_battlefield_static_grants() {
    for bad in [
        GLASS.replace("NotCommanderColorID","CommanderColorID"),
        GLASS.replace("AddPower$ 1","AffectedZone$ Hand"),
        GLASS.replace("AddKeyword$","AddHiddenKeyword$"),
        "Name:Test False Cloak\nManaCost:0\nTypes:Creature Fox\nPT:1/1\nK:Protection from NotCommanderColorID\nOracle:Text.".to_string()
    ]{assert!(!forge_test_blockers(&bad).is_empty(),"{bad}");}
}
