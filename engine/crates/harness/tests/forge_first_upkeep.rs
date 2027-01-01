//! D-1059. First actual upkeep of an enchanted player. CR 500.8–12.
use card_model::describe::rules_text;
use engine_core::{GameConfig, PlayerId, testing::Scenario, turn::Step, zones::Zone::*};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const HOUR: &str = "Name:Test Blue Hour\nManaCost:3\nTypes:Enchantment Aura\nK:Enchant:Player\n\
T:Mode$ Phase | FirstUpkeep$ True | ValidPlayer$ Player.EnchantedBy | TriggerZones$ Battlefield | Execute$ Repeat | TriggerDescription$ Text.\n\
SVar:Repeat:DB$ AddPhase | ExtraPhase$ Upkeep\nOracle:Enchant player. At the beginning of enchanted player's first upkeep each turn, that player gets another upkeep step.";
const STOP: &str = "Name:Test Broken Clock\nManaCost:1\nTypes:Enchantment\n\
R:Event$ BeginPhase | ActiveZones$ Battlefield | Phase$ Upkeep | Skip$ True | Description$ Text.\nOracle:Text.";
const SUN: &str = "Name:Test Daybreak\nManaCost:1\nTypes:Enchantment\n\
T:Mode$ Phase | Phase$ Main2 | ValidPlayer$ You | TriggerZones$ Battlefield | Execute$ Morning | TriggerDescription$ Text.\n\
SVar:Morning:DB$ AddPhase | ExtraPhase$ Beginning\nOracle:Text.";
const ERASE: &str = "Name:Test Lost Hour\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Enchantment | SpellDescription$ Text.\nOracle:Text.";
fn board() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[HOUR, STOP, SUN, ERASE], &[]),
        1059,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 15);
    }
    sc.turn(B, Step::End);
    sc
}
#[test]
fn the_enchanted_player_gets_the_step_even_after_the_aura_is_destroyed() {
    let mut sc = board();
    let aura = sc.card(B, Battlefield, "Test Blue Hour");
    sc.attach_to_player(aura, A);
    sc.card(A, Hand, "Test Lost Hour");
    let mut s = Script::new(sc.build());
    let words = rules_text(s.st.card_def(aura)).join(" ");
    assert!(
        words.contains("enchanted player's first upkeep") && words.contains("additional upkeep"),
        "{words}"
    );
    s.pass_all();
    assert_eq!(s.st.turn.step, Step::Upkeep);
    assert_eq!(s.st.stack[0].controller, B);
    s.cast("Test Lost Hour")
        .target_object(aura)
        .pass_all()
        .pass_all();
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    let n = s.events.len();
    for g in [&mut s, &mut saved] {
        g.pass_all();
        assert_eq!(g.st.turn.active, A);
        assert_eq!(g.st.turn.step, Step::Upkeep);
        g.pass_all();
        assert_eq!(g.st.turn.step, Step::Draw);
        assert_eq!(g.st.zones.list(Library, A).len(), 14);
    }
    assert_eq!(&s.events[n..], saved.events);
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
#[test]
fn each_aura_triggers_once_and_the_wrong_seat_does_not_trigger() {
    let mut sc = board();
    for (controller, enchanted) in [(A, A), (B, A), (B, B)] {
        let aura = sc.card(controller, Battlefield, "Test Blue Hour");
        sc.attach_to_player(aura, enchanted);
    }
    let mut s = Script::new(sc.build());
    s.pass_all();
    assert_eq!(s.st.stack.len(), 2);
    assert_eq!(s.st.stack[0].controller, A);
    assert_eq!(s.st.stack[1].controller, B);
    s.pass_all().pass_all();
    for _ in 0..2 {
        s.pass_all();
        assert_eq!(s.st.turn.step, Step::Upkeep);
        assert!(s.st.stack.is_empty());
    }
    s.pass_all();
    assert_eq!(s.st.turn.step, Step::Draw);
}
#[test]
fn a_skipped_ordinary_upkeep_leaves_the_first_trigger_for_an_added_beginning_phase() {
    for skipped in [false, true] {
        let mut sc = board();
        let aura = sc.card(B, Battlefield, "Test Blue Hour");
        sc.attach_to_player(aura, A);
        sc.card(A, Battlefield, "Test Daybreak");
        let clock = if skipped {
            sc.card(A, Hand, "Test Lost Hour");
            Some(sc.card(A, Battlefield, "Test Broken Clock"))
        } else {
            None
        };
        let mut s = Script::new(sc.build());
        s.pass_all();
        if let Some(id) = clock {
            assert_eq!(s.st.turn.step, Step::Draw);
            s.cast("Test Lost Hour").target_object(id).pass_all();
        } else {
            s.pass_all().pass_all().pass_all();
        }
        assert_eq!(s.st.turn.step, Step::Draw);
        let mut s = Script::new(load_json(&save_json(&s.st)).unwrap());
        for _ in 0..8 {
            if s.st.turn.step == Step::PostcombatMain {
                break;
            }
            s.pass_all();
        }
        assert_eq!(s.st.turn.step, Step::PostcombatMain);
        s.pass_all().pass_all();
        assert_eq!(s.st.turn.step, Step::Upkeep);
        assert_eq!(s.st.stack.len(), usize::from(skipped));
        if skipped {
            s.pass_all().pass_all();
            assert_eq!(s.st.turn.step, Step::Upkeep);
            assert!(s.st.stack.is_empty());
        }
        s.pass_all();
        assert_eq!(s.st.turn.step, Step::Draw);
        assert_eq!(s.st.zones.list(Library, A).len(), 13);
        s.pass_all();
        assert_eq!(s.st.turn.step, Step::End);
    }
}
#[test]
fn reject_mixed_steps_unknown_conditions_and_nonplayer_auras() {
    for bad in [
        HOUR.replace("FirstUpkeep$ True", "FirstUpkeep$ False"),
        HOUR.replace(
            "FirstUpkeep$ True",
            "FirstUpkeep$ True | Phase$ End of Turn",
        ),
        HOUR.replace("Player.EnchantedBy", "Player"),
        HOUR.replace("Enchant:Player", "Enchant:Creature"),
        HOUR.replace(
            "ExtraPhase$ Upkeep",
            "ExtraPhase$ Upkeep | AfterPhase$ EndCombat",
        ),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
