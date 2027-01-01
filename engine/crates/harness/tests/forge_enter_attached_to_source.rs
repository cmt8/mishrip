//! D-1090. Entry attached to a specified host.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, Response, player_view, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Linen Courier";
const COURIER:&str="Name:Test Linen Courier
ManaCost:0
Types:Creature Bird
PT:2/1
K:Flash
T:Mode$ ChangesZone | ValidCard$ Card.Self | Origin$ Any | Destination$ Battlefield | Execute$ Arrival | TriggerDescription$ Text.
SVar:Arrival:DB$ ChangeZone | Origin$ Hand,Graveyard | Destination$ Battlefield | ChangeType$ Aura.CanEnchantSource,Equipment.CanEnchantSource | AttachedTo$ Self | ChangeNum$ 1
Oracle:Text.";
const BOOT: &str =
    "Name:Test Courier Boot\nManaCost:2\nTypes:Artifact Equipment\nK:Equip:2\nOracle:Text.";
const CLOTH: &str =
    "Name:Test Courier Cloth\nManaCost:1\nTypes:Enchantment Aura\nK:Enchant:Creature\nOracle:Text.";
const FENCE: &str =
    "Name:Test Courier Fence\nManaCost:2\nTypes:Enchantment Aura\nK:Enchant:Land\nOracle:Text.";
const FOX: &str = "Name:Test Courier Fox\nManaCost:1\nTypes:Creature Fox\nPT:2/2\nOracle:Text.";
const WIND: &str = "Name:Test Courier Wind\nManaCost:0\nTypes:Instant\n\
A:SP$ ChangeZone | Origin$ Battlefield | Destination$ Hand | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";

fn scene(courier: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(&[courier, BOOT, CLOTH, FENCE, FOX, WIND], &[]),
        1090,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 6);
    }
    sc.card(A, Hand, NAME);
    sc.cards(B, Battlefield, &["Forest", "Test Courier Fox"]);
    sc.card(B, Graveyard, "Test Courier Boot");
    sc.card(A, Graveyard, "Test Courier Fence");
    sc
}

fn enter(sc: Scenario) -> Script {
    let mut s = Script::new(sc.build());
    let words = rules_text(s.st.card_def(s.find(A, Hand, NAME).unwrap())).join(" ");
    assert!(
        words.contains("hand or graveyard") && words.contains("attached to this"),
        "{words}"
    );
    s.cast(NAME).pay().pass_all();
    s
}

#[test]
fn both_kinds_enter_attached_to_the_shrouded_source_with_no_target_or_other_host_choice() {
    for name in ["Test Courier Boot", "Test Courier Cloth"] {
        let mut sc = scene(&COURIER.replace("K:Flash", "K:Flash\nK:Shroud"));
        sc.card(A, Hand, "Test Courier Cloth");
        sc.card(A, Graveyard, "Test Courier Boot");
        let mut s = enter(sc);
        let host = s.find(A, Battlefield, NAME).unwrap();
        s.pass_all();
        assert_eq!((s.kind(), s.who()), (ChoiceKind::ChooseCards, A));
        assert_eq!(s.options().len(), 2);
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut saved] {
            g.pick(
                "attachment",
                |s, o| matches!(o,OptionDesc::Card{card} if s.name(*card)==name),
            );
            let new = g.find(A, Battlefield, name).unwrap();
            assert_eq!(g.st.object(new).attached_to, Some(host));
            assert_eq!(g.kind(), ChoiceKind::Priority);
        }
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
    }
}

#[test]
fn an_illegal_host_keeps_auras_in_place_but_equipment_can_enter_unattached() {
    let mut sc = scene(&COURIER.replace(
        "K:Flash",
        "K:Protection:Enchantment:enchantments\nK:Protection:Artifact:artifacts",
    ));
    let aura = sc.card(A, Graveyard, "Test Courier Cloth");
    let boot = sc.card(A, Hand, "Test Courier Boot");
    let mut s = enter(sc);
    s.pass_all();
    assert_eq!(s.options(), [OptionDesc::Card { card: boot }]);
    s.respond(Response::Pick(vec![0]));
    assert_eq!(s.find(A, Graveyard, "Test Courier Cloth"), Some(aura));
    let entered = s.find(A, Battlefield, "Test Courier Boot").unwrap();
    assert_eq!(s.st.object(entered).attached_to, None);
}

#[test]
fn a_new_object_from_the_same_card_cannot_receive_the_old_attachment() {
    let mut sc = scene(COURIER);
    sc.cards(A, Hand, &["Test Courier Cloth", "Test Courier Wind"]);
    let boot = sc.card(A, Graveyard, "Test Courier Boot");
    let mut s = enter(sc);
    let old = s.find(A, Battlefield, NAME).unwrap();
    s.cast("Test Courier Wind")
        .target_object(old)
        .pay()
        .pass_all();
    s.cast(NAME).pay().pass_all().pass_all();
    assert_eq!(s.options().len(), 2);
    s.respond(Response::Pick(vec![])).pass_all();
    assert_eq!(s.options(), [OptionDesc::Card { card: boot }]);
    s.respond(Response::Pick(vec![0]));
    assert_ne!(s.find(A, Battlefield, NAME).unwrap(), old);
    let gear = s.find(A, Battlefield, "Test Courier Boot").unwrap();
    assert_eq!(s.st.object(gear).attached_to, None);
    assert!(s.find(A, Hand, "Test Courier Cloth").is_some());
}

#[test]
fn declining_the_private_choice_does_not_identify_an_eligible_hand_card() {
    let mut views = Vec::new();
    for name in ["Test Courier Boot", "Test Courier Fence"] {
        let mut sc = scene(COURIER);
        sc.card(A, Hand, name);
        let mut s = enter(sc);
        s.pass_all();
        assert_eq!(s.kind(), ChoiceKind::ChooseCards);
        assert_eq!(s.options().len(), usize::from(name == "Test Courier Boot"));
        views.push(player_view(&s.st, B));
        s.respond(Response::Pick(vec![]));
        assert!(s.find(A, Hand, name).is_some());
    }
    assert_eq!(views[0], views[1]);
}

#[test]
fn reject_a_different_host_count_or_condition() {
    for text in [
        COURIER.replace("AttachedTo$ Self", "AttachedTo$ Targeted"),
        COURIER.replace("ChangeNum$ 1", "ChangeNum$ 2"),
        COURIER.replace("Aura.CanEnchantSource", "Aura.YouOwn"),
        COURIER.replace("AttachedTo$ Self | ", ""),
        COURIER.replace("ChangeNum$ 1", "ChangeNum$ 1 | Mandatory$ True"),
    ] {
        assert!(!forge_test_blockers(&text).is_empty(), "{text}");
    }
}
