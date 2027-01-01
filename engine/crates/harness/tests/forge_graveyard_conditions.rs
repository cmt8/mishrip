//! D-529. See docs/rules-notes/d529-graveyard-conditions.md.
use engine_core::mana::ManaType::Black;
use engine_core::testing::Scenario;
use engine_core::turn::Step;
use engine_core::zones::Zone::{Graveyard, Hand, Library};
use engine_core::{GameConfig, PlayerId};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const SPELL: &str = "Name:Test Cache\nManaCost:0\nTypes:Sorcery\n\
A:SP$ Mill | Defined$ You | NumCards$ 1 | SubAbility$ Reward | SpellDescription$ Text.\n\
SVar:Reward:DB$ Mana | ConditionPresent$ Instant.YouOwn,Sorcery.YouOwn | ConditionZone$ Graveyard | ConditionCompare$ GE2 | Produced$ B | Amount$ 3\nOracle:Text.";
const NOTE: &str = "Name:Test Note\nManaCost:1\nTypes:Instant\nA:SP$ Draw | NumCards$ 1 | SpellDescription$ Text.\nOracle:Text.";
const RAT: &str = "Name:Test Mouse\nManaCost:1\nTypes:Creature Mouse\nPT:1/1\nOracle:";

#[test]
fn cr_608_2h_count_after_the_mill_and_before_this_spell_leaves_the_stack() {
    for (top, expected) in [
        ("Test Note", 3),
        ("Test Cache", 3),
        ("Test Mouse", 0),
        ("Forest", 0),
    ] {
        let mut sc = Scenario::new(
            GameConfig::constructed_1v1(),
            forge_test_catalog(&[SPELL, NOTE, RAT], &[]),
            529,
        );
        for p in [A, B] {
            sc.library(p, "Forest", 8);
        }
        sc.turn(A, Step::PrecombatMain);
        sc.card(A, Hand, "Test Cache");
        sc.card(A, Graveyard, "Test Note");
        sc.card(B, Graveyard, "Test Note");
        sc.card(A, Library, top);
        let mut s = Script::new(sc.build());
        s.cast("Test Cache").pay();
        let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut replay] {
            g.pass_all();
            assert_eq!(g.st.player(A).mana_pool.amounts[Black.index()], expected);
        }
        assert_eq!(save_json(&s.st), save_json(&replay.st));
    }
}

#[test]
fn require_the_same_owner_on_each_card_type() {
    for bad in [
        "Instant.YouOwn,Sorcery",
        "Instant.OppOwn,Sorcery.YouOwn",
        "Card.YouOwn+Other",
    ] {
        assert!(
            !forge_test_blockers(&SPELL.replace("Instant.YouOwn,Sorcery.YouOwn", bad)).is_empty()
        );
    }
}
