//! D-259. One-shot delayed triggers on the next spell cast.
//! Synthetic scripts. See docs/rules-notes/d259-next-spell.md.

use card_model::describe::rules_text;
use engine_core::{
    Event, GameConfig, PlayerId, player_view, testing::Scenario, turn::Step, zones::Zone,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const DELAY: &str = "Name:Test Echo Promise\nManaCost:0\nTypes:Instant\n\
    A:SP$ DelayedTrigger | Mode$ SpellCast | ThisTurn$ True | ValidCard$ Instant,Sorcery | ValidActivatingPlayer$ You | Execute$ Again | SpellDescription$ Text.\n\
    SVar:Again:DB$ CopySpellAbility | Defined$ TriggeredSpellAbility | MayChooseTarget$ True\n\
    Oracle:When you cast your next instant or sorcery spell this turn, copy it. You may choose new targets.";
const BENEFIT: &str = "Name:Test Small Relief\nManaCost:0\nTypes:Instant\n\
    A:SP$ GainLife | LifeAmount$ 3 | SpellDescription$ Text.\nOracle:Text.";
const ROCK: &str = "Name:Test Garnet Pebble\nManaCost:0\nTypes:Artifact\nOracle:Text.";
const COUNTER: &str = "Name:Test Late Refusal\nManaCost:0\nTypes:Instant\n\
    A:SP$ Counter | TargetType$ Spell | ValidTgts$ Card | SpellDescription$ Text.\nOracle:Text.";

fn setup(delay: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::free_for_all(2),
        forge_test_catalog(&[delay, BENEFIT, ROCK, COUNTER], &[]),
        259,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 10);
    }
    sc
}

fn copies(s: &Script) -> usize {
    s.count(|e| matches!(e, Event::CopiedOnStack { .. }))
}

#[test]
fn only_the_first_qualifying_cast_consumes_the_delayed_trigger() {
    let mut sc = setup(DELAY);
    let delay = sc.card(A, Zone::Hand, "Test Echo Promise");
    sc.cards(
        A,
        Zone::Hand,
        &[
            "Test Garnet Pebble",
            "Test Small Relief",
            "Test Small Relief",
        ],
    );
    sc.card(B, Zone::Hand, "Test Small Relief");
    let mut s = Script::new(sc.build());
    let text = &rules_text(s.st.card_def(delay))[0];
    assert!(
        text.contains("When you cast your next instant or sorcery spell this turn"),
        "{text}"
    );
    s.cast("Test Echo Promise").pass_all();
    assert!(s.find(A, Zone::Graveyard, "Test Echo Promise").is_some());
    let v = player_view(&s.st, B);
    assert_eq!(v.delayed.len(), 1);
    assert!(v.delayed[0].until_end_of_turn && !v.delayed[0].every_time);
    assert_eq!(v.delayed[0].controller, A);
    s.pass().cast("Test Small Relief").pass_all();
    s.cast("Test Garnet Pebble").pass_all();
    assert_eq!(copies(&s), 0);
    assert_eq!(s.st.player(B).life, 23);
    assert_eq!(s.st.delayed.len(), 1);
    s.st = load_json(&save_json(&s.st)).unwrap();
    s.cast("Test Small Relief");
    assert!(s.st.delayed.is_empty());
    assert_eq!(s.st.stack.len(), 2);
    // A later spell may resolve first, with the trigger still on the stack.
    s.cast("Test Small Relief").pass_all();
    assert_eq!(s.st.player(A).life, 23);
    s.pass_all();
    assert_eq!(copies(&s), 1);
    s.pass_all().pass_all();
    assert_eq!(s.st.player(A).life, 29);
    assert!(s.st.stack.is_empty());
}

#[test]
fn countering_the_cast_spell_does_not_restore_the_trigger() {
    let mut sc = setup(DELAY);
    sc.cards(
        A,
        Zone::Hand,
        &[
            "Test Echo Promise",
            "Test Small Relief",
            "Test Late Refusal",
            "Test Small Relief",
        ],
    );
    let mut s = Script::new(sc.build());
    s.cast("Test Echo Promise")
        .pass_all()
        .cast("Test Small Relief");
    let id = s.st.stack[0].id;
    s.cast("Test Late Refusal").target_object(id).pass_all();
    assert_eq!(s.st.stack.len(), 1);
    assert!(s.st.stack_object(id).is_none());
    // CR 608.2h. The trigger has no target, so the copy
    // uses the original spell as it last existed on the stack.
    s.pass_all().pass_all();
    assert_eq!(copies(&s), 1);
    assert_eq!(s.st.player(A).life, 23);
    assert!(s.st.delayed.is_empty());
    s.cast("Test Small Relief").pass_all();
    assert_eq!(copies(&s), 1);
    assert_eq!(s.st.player(A).life, 26);
}

#[test]
fn cleanup_removes_an_unused_trigger() {
    let mut sc = setup(DELAY);
    sc.turn(A, Step::End);
    sc.cards(A, Zone::Hand, &["Test Echo Promise", "Test Small Relief"]);
    let mut s = Script::new(sc.build());
    s.cast("Test Echo Promise").pass_all().pass_all();
    assert_eq!(s.st.turn.active, B);
    assert!(s.st.delayed.is_empty());
    s.pass().cast("Test Small Relief").pass_all();
    assert_eq!(s.st.player(A).life, 23);
}

#[test]
fn a_copy_count_is_distinct_from_the_number_of_triggers() {
    let delay = DELAY.replace("MayChooseTarget$ True", "MayChooseTarget$ True | Amount$ 2");
    let mut sc = setup(&delay);
    sc.cards(A, Zone::Hand, &["Test Echo Promise", "Test Small Relief"]);
    let mut s = Script::new(sc.build());
    s.cast("Test Echo Promise")
        .pass_all()
        .cast("Test Small Relief")
        .pass_all();
    assert_eq!(s.st.stack.len(), 3);
    assert_eq!(copies(&s), 2);
    s.pass_all().pass_all().pass_all();
    assert_eq!(s.st.player(A).life, 29);
}

#[test]
fn unrelated_durations_and_static_or_repeatable_abilities_stay_blocked() {
    for bad in [
        DELAY.replace("ThisTurn$ True | ", ""),
        DELAY.replace("ThisTurn$ True", "ThisTurn$ True | Static$ True"),
        DELAY.replace(
            "ValidActivatingPlayer$ You",
            "ValidActivatingPlayer$ Opponent",
        ),
        DELAY.replace("your next", "an"),
        DELAY.replace("Mode$ SpellCast", "Mode$ SpellCastOrCopy"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

// CR 202.3e, 608.2h. One test in the pending trigger, another
// in target selection. The snapshot retained by both sees the
// value on the stack even after the spell finishes resolving.
#[test]
fn an_oversize_spell_does_not_use_the_next_small_spell_trigger() {
    let delay = DELAY.replace("Instant,Sorcery", "Instant.cmcLE4,Sorcery.cmcLE4");
    let counter = COUNTER.replace("ValidTgts$ Card", "ValidTgts$ Card.cmcLE4");
    let pulse = "Name:Test Twin Pulse\nManaCost:X X G\nTypes:Sorcery\n\
        A:SP$ GainLife | LifeAmount$ X | SpellDescription$ Text.\nSVar:X:Count$xPaid\nOracle:Text.";
    let mut sc = Scenario::new(
        GameConfig::free_for_all(2),
        forge_test_catalog(&[&delay, &counter, pulse], &[]),
        281,
    );
    sc.turn(A, Step::PrecombatMain);
    sc.cards(A, Zone::Battlefield, &["Forest"; 8]);
    sc.cards(
        A,
        Zone::Hand,
        &[
            "Test Echo Promise",
            "Test Twin Pulse",
            "Test Twin Pulse",
            "Test Late Refusal",
        ],
    );
    for p in [A, B] {
        sc.library(p, "Forest", 10);
    }
    let mut s = Script::new(sc.build());
    s.cast("Test Echo Promise")
        .pass_all()
        .cast("Test Twin Pulse")
        .x(2)
        .pay();
    assert_eq!(s.st.delayed.len(), 1);
    let card = s.find(A, Zone::Hand, "Test Late Refusal").unwrap();
    assert_eq!(
        rules_text(s.st.card_def(card))[0],
        "Counter target spell with mana value 4 or less."
    );
    assert!(!s.can_cast("Test Late Refusal"));
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all();
    assert_eq!(s.st.player(A).life, 22);
    let id = s.find(A, Zone::Graveyard, "Test Twin Pulse").unwrap();
    assert_eq!(engine_core::layers::chars(&s.st, id).mana_value(), 1);
    s.st = load_json(&save_json(&s.st)).unwrap();
    assert_eq!(
        s.st.player(A)
            .cast_this_turn
            .last()
            .unwrap()
            .chars
            .mana_value(),
        5
    );
    s.cast("Test Twin Pulse").x(1).pay();
    assert!(s.can_cast("Test Late Refusal"));
    assert!(s.st.delayed.is_empty());
    s.pass_all();
    assert_eq!(copies(&s), 1);
    assert_eq!(
        engine_core::layers::chars(&s.st, s.st.stack.last().unwrap().id).mana_value(),
        3
    );
    s.pass_all().pass_all();
    assert_eq!(s.st.player(A).life, 24);
}

#[test]
fn spell_target_filters_preserve_color_and_excluded_types() {
    for (property, name, legal) in [
        ("Colorless", "colorless", true),
        ("nonBlue", "nonblue", true),
        ("nonFaerie", "non-Faerie", true),
        ("nonInstant", "noninstant", false),
        ("cmcEQ1", "", false),
    ] {
        let gate = COUNTER.replace(
            "ValidTgts$ Card",
            &format!("ValidTgts$ Card.{property} | AIPhyrexianPayment$ Never"),
        );
        let mut sc = Scenario::new(
            GameConfig::free_for_all(2),
            forge_test_catalog(&[&gate, BENEFIT], &[]),
            281,
        );
        sc.turn(A, Step::PrecombatMain);
        sc.cards(A, Zone::Hand, &["Test Small Relief", "Test Late Refusal"]);
        let mut s = Script::new(sc.build());
        let card = s.find(A, Zone::Hand, "Test Late Refusal").unwrap();
        let text = &rules_text(s.st.card_def(card))[0];
        if name.is_empty() {
            assert!(text.contains("mana value 1"), "{text}");
        } else {
            assert_eq!(text, &format!("Counter target {name} spell."));
        }
        s.cast("Test Small Relief");
        assert_eq!(s.can_cast("Test Late Refusal"), legal);
    }
}

// D-654. Preserve the identity of the spell across two separate resolutions.
const PROSPECT: &str = "Name:Test Sprouting Wish\nManaCost:0\nTypes:Instant\n\
    A:SP$ Effect | Triggers$ Next | SpellDescription$ Text.\n\
    SVar:Next:Mode$ SpellCast | ValidCard$ Creature | ValidActivatingPlayer$ You | OneOff$ True | Execute$ Install | TriggerDescription$ Text.\n\
    SVar:Install:DB$ Effect | RememberObjects$ TriggeredCard | ReplacementEffects$ Entry | ExileOnMoved$ Stack\n\
    SVar:Entry:Event$ Moved | ValidCard$ Card.IsRemembered | Destination$ Battlefield | ReplaceWith$ Add | ReplacementResult$ Updated\n\
    SVar:Add:DB$ PutCounter | Defined$ ReplacedCard | CounterType$ P1P1 | ETB$ True | CounterNum$ 1\n\
    Oracle:When you next cast a creature spell this turn, that creature enters with an additional +1/+1 counter on it.";
const FIRST: &str =
    "Name:Test Quick Leaf\nManaCost:0\nTypes:Creature Plant\nPT:1/1\nK:Flash\nOracle:Flash";

fn sprout(delay: &str) -> Script {
    let second = FIRST.replace("Quick Leaf", "Small Bud");
    let mut sc = Scenario::new(
        GameConfig::free_for_all(2),
        forge_test_catalog(&[delay, FIRST, &second, ROCK, COUNTER], &[]),
        654,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 10);
        sc.card(p, Zone::Hand, "Test Quick Leaf");
    }
    sc.cards(
        A,
        Zone::Hand,
        &[
            "Test Sprouting Wish",
            "Test Garnet Pebble",
            "Test Small Bud",
            "Test Late Refusal",
        ],
    );
    Script::new(sc.build())
}
fn check_plant(s: &Script, player: PlayerId, name: &str, with_counter: bool) {
    let plant = s.find(player, Zone::Battlefield, name).unwrap();
    assert_eq!(
        s.st.object(plant)
            .counters_of(card_model::CounterKind::PlusOne),
        if with_counter { 1 } else { 0 }
    );
}

#[test]
fn the_cast_trigger_links_only_the_first_creature_spell_even_if_another_resolves_first() {
    let mut s = sprout(PROSPECT);
    s.cast("Test Sprouting Wish").pass_all();
    s.pass().cast("Test Quick Leaf").pass_all();
    check_plant(&s, B, "Test Quick Leaf", false);
    s.cast("Test Garnet Pebble").pass_all();
    assert_eq!(s.st.delayed.len(), 1);
    s.cast("Test Quick Leaf");
    assert_eq!(s.st.stack.len(), 2);
    assert!(s.st.delayed.is_empty());
    s.st = load_json(&save_json(&s.st)).unwrap();
    s.pass_all();
    s.st = load_json(&save_json(&s.st)).unwrap();
    s.cast("Test Small Bud").pass_all();
    check_plant(&s, A, "Test Small Bud", false);
    s.pass_all();
    check_plant(&s, A, "Test Quick Leaf", true);
}

#[test]
fn a_countered_creature_cannot_pass_its_promised_counter_to_the_next_spell() {
    for after_trigger in [false, true] {
        let mut s = sprout(PROSPECT);
        s.cast("Test Sprouting Wish")
            .pass_all()
            .cast("Test Quick Leaf");
        let id = s.st.stack[0].id;
        if after_trigger {
            s.pass_all();
        }
        s.cast("Test Late Refusal").target_object(id).pass_all();
        if !after_trigger {
            s.pass_all();
        }
        assert!(s.st.stack.is_empty());
        s.cast("Test Small Bud").pass_all();
        check_plant(&s, A, "Test Small Bud", false);
    }
}

#[test]
fn final_chapter_can_leave_a_delayed_entry_counter_after_the_saga_is_gone() {
    let saga = PROSPECT
        .replace(
            "Types:Instant\nA:SP$",
            "Types:Enchantment Saga\nK:Chapter:1:Begin\nSVar:Begin:DB$",
        )
        .replace("Oracle:When", "Oracle:I — When");
    let mut s = sprout(&saga);
    s.cast("Test Sprouting Wish").pass_all().pass_all();
    assert!(s.find(A, Zone::Graveyard, "Test Sprouting Wish").is_some());
    s.cast("Test Quick Leaf").pass_all().pass_all();
    check_plant(&s, A, "Test Quick Leaf", true);
}

#[test]
fn unrelated_spell_events_and_entry_modifiers_are_not_promised_counters() {
    for bad in [
        PROSPECT.replace("OneOff$ True", "OneOff$ False"),
        PROSPECT.replace("Creature |", "Permanent |"),
        PROSPECT.replace("TriggeredCard", "Self"),
        PROSPECT.replace("ExileOnMoved$ Stack", "ExileOnMoved$ Graveyard"),
        PROSPECT.replace("ETB$ True", "ETB$ False"),
        PROSPECT.replace("CounterNum$ 1", "CounterNum$ 2"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

const VARIABLE: &str = "Name:Test Ember Promise\nManaCost:X R\nTypes:Instant\n\
 A:SP$ DelayedTrigger | Execute$ Repeat | ThisTurn$ True | Mode$ SpellCast | ValidCard$ Instant,Sorcery | ValidActivatingPlayer$ You | SpellDescription$ Text.\n\
 SVar:Repeat:DB$ CopySpellAbility | Defined$ TriggeredSpellAbility | Amount$ X | MayChooseTarget$ True\n\
 SVar:X:Count$xPaid\nOracle:When you cast your next instant or sorcery spell this turn, copy that spell X times. You may choose new targets for the copies.";
const PULSE: &str = "Name:Test Spark Pulse\nManaCost:X R\nTypes:Instant\n\
 A:SP$ GainLife | LifeAmount$ X | SpellDescription$ Text.\nSVar:X:Count$xPaid\nOracle:Text.";

#[test]
fn cr_603_7_the_copy_count_and_the_copied_spells_x_are_independent() {
    for (count, x, denied) in [(0, 3, false), (2, 1, false), (1, 3, true), (3, 0, false)] {
        let mut sc = Scenario::new(
            GameConfig::free_for_all(2),
            forge_test_catalog(&[VARIABLE, PULSE, BENEFIT, COUNTER, ROCK], &[]),
            1502,
        );
        sc.turn(A, Step::PrecombatMain);
        for p in [A, B] {
            sc.library(p, "Forest", 8);
        }
        sc.cards(A, Zone::Battlefield, &["Mountain"; 8]);
        let id = sc.card(A, Zone::Hand, "Test Ember Promise");
        sc.cards(
            A,
            Zone::Hand,
            &[
                "Test Garnet Pebble",
                "Test Spark Pulse",
                "Test Small Relief",
            ],
        );
        sc.card(B, Zone::Hand, "Test Late Refusal");
        let mut s = Script::new(sc.build());
        let words = rules_text(s.st.card_def(id)).join(" ");
        assert!(words.contains("copy that spell X times"), "{words}");
        s.cast("Test Ember Promise").x(count).pay().pass_all();
        assert_eq!(s.st.delayed.len(), 1);
        s.cast("Test Garnet Pebble").pay().pass_all();
        assert_eq!(s.st.delayed.len(), 1);
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        for game in [&mut s, &mut saved] {
            game.cast("Test Spark Pulse").x(x).pay();
            assert_eq!(game.st.stack.len(), 2);
            assert!(game.st.delayed.is_empty());
            if denied {
                let id = game.st.stack[0].id;
                game.pass()
                    .cast("Test Late Refusal")
                    .target_object(id)
                    .pay()
                    .pass_all();
            }
            game.pass_all();
            assert_eq!(copies(game), count as usize);
            assert_eq!(game.st.stack.len(), (count + u32::from(!denied)) as usize);
            assert!(game.st.stack.iter().all(|s| s.x == x));
            while !game.st.stack.is_empty() {
                game.pass_all();
            }
            assert_eq!(
                game.st.player(A).life,
                20 + (x * (count + u32::from(!denied))) as i32
            );
            game.cast("Test Small Relief").pass_all();
            assert_eq!(copies(game), count as usize);
            assert!(game.st.stack.is_empty());
        }
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
    }
}

#[test]
fn two_delays_retain_their_own_copy_counts() {
    let mut sc = setup(VARIABLE);
    sc.cards(A, Zone::Battlefield, &["Mountain"; 6]);
    sc.cards(
        A,
        Zone::Hand,
        &[
            "Test Ember Promise",
            "Test Ember Promise",
            "Test Small Relief",
        ],
    );
    let mut s = Script::new(sc.build());
    // The second cast consumes the first delay. Its copy can create
    // a second delay without being another cast.
    s.cast("Test Ember Promise").x(1).pay().pass_all();
    s.cast("Test Ember Promise").x(2).pay().pass_all();
    assert_eq!(copies(&s), 1);
    assert_eq!(s.st.stack.len(), 2);
    s.pass_all().pass_all();
    assert_eq!(s.st.delayed.len(), 2);
    s.cast("Test Small Relief")
        .respond(engine_core::Response::Order(vec![0, 1]));
    assert!(s.st.delayed.is_empty());
    for _ in 0..7 {
        s.pass_all();
    }
    assert_eq!(copies(&s), 5);
    assert!(s.st.stack.is_empty());
    assert_eq!(s.st.player(A).life, 35);
}
#[test]
fn a_delayed_copy_requires_the_original_spells_x() {
    for bad in [
        VARIABLE.replace("ManaCost:X R", "ManaCost:R"),
        VARIABLE.replace("Count$xPaid", "Count$CardPower"),
        VARIABLE.replace("Amount$ X", "Amount$ Other"),
        VARIABLE.replace("Instant,Sorcery", "Creature"),
        VARIABLE.replace("ThisTurn$ True", "NextTurn$ True"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
