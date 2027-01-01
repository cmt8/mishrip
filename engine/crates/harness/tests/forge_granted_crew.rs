//! D-731. See docs/rules-notes/d731-granted-crew.md.
use card_model::{CardType, Keyword, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, layers::chars, testing::Scenario, turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const FOX: &str = "Name:Test Wagon Fox\nManaCost:1\nTypes:Artifact Creature Equipment Fox\nPT:2/3\nK:Flying\nOracle:Flying";
const OX: &str = "Name:Test Wagon Ox\nManaCost:2\nTypes:Creature Ox\nPT:5/5\nOracle:";
const CAR: &str =
    "Name:Test Wagon Wheel\nManaCost:2\nTypes:Artifact Vehicle\nPT:4/4\nK:Crew:1\nOracle:Crew 1";
const SEAL: &str = "Name:Test Wagon Seal\nManaCost:0\nTypes:Enchantment Aura\nK:Flash\nK:Enchant:Creature,Vehicle:creature or Vehicle\n\
S:Mode$ Continuous | AffectedDefined$ Enchanted | AddType$ Artifact & Vehicle | AddKeyword$ Crew:5 | RemoveCardTypes$ True | RemoveArtifactTypes$ True | Description$ Text.\nOracle:Flash\\nEnchant creature or Vehicle\\nEnchanted permanent is a Vehicle artifact with crew 5 and loses all other card types.";
fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[SEAL, FOX, OX, CAR], &[]),
        731,
    );
    sc.turn(A, Step::PostcombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 7);
    }
    sc.card(A, Hand, "Test Wagon Seal");
    sc
}
#[test]
fn the_new_vehicle_keeps_flying_and_crews_with_its_own_printed_power() {
    let mut sc = scene();
    let fox = sc.card(A, Battlefield, "Test Wagon Fox");
    let ox = sc.card(A, Battlefield, "Test Wagon Ox");
    sc.sick(ox);
    let mut s = Script::new(sc.build());
    let words = rules_text(s.st.card_def(s.find(A, Hand, "Test Wagon Seal").unwrap())).join(" ");
    assert!(
        words.contains("Vehicle") && words.to_ascii_lowercase().contains("crew 5"),
        "{words}"
    );
    s.cast("Test Wagon Seal").target_object(fox).pass_all();
    let c = chars(&s.st, fox);
    assert_eq!(c.card_types, [CardType::Artifact]);
    assert_eq!(c.subtypes, ["Vehicle"]);
    assert!(c.has(Keyword::Flying));
    s.activate("Test Wagon Fox");
    assert_eq!(s.kind(), ChoiceKind::TapForCost);
    let mut s = Script::new(load_json(&save_json(&s.st)).unwrap());
    s.pick("pilot", |_, o| *o == OptionDesc::Card { card: ox })
        .pass_all();
    assert!(s.st.object(ox).tapped);
    let c = chars(&s.st, fox);
    assert!(c.is(CardType::Creature) && c.has_subtype("Vehicle"));
    assert_eq!((c.power, c.toughness), (Some(2), Some(3)));
    for _ in 0..5 {
        if s.st.turn.active == B {
            break;
        }
        s.pass_all();
    }
    assert_eq!(s.st.turn.active, B);
    assert!(!chars(&s.st, fox).is(CardType::Creature));
}
#[test]
fn the_old_crew_ability_still_works_separately() {
    for enough in [false, true] {
        let mut sc = scene();
        let cart = sc.card(A, Battlefield, "Test Wagon Wheel");
        sc.card(
            A,
            Battlefield,
            if enough {
                "Test Wagon Ox"
            } else {
                "Test Wagon Fox"
            },
        );
        let mut s = Script::new(sc.build());
        s.cast("Test Wagon Seal").target_object(cart).pass_all();
        let choices = s
            .options()
            .iter()
            .filter(|o| matches!(o,OptionDesc::ActivateAbility{source,..} if *source==cart))
            .count();
        assert_eq!(choices, if enough { 2 } else { 1 });
    }
}
#[test]
fn unsupported_costs_stay_blocked() {
    for bad in ["Crew:0", "Crew:X", "Crew:5:Other"] {
        assert!(!forge_test_blockers(&SEAL.replace("Crew:5", bad)).is_empty());
    }
}
