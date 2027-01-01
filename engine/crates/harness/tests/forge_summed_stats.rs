//! D-1812. See docs/rules-notes/d1812-summed-stats.md.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    Event, GameConfig, OptionDesc, PlayerId, stack::Target, testing::Scenario, turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const CUT: &str = "Name:Test Pale Axe\nManaCost:0\nTypes:Instant\n\
A:SP$ Destroy | ValidTgts$ Creature.totalPT_LE5 | SpellDescription$ Text.\nOracle:Text.";
const CLEAR: &str = "Name:Test Level Sweep\nManaCost:0\nTypes:Sorcery\n\
A:SP$ DestroyAll | ValidCards$ Creature.totalPT_GE5+totalPT_LE8 | SpellDescription$ Text.\nOracle:Text.";
const AID: &str = "Name:Test Hill Guard\nManaCost:1\nTypes:Enchantment\n\
S:Mode$ Continuous | Affected$ Creature.YouCtrl | AddToughness$ 1 | Description$ Text.\nOracle:Text.";
const GROW: &str = "Name:Test Hill Song\nManaCost:0\nTypes:Instant\n\
A:SP$ Pump | ValidTgts$ Creature | NumAtt$ +1 | NumDef$ +0 | SpellDescription$ Text.\nOracle:Text.";
const BEAR: &str = "Name:Test Hill Bear\nManaCost:1\nTypes:Creature Bear\nPT:2/3\nOracle:";
const BAT: &str = "Name:Test Hill Bat\nManaCost:1\nTypes:Creature Bat\nPT:-2/7\nOracle:";
fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(&[CUT, CLEAR, AID, GROW, BEAR, BAT], &[]),
        1812,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 10);
    }
    sc.cards(
        A,
        Hand,
        &["Test Pale Axe", "Test Level Sweep", "Test Hill Song"],
    );
    sc
}

#[test]
fn sum_signed_layered_stats_with_the_endpoint_included() {
    let mut sc = scene();
    sc.card(B, Battlefield, "Test Hill Guard");
    sc.card(B, Battlefield, "Test Hill Bear");
    let bear = sc.card(A, Battlefield, "Test Hill Bear");
    let bat = sc.card(A, Battlefield, "Test Hill Bat");
    let large = sc.card(A, Battlefield, "Test Hill Bat");
    sc.counters(large, CounterKind::PlusOne, 1);
    let mut s = Script::new(sc.build());
    let card = s.find(A, Hand, "Test Pale Axe").unwrap();
    let text = rules_text(s.st.card_def(card)).join(" ");
    assert!(
        text.contains("total power and toughness 5 or less"),
        "{text}"
    );
    s.cast("Test Pale Axe");
    assert_eq!(
        s.options(),
        [bear, bat].map(|id| OptionDesc::Target {
            target: Target::Object(id)
        })
    );
    s.target_object(bat).pass_all();
    assert!(!s.st.still_there(bat));
    assert!(s.st.still_there(large));
}

#[test]
fn increasing_either_stat_can_make_the_announced_target_illegal() {
    let mut sc = scene();
    let id = sc.card(B, Battlefield, "Test Hill Bear");
    let mut s = Script::new(sc.build());
    s.cast("Test Pale Axe").target_object(id);
    let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut replay] {
        g.cast("Test Hill Song")
            .target_object(id)
            .pass_all()
            .pass_all();
        assert_eq!(g.count(|e| matches!(e, Event::Fizzled { .. })), 1);
        assert!(g.st.still_there(id));
    }
    assert_eq!(save_json(&s.st), save_json(&replay.st));
}

#[test]
fn an_interval_on_a_mass_effect_checks_both_bounds() {
    let mut sc = scene();
    let ids = [-1, 0, 1, 2].map(|n: i32| {
        let id = sc.card(A, Battlefield, "Test Hill Bear");
        if n != 0 {
            sc.counters(
                id,
                if n < 0 {
                    CounterKind::MinusOne
                } else {
                    CounterKind::PlusOne
                },
                n.unsigned_abs(),
            );
        }
        id
    });
    let mut s = Script::new(sc.build());
    s.cast("Test Level Sweep").pass_all();
    assert_eq!(
        ids.map(|id| s.st.still_there(id)),
        [true, false, false, true]
    );
}

#[test]
fn reject_malformed_comparisons_and_circular_or_noncreature_filters() {
    for bad in [
        CUT.replace("Creature.", "Permanent."),
        CUT.replace("LE5", "LEX"),
        CUT.replace("LE5", "NE5"),
        CUT.replace("LE5", "LE5+totalPT_GE6"),
        AID.replace("Creature.YouCtrl", "Creature.YouCtrl+totalPT_LE5"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
