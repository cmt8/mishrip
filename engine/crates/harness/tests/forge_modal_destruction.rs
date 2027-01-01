//! D-1023. Distinct target words within a single spell mode.
use card_model::describe::rules_text;
use engine_core::{
    Event, GameConfig, OptionDesc, PlayerId, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Break Line";
const MODES: &str = "Name:Test Break Line
ManaCost:0
Types:Sorcery
A:SP$ Charm | Choices$ Stone,Cloud,Both
SVar:Stone:DB$ Destroy | ValidTgts$ Artifact
SVar:Cloud:DB$ Destroy | ValidTgts$ Enchantment
SVar:Both:DB$ Pump | ValidTgts$ Artifact | SubAbility$ More
SVar:More:DB$ Pump | ValidTgts$ Enchantment | SubAbility$ Break
SVar:Break:DB$ Destroy | Defined$ Targeted
Oracle:Text.";
const STONE: &str = "Name:Test Stone\nManaCost:1\nTypes:Artifact\nOracle:";
const CLOUD: &str = "Name:Test Cloud\nManaCost:1\nTypes:Enchantment\nOracle:";
const ORB: &str = "Name:Test Orb\nManaCost:1\nTypes:Artifact Enchantment\nOracle:";
const GUST: &str = "Name:Test Gust\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Battlefield | Destination$ Hand | ValidTgts$ Permanent | SpellDescription$ Text.\nOracle:Text.";
fn scene(objects: &[&str]) -> Script {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[MODES, STONE, CLOUD, ORB, GUST], &[]),
        1023,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    sc.cards(A, Hand, &[NAME, "Test Gust"]);
    sc.cards(B, Battlefield, objects);
    Script::new(sc.build())
}
#[test]
fn a_missing_type_keeps_the_related_modes_out_of_the_announcement() {
    assert!(!scene(&[]).can_cast(NAME));
    let mut s = scene(&["Test Stone"]);
    s.cast(NAME);
    assert_eq!(s.options(), [OptionDesc::Mode { index: 0 }]);
    s.mode(0).target("Test Stone").pass_all();
    assert!(s.find(B, Graveyard, "Test Stone").is_some());
}
#[test]
fn the_same_object_can_fill_both_slots_but_leaves_only_once() {
    let mut s = scene(&["Test Orb"]);
    let text = rules_text(s.st.card_def(s.find(A, Hand, NAME).unwrap())).join(" ");
    assert!(
        text.contains("Destroy target artifact and target enchantment"),
        "{text}"
    );
    s.cast(NAME)
        .mode(2)
        .target("Test Orb")
        .target("Test Orb")
        .pass_all();
    assert_eq!(
        s.count(|e| matches!(
            e,
            Event::ZoneChange {
                from: Battlefield,
                to: Graveyard,
                ..
            }
        )),
        1
    );
}
#[test]
fn losing_one_target_does_not_protect_the_other() {
    let mut s = scene(&["Test Stone", "Test Cloud"]);
    s.cast(NAME)
        .mode(2)
        .target("Test Stone")
        .target("Test Cloud");
    s.cast("Test Gust")
        .target("Test Stone")
        .pass_all()
        .pass_all();
    assert!(s.find(B, Hand, "Test Stone").is_some());
    assert!(s.find(B, Graveyard, "Test Cloud").is_some());
}
#[test]
fn reject_a_cycle_a_pump_or_an_unused_target() {
    for bad in [
        MODES.replace("SubAbility$ Break", "SubAbility$ More"),
        MODES.replace("SubAbility$ More", "NumAtt$ 2 | SubAbility$ More"),
        MODES.replace("Defined$ Targeted", "Defined$ Self"),
        MODES.replace("ValidTgts$ Enchantment |", "ValidTgts$ Player |"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
