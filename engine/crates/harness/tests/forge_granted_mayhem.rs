//! D-890. Mayhem given to discarded cards in the graveyard.
use engine_core::{
    Event, GameConfig, PlayerId, Response, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const MACHINE: &str = "Name:Test Spare Parts\nManaCost:0\nTypes:Artifact\n\
 S:Mode$ ReduceCost | ValidCard$ Card.wasCastFromYourGraveyard | Amount$ 1 | Type$ Spell | Activator$ You\n\
 S:Mode$ Continuous | AffectedZone$ Graveyard | Affected$ Card.YouOwn+nonLand | AddKeyword$ Mayhem:CardManaCost\nOracle:Text.";
const BIRD: &str =
    "Name:Test Tinker Bird\nManaCost:1 U\nTypes:Creature Bird\nPT:1/1\nK:Cycling:0\nOracle:Text.";
const DRINK: &str = "Name:Test Rapid Tonic\nManaCost:X G\nTypes:Instant\n\
 A:SP$ GainLife | LifeAmount$ X | SpellDescription$ Text.\nSVar:X:Count$xPaid\nOracle:Text.";
const DROP: &str = "Name:Test Drop\nManaCost:0\nTypes:Instant\n\
 A:SP$ GainLife | Cost$ 0 Discard<1/Card> | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";
const RUST: &str = "Name:Test Shatter Pot\nManaCost:0\nTypes:Instant\n\
 A:SP$ Destroy | ValidTgts$ Artifact | SpellDescription$ Text.\nOracle:Text.";

fn scene(extra: &[&str]) -> Scenario {
    let mut cards = vec![MACHINE, BIRD, DRINK, DROP, RUST];
    cards.extend_from_slice(extra);
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&cards, &[]),
        890,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    sc
}

#[test]
fn late_grant_recognizes_the_same_discarded_object_and_removal_revokes_it() {
    let mut sc = scene(&[]);
    sc.cards(
        A,
        Hand,
        &["Test Tinker Bird", "Test Spare Parts", "Test Shatter Pot"],
    );
    sc.cards(A, Battlefield, &["Island", "Forest"]);
    sc.card(A, Graveyard, "Test Rapid Tonic");
    sc.card(B, Battlefield, "Test Spare Parts");
    let mut s = Script::new(sc.build());
    s.activate("Test Tinker Bird").pay().pass_all();
    assert!(!s.can_cast_with("Test Tinker Bird"));
    s.cast("Test Spare Parts").pass_all();
    let engine = s.find(A, Battlefield, "Test Spare Parts").unwrap();
    let text = card_model::describe::rules_text(s.st.card_def(engine))
        .join(" ")
        .to_lowercase();
    assert!(
        text.contains("mayhem") && text.contains("mana cost"),
        "{text}"
    );
    assert!(s.can_cast_with("Test Tinker Bird"));
    assert!(!s.can_cast_with("Test Rapid Tonic"));
    s.cast("Test Shatter Pot").target_object(engine).pass_all();
    assert!(!s.can_cast_with("Test Tinker Bird"));
}

#[test]
fn can_cast_a_creature_for_its_reduced_mana_cost_after_cycling_resolves() {
    for land in ["Forest", "Island"] {
        let mut sc = scene(&[]);
        sc.card(A, Hand, "Test Tinker Bird");
        sc.cards(A, Battlefield, &["Test Spare Parts", land]);
        let mut s = Script::new(sc.build());
        s.activate("Test Tinker Bird").pay();
        assert!(!s.can_cast_with("Test Tinker Bird"));
        s.pass_all();
        assert_eq!(s.can_cast_with("Test Tinker Bird"), land == "Island");
        if land == "Island" {
            s.cast_with("Test Tinker Bird").pay().pass_all();
            assert!(s.find(A, Battlefield, "Test Tinker Bird").is_some());
            assert_eq!(
                s.count(|e| matches!(e, Event::ManaPaid { amount: 1, .. })),
                1
            );
        }
    }
}

#[test]
fn chosen_x_survives_losing_the_grant_and_resolving_creates_a_fresh_card() {
    let mut sc = scene(&[]);
    sc.cards(A, Hand, &["Test Rapid Tonic", "Test Drop"]);
    sc.cards(
        A,
        Battlefield,
        &["Test Spare Parts", "Forest", "Forest", "Forest"],
    );
    let mut s = Script::new(sc.build());
    s.cast("Test Drop").respond(Response::Pick(vec![0])).pay();
    let discarded = s.find(A, Graveyard, "Test Rapid Tonic").unwrap();
    s.cast_with("Test Rapid Tonic").x(2);
    let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut replay] {
        g.pay().pass_all();
        assert_eq!(g.st.player(A).life, 42);
        let returned = g.find(A, Graveyard, "Test Rapid Tonic").unwrap();
        assert_ne!(discarded, returned);
        assert!(!g.can_cast_with("Test Rapid Tonic"));
    }
    assert_eq!(s.st.state_hash(), replay.st.state_hash());
}

#[test]
fn reject_other_prices_zones_and_ambiguous_recipients() {
    for bad in [
        MACHINE.replace("CardManaCost", "0"),
        MACHINE.replace("CardManaCost", "X"),
        MACHINE.replace("Zone$ Graveyard", "Zone$ Hand"),
        MACHINE.replace("+nonLand", ""),
        MACHINE.replace("YouOwn", "OppOwn"),
        MACHINE.replace("AddKeyword", "AddHiddenKeyword"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

#[test]
fn each_half_sees_its_own_cost_and_the_same_discard() {
    let split = "Name:Test Turn Left\nManaCost:U\nTypes:Instant\nAlternateMode:Split\n\
        A:SP$ GainLife | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.\n\nALTERNATE\n\n\
        Name:Test Turn Right\nManaCost:1 R\nTypes:Instant\n\
        A:SP$ GainLife | LifeAmount$ 3 | SpellDescription$ Text.\nOracle:Text.";
    let mut sc = scene(&[split]);
    sc.cards(A, Hand, &["Test Turn Left // Test Turn Right", "Test Drop"]);
    sc.cards(A, Battlefield, &["Test Spare Parts", "Mountain"]);
    let mut s = Script::new(sc.build());
    s.cast("Test Drop").respond(Response::Pick(vec![0])).pay();
    assert!(!s.can_cast_with("Test Turn Left"));
    s.cast_with("Test Turn Right").pay().pass_all();
    assert_eq!(s.st.player(A).life, 43);
}

#[test]
fn transforming_a_source_can_grant_mayhem_for_an_earlier_discard() {
    let back = MACHINE.replace("Test Spare Parts", "Test Full Drawer");
    let two = format!(
        "Name:Test Empty Drawer\nManaCost:0\nTypes:Artifact\nAlternateMode:Modal\n\
        A:AB$ SetState | Cost$ 0 | Defined$ Self | Mode$ Transform | SorcerySpeed$ True | SpellDescription$ Text.\nOracle:Text.\n\nALTERNATE\n\n{back}"
    );
    let mut sc = scene(&[&two]);
    sc.card(A, Hand, "Test Tinker Bird");
    sc.cards(A, Battlefield, &["Island", "Test Empty Drawer"]);
    let mut s = Script::new(sc.build());
    s.activate("Test Tinker Bird").pay().pass_all();
    assert!(!s.can_cast_with("Test Tinker Bird"));
    s.activate("Test Empty Drawer").pay().pass_all();
    s.cast_with("Test Tinker Bird").pay().pass_all();
    assert!(s.find(A, Battlefield, "Test Tinker Bird").is_some());
}
