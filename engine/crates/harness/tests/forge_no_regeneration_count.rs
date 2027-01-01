//! D-723. See docs/rules-notes/d723-count-destroyed.md.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{GameConfig, PlayerId, testing::Scenario, turn::Step, zones::Zone::*};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const SPELL: &str = "Name:Test Bitter Storm\nManaCost:0\nTypes:Sorcery\n\
A:SP$ DestroyAll | ValidCards$ Creature | RememberDestroyed$ True | NoRegen$ True | SubAbility$ Draw | SpellDescription$ Text.\n\
SVar:Draw:DB$ Draw | NumCards$ X | SubAbility$ End\nSVar:X:Remembered$Amount\nSVar:End:DB$ Cleanup | ClearRemembered$ True\nOracle:Destroy all creatures. They can't be regenerated. Draw a card for each creature destroyed this way.";
const BEAR: &str = "Name:Test Bark Bear\nManaCost:1\nTypes:Creature Bear\nPT:2/2\nOracle:";
const IRON: &str = "Name:Test Iron Wolf\nManaCost:1\nTypes:Creature Wolf\nPT:3/3\nK:Indestructible\nOracle:Indestructible";
const GUARD: &str = "Name:Test Regrow\nManaCost:0\nTypes:Instant\nA:SP$ Regenerate | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Regenerate target creature.";
const GATE: &str = "Name:Test Mist Gate\nManaCost:1\nTypes:Enchantment\n\
R:Event$ Moved | ActiveZones$ Battlefield | Origin$ Battlefield | Destination$ Graveyard | ValidLKI$ Creature | ReplaceWith$ Exile | Description$ Text.\n\
SVar:Exile:DB$ ChangeZone | Hidden$ True | Origin$ All | Destination$ Exile | Defined$ ReplacedCard\nOracle:Text.";
#[test]
fn regeneration_is_bypassed_but_a_shield_and_indestructible_still_work() {
    for exile in [false, true] {
        let mut sc = Scenario::new(
            GameConfig::commander(2),
            forge_test_catalog(&[SPELL, BEAR, IRON, GUARD, GATE], &[]),
            723,
        );
        sc.turn(A, Step::PrecombatMain);
        for p in [A, B] {
            sc.library(p, "Forest", 8);
        }
        let bears = sc.cards(A, Battlefield, &["Test Bark Bear"; 2]);
        sc.counters(bears[0], CounterKind::SHIELD, 1);
        sc.cards(B, Battlefield, &["Test Iron Wolf", "Test Bark Bear"]);
        if exile {
            sc.card(B, Battlefield, "Test Mist Gate");
        }
        sc.card(A, Hand, "Test Regrow");
        let spell = sc.card(A, Hand, "Test Bitter Storm");
        let mut s = Script::new(sc.build());
        let words = rules_text(s.st.card_def(spell)).join(" ");
        assert!(
            words.contains("can't be regenerated")
                && words.contains("each creature destroyed this way"),
            "{words}"
        );
        s.cast("Test Regrow")
            .target_object(bears[1])
            .pass_all()
            .cast("Test Bitter Storm");
        let mut g = Script::new(load_json(&save_json(&s.st)).unwrap());
        g.pass_all();
        if exile {
            g.pick("shield first",|_,o|matches!(o,engine_core::OptionDesc::CounterRule{object,..} if *object==bears[0]));
        }
        assert_eq!(g.st.player(A).drawn_this_turn, 2);
        assert_eq!(g.st.object(bears[0]).zone, Battlefield);
        assert_eq!(g.st.object(bears[0]).counters_of(CounterKind::SHIELD), 0);
        assert!(g.find(B, Battlefield, "Test Iron Wolf").is_some());
        for p in [A, B] {
            assert!(
                g.find(p, if exile { Exile } else { Graveyard }, "Test Bark Bear")
                    .is_some()
            );
        }
    }
}
#[test]
fn unsupported_destruction_scopes_stay_blocked() {
    for bad in [
        SPELL.replace("NoRegen$ True", "NoRegenValid$ Creature.Red"),
        SPELL.replace(
            "ValidCards$ Creature",
            "ValidCards$ Creature | Zone$ Graveyard",
        ),
        SPELL.replace("Remembered$Amount", "Remembered$Unknown"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
