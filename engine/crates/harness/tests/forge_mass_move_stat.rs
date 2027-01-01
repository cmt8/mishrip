//! D-1018. Freeze a mass movement's stat comparison at resolution.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{GameConfig, PlayerId, testing::Scenario, turn::Step, zones::Zone::*};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const TIDE:&str="Name:Test Harbor Seal
ManaCost:0
Types:Creature Seal
PT:0/1
T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ Wake | TriggerDescription$ Text.
SVar:Wake:DB$ ChangeZoneAll | Origin$ Battlefield | Destination$ Hand | ChangeType$ Creature.toughnessLECoast+OppCtrl
SVar:Coast:Count$Valid Island.YouCtrl
Oracle:Text.";
const WAVE:&str="Name:Test Surf
ManaCost:0
Types:Instant
A:SP$ ChangeZoneAll | Origin$ Battlefield | Destination$ Hand | ChangeType$ Creature.toughnessLEX | SpellDescription$ Text.
SVar:X:Count$Valid Island.YouCtrl
Oracle:Text.";
const SUN:&str="Name:Test Horizon
ManaCost:0
Types:Sorcery
A:SP$ Charm | Choices$ High,Low
SVar:High:DB$ ChangeZoneAll | Origin$ Battlefield | Destination$ Exile | ChangeType$ Creature.powerGTX
SVar:Low:DB$ ChangeZoneAll | Origin$ Battlefield | Destination$ Exile | ChangeType$ Creature.powerLTX
SVar:X:Count$ValidHand Card.YouOwn
Oracle:Text.";
const FOAM: &str =
    "Name:Test Foam\nManaCost:no cost\nTypes:Land Creature Island Elemental\nPT:1/2\nOracle:";
const FISH: &str = "Name:Test Carp\nManaCost:1\nTypes:Creature Fish\nPT:2/2\nOracle:";
const SAND: &str = "Name:Test Sand\nManaCost:1\nTypes:Creature Wall\nPT:0/3\nOracle:";
const DRAIN: &str = "Name:Test Drain\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Land | SpellDescription$ Text.\nOracle:Text.";
const TAKE: &str = "Name:Test Tide Pull\nManaCost:0\nTypes:Instant\nA:SP$ GainControl | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";

fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[TIDE, WAVE, SUN, FOAM, FISH, SAND, DRAIN, TAKE], &[]),
        1018,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    sc.turn(A, Step::PrecombatMain);
    sc
}

#[test]
fn count_only_current_islands_and_compare_final_toughness_on_resolution() {
    let mut sc = scene();
    let land = sc.cards(A, Battlefield, &["Island"; 3])[0];
    sc.card(B, Battlefield, "Island");
    sc.cards(A, Hand, &["Test Harbor Seal", "Test Drain"]);
    let large = sc.card(B, Battlefield, "Test Carp");
    sc.counters(large, CounterKind::PlusOne, 1);
    sc.card(B, Battlefield, "Test Carp");
    let mut s = Script::new(sc.build());
    s.cast("Test Harbor Seal").pass_all();
    assert_eq!(s.st.stack.len(), 1);
    s.cast("Test Drain").target_object(land).pass_all();
    let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut replay] {
        g.pass_all();
        assert!(g.find(B, Hand, "Test Carp").is_some());
        assert!(g.st.objects.contains_key(&large));
        let seal = g.find(A, Battlefield, "Test Harbor Seal").unwrap();
        let text = rules_text(g.st.card_def(seal)).join(" ");
        assert!(
            text.contains("toughness less than or equal to the number of Islands you control"),
            "{text}"
        );
    }
    assert_eq!(s.st.state_hash(), replay.st.state_hash());
}

#[test]
fn a_matching_island_is_counted_even_when_it_leaves_in_the_same_move() {
    let mut sc = scene();
    sc.cards(A, Battlefield, &["Test Foam", "Island"]);
    sc.card(B, Battlefield, "Test Carp");
    sc.cards(A, Hand, &["Test Surf", "Test Tide Pull"]);
    let mut s = Script::new(sc.build());
    s.cast("Test Tide Pull").target("Test Carp").pass_all();
    let fish = s.find(B, Battlefield, "Test Carp").unwrap();
    assert_eq!(engine_core::layers::chars(&s.st, fish).controller, A);
    s.cast("Test Surf").pass_all();
    assert!(s.find(A, Hand, "Test Foam").is_some());
    assert!(s.find(B, Hand, "Test Carp").is_some());
}

#[test]
fn strict_power_comparisons_include_negative_power_and_exclude_equality() {
    for mode in [0, 1] {
        let mut sc = scene();
        sc.card(A, Hand, "Test Horizon");
        let low = sc.card(B, Battlefield, "Test Sand");
        sc.counters(low, CounterKind::MinusOne, 1);
        let equal = sc.card(A, Battlefield, "Test Sand");
        sc.card(A, Battlefield, "Test Carp");
        let mut s = Script::new(sc.build());
        s.cast("Test Horizon").mode(mode).pass_all();
        assert_eq!(s.find(A, Exile, "Test Carp").is_some(), mode == 0);
        assert_eq!(s.find(B, Exile, "Test Sand").is_some(), mode == 1);
        assert!(s.st.objects.contains_key(&equal));
    }
}
#[test]
fn a_stat_comparison_is_not_a_target_or_a_card_filter() {
    for bad in [
        WAVE.replace("Battlefield", "Graveyard"),
        WAVE.replace("Island.YouCtrl", "Creature.toughnessLEX"),
        WAVE.replace("Creature.toughnessLEX", "Artifact.toughnessLEX"),
        WAVE.replace("Creature.toughnessLEX", "Creature.toughnessLEX,Land"),
        WAVE.replace("ChangeZoneAll", "ChangeZone")
            .replace("ChangeType", "ValidTgts"),
        WAVE.replace("Count$Valid Island.YouCtrl", "Count$xPaid"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
