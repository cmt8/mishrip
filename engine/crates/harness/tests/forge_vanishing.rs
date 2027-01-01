//! D-423. See docs/rules-notes/d423-vanishing.md.
use card_model::{AbilityDef, CounterKind, Trigger, describe::rules_text};
use engine_core::{
    GameConfig, ObjectId, OptionDesc, PlayerId, layers::chars, testing::Scenario, turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Fading Sail";
const SHIP: &str =
    "Name:Test Fading Sail\nManaCost:0\nTypes:Creature Whale\nPT:2/2\nK:Vanishing:2\nOracle:Text.";
const BEAR: &str = "Name:Test Eager Cub\nManaCost:0\nTypes:Creature Bear\nPT:1/2\nOracle:";
const COPY: &str = "Name:Test Fleeting Twin\nManaCost:0\nTypes:Creature Illusion\nPT:1/1\nK:ETBReplacement:Copy:Find:Optional\nSVar:Find:DB$ Clone | Choices$ Creature.Other | AddKeywords$ IfNew Vanishing:3 | SpellDescription$ Text.\nOracle:Text.";
const DROP: &str = "Name:Test Skip Ahead\nManaCost:0\nTypes:Instant\nA:SP$ RemoveCounter | ValidTgts$ Permanent | CounterType$ TIME | CounterNum$ All | SpellDescription$ Text.\nOracle:Text.";
const EXTRA: &str = "Name:Test Extra Night\nManaCost:0\nTypes:Instant\nA:SP$ PutCounter | ValidTgts$ Permanent | CounterType$ TIME | CounterNum$ 1 | SpellDescription$ Text.\nOracle:Text.";
const SILENCE: &str = "Name:Test Silence Time\nManaCost:0\nTypes:Instant\nA:SP$ Animate | ValidTgts$ Permanent | RemoveAllAbilities$ True | SpellDescription$ Text.\nOracle:Text.";
fn scene(ship: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[ship, BEAR, COPY, DROP, EXTRA, SILENCE, TAKE], &[]),
        423,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 12);
    }
    sc.turn(A, Step::PrecombatMain);
    sc
}
fn time(s: &Script, id: ObjectId) -> u32 {
    s.st.object(id).counters_of(CounterKind::TIME)
}
#[test]
fn cr_702_63a_ability_places_counters_as_it_enters() {
    let mut sc = scene(SHIP);
    let id = sc.card(A, Hand, NAME);
    let mut s = Script::new(sc.build());
    let desc = rules_text(s.st.card_def(id)).join(" ");
    assert!(
        desc.contains("time counter") && desc.contains("last time"),
        "{desc}"
    );
    s.cast(NAME).pay().pass_all();
    let ship = s.find(A, Battlefield, NAME).unwrap();
    assert_eq!(time(&s, ship), 2);
    assert!(s.st.stack.is_empty());
}
#[test]
fn cr_603_4_check_the_controller_and_counter_count_for_the_upkeep_trigger() {
    for (player, n, expected) in [(A, 0, 0), (A, 1, 1), (A, 2, 1), (B, 2, 0)] {
        let mut sc = scene(SHIP);
        sc.turn(B, Step::End);
        let ship = sc.card(player, Battlefield, NAME);
        if n > 0 {
            sc.counters(ship, CounterKind::TIME, n);
        }
        let mut s = Script::new(sc.build());
        s.pass_all();
        assert_eq!(s.st.turn.step, Step::Upkeep);
        assert_eq!(s.st.stack.len(), expected);
        if expected == 1 {
            s.pass_all();
            assert_eq!(time(&s, ship), n - 1);
            if n == 1 {
                assert_eq!(s.st.stack.len(), 1);
                s.pass_all();
                assert!(s.find(A, Graveyard, NAME).is_some());
            } else {
                assert!(s.st.stack.is_empty());
            }
        }
    }
}
#[test]
fn cr_702_63b_removing_the_last_at_any_time_stacks_the_sacrifice() {
    let mut sc = scene(&SHIP.replace("Vanishing:2", "Vanishing"));
    let ship = sc.card(A, Battlefield, NAME);
    sc.counters(ship, CounterKind::TIME, 4);
    sc.cards(A, Hand, &["Test Skip Ahead", "Test Extra Night"]);
    let mut s = Script::new(sc.build());
    s.cast("Test Skip Ahead")
        .target_object(ship)
        .pay()
        .pass_all();
    assert_eq!(time(&s, ship), 0);
    assert_eq!(s.st.stack.len(), 1);
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.cast("Test Extra Night")
            .target_object(ship)
            .pay()
            .pass_all();
        assert_eq!(time(g, ship), 1);
        g.pass_all();
        assert!(g.find(A, Graveyard, NAME).is_some());
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
#[test]
fn no_sacrifice_for_a_missing_counter_or_an_ability_lost_before_removal() {
    for n in [0, 1] {
        let mut sc = scene(SHIP);
        let ship = sc.card(A, Battlefield, NAME);
        if n > 0 {
            sc.counters(ship, CounterKind::TIME, n);
        }
        sc.cards(A, Hand, &["Test Silence Time", "Test Skip Ahead"]);
        let mut s = Script::new(sc.build());
        if n > 0 {
            s.cast("Test Silence Time")
                .target_object(ship)
                .pay()
                .pass_all();
        }
        s.cast("Test Skip Ahead")
            .target_object(ship)
            .pay()
            .pass_all();
        assert!(s.st.stack.is_empty());
        assert!(s.find(A, Battlefield, NAME).is_some());
    }
}
#[test]
fn cr_707_9a_copy_only_adds_vanishing_when_the_original_has_none() {
    for (source, number, expected) in [("Test Eager Cub", ":2", 3), (NAME, ":2", 2), (NAME, "", 0)]
    {
        let mut sc = scene(&SHIP.replace("Vanishing:2", &format!("Vanishing{number}")));
        let copied = sc.card(B, Battlefield, source);
        let card = sc.card(A, Hand, "Test Fleeting Twin");
        let mut s = Script::new(sc.build());
        let desc = rules_text(s.st.card_def(card)).join(" ");
        assert!(desc.contains("vanishing 3 if"), "{desc}");
        s.cast("Test Fleeting Twin")
            .pay()
            .pass_all()
            .pick("copy", |_, o| *o == OptionDesc::Card { card: copied });
        let id = s.find(A, Battlefield, "Test Fleeting Twin").unwrap();
        let c = chars(&s.st, id);
        assert_eq!(c.name, source);
        assert_eq!(time(&s, id), expected);
        assert_eq!(
            c.abilities
                .iter()
                .filter(|a| matches!(
                    s.st.catalog.ability(**a),
                    AbilityDef::Triggered {
                        when: Trigger::Vanishing,
                        ..
                    }
                ))
                .count(),
            1
        );
    }
}
#[test]
fn reject_unsupported_values_and_mixed_copy_keywords() {
    for bad in [
        SHIP.replace("Vanishing:2", "Vanishing:X"),
        SHIP.replace("Vanishing:2", "Vanishing:2:1"),
        COPY.replace("Vanishing:3", "Vanishing:X"),
        COPY.replace("Vanishing:3", "Vanishing:3 & Flying"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
const TAKE: &str = "Name:Test Ferry\nManaCost:0\nTypes:Instant\nA:SP$ GainControl | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
#[test]
fn cr_701_21a_cannot_sacrifice_after_losing_control() {
    let mut sc = scene(SHIP);
    let ship = sc.card(B, Battlefield, NAME);
    sc.counters(ship, CounterKind::TIME, 1);
    sc.cards(A, Hand, &["Test Skip Ahead", "Test Ferry"]);
    let mut s = Script::new(sc.build());
    s.cast("Test Skip Ahead")
        .target_object(ship)
        .pay()
        .pass_all();
    assert_eq!(s.st.stack.len(), 1);
    s.cast("Test Ferry").target_object(ship).pay().pass_all();
    assert_eq!(chars(&s.st, ship).controller, A);
    s.pass_all();
    assert!(s.st.stack.is_empty());
    assert_eq!(s.st.object(ship).zone, Battlefield);
}
