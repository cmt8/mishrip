//! D-793. Attachment legality at target choice and again at resolution.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, Primitive, Response, layers::chars,
    stack::Target, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Relic Lace";
const LACE:&str="Name:Test Relic Lace
ManaCost:0
Types:Enchantment Aura
K:Enchant:Creature.YouCtrl:creature you control
T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ Back | TriggerDescription$ Text.
SVar:Back:DB$ ChangeZone | ValidTgts$ Aura.CanEnchantEquippedBy+YouOwn,Equipment.CanEnchantEquippedBy+YouOwn | TargetMin$ 0 | TargetMax$ Max | TgtZone$ Graveyard | TargetUnique$ True | Origin$ Graveyard | Destination$ Battlefield | AttachedTo$ Valid Creature.EnchantedBy
SVar:Max:Count$ValidGraveyard Aura.CanEnchantEquippedBy,Equipment.CanEnchantEquippedBy
S:Mode$ Continuous | AffectedDefined$ Enchanted | Affected$ Creature | AddPower$ Y | AddToughness$ Y | Description$ Text.
SVar:Y:Count$Valid Aura.AttachedTo Creature.EnchantedBy,Equipment.AttachedTo Creature.EnchantedBy
Oracle:Text.";
const FOX: &str = "Name:Test Quiet Fox\nManaCost:1\nTypes:Creature Fox\nPT:2/2\nK:Protection from red\nOracle:Protection from red";
const VEIL: &str = "Name:Test Cloud Veil\nManaCost:G\nTypes:Enchantment Aura\nK:Enchant:Creature.YouCtrl:creature you control\nOracle:Text.";
const HAZE: &str =
    "Name:Test Smoke Veil\nManaCost:R\nTypes:Enchantment Aura\nK:Enchant:Creature\nOracle:Text.";
const BLADE: &str =
    "Name:Test Relic Blade\nManaCost:1\nTypes:Artifact Equipment\nK:Equip:1\nOracle:Text.";
const BAD: &str = "Name:Test Living Blade\nManaCost:1\nTypes:Artifact Creature Equipment Construct\nPT:2/1\nOracle:";
const STEAL: &str = "Name:Test Relic Theft\nManaCost:0\nTypes:Instant\nA:SP$ GainControl | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const BOUNCE: &str = "Name:Test Relic Lift\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | ValidTgts$ Permanent | Origin$ Battlefield | Destination$ Hand | SpellDescription$ Text.\nOracle:Text.";
fn setup() -> (Script, ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[LACE, FOX, VEIL, HAZE, BLADE, BAD, STEAL, BOUNCE], &[]),
        793,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 6);
        sc.card(p, Battlefield, "Test Quiet Fox");
    }
    let host = sc.card(A, Battlefield, "Test Quiet Fox");
    sc.cards(A, Hand, &[NAME, "Test Relic Lift"]);
    sc.card(B, Hand, "Test Relic Theft");
    let good = sc.cards(A, Graveyard, &["Test Cloud Veil", "Test Relic Blade"]);
    sc.cards(
        A,
        Graveyard,
        &[
            "Test Smoke Veil",
            "Test Living Blade",
            "Test Quiet Fox",
            "Forest",
        ],
    );
    sc.card(B, Graveyard, "Test Relic Blade");
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(s.find(A, Hand, NAME).unwrap())).join(" ");
    assert!(
        text.contains("any number of target Aura and/or Equipment cards")
            && text.contains("attached to enchanted creature"),
        "{text}"
    );
    s.cast(NAME).target_object(host).pass_all();
    assert_eq!(s.kind(), ChoiceKind::ChooseTargets { slot: 0 });
    assert_eq!(s.decision().prim, Primitive::PickN { min: 0, max: 2 });
    for id in good {
        assert!(s.options().contains(&OptionDesc::Target {
            target: Target::Object(id)
        }));
    }
    (s, host)
}
#[test]
fn enter_attached_even_with_other_possible_hosts() {
    let (mut s, host) = setup();
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for game in [&mut s, &mut saved] {
        game.respond(Response::Pick(vec![0, 1])).pass_all();
        for name in [NAME, "Test Cloud Veil", "Test Relic Blade"] {
            let id = game.find(A, Battlefield, name).unwrap();
            assert_eq!(game.st.object(id).attached_to, Some(host));
        }
        assert_eq!(chars(&game.st, host).power, Some(5));
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
#[test]
fn host_changes_controller_and_only_the_equipment_is_legal() {
    let (mut s, host) = setup();
    s.respond(Response::Pick(vec![0, 1]))
        .pass()
        .cast("Test Relic Theft")
        .target_object(host)
        .pass_all();
    assert!(s.find(A, Graveyard, NAME).is_some());
    assert_eq!(chars(&s.st, host).controller, B);
    s.pass_all();
    assert!(s.find(A, Graveyard, "Test Cloud Veil").is_some());
    let id = s.find(A, Battlefield, "Test Relic Blade").unwrap();
    assert_eq!(s.st.object(id).attached_to, Some(host));
    assert_eq!(chars(&s.st, id).controller, A);
}
#[test]
fn empty_choice_or_a_missing_host_returns_nothing() {
    for empty in [false, true] {
        let (mut s, host) = setup();
        s.respond(Response::Pick(if empty { vec![] } else { vec![0, 1] }));
        if !empty {
            s.cast("Test Relic Lift").target_object(host).pass_all();
        }
        s.pass_all();
        for name in ["Test Cloud Veil", "Test Relic Blade"] {
            assert!(s.find(A, Graveyard, name).is_some());
        }
    }
}
#[test]
fn the_target_group_and_its_attachment_destination_must_agree() {
    assert!(forge_test_blockers(LACE).is_empty());
    for bad in [
        LACE.replace("TargetUnique$ True", "TargetUnique$ False"),
        LACE.replace("Creature.EnchantedBy", "Creature.EquippedBy"),
        LACE.replace("Count$ValidGraveyard", "Count$Valid"),
        LACE.replace("Equipment.CanEnchantEquippedBy+YouOwn", "Equipment.YouOwn"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
