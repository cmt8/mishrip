//! D-2497. CR 107.1b, 603.4, 608.2h and 613.4.
use card_model::describe::rules_text;
use engine_core::{GameConfig, PlayerId, testing::Scenario, turn::Step, zones::Zone::*};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const READER: &str = "Test Oak Wolf";
const BIRD: &str = "Test Oak Bird";
const OX: &str = "Test Oak Ox";
const GROW: &str = "Test Oak Bark";
const KILL: &str = "Test Oak Fall";
const WATCH: &str = "Name:Test Oak Wolf\nManaCost:2 G\nTypes:Creature Wolf\nPT:6/2\n\
T:Mode$ Phase | Phase$ Upkeep | ValidPlayer$ You | TriggerZones$ Battlefield | Execute$ Read | TriggerDescription$ Text.\n\
SVar:Read:DB$ Draw | Defined$ You | ConditionPresent$ Creature.YouCtrl | ConditionCompare$ GE1 | ConditionCheckSVar$ Mine | ConditionSVarCompare$ GETheirs\n\
SVar:Mine:Count$Valid Creature.YouCtrl$GreatestCardToughness\n\
SVar:Theirs:Count$Valid Creature.YouDontCtrl$GreatestCardToughness\nOracle:Text.";
const TALL: &str = "Name:Test Oak Ox\nManaCost:2\nTypes:Creature Ox\nPT:1/4\nOracle:";
const SHORT: &str = "Name:Test Oak Bird\nManaCost:2\nTypes:Creature Bird\nPT:8/2\nOracle:";
const PUMP: &str = "Name:Test Oak Bark\nManaCost:0\nTypes:Instant\nA:SP$ Pump | ValidTgts$ Creature | NumDef$ +2 | SpellDescription$ Text.\nOracle:Text.";
const FALL: &str = "Name:Test Oak Fall\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::free_for_all(3),
        forge_test_catalog(&[WATCH, TALL, SHORT, PUMP, FALL], &[]),
        2497,
    );
    sc.turn(C, Step::End);
    for p in [A, B, C] {
        sc.library(p, "Forest", 8);
    }
    sc.card(A, Battlefield, READER);
    sc.cards(A, Hand, &[GROW, KILL]);
    sc
}
fn upkeep(sc: Scenario) -> Script {
    let mut s = Script::new(sc.build());
    let id = s.find(A, Battlefield, READER).unwrap();
    let text = rules_text(s.st.card_def(id)).join(" ");
    assert!(
        text.contains("greatest toughness") && !text.contains("greatest power"),
        "{text}"
    );
    s.pass_all();
    assert_eq!((s.st.turn.step, s.st.stack.len()), (Step::Upkeep, 1));
    s
}
#[test]
fn the_trigger_waits_for_resolution_and_a_tie_after_a_response_is_sufficient() {
    for pump in [false, true] {
        let mut sc = scene();
        sc.card(B, Battlefield, BIRD);
        sc.card(C, Battlefield, OX);
        let mut s = upkeep(sc);
        if pump {
            s.cast(GROW).target(READER).pass_all();
        }
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut saved] {
            g.pass_all();
            assert_eq!(g.st.player(A).drawn_this_turn, u32::from(pump));
        }
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
    }
}
#[test]
fn a_tie_broken_in_response_prevents_the_draw() {
    let mut sc = scene();
    sc.card(B, Battlefield, BIRD);
    let mut s = upkeep(sc);
    s.cast(GROW).target(BIRD).pass_all().pass_all();
    assert_eq!(s.st.player(A).drawn_this_turn, 0);
}
#[test]
fn the_source_may_leave_but_the_controller_needs_a_creature() {
    for ally in [true, false] {
        let mut sc = scene();
        if ally {
            sc.card(A, Battlefield, OX);
        }
        let mut s = upkeep(sc);
        s.cast(KILL).target(READER).pass_all().pass_all();
        assert_eq!(s.st.player(A).drawn_this_turn, u32::from(ally));
    }
}
#[test]
fn mismatched_characteristics_or_non_equivalent_bounds_stay_blocked() {
    assert!(forge_test_blockers(WATCH).is_empty());
    for bad in [
        WATCH.replacen("GreatestCardToughness", "GreatestCardPower", 1),
        WATCH.replace("GETheirs", "GTTheirs"),
        WATCH.replace("GE1", "GE2"),
        WATCH.replace("Creature.YouDontCtrl", "Creature.YouCtrl"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
