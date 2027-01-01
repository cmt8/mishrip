//! D-1067. Count qualifying controllers, not creatures.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{GameConfig, PlayerId, testing::Scenario, turn::Step, zones::Zone::*};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const SONG: &str = "Name:Test Amber Song\nManaCost:1\nTypes:Enchantment Creature Saga Bard\nPT:5/5\n\
K:Chapter:2:Shield,Reward\n\
SVar:Shield:DB$ Effect | StaticAbilities$ Toll | Duration$ UntilYourNextTurn | SpellDescription$ Text.\n\
SVar:Toll:Mode$ CantAttackUnless | ValidCard$ Creature | Target$ You | Cost$ 1 | Description$ Text.\n\
SVar:Reward:DB$ Token | TokenAmount$ PlayerCountOpponents$HasPropertycontrolsCreature.powerGE3 | TokenScript$ c_a_treasure_sac | TokenOwner$ You | SpellDescription$ Text.\n\
Oracle:Creatures can't attack you unless their controller pays. Create X Treasure tokens, where X is the number of opponents who control a creature with power 3 or greater.";
const FOX: &str = "Name:Test Amber Fox\nManaCost:2\nTypes:Creature Fox\nPT:2/2\nOracle:Text.";
const WIND: &str = "Name:Test Amber Wind\nManaCost:0\nTypes:Instant\nA:SP$ Pump | ValidTgts$ Creature | NumAtt$ +1 | NumDef$ +0 | SpellDescription$ Text.\nOracle:Text.";
const TOKEN: (&str, &str) = (
    "c_a_treasure_sac",
    "Name:Test Honey Coin\nManaCost:no cost\nTypes:Artifact Treasure\nOracle:",
);
#[test]
fn the_final_chapter_counts_each_opponent_once_using_current_power() {
    for (several, pump, expected) in [(true, true, 2), (true, false, 1), (false, false, 0)] {
        let mut sc = Scenario::new(
            GameConfig::commander(3),
            forge_test_catalog(&[SONG, FOX, WIND], &[TOKEN]),
            1067,
        );
        sc.turn(A, Step::Draw);
        for p in [A, B, C] {
            sc.library(p, "Forest", 8);
        }
        let song = sc.card(A, Battlefield, "Test Amber Song");
        sc.counters(song, CounterKind::LORE, 1);
        if several {
            for n in [1, 4] {
                let id = sc.card(B, Battlefield, "Test Amber Fox");
                sc.counters(id, CounterKind::PlusOne, n);
            }
        }
        let cub = sc.card(C, Battlefield, "Test Amber Fox");
        sc.card(A, Hand, "Test Amber Wind");
        let mut s = Script::new(sc.build());
        let text = rules_text(s.st.card_def(song)).join(" ");
        assert!(
            text.contains("number of opponents who control a creature with power 3 or greater"),
            "{text}"
        );
        s.pass_all();
        if pump {
            s.cast("Test Amber Wind").target_object(cub).pass_all();
        }
        let mut s = Script::new(load_json(&save_json(&s.st)).unwrap());
        s.pass_all();
        assert!(s.find(A, Graveyard, "Test Amber Song").is_some());
        assert_eq!(
            s.st.zones
                .battlefield
                .iter()
                .filter(|&&id| s.name(id) == "Test Honey Coin")
                .count(),
            expected
        );
    }
}
#[test]
fn reject_unrelated_properties_or_unbound_thresholds() {
    for bad in [
        SONG.replace("GE3", "GEX"),
        SONG.replace("GE3", "GE3+YouCtrl"),
        SONG.replace("controlsCreature", "controlsCard"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
