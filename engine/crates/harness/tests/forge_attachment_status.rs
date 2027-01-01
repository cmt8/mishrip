//! D-191. See docs/rules-notes/d191-attachment-status.md.

use card_model::{CardType, CounterKind, Keyword};
use engine_core::layers::chars;
use engine_core::testing::Scenario;
use engine_core::turn::Step;
use engine_core::zones::Zone;
use engine_core::{GameConfig, ObjectId, OptionDesc, PlayerId};
use harness::script::Script;
use harness::{forge_test_blockers, forge_test_catalog};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const GULL: &str = "Name:Test Gull\nManaCost:0\nTypes:Creature Bird\nPT:2/3\nOracle:";
const HELM: &str =
    "Name:Test Sunhat\nManaCost:0\nTypes:Artifact Equipment\nK:Equip:0\nOracle:Equip {0}";
const AURA: &str = "Name:Test Painted Sky\nManaCost:0\nTypes:Enchantment Aura\nK:Enchant:Creature\nOracle:Enchant creature";
const BOUNCE: &str = "Name:Test Vacate\nManaCost:0\nTypes:Instant\n\
    A:SP$ ChangeZone | Origin$ Battlefield | Destination$ Hand | ValidTgts$ Permanent | SpellDescription$ Text.\nOracle:Text.";
const TAKE: &str = "Name:Test Transfer\nManaCost:0\nTypes:Instant\n\
    A:SP$ GainControl | ValidTgts$ Permanent | SpellDescription$ Text.\nOracle:Text.";

fn scenario(extra: &[&str]) -> Scenario {
    let mut list = vec![GULL, HELM, AURA, BOUNCE, TAKE];
    list.extend_from_slice(extra);
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&list, &[]),
        191,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 10);
    }
    sc.turn(A, Step::PrecombatMain);
    sc
}

fn grant(filter: &str, what: &str) -> String {
    format!(
        "Name:Test Bridging\nManaCost:0\nTypes:Enchantment\nS:Mode$ Continuous | Affected$ {filter} | {what} | Description$ Text.\nOracle:Text."
    )
}

fn stats(s: &Script, id: ObjectId) -> (i32, i32) {
    let c = chars(&s.st, id);
    (c.power.unwrap(), c.toughness.unwrap())
}

#[test]
fn equipment_and_enchantment_are_independent_of_the_attachments_controller() {
    let both = grant("Creature.equipped+YouCtrl", "AddPower$ 2").replace(
        "Oracle:Text.",
        "S:Mode$ Continuous | Affected$ Creature.YouCtrl+enchanted | AddToughness$ 1 | Description$ Text.\nOracle:Text.",
    );
    let mut sc = scenario(&[&both]);
    sc.card(A, Zone::Battlefield, "Test Bridging");
    let ours = sc.card(A, Zone::Battlefield, "Test Gull");
    let theirs = sc.card(B, Zone::Battlefield, "Test Gull");
    for bird in [ours, theirs] {
        let helm = sc.card(B, Zone::Battlefield, "Test Sunhat");
        let aura = sc.card(B, Zone::Battlefield, "Test Painted Sky");
        sc.attach(helm, bird);
        sc.attach(aura, bird);
    }
    let s = Script::new(sc.build());
    assert_eq!(stats(&s, ours), (4, 4));
    assert_eq!(stats(&s, theirs), (2, 3));
}

#[test]
fn an_attachment_filter_in_a_union_does_not_double_count_the_host() {
    let status = grant(
        "Creature.YouCtrl+enchanted,Creature.YouCtrl+equipped",
        "AddPower$ 2",
    );
    let mut sc = scenario(&[&status]);
    sc.card(A, Zone::Battlefield, "Test Bridging");
    let first = sc.card(A, Zone::Battlefield, "Test Gull");
    let second = sc.card(A, Zone::Battlefield, "Test Gull");
    let helm = sc.card(A, Zone::Battlefield, "Test Sunhat");
    let aura = sc.card(B, Zone::Battlefield, "Test Painted Sky");
    sc.attach(helm, first);
    sc.attach(aura, first);
    sc.card(A, Zone::Hand, "Test Vacate");
    let mut s = Script::new(sc.build());
    assert_eq!(stats(&s, first), (4, 3));
    assert_eq!(stats(&s, second), (2, 3));
    s.activate("Test Sunhat").target_object(second).pass_all();
    assert_eq!(stats(&s, first), (4, 3));
    assert_eq!(stats(&s, second), (4, 3));
    s.cast("Test Vacate").target_object(aura).pass_all();
    assert_eq!(stats(&s, first), (2, 3));
}

#[test]
fn modified_distinguishes_who_controls_an_aura_but_accepts_any_equipment_or_counter() {
    let status = grant("Creature.modified", "AddKeyword$ Flying");
    let mut sc = scenario(&[&status]);
    sc.card(A, Zone::Battlefield, "Test Bridging");
    let mut birds = Vec::new();
    for _ in 0..5 {
        birds.push(sc.card(A, Zone::Battlefield, "Test Gull"));
    }
    for (i, p, n) in [
        (0, A, "Test Painted Sky"),
        (1, B, "Test Painted Sky"),
        (2, B, "Test Sunhat"),
    ] {
        let item = sc.card(p, Zone::Battlefield, n);
        sc.attach(item, birds[i]);
    }
    sc.counters(birds[3], CounterKind::CHARGE, 1);
    let s = Script::new(sc.build());
    for (id, modified) in birds.iter().zip([true, false, true, true, false]) {
        assert_eq!(chars(&s.st, *id).has(Keyword::Flying), modified);
    }
}

#[test]
fn changing_control_of_the_host_or_the_aura_updates_modified() {
    let status = grant("Creature.modified", "AddPower$ 1");
    let mut sc = scenario(&[&status]);
    sc.card(A, Zone::Battlefield, "Test Bridging");
    let bird = sc.card(B, Zone::Battlefield, "Test Gull");
    let aura = sc.card(B, Zone::Battlefield, "Test Painted Sky");
    sc.attach(aura, bird);
    sc.cards(A, Zone::Hand, &["Test Transfer"; 2]);
    let mut s = Script::new(sc.build());
    assert_eq!(stats(&s, bird), (3, 3));
    s.cast("Test Transfer").target_object(bird).pass_all();
    assert_eq!(stats(&s, bird), (2, 3));
    s.cast("Test Transfer").target_object(aura).pass_all();
    assert_eq!(stats(&s, bird), (3, 3));
}

#[test]
fn leaving_play_sees_the_aura_even_if_everything_leaves_together() {
    let record = "Name:Test Sky Register\nManaCost:0\nTypes:Enchantment\n\
        T:Mode$ ChangesZone | Origin$ Battlefield | Destination$ Graveyard | ValidCard$ Creature.modified+YouCtrl | TriggerZones$ Battlefield | Execute$ Gift | TriggerDescription$ Text.\n\
        SVar:Gift:DB$ GainLife | LifeAmount$ 1\nOracle:Text.";
    let sweep = "Name:Test Still Sea\nManaCost:0\nTypes:Instant\n\
        A:SP$ DestroyAll | ValidCards$ Permanent.nonLand | SpellDescription$ Text.\nOracle:Text.";
    let mut sc = scenario(&[record, sweep]);
    sc.card(A, Zone::Battlefield, "Test Sky Register");
    for p in [A, B] {
        let aura = sc.card(p, Zone::Battlefield, "Test Painted Sky");
        let bird = sc.card(A, Zone::Battlefield, "Test Gull");
        sc.attach(aura, bird);
    }
    sc.card(A, Zone::Hand, "Test Still Sea");
    let mut s = Script::new(sc.build());
    s.cast("Test Still Sea").pass_all().keep_graveyard_order();
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all();
    assert_eq!(s.st.player(A).life, 41);
}

#[test]
fn changing_a_third_permanents_type_recomputes_the_same_layer_filter() {
    let status = grant("Creature.equipped", "AddType$ Artifact");
    let smith = "Name:Test Metal Workshop\nManaCost:0\nTypes:Enchantment\n\
        S:Mode$ Continuous | Affected$ Aura | AddType$ Artifact & Equipment | Description$ Text.\nOracle:Text.";
    let mut sc = scenario(&[&status, smith]);
    sc.card(A, Zone::Battlefield, "Test Bridging");
    let bird = sc.card(A, Zone::Battlefield, "Test Gull");
    let aura = sc.card(B, Zone::Battlefield, "Test Painted Sky");
    sc.attach(aura, bird);
    sc.card(A, Zone::Hand, "Test Metal Workshop");
    let mut s = Script::new(sc.build());
    assert!(!chars(&s.st, bird).is(CardType::Artifact));
    s.cast("Test Metal Workshop").pass_all();
    assert!(chars(&s.st, aura).has_subtype("Equipment"));
    assert!(chars(&s.st, bird).is(CardType::Artifact));
}

#[test]
fn an_enchanted_target_losing_its_aura_no_longer_qualifies() {
    use engine_core::stack::Target;
    let spell = "Name:Test Fray\nManaCost:0\nTypes:Instant\n\
        A:SP$ Destroy | ValidTgts$ Creature.enchanted | SpellDescription$ Text.\nOracle:Destroy target enchanted creature.";
    let mut sc = scenario(&[spell]);
    let enchanted = sc.card(A, Zone::Battlefield, "Test Gull");
    let bare = sc.card(A, Zone::Battlefield, "Test Gull");
    let aura = sc.card(B, Zone::Battlefield, "Test Painted Sky");
    sc.attach(aura, enchanted);
    sc.cards(A, Zone::Hand, &["Test Vacate", "Test Fray"]);
    let mut s = Script::new(sc.build());
    s.cast("Test Fray");
    assert!(
        !s.has(
            |_, o| matches!(o, OptionDesc::Target { target: Target::Object(id) } if *id == bare)
        )
    );
    s.target_object(enchanted)
        .cast("Test Vacate")
        .target_object(aura)
        .pass_all()
        .pass_all();
    assert!(s.st.still_there(enchanted));
}

#[test]
fn negative_attachment_filters_are_checked_independently() {
    let status = grant("Creature.!equipped", "AddPower$ 1");
    let sweep = "Name:Test Low Tide\nManaCost:0\nTypes:Instant\n\
        A:SP$ DestroyAll | ValidCards$ Creature.!enchanted | SpellDescription$ Text.\nOracle:Text.";
    let mut sc = scenario(&[&status, sweep]);
    sc.card(A, Zone::Battlefield, "Test Bridging");
    let bird = sc.card(A, Zone::Battlefield, "Test Gull");
    let second = sc.card(A, Zone::Battlefield, "Test Gull");
    let aura = sc.card(A, Zone::Battlefield, "Test Painted Sky");
    let helm = sc.card(A, Zone::Battlefield, "Test Sunhat");
    sc.attach(aura, bird);
    sc.attach(helm, second);
    sc.card(A, Zone::Hand, "Test Low Tide");
    let mut s = Script::new(sc.build());
    assert_eq!(stats(&s, bird), (3, 3));
    assert_eq!(stats(&s, second), (2, 3));
    s.cast("Test Low Tide").pass_all();
    assert!(s.st.still_there(bird));
    assert!(!s.st.still_there(second));
}

#[test]
fn a_modified_source_gains_its_ability_from_a_counter() {
    let creature = GULL.replace(
        "Oracle:",
        "S:Mode$ Continuous | AffectedDefined$ Self | Affected$ Card.modified | AddKeyword$ Flying | Description$ Text.\nOracle:",
    ).replace("Test Gull", "Test Petrel");
    let mut sc = scenario(&[&creature]);
    let bird = sc.card(A, Zone::Battlefield, "Test Petrel");
    let second = sc.card(A, Zone::Battlefield, "Test Petrel");
    sc.counters(bird, CounterKind::PlusOne, 1);
    let s = Script::new(sc.build());
    assert!(chars(&s.st, bird).has(Keyword::Flying));
    assert!(!chars(&s.st, second).has(Keyword::Flying));
}

#[test]
fn a_static_count_includes_each_qualifying_permanent_once() {
    let bird = GULL
        .replace(
            "Oracle:",
            "S:Mode$ Continuous | AffectedDefined$ Self | AddPower$ X | Description$ Text.\n\
         SVar:X:Count$Valid Creature.modified+Other+YouCtrl\nOracle:",
        )
        .replace("Test Gull", "Test Albatross");
    let mut sc = scenario(&[&bird]);
    let source = sc.card(A, Zone::Battlefield, "Test Albatross");
    let host = sc.card(A, Zone::Battlefield, "Test Gull");
    let third = sc.card(A, Zone::Battlefield, "Test Gull");
    let other = sc.card(B, Zone::Battlefield, "Test Gull");
    let helm = sc.card(A, Zone::Battlefield, "Test Sunhat");
    let aura = sc.card(A, Zone::Battlefield, "Test Painted Sky");
    sc.attach(helm, host);
    sc.attach(aura, host);
    for id in [source, other] {
        sc.counters(id, CounterKind::CHARGE, 1);
    }
    let mut s = Script::new(sc.build());
    assert_eq!(stats(&s, source), (3, 3));
    s.activate("Test Sunhat").target_object(third).pass_all();
    assert_eq!(stats(&s, source), (4, 3));
}

#[test]
fn simultaneous_or_unsupported_relationships_remain_blocked() {
    for filter in [
        "Creature.equipped+!equipped",
        "Creature.enchanted+equipped",
        "Creature.equipped+modified",
        "Creature.modified+Attached",
        "Creature.modified+Mystery",
        "Creature.enchanted,Artifact.Mystery",
    ] {
        assert!(
            !forge_test_blockers(&grant(filter, "AddPower$ 2")).is_empty(),
            "{filter}"
        );
    }
}
