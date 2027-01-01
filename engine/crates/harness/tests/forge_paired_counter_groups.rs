//! D-980. See docs/rules-notes/d980-paired-counter-groups.md.
use card_model::{CounterKind as C, describe::rules_text};
use engine_core::{GameConfig, PlayerId, testing::Scenario, turn::Step, zones::Zone::*};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const PAINTER: &str = "Name:Test Pair Painter\nManaCost:0\nTypes:Legendary Planeswalker Brush\nLoyalty:4\n\
 A:AB$ PutCounterAll | Cost$ SubCounter<1/LOYALTY> | ValidCards$ Creature.YouCtrl | CounterType$ P1P1 | CounterNum$ 2 | Planeswalker$ True | ValidCards2$ Planeswalker.YouCtrl+StrictlyOther | CounterType2$ LOYALTY | SpellDescription$ Text.\nOracle:Text.";
const WALKER: &str = "Name:Test Pair Friend\nManaCost:0\nTypes:Legendary Planeswalker Pencil\nLoyalty:3\n\
 A:AB$ GainLife | Cost$ AddCounter<1/LOYALTY> | Planeswalker$ True | LifeAmount$ 2 | SpellDescription$ Text.\nOracle:Text.";
const ANIMATE: &str = "Name:Test Pair Motion\nManaCost:0\nTypes:Enchantment\n\
 S:Mode$ Continuous | Affected$ Planeswalker | AddType$ Creature | SetPower$ 1 | SetToughness$ 2 | Description$ Text.\nOracle:Text.";
const FOX: &str = "Name:Test Pair Fox\nManaCost:0\nTypes:Artifact Creature Fox\nPT:1/1\nOracle:";
const DUSK: &str = "Name:Test Pair Sunset\nManaCost:0\nTypes:Enchantment\n\
 T:Mode$ Phase | Phase$ End of Turn | ValidPlayer$ You | TriggerZones$ Battlefield | Execute$ Pair | TriggerDescription$ Text.\n\
 SVar:Pair:DB$ PutCounterAll | ValidCards$ Creature.YouCtrl | CounterType$ P1P1 | ValidCards2$ Artifact.YouCtrl+counters_EQ0_P1P1 | CounterType2$ CHARGE | CounterNum2$ 3\nOracle:Text.";
const STOP: &str = "Name:Test Pair Stop\nManaCost:0\nTypes:Enchantment\n\
 S:Mode$ CantPutCounter | ValidCard$ Creature.OppCtrl | CounterType$ P1P1 | Description$ Text.\nOracle:Text.";
fn game(cards: &[&str], step: Step) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(cards, &[]),
        980,
    );
    sc.turn(A, step);
    for p in [A, B] {
        sc.library(p, "Forest", 5);
    }
    sc
}
#[test]
fn other_excludes_the_source_from_the_second_group_only() {
    let mut sc = game(&[PAINTER, WALKER, ANIMATE, FOX], Step::PrecombatMain);
    let painter = sc.card(A, Battlefield, "Test Pair Painter");
    let walker = sc.card(A, Battlefield, "Test Pair Friend");
    let foe = sc.card(B, Battlefield, "Test Pair Friend");
    for (id, n) in [(painter, 4), (walker, 3), (foe, 3)] {
        sc.counters(id, C::LOYALTY, n);
    }
    let fox = sc.card(A, Battlefield, "Test Pair Fox");
    sc.card(A, Battlefield, "Test Pair Motion");
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(painter)).join(" ");
    assert!(text.contains("two +1/+1 counters on each creature you control and two loyalty counters on each other planeswalker you control"),"{text}");
    s.activate("Test Pair Painter").pay();
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for game in [&mut s, &mut saved] {
        game.pass_all();
        for (id, plus, loyalty) in [(painter, 2, 3), (walker, 2, 5), (foe, 0, 3), (fox, 2, 0)] {
            assert_eq!(game.st.object(id).counters_of(C::PlusOne), plus);
            assert_eq!(game.st.object(id).counters_of(C::LOYALTY), loyalty);
        }
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
#[test]
fn both_groups_use_the_resolution_view_and_each_placement_can_be_prohibited() {
    for stop in [false, true] {
        let mut sc = game(&[DUSK, FOX, STOP], Step::PostcombatMain);
        sc.card(A, Battlefield, "Test Pair Sunset");
        let mine = sc.card(A, Battlefield, "Test Pair Fox");
        let theirs = sc.card(B, Battlefield, "Test Pair Fox");
        if stop {
            sc.card(B, Battlefield, "Test Pair Stop");
        }
        let mut s = Script::new(sc.build());
        s.pass_all();
        assert_eq!(s.st.stack.len(), 1);
        s.pass_all();
        assert_eq!(s.st.object(mine).counters_of(C::PlusOne), u32::from(!stop));
        assert_eq!(s.st.object(mine).counters_of(C::CHARGE), 3);
        assert!(s.st.object(theirs).counters.is_empty());
    }
}
#[test]
fn unsupported_second_groups_do_not_become_unrestricted_placements() {
    for bad in [
        DUSK.replace("Artifact.YouCtrl", "Artifact.IsRemembered"),
        DUSK.replace("CHARGE", "P1P1"),
        DUSK.replace("CounterNum2$ 3", "CounterNum2$ X"),
        DUSK.replace("CounterNum2$ 3", "CounterNum2$ 0"),
        DUSK.replace("CounterNum2$ 3", "ValidZone2$ Graveyard"),
        DUSK.replace("CounterNum2$ 3", "Placer$ Owner"),
        DUSK.replace("CounterNum2$ 3", "ValidTgts$ Player"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
