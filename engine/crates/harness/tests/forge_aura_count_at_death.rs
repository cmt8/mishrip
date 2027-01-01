//! D-1441. See docs/rules-notes/d1441-aura-count-at-death.md.
use card_model::describe::rules_text;
use engine_core::{GameConfig, PlayerId, Response, testing::Scenario, turn::Step, zones::Zone::*};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const WATCH:&str="Name:Test Strand Sage
ManaCost:3
Types:Creature Elf
PT:2/4
T:Mode$ ChangesZone | Origin$ Battlefield | Destination$ Graveyard | ValidCard$ Creature.enchanted | TriggerZones$ Battlefield | Execute$ Refill | TriggerDescription$ Text.
SVar:Refill:DB$ Draw | Defined$ You | NumCards$ N
SVar:N:TriggeredCard$AttachedTo Aura.YouCtrl
Oracle:Text.";
const BIRD: &str = "Name:Test Strand Bird\nManaCost:1\nTypes:Creature Bird\nPT:1/3\nOracle:";
const AURA: &str = "Name:Test Strand Lace\nManaCost:1\nTypes:Enchantment Aura\nK:Enchant:Creature\nOracle:Enchant creature";
const HELM: &str =
    "Name:Test Strand Helm\nManaCost:1\nTypes:Artifact Equipment\nK:Equip:0\nOracle:Equip {0}";
const DESTROY: &str = "Name:Test Strand Cut\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const SWEEP: &str = "Name:Test Strand Storm\nManaCost:0\nTypes:Instant\nA:SP$ DestroyAll | ValidCards$ Permanent.nonLand | SpellDescription$ Text.\nOracle:Text.";
const TAKE: &str = "Name:Test Strand Grab\nManaCost:0\nTypes:Instant\nA:SP$ GainControl | ValidTgts$ Permanent | SpellDescription$ Text.\nOracle:Text.";
const COPY: &str = "Name:Test Strand Lens\nManaCost:2\nTypes:Artifact\nA:AB$ CopySpellAbility | Cost$ T | TargetType$ Triggered | ValidTgts$ Card,Emblem | SpellDescription$ Text.\nOracle:Copy target triggered ability.";
fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[WATCH, BIRD, AURA, HELM, DESTROY, SWEEP, TAKE, COPY], &[]),
        1441,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 10);
    }
    sc.turn(A, Step::PrecombatMain);
    sc
}
#[test]
fn aura_control_before_the_death_counts_even_for_the_copy_controller() {
    let mut sc = scene();
    let sage = sc.card(B, Battlefield, "Test Strand Sage");
    let bird = sc.card(B, Battlefield, "Test Strand Bird");
    for p in [A, B] {
        let aura = sc.card(p, Battlefield, "Test Strand Lace");
        sc.attach(aura, bird);
    }
    let stolen = sc.card(B, Battlefield, "Test Strand Lace");
    sc.attach(stolen, bird);
    sc.card(A, Battlefield, "Test Strand Lens");
    sc.cards(A, Hand, &["Test Strand Grab", "Test Strand Cut"]);
    let mut s = Script::new(sc.build());
    let t = rules_text(s.st.card_def(sage)).join(" ");
    assert!(t.contains("Auras you controlled"), "{t}");
    s.cast("Test Strand Grab").target_object(stolen).pass_all();
    s.cast("Test Strand Cut")
        .target_object(bird)
        .pass_all()
        .keep_graveyard_order();
    assert_eq!(s.st.stack.len(), 1);
    assert!(!s.st.still_there(stolen));
    let trigger = s.st.stack[0].id;
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.activate("Test Strand Lens")
            .target_object(trigger)
            .pay()
            .pass_all()
            .pass_all();
        assert_eq!(g.st.zones.hands[0].len(), 2);
        assert!(g.st.zones.hands[1].is_empty());
        g.pass_all();
        assert_eq!(g.st.zones.hands[1].len(), 1);
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
#[test]
fn concurrent_deaths_include_the_source_and_count_each_host_separately() {
    let mut sc = scene();
    let sage = sc.card(A, Battlefield, "Test Strand Sage");
    let bird = sc.card(B, Battlefield, "Test Strand Bird");
    for host in [sage, bird, bird] {
        let aura = sc.card(A, Battlefield, "Test Strand Lace");
        sc.attach(aura, host);
    }
    let helm = sc.card(A, Battlefield, "Test Strand Helm");
    sc.attach(helm, bird);
    sc.card(A, Hand, "Test Strand Storm");
    let mut s = Script::new(sc.build());
    s.cast("Test Strand Storm")
        .pass_all()
        .keep_graveyard_order()
        .respond(Response::Order(vec![1, 0]));
    assert_eq!(s.st.stack.len(), 2);
    assert!(s.st.zones.battlefield.is_empty());
    s.pass_all();
    assert!(matches!(s.st.zones.hands[0].len(), 1 | 2));
    s.pass_all();
    assert_eq!(s.st.zones.hands[0].len(), 3);
}
#[test]
fn any_aura_qualifies_but_equipment_alone_never_triggers() {
    for aura in [false, true] {
        let mut sc = scene();
        sc.card(A, Battlefield, "Test Strand Sage");
        let bird = sc.card(A, Battlefield, "Test Strand Bird");
        let hat = sc.card(A, Battlefield, "Test Strand Helm");
        sc.attach(hat, bird);
        if aura {
            let lace = sc.card(B, Battlefield, "Test Strand Lace");
            sc.attach(lace, bird);
        }
        sc.card(A, Hand, "Test Strand Cut");
        let mut s = Script::new(sc.build());
        s.cast("Test Strand Cut").target_object(bird).pass_all();
        assert_eq!(s.st.stack.len(), usize::from(aura));
        if aura {
            s.pass_all();
        }
        assert!(s.st.zones.hands[0].is_empty());
    }
}
#[test]
fn other_filters_or_unrelated_entries_are_not_departure_counts() {
    for (from, to) in [
        ("Aura.YouCtrl", "Aura.OppCtrl"),
        ("Aura.YouCtrl", "Equipment.YouCtrl"),
        (
            "Origin$ Battlefield | Destination$ Graveyard",
            "Origin$ Any | Destination$ Battlefield",
        ),
    ] {
        assert!(
            !forge_test_blockers(&WATCH.replace(from, to)).is_empty(),
            "{to}"
        );
    }
}
