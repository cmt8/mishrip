//! D-126. Invented scripts through the Forge compiler, then real decisions.
//! See docs/rules-notes/d126-counter-commander-filters.md.
use card_model::{CounterKind, Keyword};
use engine_core::layers::chars;
use engine_core::testing::Scenario;
use engine_core::turn::Step;
use engine_core::zones::Zone;
use engine_core::{ChoiceKind, Event, GameConfig, OptionDesc, PlayerId};
use harness::script::Script;
use harness::{forge_test_blockers, forge_test_catalog};

const P0: PlayerId = PlayerId(0);
const P1: PlayerId = PlayerId(1);
const CAPTAIN: &str =
    "Name:Test Cartographer\nManaCost:U\nTypes:Legendary Creature Scout\nPT:2/2\nOracle:";
const SCOUT: &str = "Name:Test Mapper\nManaCost:U\nTypes:Creature Scout\nPT:2/2\nOracle:";
const KILL: &str = "Name:Test Dismissal\nManaCost:U\nTypes:Instant\n\
    A:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Destroy target creature.";

fn scenario(cards: &[&str]) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(cards, &[]),
        126,
    );
    for p in [P0, P1] {
        sc.library(p, "Forest", 12);
    }
    sc.turn(P0, Step::PrecombatMain);
    sc
}

// CR 122.1, 613.1f (2026-11-06). Non-stat counters too. The negated filter
// is the complement, independent of the specific counter kind.
#[test]
fn cr_122_1_any_kind_of_counter() {
    let flag = "Name:Test Travel Permit\nManaCost:U\nTypes:Enchantment\n\
        S:Mode$ Continuous | Affected$ Creature.YouCtrl+HasCounters | AddKeyword$ Trample | Description$ Text.\nOracle:Text.";
    let fall = "Name:Test Empty Pockets\nManaCost:U\nTypes:Instant\n\
        A:SP$ DestroyAll | ValidCards$ Creature.!HasCounters | SpellDescription$ Text.\nOracle:Text.";
    let mut sc = scenario(&[SCOUT, flag, fall]);
    sc.cards(P0, Zone::Battlefield, &["Island", "Test Travel Permit"]);
    sc.card(P0, Zone::Hand, "Test Empty Pockets");
    let plain = sc.card(P0, Zone::Battlefield, "Test Mapper");
    let marked: Vec<_> = [CounterKind::PlusOne, CounterKind::STUN, CounterKind::LORE]
        .into_iter()
        .map(|kind| {
            let id = sc.card(P0, Zone::Battlefield, "Test Mapper");
            sc.counters(id, kind, 1);
            id
        })
        .collect();
    let mut s = Script::new(sc.build());
    assert!(!chars(&s.st, plain).has(Keyword::Trample));
    for &id in &marked {
        assert!(chars(&s.st, id).has(Keyword::Trample));
    }
    s.cast("Test Empty Pockets").pay().pass_all();
    assert!(!s.st.zones.battlefield.contains(&plain));
    assert!(marked.iter().all(|id| s.st.zones.battlefield.contains(id)));
    let cat = &s.st.catalog;
    let text = |name| card_model::describe::rules_text(cat.get(cat.find(name).unwrap())).join(" ");
    assert!(
        text("Test Travel Permit")
            .contains("Creatures you control with counters on them have trample")
    );
    assert!(text("Test Empty Pockets").contains("creatures with no counters on them"));
}

// CR 122.1c, 608.2b (2026-11-06). The first destruction consumes the shield,
// which was the only counter. The spell below it now has no legal target.
#[test]
fn cr_608_2b_only_counter_lost() {
    let remove = "Name:Test Expired Permit\nManaCost:U\nTypes:Instant\n\
        A:SP$ Destroy | ValidTgts$ Creature.HasCounters | SpellDescription$ Text.\nOracle:Text.";
    let mut sc = scenario(&[SCOUT, KILL, remove]);
    sc.cards(P0, Zone::Battlefield, &["Island", "Island"]);
    sc.cards(P0, Zone::Hand, &["Test Dismissal", "Test Expired Permit"]);
    let id = sc.card(P1, Zone::Battlefield, "Test Mapper");
    sc.counters(id, CounterKind::SHIELD, 1);
    let mut s = Script::new(sc.build());
    s.cast("Test Expired Permit")
        .target_object(id)
        .pay()
        .cast("Test Dismissal")
        .target_object(id)
        .pay()
        .pass_all()
        .pass_all();
    assert!(s.st.zones.battlefield.contains(&id));
    assert!(chars(&s.st, id).counters.is_empty());
    assert_eq!(s.count(|e| matches!(e, Event::Fizzled { .. })), 1);
}

// CR 603.10a, 903.9a, 608.2h (2026-11-06). Last known information
// survives the command zone move. The new object keeps only the designation.
#[test]
fn cr_603_10a_designated_card_had_counters() {
    let watch = "Name:Test Journal\nManaCost:2\nTypes:Artifact\n\
        T:Mode$ ChangesZone | Origin$ Battlefield | Destination$ Graveyard | ValidCard$ Creature.IsCommander+YouOwn+HasCounters | TriggerZones$ Battlefield | Execute$ Mark | TriggerDescription$ Text.\n\
        SVar:Mark:DB$ GainLife | LifeAmount$ 3\nOracle:Text.";
    let mut sc = scenario(&[CAPTAIN, KILL, watch]);
    let id = sc.commander(P0, Zone::Battlefield, "Test Cartographer");
    sc.counters(id, CounterKind::PlusOne, 1);
    sc.cards(P0, Zone::Battlefield, &["Island", "Test Journal"]);
    sc.card(P0, Zone::Hand, "Test Dismissal");
    let mut s = Script::new(sc.build());
    s.cast("Test Dismissal").target_object(id).pay().pass_all();
    assert_eq!(s.kind(), ChoiceKind::CommanderToCommandZone);
    s.pick("return", |_, o| *o == OptionDesc::Accept);
    let new = s.find(P0, Zone::Command, "Test Cartographer").unwrap();
    assert_ne!(id, new);
    assert!(s.st.is_commander(new));
    assert!(chars(&s.st, new).counters.is_empty());
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all();
    assert_eq!(s.st.player(P0).life, 43);
}

// CR 903.3, 707.2 (2026-11-06). A copied commander and the card itself
// share printed characteristics, but only the designated card survives.
#[test]
fn cr_707_2_commander_is_not_copied() {
    let copy = "Name:Test Mirror Scout\nManaCost:U\nTypes:Legendary Creature Shapeshifter\nPT:0/0\n\
        K:ETBReplacement:Copy:Reflect:Optional\n\
        SVar:Reflect:DB$ Clone | Choices$ Creature.Other | SpellDescription$ Text.\nOracle:Text.";
    let sweep = "Name:Test Recall Crew\nManaCost:U\nTypes:Instant\n\
        A:SP$ DestroyAll | ValidCards$ Creature.!IsCommander,Planeswalker.!IsCommander | SpellDescription$ Text.\nOracle:Text.";
    for copying_commander in [false, true] {
        let mut sc = scenario(&[CAPTAIN, copy, sweep]);
        let original = if copying_commander {
            sc.card(P0, Zone::Hand, "Test Mirror Scout");
            sc.commander(P1, Zone::Battlefield, "Test Cartographer")
        } else {
            sc.commander(P0, Zone::Hand, "Test Mirror Scout");
            sc.card(P1, Zone::Battlefield, "Test Cartographer")
        };
        sc.cards(P0, Zone::Battlefield, &["Island", "Island"]);
        sc.card(P0, Zone::Hand, "Test Recall Crew");
        let mut s = Script::new(sc.build());
        s.cast("Test Mirror Scout").pay().pass_all();
        s.pick("copy", |_, o| *o == OptionDesc::Card { card: original });
        let clone = s.find(P0, Zone::Battlefield, "Test Mirror Scout").unwrap();
        assert_eq!(chars(&s.st, clone).name, chars(&s.st, original).name);
        s.cast("Test Recall Crew").pay().pass_all();
        assert_eq!(
            s.st.zones.battlefield.contains(&original),
            copying_commander
        );
        assert_eq!(s.st.zones.battlefield.contains(&clone), !copying_commander);
    }
}

// CR 108.3, 903.3d (2026-11-06). Control follows layer 2, ownership
// follows the original card. Both tests use the same designation.
#[test]
fn cr_903_3d_owner_and_controller() {
    let owners = "Name:Test Home Base\nManaCost:U\nTypes:Enchantment\n\
        S:Mode$ Continuous | Affected$ Creature.IsCommander+YouOwn | AddKeyword$ Vigilance | Description$ Text.\nOracle:Text.";
    let hired = "Name:Test Field Office\nManaCost:U\nTypes:Enchantment\n\
        S:Mode$ Continuous | Affected$ Creature.IsCommander+YouCtrl | AddKeyword$ Haste | Description$ Text.\nOracle:Text.";
    let take = "Name:Test Recruit\nManaCost:U\nTypes:Instant\n\
        A:SP$ GainControl | ValidTgts$ Creature.IsCommander | SpellDescription$ Text.\nOracle:Text.";
    let mut sc = scenario(&[CAPTAIN, owners, hired, take]);
    let id = sc.commander(P1, Zone::Battlefield, "Test Cartographer");
    sc.card(P1, Zone::Battlefield, "Test Home Base");
    sc.cards(P0, Zone::Battlefield, &["Island", "Test Field Office"]);
    sc.card(P0, Zone::Hand, "Test Recruit");
    let mut s = Script::new(sc.build());
    assert!(chars(&s.st, id).has(Keyword::Vigilance));
    assert!(!chars(&s.st, id).has(Keyword::Haste));
    s.cast("Test Recruit").target_object(id).pay().pass_all();
    let c = chars(&s.st, id);
    assert_eq!(c.controller, P0);
    assert!(c.has(Keyword::Vigilance) && c.has(Keyword::Haste));
}

// CR 903.3d, 106.6, 601.2 (2026-11-06). A spending restriction sees
// the individual card even when casting a commander out of a player's hand.
#[test]
fn cr_903_3d_spending_on_a_commander() {
    let rock = "Name:Test Navigator Stone\nManaCost:1\nTypes:Artifact\n\
        A:AB$ Mana | Cost$ T | Produced$ U | RestrictValid$ Spell.IsCommander+YouOwn | SpellDescription$ Text.\nOracle:Text.";
    for zone in [None, Some(Zone::Hand), Some(Zone::Command)] {
        let mut sc = scenario(&[CAPTAIN, SCOUT, rock]);
        sc.card(P0, Zone::Battlefield, "Test Navigator Stone");
        sc.card(P0, Zone::Hand, "Test Mapper");
        if let Some(z) = zone {
            sc.commander(P0, z, "Test Cartographer");
        } else {
            sc.card(P0, Zone::Hand, "Test Cartographer");
        }
        let mut s = Script::new(sc.build());
        assert!(!s.can_cast("Test Mapper"));
        assert_eq!(s.can_cast("Test Cartographer"), zone.is_some());
        if zone.is_some() {
            s.cast("Test Cartographer").pay().pass_all();
            let id = s.find(P0, Zone::Battlefield, "Test Cartographer").unwrap();
            assert!(s.st.is_commander(id));
        }
    }
}

#[test]
fn malformed_or_conflicting_properties_are_blocked() {
    for filter in [
        "HasCountersOther",
        "IsCommanderOfPlayer",
        "IsCommander+!IsCommander",
        "!HasCounters+HasCounters",
    ] {
        let line = format!(
            "Name:Test Bad Permit\nManaCost:U\nTypes:Instant\n\
            A:SP$ Destroy | ValidTgts$ Creature.{filter} | SpellDescription$ Text.\nOracle:Text."
        );
        let blockers = forge_test_blockers(&line);
        assert!(
            blockers.iter().any(|s| s.starts_with("filter:")),
            "{filter} {blockers:?}"
        );
    }
}

// CR 903.3e, 202.3e (2026-11-06). The greater of the two values, including
// the hidden commander and X on the stack. Only the result is public.
#[test]
fn cr_903_3e_value_in_hidden_zones_and_on_stack() {
    let flag = "Name:Test Milestone\nManaCost:U\nTypes:Enchantment\n\
        S:Mode$ Continuous | Affected$ Creature.YouCtrl | AddPower$ X | AddToughness$ X | Description$ Text.\n\
        SVar:X:Count$ValidAll Card.IsCommander+YouOwn$GreatestCardManaCost\nOracle:Text.";
    let x =
        "Name:Test Variable Trail\nManaCost:X U\nTypes:Legendary Creature Scout\nPT:2/2\nOracle:";
    let chief =
        "Name:Test Trail Leader\nManaCost:2 U\nTypes:Legendary Creature Scout\nPT:2/2\nOracle:";
    let huge = "Name:Test Rival\nManaCost:8 U\nTypes:Legendary Creature Scout\nPT:2/2\nOracle:";
    let mut sc = scenario(&[flag, x, chief, huge, SCOUT]);
    sc.commander(P0, Zone::Hand, "Test Variable Trail");
    sc.commander(P0, Zone::Library, "Test Trail Leader");
    sc.commander(P1, Zone::Command, "Test Rival");
    let mapper = sc.card(P0, Zone::Battlefield, "Test Mapper");
    sc.cards(
        P0,
        Zone::Battlefield,
        &[
            "Test Milestone",
            "Island",
            "Island",
            "Island",
            "Island",
            "Island",
        ],
    );
    let mut s = Script::new(sc.build());
    assert_eq!(chars(&s.st, mapper).power, Some(5));
    let view = engine_core::player_view(&s.st, P1);
    assert!(view.players[0].hand.is_none() && view.players[0].library.is_none());
    assert_eq!(view.players[0].hand_size, 1);
    assert_eq!(view.players[0].library_size, 13);
    assert_eq!(
        view.battlefield
            .iter()
            .find(|o| o.id == mapper)
            .unwrap()
            .power,
        Some(5)
    );
    s.cast("Test Variable Trail").x(4).pay();
    assert_eq!(chars(&s.st, mapper).power, Some(7));
    s.pass_all();
    assert_eq!(chars(&s.st, mapper).power, Some(5));
    let bad = flag.replace("+YouOwn", "+YouCtrl");
    assert!(
        forge_test_blockers(&bad)
            .iter()
            .any(|s| s.starts_with("expr:Count$ValidAll"))
    );
}
