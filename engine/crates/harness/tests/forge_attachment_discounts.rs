//! D-895. Aura and equip prices for the actual enchanted creature.
use card_model::describe::rules_text;
use engine_core::{
    Event, GameConfig, ObjectId, OptionDesc, PlayerId, stack::Target, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const LOOP: &str = "Name:Test Silk Loop\nManaCost:1\nTypes:Enchantment Aura\nK:Enchant:Creature\n\
 S:Mode$ ReduceCost | ValidSpell$ Activated.Equip | Activator$ You | ValidTarget$ Creature.EnchantedBy | Amount$ 2\n\
 S:Mode$ ReduceCost | ValidCard$ Aura | Activator$ You | Type$ Spell | ValidTarget$ Creature.EnchantedBy | Amount$ 2\nOracle:Enchant creature";
const RING: &str =
    "Name:Test Brass Ring\nManaCost:0\nTypes:Artifact Equipment\nK:Equip:3\nOracle:Text.";
const SCARF: &str = "Name:Test Red Scarf\nManaCost:3 R\nTypes:Enchantment Aura\nK:Enchant:Creature\nOracle:Enchant creature";
const FOG: &str = "Name:Test Warm Fog\nManaCost:3 R\nTypes:Instant\nA:SP$ Tap | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const ELF: &str = "Name:Test Silk Elf\nManaCost:0\nTypes:Creature Elf\nPT:2/3\nOracle:";
const FOX: &str = "Name:Test Silk Fox\nManaCost:0\nTypes:Creature Fox\nPT:2/3\n\
 S:Mode$ RaiseCost | Type$ Spell | ValidTarget$ Card.Self | Amount$ 1 | Activator$ Opponent\nOracle:Text.";
const CLOAK: &str = "Name:Test Silk Spirit\nManaCost:3\nTypes:Enchantment Creature Spirit\nPT:1/1\nK:Bestow:3\n\
 S:Mode$ Continuous | AffectedDefined$ Enchanted | AddPower$ 1 | AddToughness$ 1 | Description$ Text.\nOracle:Bestow {3}\\nEnchanted creature gets +1/+1.";

fn scene(lands: usize) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[LOOP, RING, SCARF, FOG, ELF, FOX, CLOAK], &[]),
        895,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    sc.cards(
        A,
        Hand,
        &["Test Red Scarf", "Test Warm Fog", "Test Silk Spirit"],
    );
    sc.cards(A, Battlefield, &vec!["Mountain"; lands]);
    sc
}
fn attach(sc: &mut Scenario, owner: PlayerId, host: ObjectId) -> ObjectId {
    let id = sc.card(owner, Battlefield, "Test Silk Loop");
    sc.attach(id, host);
    id
}
fn has_target(s: &Script, id: ObjectId) -> bool {
    s.has(|_, o| matches!(o,OptionDesc::Target{target:Target::Object(t)}if *t==id))
}

#[test]
fn auras_keep_colored_mana_and_only_target_what_was_affordable() {
    let mut sc = scene(2);
    let plain = sc.card(A, Battlefield, "Test Silk Elf");
    let cheap = sc.card(B, Battlefield, "Test Silk Elf");
    let aid = attach(&mut sc, A, cheap);
    attach(&mut sc, B, plain);
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(aid)).join(" ").to_lowercase();
    assert!(
        text.contains("aura spells")
            && text.contains("equip abilities")
            && text.contains("target enchanted creature"),
        "{text}"
    );
    assert!(!s.can_cast("Test Warm Fog"));
    s.cast("Test Red Scarf");
    assert!(has_target(&s, cheap));
    assert!(!has_target(&s, plain));
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.target_object(cheap).pay().pass_all();
        let scarf = g.find(A, Battlefield, "Test Red Scarf").unwrap();
        assert_eq!(g.st.object(scarf).attached_to, Some(cheap));
        assert_eq!(
            g.count(|e| matches!(e, Event::ManaPaid { amount: 2, .. })),
            1
        );
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}

#[test]
fn two_discounts_on_separate_creatures_cannot_be_combined() {
    for same in [false, true] {
        let mut sc = scene(1);
        let first = sc.card(A, Battlefield, "Test Silk Elf");
        let second = sc.card(A, Battlefield, "Test Silk Elf");
        attach(&mut sc, A, first);
        attach(&mut sc, A, if same { first } else { second });
        let mut s = Script::new(sc.build());
        assert_eq!(s.can_cast("Test Red Scarf"), same);
        if same {
            s.cast("Test Red Scarf")
                .target_object(first)
                .pay()
                .pass_all();
            assert_eq!(
                s.count(|e| matches!(e, Event::ManaPaid { amount: 1, .. })),
                1
            );
        }
    }
}

#[test]
fn equip_checks_its_own_target_restriction_and_uses_one_price() {
    let mut sc = scene(1);
    let first = sc.card(A, Battlefield, "Test Silk Elf");
    let second = sc.card(A, Battlefield, "Test Silk Elf");
    let their = sc.card(B, Battlefield, "Test Silk Elf");
    let ring = sc.card(A, Battlefield, "Test Brass Ring");
    attach(&mut sc, A, first);
    attach(&mut sc, A, their);
    let mut s = Script::new(sc.build());
    s.activate("Test Brass Ring");
    assert!(has_target(&s, first));
    assert!(!has_target(&s, second));
    assert!(!has_target(&s, their));
    s.target_object(first).pay().pass_all();
    assert_eq!(s.st.object(ring).attached_to, Some(first));
    assert_eq!(
        s.count(|e| matches!(e, Event::ManaPaid { amount: 1, .. })),
        1
    );
}

#[test]
fn a_tax_and_reduction_apply_to_the_same_target() {
    for n in [2, 3] {
        let mut sc = scene(n);
        let fox = sc.card(B, Battlefield, "Test Silk Fox");
        sc.card(A, Battlefield, "Test Silk Elf");
        attach(&mut sc, A, fox);
        let mut s = Script::new(sc.build());
        assert_eq!(s.can_cast("Test Red Scarf"), n == 3);
        if n == 3 {
            s.cast("Test Red Scarf").target_object(fox).pay().pass_all();
            assert_eq!(
                s.count(|e| matches!(e, Event::ManaPaid { amount: 3, .. })),
                1
            );
        }
    }
}

#[test]
fn bestow_gets_the_discount_only_as_an_aura() {
    let mut sc = scene(1);
    let elf = sc.card(A, Battlefield, "Test Silk Elf");
    attach(&mut sc, A, elf);
    let mut s = Script::new(sc.build());
    assert!(!s.can_cast("Test Silk Spirit"));
    s.cast_with("Test Silk Spirit")
        .target_object(elf)
        .pay()
        .pass_all();
    let aura = s.find(A, Battlefield, "Test Silk Spirit").unwrap();
    assert_eq!(s.st.object(aura).attached_to, Some(elf));
}

#[test]
fn reject_other_attachments_and_filters() {
    for bad in [
        LOOP.replace("EnchantedBy", "EquippedBy"),
        LOOP.replace("Amount$ 2", "Amount$ 0"),
        LOOP.replace("ValidCard$ Aura", "ValidCard$ Enchantment"),
        LOOP.replace("Activator$ You", "Activator$ Opponent"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
