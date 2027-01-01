//! D-981. See docs/rules-notes/d981-emblem-prevention.md.
use card_model::{CounterKind as C, describe::rules_text};
use engine_core::{Event, GameConfig, PlayerId, testing::Scenario, turn::Step, zones::Zone::*};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const VOW: &str = "Name:Test Frost Scribe\nManaCost:0\nTypes:Legendary Planeswalker Scribe\nLoyalty:3\n\
 A:AB$ Effect | Cost$ SubCounter<3/LOYALTY> | Planeswalker$ True | Ultimate$ True | Name$ Emblem — Test Frost | ReplacementEffects$ Cool | Duration$ Permanent | SpellDescription$ Text.\n\
 SVar:Cool:Event$ DamageDone | ValidTarget$ You,Planeswalker.YouCtrl | ReplaceWith$ Melt | PreventionEffect$ True | Description$ Text.\n\
 SVar:Melt:DB$ ReplaceDamage | Amount$ Left\n\
 SVar:Left:ReplaceCount$DamageAmount/Minus.2\nOracle:Text.";
const WALKER: &str = "Name:Test Furnace Scribe\nManaCost:0\nTypes:Legendary Planeswalker Furnace\nLoyalty:13\n\
 A:AB$ GainLife | Cost$ AddCounter<1/LOYALTY> | Planeswalker$ True | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";
const FLAME: &str = "Name:Test Furnace Blast\nManaCost:0\nTypes:Instant\n\
 A:SP$ DamageAll | ValidPlayers$ Player | ValidCards$ Planeswalker | NumDmg$ 5 | SpellDescription$ Text.\nOracle:Text.";
const SPARK: &str = "Name:Test Furnace Spark\nManaCost:0\nTypes:Instant\n\
 A:SP$ DealDamage | ValidTgts$ Player | NumDmg$ 1 | SpellDescription$ Text.\nOracle:Text.";
#[test]
fn prevention_outlives_its_creator_and_applies_separately_for_each_recipient_and_hit() {
    for zone in ["", "ActiveZones$ Command | "] {
        let vow = VOW.replace("ValidTarget$ You", &format!("{zone}ValidTarget$ You"));
        let mut sc = Scenario::new(
            GameConfig::commander(2),
            forge_test_catalog(&[&vow, WALKER, FLAME, SPARK], &[]),
            981,
        );
        sc.turn(A, Step::PrecombatMain);
        for p in [A, B] {
            sc.library(p, "Forest", 5);
        }
        let maker = sc.card(A, Battlefield, "Test Frost Scribe");
        let own = sc.card(A, Battlefield, "Test Furnace Scribe");
        let other = sc.card(B, Battlefield, "Test Furnace Scribe");
        for (object, n) in [(maker, 3), (own, 13), (other, 13)] {
            sc.counters(object, C::LOYALTY, n);
        }
        sc.cards(
            A,
            Hand,
            &[
                "Test Furnace Blast",
                "Test Furnace Blast",
                "Test Furnace Spark",
            ],
        );
        let mut s = Script::new(sc.build());
        let text = rules_text(s.st.card_def(maker)).join(" ");
        assert!(
            text.contains("you or a planeswalker you control")
                && text.contains("prevent all but 2 of that damage"),
            "{text}"
        );
        s.activate("Test Frost Scribe").pay().pass_all();
        assert!(s.find(A, Graveyard, "Test Frost Scribe").is_some());
        assert!(
            s.st.zones
                .command
                .iter()
                .any(|id| s.st.object(*id).emblem.is_some())
        );
        let mut restored = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut restored] {
            for _ in 0..2 {
                g.cast("Test Furnace Blast").pay().pass_all();
            }
            g.cast("Test Furnace Spark")
                .target_player(A)
                .pay()
                .pass_all();
            assert_eq!(g.st.player(A).life, 35);
            assert_eq!(g.st.player(B).life, 30);
            assert_eq!(g.st.object(own).counters_of(C::LOYALTY), 9);
            assert_eq!(g.st.object(other).counters_of(C::LOYALTY), 3);
            assert_eq!(
                g.events
                    .iter()
                    .filter(|e| matches!(e, Event::DamagePrevented { amount: 3, .. }))
                    .count(),
                4
            );
            assert!(g.st.shields.is_empty());
        }
        assert_eq!(s.st.state_hash(), restored.st.state_hash());
    }
}
#[test]
fn incompatible_zones_and_unsupported_amounts_stay_blocked() {
    for bad in [
        VOW.replace(
            "ValidTarget$ You",
            "ActiveZones$ Battlefield | ValidTarget$ You",
        ),
        VOW.replace("ValidTarget$ You", "ActiveZones$ Hand | ValidTarget$ You"),
        VOW.replace("Duration$ Permanent", "Duration$ UntilEndOfTurn"),
        VOW.replace("/Minus.2", "/Minus.X"),
        VOW.replace(
            "ValidTarget$ You",
            "IsPresent$ Card.Self+untapped | ValidTarget$ You",
        ),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
