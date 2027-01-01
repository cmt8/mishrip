//! D-2103. Prices belong to one equip ability and lock after targeting.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    GameConfig, ObjectId, OptionDesc, PlayerId, layers::chars, stack::Target, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const BAND: &str = "Name:Test Orchard Band\nManaCost:1\nTypes:Artifact Equipment\n\
 K:Equip:3:::ReduceCost$ Cut:Text.\n\
 SVar:Cut:Count$Monarch.2.0\nOracle:Text.";
const TOOL: &str =
    "Name:Test Orchard Tool\nManaCost:2\nTypes:Artifact Equipment\nK:Equip:2\nOracle:Text.";
const FOX: &str = "Name:Test Orchard Fox\nManaCost:1\nTypes:Creature Fox\nPT:1/3\nOracle:";
const BEAR: &str = "Name:Test Orchard Bear\nManaCost:1\nTypes:Creature Bear\nPT:2/2\nOracle:";
const BADGER: &str =
    "Name:Test Orchard Badger\nManaCost:1\nTypes:Creature Badger\nPT:-2/3\nOracle:";
const RULER: &str = "Name:Test Orchard Throne\nManaCost:0\nTypes:Instant\nA:SP$ BecomeMonarch | ValidTgts$ Player | SpellDescription$ Text.\nOracle:Text.";
const SUN: &str = "Name:Test Orchard Sun\nManaCost:0\nTypes:Instant\nA:SP$ Pump | ValidTgts$ Creature | NumAtt$ -2 | NumDef$ +1 | SpellDescription$ Text.\nOracle:Text.";

fn scene(band: &str, n: usize) -> (Scenario, ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[band, TOOL, FOX, BEAR, BADGER, RULER, SUN], &[]),
        2103,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Island", 7);
    }
    sc.cards(A, Battlefield, &vec!["Island"; n]);
    let id = sc.card(A, Battlefield, "Test Orchard Band");
    (sc, id)
}
fn activations(s: &Script, id: ObjectId) -> usize {
    s.options()
        .iter()
        .filter(|o| matches!(o,OptionDesc::ActivateAbility{source,..} if *source==id))
        .count()
}
fn islands_used(s: &Script) -> usize {
    s.st.zones
        .battlefield
        .iter()
        .filter(|&&id| s.name(id) == "Island" && s.st.object(id).tapped)
        .count()
}
#[test]
fn monarch_changes_affordability_before_activation_but_not_after_determining_the_cost() {
    let band = BAND.replace("SVar:Cut", "K:Equip:3\nSVar:Cut");
    let (mut sc, id) = scene(&band, 1);
    sc.cards(A, Hand, &["Test Orchard Throne"; 3]);
    let bear = sc.card(A, Battlefield, "Test Orchard Bear");
    let mut s = Script::new(sc.build());
    assert!(
        rules_text(s.st.card_def(id))
            .join(" ")
            .contains("{2} less to activate if you're the monarch")
    );
    assert_eq!(activations(&s, id), 0);
    s.cast("Test Orchard Throne").target_player(B).pass_all();
    assert_eq!(activations(&s, id), 0);
    s.cast("Test Orchard Throne").target_player(A).pass_all();
    assert_eq!(activations(&s, id), 1);
    s.activate("Test Orchard Band");
    let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut replay] {
        g.target_object(bear)
            .pay()
            .cast("Test Orchard Throne")
            .target_player(B)
            .pass_all()
            .pass_all();
        assert_eq!(g.st.monarch, Some(B));
        assert_eq!(islands_used(g), 1);
        assert_eq!(g.st.object(id).attached_to, Some(bear));
    }
    assert_eq!(s.st.state_hash(), replay.st.state_hash());
}
#[test]
fn only_other_equipment_you_control_counts_and_colored_mana_still_matters() {
    let band = BAND
        .replace("Count$Monarch.2.0", "Count$Valid Equipment.YouCtrl+Other")
        .replace("Equip:3", "Equip:1 U");
    for n in 0..=2 {
        let (mut sc, id) = scene(&band, 1);
        sc.card(A, Battlefield, "Plains");
        let bear = sc.card(A, Battlefield, "Test Orchard Bear");
        sc.card(B, Battlefield, "Test Orchard Tool");
        for _ in 0..n {
            sc.card(A, Battlefield, "Test Orchard Tool");
        }
        let mut s = Script::new(sc.build());
        s.activate("Test Orchard Band")
            .target_object(bear)
            .pay()
            .pass_all();
        assert_eq!(islands_used(&s), 1);
        assert_eq!(
            s.st.object(s.find(A, Battlefield, "Plains").unwrap())
                .tapped,
            n == 0
        );
        assert_eq!(s.st.object(id).attached_to, Some(bear));
    }
}
#[test]
fn power_uses_the_layered_target_and_counters_are_kind_specific() {
    for by_power in [true, false] {
        let band = BAND.replace(
            "Count$Monarch.2.0",
            if by_power {
                "Targeted$CardPower"
            } else {
                "Targeted$CardCounters.P1P1"
            },
        );
        let (mut sc, id) = scene(&band, 1);
        let fox = sc.card(A, Battlefield, "Test Orchard Fox");
        sc.counters(fox, CounterKind::PlusOne, 1);
        sc.counters(fox, CounterKind::CHARGE, 2);
        let bear = sc.card(A, Battlefield, "Test Orchard Bear");
        sc.counters(bear, CounterKind::PlusOne, 2);
        sc.card(A, Hand, "Test Orchard Sun");
        let mut s = Script::new(sc.build());
        s.activate("Test Orchard Band");
        assert_eq!(
            s.has(|_, o| matches!(o,OptionDesc::Target{target:Target::Object(t)} if *t==fox)),
            by_power
        );
        let picked = if by_power { fox } else { bear };
        s.target_object(picked)
            .pay()
            .cast("Test Orchard Sun")
            .target_object(picked)
            .pass_all()
            .pass_all();
        assert_eq!(s.st.object(id).attached_to, Some(picked));
        assert_eq!(islands_used(&s), 1);
        assert_eq!(
            chars(&s.st, picked).power,
            Some(if by_power { 0 } else { 2 })
        );
    }
}
#[test]
fn negative_power_never_raises_the_cost() {
    let band = BAND.replace("Count$Monarch.2.0", "Targeted$CardPower");
    for n in [2, 3] {
        let (mut sc, id) = scene(&band, n);
        let badger = sc.card(A, Battlefield, "Test Orchard Badger");
        let mut s = Script::new(sc.build());
        assert_eq!(activations(&s, id), usize::from(n == 3));
        if n == 3 {
            s.activate("Test Orchard Band")
                .target_object(badger)
                .pay()
                .pass_all();
            assert_eq!(islands_used(&s), 3);
        }
    }
}
#[test]
fn unresolved_target_expressions_and_disallowed_counter_kinds_stay_blocked() {
    for bad in [
        "Targeted$CardToughness",
        "Targeted$CardCounters.ALL",
        "Targeted$CardCounters.",
        "Count$Monarch.Q.0",
        "Count$xPaid",
    ] {
        assert!(
            !forge_test_blockers(&BAND.replace("Count$Monarch.2.0", bad)).is_empty(),
            "{bad}"
        );
    }
}
