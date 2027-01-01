//! CR 704.5k. Invented Forge scripts, compiled and played (D-127).
//! Rules and tests in docs/rules-notes/d127-world.md.

use engine_core::actions::{GameAction, execute};
use engine_core::layers::chars;
use engine_core::replacement::{MoveCause, Proposed};
use engine_core::testing::{Scenario, perform_batch};
use engine_core::turn::Step;
use engine_core::zones::Zone;
use engine_core::{ChoiceKind, Event, GameConfig, PlayerId};
use harness::forge_test_catalog;
use harness::script::Script;

const P0: PlayerId = PlayerId(0);
const P1: PlayerId = PlayerId(1);
const HILL: &str = "Name:Test Hill\nManaCost:G\nTypes:World Enchantment\nOracle:";
const SEA: &str = "Name:Test Sea\nManaCost:U\nTypes:World Creature Elemental\nPT:1/4\nK:Indestructible\nOracle:Indestructible";
const GATE: &str = "Name:Test Brass Horizon\nManaCost:1\nTypes:World Artifact\nOracle:";
const SKY: &str = "Name:Test Sky\nManaCost:W\nTypes:World Enchantment\nOracle:";

fn scenario(extra: &[&str]) -> Scenario {
    let mut cards = vec![HILL, SEA, GATE, SKY];
    cards.extend_from_slice(extra);
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&cards, &[]),
        127,
    );
    for p in [P0, P1] {
        sc.library(p, "Forest", 10);
    }
    sc.turn(P0, Step::PrecombatMain);
    sc
}

// CR 205.4f, 704.5k, 701.8b (2026-11-06). All names, controllers and types
// compete. The old indestructible world goes without a destruction or sacrifice.
#[test]
fn casting_a_world_replaces_the_old_world_even_under_another_controller() {
    let mut sc = scenario(&[]);
    let old = sc.card(P1, Zone::Battlefield, "Test Sea");
    sc.card(P0, Zone::Battlefield, "Forest");
    sc.card(P0, Zone::Hand, "Test Hill");
    let mut s = Script::new(sc.build());
    s.cast("Test Hill").pay();
    assert!(s.st.objects.contains_key(&old));
    s.pass_all();
    assert_eq!(s.kind(), ChoiceKind::Priority);
    assert!(s.find(P1, Zone::Graveyard, "Test Sea").is_some());
    assert!(s.find(P0, Zone::Battlefield, "Test Hill").is_some());
    assert_eq!(
        s.count(|e| matches!(e, Event::ZoneChange { old: id, .. } if *id == old)),
        1
    );
    assert_eq!(s.count(|e| matches!(e, Event::Sacrificed { .. })), 0);
}

// CR 704.5k / 614.1. The world rule proposes a graveyard move and replacements
// can change the destination. A fresh layer timestamp doesn't renew world.
#[test]
fn a_layer_timestamp_is_not_the_duration_and_the_move_is_replaceable() {
    let mut sc = scenario(&[]);
    let old = sc.card(P0, Zone::Battlefield, "Test Brass Horizon");
    let fresh = sc.card(P0, Zone::Battlefield, "Test Sea");
    sc.card(P0, Zone::Battlefield, "Test Exiler");
    let mut st = sc.build();
    execute(&mut st, GameAction::NewTimestamp { object: old });
    assert!(st.object(old).timestamp > st.object(fresh).timestamp);
    let s = Script::new(st);
    assert!(s.st.objects.contains_key(&fresh));
    assert!(s.find(P0, Zone::Exile, "Test Brass Horizon").is_some());
}

// CR 704.5k / 613.7m. Two worlds enter from a graveyard together. The tie
// puts both of them and the older one into their owners' graveyards.
#[test]
fn a_tie_for_newest_leaves_no_world() {
    let restore = "Name:Test Rekindle\nManaCost:W\nTypes:Sorcery\n\
        A:SP$ ChangeZoneAll | ChangeType$ Enchantment.YouCtrl | Origin$ Graveyard | Destination$ Battlefield | SpellDescription$ Text.\nOracle:Text.";
    let mut sc = scenario(&[restore]);
    sc.card(P1, Zone::Battlefield, "Test Sea");
    sc.cards(P0, Zone::Graveyard, &["Test Hill", "Test Sky"]);
    sc.card(P0, Zone::Battlefield, "Plains");
    sc.card(P0, Zone::Hand, "Test Rekindle");
    let mut s = Script::new(sc.build());
    s.cast("Test Rekindle").pay().pass_all();
    assert_eq!(
        s.count(|e| matches!(
            e,
            Event::ZoneChange {
                to: Zone::Battlefield,
                ..
            }
        )),
        2
    );
    assert!(s.find(P0, Zone::Graveyard, "Test Hill").is_some());
    assert!(s.find(P0, Zone::Graveyard, "Test Sky").is_some());
    assert!(s.find(P1, Zone::Graveyard, "Test Sea").is_some());
}

// CR 704.5k / 704.4 / 704.8. Two players' worlds enter together, then a
// third enters before priority. Only a tie for *shortest* matters.
#[test]
fn a_tie_among_older_worlds_allows_the_unique_newest_to_stay() {
    let mut sc = scenario(&[]);
    let a = sc.card(P0, Zone::Hand, "Test Hill");
    let b = sc.card(P1, Zone::Hand, "Test Sky");
    let c = sc.card(P0, Zone::Hand, "Test Sea");
    let mut st = sc.build();
    let enter = |id| Proposed::moving(id, Zone::Battlefield, MoveCause::Resolve);
    perform_batch(&mut st, vec![enter(a), enter(b)]);
    perform_batch(&mut st, vec![enter(c)]);
    let s = Script::new(st);
    assert!(s.find(P0, Zone::Graveyard, "Test Hill").is_some());
    assert!(s.find(P1, Zone::Graveyard, "Test Sky").is_some());
    assert!(s.find(P0, Zone::Battlefield, "Test Sea").is_some());
}

// CR 707.2, 707.4, 704.5k. A permanent already in play becomes a world,
// more recently than the permanent it copied, despite being an older object.
#[test]
fn becoming_a_copy_acquires_world_now() {
    let glass = "Name:Test Glass\nManaCost:1\nTypes:Artifact\n\
        A:AB$ Clone | Cost$ T | ValidTgts$ Artifact | SpellDescription$ Text.\nOracle:Text.";
    let mut sc = scenario(&[glass]);
    let mirror = sc.card(P0, Zone::Battlefield, "Test Glass");
    let fresh = sc.card(P1, Zone::Battlefield, "Test Brass Horizon");
    let mut s = Script::new(sc.build());
    s.activate("Test Glass").target_object(fresh).pass_all();
    assert!(s.find(P1, Zone::Graveyard, "Test Brass Horizon").is_some());
    assert_eq!(chars(&s.st, mirror).name, "Test Brass Horizon");
}

// CR 707.2, 704.5k, 704.5d. The two token copies become worlds at the
// same time. All three go to the graveyard before the tokens cease to exist.
#[test]
fn token_copies_tie_without_copying_the_originals_age() {
    let copy = "Name:Test Tide\nManaCost:U\nTypes:Instant\n\
        A:SP$ CopyPermanent | ValidTgts$ Creature | NumCopies$ 2 | SpellDescription$ Text.\nOracle:Text.";
    let mut sc = scenario(&[copy]);
    let original = sc.card(P1, Zone::Battlefield, "Test Sea");
    sc.card(P0, Zone::Battlefield, "Island");
    sc.card(P0, Zone::Hand, "Test Tide");
    let mut s = Script::new(sc.build());
    s.cast("Test Tide").target_object(original).pay().pass_all();
    assert_eq!(s.count(|e| matches!(e, Event::TokenCreated { .. })), 2);
    assert_eq!(
        s.count(|e| matches!(
            e,
            Event::ZoneChange {
                from: Zone::Battlefield,
                to: Zone::Graveyard,
                ..
            }
        )),
        3
    );
    assert!(s.find(P1, Zone::Graveyard, "Test Sea").is_some());
    assert!(s.st.objects.values().all(|o| !o.is_token));
}

// CR 702.26b–d / 704.5k. Phased-out worlds do not count. Phasing in does
// not give one a new age, even after a save and reload.
#[test]
fn a_phased_out_world_keeps_its_age() {
    let mut sc = scenario(&[]);
    let old = sc.card(P0, Zone::Battlefield, "Test Brass Horizon");
    let fresh = sc.card(P1, Zone::Battlefield, "Test Sky");
    let mut st = sc.build();
    execute(&mut st, GameAction::PhaseOut { objects: vec![old] });
    let mut s = Script::new(st);
    assert!(s.st.objects.contains_key(&old) && s.st.objects.contains_key(&fresh));
    for player in [P0, P1] {
        let view = engine_core::player_view(&s.st, player);
        assert_eq!(view.phased_out[0].older_worlds, Some(0));
        assert_eq!(view.battlefield[0].older_worlds, Some(1));
    }
    let mut reload = Script::new(harness::load_json(&harness::save_json(&s.st)).unwrap());
    for game in [&mut s, &mut reload] {
        execute(&mut game.st, GameAction::PhaseIn { objects: vec![old] });
        game.pass();
        assert!(
            game.find(P0, Zone::Graveyard, "Test Brass Horizon")
                .is_some()
        );
        assert!(game.st.objects.contains_key(&fresh));
    }
    assert_eq!(s.st.state_hash(), reload.st.state_hash());
}

// CR 704.5j–k / 704.7. A legend choice remains necessary even though the
// older world is going away. Choosing the newer legend gives the older two
// reasons to leave, but the controller only chooses a replacement once.
#[test]
fn world_and_legend_rule_have_one_replaceable_move() {
    use engine_core::OptionDesc;
    let crown = "Name:Test Deep Crown\nManaCost:B\nTypes:Legendary World Artifact\nOracle:";
    let mut sc = scenario(&[crown]);
    sc.card(P0, Zone::Battlefield, "Test Deep Crown");
    let keep = sc.card(P0, Zone::Battlefield, "Test Deep Crown");
    let replacement = sc.card(P0, Zone::Battlefield, "Test Exiler");
    sc.card(P1, Zone::Battlefield, "Test Exiler");
    let mut s = Script::new(sc.build());
    assert_eq!(s.kind(), ChoiceKind::LegendRule);
    s.pick(
        "newer legend",
        |_, o| matches!(o, OptionDesc::Card { card } if *card == keep),
    );
    assert_eq!(s.kind(), ChoiceKind::ChooseReplacement);
    s.pick(
        "one exile replacement",
        |_, o| matches!(o, OptionDesc::Replacement { source, .. } if *source == replacement),
    );
    assert_eq!(s.kind(), ChoiceKind::Priority);
    assert!(s.st.objects.contains_key(&keep));
    assert!(s.find(P0, Zone::Exile, "Test Deep Crown").is_some());
}

// CR 707.2 / 704.5k. Becoming another world doesn't interrupt having the
// supertype, but losing and regaining it starts the duration over.
#[test]
fn copying_preserves_uninterrupted_world_time_only() {
    for interrupted in [true, false] {
        let mut sc = scenario(&[]);
        let old = sc.card(P0, Zone::Battlefield, "Test Hill");
        let new = sc.card(P1, Zone::Battlefield, "Test Sky");
        let land = sc.card(P0, Zone::Battlefield, "Forest");
        let mut st = sc.build();
        for target in [land, new] {
            if target == land && !interrupted {
                continue;
            }
            let values = engine_core::copy::values(&st, target);
            execute(
                &mut st,
                GameAction::BecomeCopy {
                    object: old,
                    origin: None,
                    values,
                    until_end_of_turn: false,
                },
            );
        }
        let s = Script::new(st);
        assert_eq!(s.st.objects.contains_key(&old), interrupted);
        assert_eq!(s.st.objects.contains_key(&new), !interrupted);
    }
}

// CR 701.27 / 704.5k. A new timestamp from transforming is relevant only if
// the permanent acquired world by transforming.
#[test]
fn transforming_to_a_world_can_be_a_new_acquisition() {
    for already in [true, false] {
        let front = if already {
            "World Enchantment"
        } else {
            "Enchantment"
        };
        let horizon = format!(
            "Name:Test Dark Horizon\nManaCost:U\nTypes:{front}\n\
            AlternateMode:DoubleFaced\nOracle:\n\nALTERNATE\n\n\
            Name:Test Bright Horizon\nManaCost:no cost\nColors:white\nTypes:World Enchantment\nOracle:"
        );
        let mut sc = scenario(&[&horizon]);
        let old = sc.card(P0, Zone::Battlefield, "Test Dark Horizon");
        let new = sc.card(P1, Zone::Battlefield, "Test Sky");
        let mut st = sc.build();
        execute(&mut st, GameAction::Transform { object: old });
        let s = Script::new(st);
        assert_eq!(s.st.objects.contains_key(&old), !already);
        assert_eq!(s.st.objects.contains_key(&new), already);
    }
}

// CR 704.5k / 707.5. An entering copy starts its own duration. It survives
// the original like any other newer world.
#[test]
fn a_single_token_copy_is_newer_than_the_world_it_copies() {
    let copy = "Name:Test Sea Mirror\nManaCost:U\nTypes:Instant\n\
        A:SP$ CopyPermanent | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
    let mut sc = scenario(&[copy]);
    let original = sc.card(P1, Zone::Battlefield, "Test Sea");
    sc.card(P0, Zone::Battlefield, "Island");
    sc.card(P0, Zone::Hand, "Test Sea Mirror");
    let mut s = Script::new(sc.build());
    s.cast("Test Sea Mirror")
        .target_object(original)
        .pay()
        .pass_all();
    assert!(s.find(P1, Zone::Graveyard, "Test Sea").is_some());
    let token = s.st.objects.values().find(|o| o.is_token).unwrap();
    assert_eq!(token.zone, Zone::Battlefield);
    assert_eq!(chars(&s.st, token.id).name, "Test Sea");
}

// CR 704.3 / 704.8 / 603.10a. The newest world is a zero-toughness creature.
// It and the older world leave together. Its own death trigger still sees it.
#[test]
fn other_state_based_actions_see_the_same_battlefield() {
    let spark = "Name:Test Last Spark\nManaCost:R\nTypes:World Creature Elemental\nPT:1/0\n\
        T:Mode$ ChangesZone | Origin$ Battlefield | Destination$ Graveyard | ValidCard$ Card.Self | Execute$ TrigGain | TriggerDescription$ Text.\n\
        SVar:TrigGain:DB$ GainLife | LifeAmount$ 2\nOracle:Text.";
    let mut sc = scenario(&[spark]);
    sc.card(P1, Zone::Battlefield, "Test Sky");
    sc.card(P0, Zone::Battlefield, "Test Last Spark");
    let mut s = Script::new(sc.build());
    assert!(s.find(P0, Zone::Graveyard, "Test Last Spark").is_some());
    assert!(s.find(P1, Zone::Graveyard, "Test Sky").is_some());
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all();
    assert_eq!(s.st.player(P0).life, 42);
}

// CR 701.19a / 704.5g, k / 704.7. A regeneration shield replaces the
// lethal damage destruction, but cannot undo the separate world rule.
#[test]
fn regenerating_a_lethally_damaged_world_cannot_keep_it() {
    let shore = "Name:Test Shore\nManaCost:G\nTypes:World Creature Elemental\nPT:2/1\nOracle:";
    let mut sc = scenario(&[shore]);
    let damaged = sc.card(P0, Zone::Battlefield, "Test Shore");
    let new = sc.card(P1, Zone::Battlefield, "Test Sky");
    let mut st = sc.build();
    execute(
        &mut st,
        GameAction::AddRegenerationShield { object: damaged },
    );
    execute(
        &mut st,
        GameAction::Damage {
            source: new,
            target: engine_core::events::DamageTarget::Object(damaged),
            amount: 1,
            combat: false,
            deathtouch: false,
            infect: false,
            wither: false,
        },
    );
    let s = Script::new(st);
    assert_eq!(s.count(|e| matches!(e, Event::Regenerated { .. })), 1);
    assert!(s.find(P0, Zone::Graveyard, "Test Shore").is_some());
}
