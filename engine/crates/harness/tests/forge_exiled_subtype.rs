//! D-1864. Return the card to its owner, looking back to the permanent exiled.
use card_model::describe::rules_text;
use engine_core::{
    Event, GameConfig, PlayerId, layers::chars, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const LEAP: &str = "Name:Test Leaf Leap\nManaCost:0\nTypes:Instant\n\
A:SP$ ChangeZone | ValidTgts$ Creature.YouCtrl | Origin$ Battlefield | Destination$ Exile | RememberLKI$ True | Imprint$ True | SubAbility$ Put | SpellDescription$ Text.\n\
SVar:Put:DB$ ChangeZone | Defined$ Imprinted | Origin$ All | Destination$ Battlefield | SubAbility$ Reward\n\
SVar:Reward:DB$ Draw | ConditionDefined$ Remembered | ConditionPresent$ Elf | SubAbility$ Clear\n\
SVar:Clear:DB$ Cleanup | ClearRemembered$ True | ClearImprinted$ True\nOracle:Exile target creature you control, then return it under its owner's control. If an Elf was exiled this way, draw a card.";
const BIRD: &str = "Name:Test Swift Finch\nManaCost:2\nTypes:Creature Bird\nPT:1/1\nOracle:";
const MASK: &str = "Name:Test Woven Mask\nManaCost:1\nTypes:Enchantment Aura\nK:Enchant:Creature\n\
S:Mode$ Continuous | AffectedDefined$ Enchanted | Affected$ Creature | GainControl$ You | Description$ Text.\n\
S:Mode$ Continuous | AffectedDefined$ Enchanted | Affected$ Creature | AddType$ Elf | Description$ Text.\nOracle:Text.";
const ELF: &str = "Name:Test Leaf Elf\nManaCost:1\nTypes:Creature Elf\nPT:1/1\nOracle:";
const COPY: &str = "Name:Test More Leaves\nManaCost:0\nTypes:Instant\nA:SP$ CopyPermanent | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const KILL: &str = "Name:Test Pluck\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(&[LEAP, BIRD, ELF, MASK, COPY, KILL], &[]),
        1864,
    );
    for p in [A, B] {
        sc.library(p, "Island", 10);
    }
    sc.turn(A, Step::PrecombatMain);
    sc.cards(
        A,
        Hand,
        &["Test Leaf Leap", "Test More Leaves", "Test Pluck"],
    );
    sc
}

#[test]
fn cr_608_2h_a_borrowed_creature_can_lose_its_granted_type_before_the_reward() {
    for (name, owner, mask, draw) in [
        ("Test Swift Finch", A, false, false),
        ("Test Swift Finch", B, true, true),
        ("Test Leaf Elf", A, false, true),
    ] {
        let mut sc = scene();
        let old = sc.card(owner, Battlefield, name);
        if mask {
            let aura = sc.card(A, Battlefield, "Test Woven Mask");
            sc.attach(aura, old);
        }
        let mut s = Script::new(sc.build());
        let spell = s.find(A, Hand, "Test Leaf Leap").unwrap();
        let words = rules_text(s.st.card_def(spell)).join(" ");
        assert!(
            words.contains("under its owner's control")
                && words.contains("If an Elf was exiled this way, draw a card"),
            "{words}"
        );
        s.cast("Test Leaf Leap").target_object(old).pay();
        let mut loaded = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut loaded] {
            g.pass_all();
            let new = g.find(owner, Battlefield, name).unwrap();
            assert_ne!(old, new);
            assert_eq!(chars(&g.st, new).controller, owner);
            assert_eq!(
                chars(&g.st, new).has_subtype("Elf"),
                name == "Test Leaf Elf"
            );
            assert_eq!(g.find(A, Hand, "Island").is_some(), draw);
        }
        assert_eq!(s.st.state_hash(), loaded.st.state_hash());
    }
}

#[test]
fn cr_111_8_an_exiled_token_counts_even_though_it_cannot_return() {
    let mut sc = scene();
    let original = sc.card(B, Battlefield, "Test Leaf Elf");
    let mut s = Script::new(sc.build());
    s.cast("Test More Leaves")
        .target_object(original)
        .pay()
        .pass_all();
    let token = s.find(A, Battlefield, "Test Leaf Elf").unwrap();
    s.cast("Test Leaf Leap")
        .target_object(token)
        .pay()
        .pass_all();
    assert!(s.find(A, Battlefield, "Test Leaf Elf").is_none());
    assert_eq!(s.count(|e| matches!(e, Event::Drew { .. })), 1);
}
#[test]
fn an_illegal_target_cannot_supply_the_reward() {
    let mut sc = scene();
    let old = sc.card(A, Battlefield, "Test Leaf Elf");
    let mut s = Script::new(sc.build());
    s.cast("Test Leaf Leap")
        .target_object(old)
        .pay()
        .cast("Test Pluck")
        .target_object(old)
        .pay()
        .pass_all()
        .pass_all();
    assert!(s.find(A, Graveyard, "Test Leaf Elf").is_some());
    assert_eq!(s.count(|e| matches!(e, Event::Drew { .. })), 0);
}

#[test]
fn reject_unverified_links_changes_and_conditions() {
    for bad in [
        LEAP.replace("Imprint$ True", "Imprint$ False"),
        LEAP.replace("Defined$ Imprinted", "Defined$ Card.Self"),
        LEAP.replace("Origin$ All", "Origin$ Graveyard"),
        LEAP.replace("ConditionPresent$ Elf", "ConditionPresent$ Elf.YouCtrl"),
        LEAP.replace("ClearImprinted$ True", "ClearImprinted$ False"),
        LEAP.replace("DB$ Draw", "DB$ Draw | NumCards$ 2"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
