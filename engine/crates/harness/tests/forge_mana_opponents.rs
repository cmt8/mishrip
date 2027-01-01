//! D-528. See docs/rules-notes/d528-opponents-gain-life.md.
use engine_core::mana::ManaType::{Colorless, Green};
use engine_core::testing::Scenario;
use engine_core::turn::Step;
use engine_core::zones::Zone::{Battlefield, Hand};
use engine_core::{GameConfig, PlayerId};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const LAND: &str = "Name:Test Brook\nManaCost:no cost\nTypes:Land\n\
A:AB$ Mana | Cost$ T | Produced$ C | SpellDescription$ Text.\n\
A:AB$ Mana | Cost$ T | Produced$ Combo R G | SubAbility$ Bless | SpellDescription$ Text.\n\
SVar:Bless:DB$ GainLife | LifeAmount$ 1 | Defined$ Player.Opponent\nOracle:Text.";
const LIMIT: &str = "Name:Test Crown\nManaCost:1\nTypes:Artifact\nS:Mode$ CantChangeLife | ValidPlayer$ You | Description$ Text.\nOracle:Text.";
const WATCH: &str = "Name:Test Garden\nManaCost:1\nTypes:Enchantment\n\
T:Mode$ LifeGained | ValidPlayer$ You | TriggerZones$ Battlefield | Execute$ Study | TriggerDescription$ Text.\n\
SVar:Study:DB$ Draw | NumCards$ 1\nOracle:Text.";
const SPELL: &str = "Name:Test Hare\nManaCost:G\nTypes:Creature Rabbit\nPT:1/1\nOracle:";

fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[LAND, LIMIT, WATCH, SPELL], &[]),
        528,
    );
    for p in [A, B, C] {
        sc.library(p, "Forest", 7);
    }
    sc.turn(A, Step::PrecombatMain);
    sc.card(A, Battlefield, "Test Brook");
    sc.card(A, Hand, "Test Hare");
    sc
}

#[test]
fn cr_605_3b_each_opponent_gains_only_on_the_colored_activation() {
    for (mana, life) in [(Green, 41), (Colorless, 40)] {
        let mut s = Script::new(scene().build());
        s.tap("Test Brook", mana);
        assert_eq!(s.st.player(A).life, 40);
        assert_eq!(s.st.player(A).mana_pool.amounts[mana.index()], 1);
        assert_eq!(s.st.player(B).life, life);
        assert_eq!(s.st.player(C).life, life);
    }
}

#[test]
fn cr_119_9_only_a_player_who_gained_life_triggers_before_priority() {
    let mut sc = scene();
    sc.card(C, Battlefield, "Test Crown");
    sc.card(B, Battlefield, "Test Garden");
    sc.card(C, Battlefield, "Test Garden");
    let mut s = Script::new(sc.build());
    s.cast("Test Hare");
    let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut replay] {
        g.tap("Test Brook", Green).pay();
        assert_eq!(g.st.player(B).life, 41);
        assert_eq!(g.st.player(C).life, 40);
        assert_eq!(g.st.stack.len(), 2);
        g.pass_all();
        assert!(g.find(B, Hand, "Forest").is_some());
        assert!(g.find(C, Hand, "Forest").is_none());
        g.pass_all();
        assert!(g.find(A, Battlefield, "Test Hare").is_some());
    }
    assert_eq!(save_json(&s.st), save_json(&replay.st));
}

#[test]
fn refuse_targeted_or_unknown_mana_instructions() {
    for text in [
        LAND.replace("Defined$ Player.Opponent", "ValidTgts$ Opponent"),
        LAND.replace("LifeAmount$ 1", "LifeAmount$ X"),
    ] {
        assert!(!forge_test_blockers(&text).is_empty(), "{text}");
    }
}
