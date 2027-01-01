//! D-2808. CR 117.2e, 121.2c, 608.2c,h, 613.1, 701.8 and 702.12b.
use card_model::{
    AbilityDef, Body, CardScript, CounterKind, Effect, PlayerRef, describe::rules_text,
};
use engine_core::{Event, GameConfig, PlayerId, testing::Scenario, turn::Step, zones::Zone::*};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const D: PlayerId = PlayerId(3);
const RAIN: &str = "Test Rain over Peaks";
const GOAT: &str = "Test Peak Goat";
const RAM: &str = "Test Granite Ram";
const BOAR: &str = "Test Old Boar";
const SPELL: &str = "Name:Test Rain over Peaks\nManaCost:0\nTypes:Sorcery\n\
A:SP$ Draw | Defined$ Player.controlsCreature.powerGE4_GE1 | SubAbility$ Storm | SpellDescription$ Text.\n\
SVar:Storm:DB$ DestroyAll | ValidCards$ Creature\nOracle:Text.";
const SMALL: &str = "Name:Test Peak Goat\nManaCost:2\nTypes:Creature Goat\nPT:3/2\nOracle:";
const LARGE: &str = "Name:Test Old Boar\nManaCost:3\nTypes:Creature Boar\nPT:4/3\nOracle:";
const STONE: &str = "Name:Test Granite Ram\nManaCost:4\nTypes:Artifact Creature Sheep\nPT:6/5\nK:Indestructible\nOracle:Indestructible";
const GAIN: &str = "Name:Test Mountain Lure\nManaCost:0\nTypes:Instant\nA:SP$ GainControl | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const DOUBLE: &str = "Name:Test Twin Peaks\nManaCost:2\nTypes:Enchantment\n\
R:Event$ Draw | ActiveZones$ Battlefield | ValidPlayer$ You | ReplaceWith$ Pair | Description$ Text.\n\
SVar:Pair:DB$ Draw | Defined$ You | NumCards$ 2\nOracle:Text.";
fn scene(spell: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::free_for_all(4),
        forge_test_catalog(&[spell, SMALL, LARGE, STONE, GAIN, DOUBLE], &[]),
        2808,
    );
    for p in [A, B, C, D] {
        sc.library(p, "Forest", 8);
    }
    sc.card(B, Hand, RAIN);
    sc.turn(B, Step::PostcombatMain);
    sc
}
fn draws(s: &Script) -> Vec<PlayerId> {
    s.events
        .iter()
        .filter_map(|e| match e {
            Event::Drew { player, .. } => Some(*player),
            _ => None,
        })
        .collect()
}
#[test]
fn draw_once_per_qualifying_player_in_turn_order_then_destroy() {
    let mut sc = scene(SPELL);
    sc.cards(B, Battlefield, &[GOAT, BOAR, RAM]);
    sc.card(A, Battlefield, GOAT);
    sc.card(A, Battlefield, BOAR);
    sc.card(C, Battlefield, GOAT);
    let goat = sc.card(D, Battlefield, GOAT);
    sc.counters(goat, CounterKind::PlusOne, 1);
    sc.card(D, Battlefield, "Test Twin Peaks");
    let mut s = Script::new(sc.build());
    let id = s.find(B, Hand, RAIN).unwrap();
    let text = rules_text(s.st.card_def(id)).join(" ");
    assert!(
        text.contains("controls a creature with power 4 or greater")
            && text.contains("draws a card"),
        "{text}"
    );
    s.cast(RAIN);
    let mut copy = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut copy] {
        g.pass_all().keep_graveyard_order();
        assert_eq!(draws(g), [B, D, D, A]);
        let last_draw = g
            .events
            .iter()
            .rposition(|e| matches!(e, Event::Drew { .. }))
            .unwrap();
        let first_death = g
            .events
            .iter()
            .position(|e| {
                matches!(
                    e,
                    Event::ZoneChange {
                        from: Battlefield,
                        to: Graveyard,
                        ..
                    }
                )
            })
            .unwrap();
        assert!(last_draw < first_death);
        assert!(g.find(B, Battlefield, RAM).is_some());
        for p in [A, B, C, D] {
            assert!(g.find(p, Graveyard, GOAT).is_some());
        }
    }
    assert_eq!(s.st.state_hash(), copy.st.state_hash());
}
#[test]
fn eligibility_uses_the_controller_at_resolution() {
    let mut sc = scene(SPELL);
    sc.card(A, Battlefield, BOAR);
    sc.card(C, Hand, "Test Mountain Lure");
    let mut s = Script::new(sc.build());
    s.cast(RAIN)
        .pass()
        .cast("Test Mountain Lure")
        .target(BOAR)
        .pass_all()
        .pass_all();
    assert_eq!(draws(&s), [C]);
    assert!(s.find(A, Graveyard, BOAR).is_some());
}
#[test]
fn the_destruction_still_happens_with_no_draws() {
    for (power, expected) in [(3, vec![A]), (4, vec![]), (7, vec![])] {
        let mut sc = scene(&SPELL.replace("powerGE4", &format!("powerGE{power}")));
        sc.card(A, Battlefield, GOAT);
        let boar = sc.card(C, Battlefield, BOAR);
        sc.counters(boar, CounterKind::MinusOne, 2);
        let mut s = Script::new(sc.build());
        s.cast(RAIN).pass_all();
        assert_eq!(draws(&s), expected);
        assert!(s.find(A, Graveyard, GOAT).is_some());
        assert!(s.find(C, Graveyard, BOAR).is_some());
    }
}
#[test]
fn a_group_cannot_be_a_single_winner() {
    let catalog = forge_test_catalog(&[SPELL], &[]);
    for who in [
        PlayerRef::You,
        PlayerRef::ExceptCaster,
        PlayerRef::OtherOpponents,
        PlayerRef::ControllersWithMinimumPower(3),
    ] {
        let mut script = CardScript {
            verified: true,
            tests: vec!["winning".into()],
            card: catalog.get(catalog.find(RAIN).unwrap()).clone(),
        };
        let AbilityDef::Spell(Body::Effect(m)) = &mut script.card.abilities[0] else {
            panic!()
        };
        m.effect = Effect::WinGame { who };
        let issues = card_db::validate(&script, card_db::Strictness::Strict);
        if who == PlayerRef::You {
            assert!(issues.is_empty(), "{issues:?}");
        } else {
            assert!(
                issues
                    .iter()
                    .any(|e| e.contains("a win instruction needs a single player")),
                "{issues:?}"
            );
        }
    }
}
#[test]
fn require_supported_comparison_and_a_single_creature_threshold() {
    assert!(forge_test_blockers(SPELL).is_empty());
    for bad in [
        SPELL.replace("_GE1", "_GE2"),
        SPELL.replace("powerGE4", "powerGT4"),
        SPELL.replace("powerGE4", "powerGEX"),
        SPELL.replace("Creature.", "Land."),
        SPELL.replace("SP$ Draw", "SP$ GainLife"),
    ] {
        assert!(
            forge_test_blockers(&bad)
                .iter()
                .any(|s| s.starts_with("defined:player ")),
            "{bad}"
        );
    }
}
