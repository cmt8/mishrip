//! D-1271. CR 107.3, 202.3e, 601.2, 602.2 and 707.10.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    ChoiceKind, Event, GameConfig, PlayerId, Response, testing::Scenario, turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const GROVE: &str = "Name:Test Deep Grove\nManaCost:1\nTypes:Enchantment\n\
T:Mode$ SpellCast | ValidActivatingPlayer$ You | ValidCard$ Permanent | HasXManaCost$ True | TriggerZones$ Battlefield | Execute$ Expand | TriggerDescription$ Text.\n\
SVar:Expand:DB$ ChangeX | Value$ TriggeredSpellAbility>Count$xPaid/Twice | Defined$ TriggeredSpellAbility\n\
T:Mode$ SpellAbilityCast | ValidActivatingPlayer$ You | ValidSA$ Instant,Sorcery,Activated | HasXManaCost$ True | TriggerZones$ Battlefield | Execute$ Echo | TriggerDescription$ Text.\n\
SVar:Echo:DB$ CopySpellAbility | MayChooseTarget$ True | Defined$ TriggeredSpellAbility\nOracle:Copy that spell or ability. You may choose new targets for the copy.";
const SEED: &str = "Name:Test Seed\nManaCost:X X G\nTypes:Creature Plant\nPT:1/1\nK:etbCounter:P1P1:X\nSVar:X:Count$xPaid\nOracle:Text.";
const SUN: &str = "Name:Test Sun\nManaCost:X G\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ X | SpellDescription$ Text.\nSVar:X:Count$xPaid\nOracle:Text.";
const LAMP: &str = "Name:Test Deep Lamp\nManaCost:1\nTypes:Artifact\nA:AB$ GainLife | Cost$ X T | ValidTgts$ Player | LifeAmount$ X | SpellDescription$ Text.\nSVar:X:Count$xPaid\nOracle:Text.";
const STOP: &str = "Name:Test Break\nManaCost:0\nTypes:Instant\nA:SP$ Counter | TargetType$ Spell | ValidTgts$ Card | SpellDescription$ Text.\nOracle:Text.";
const WALKER: &str = "Name:Test Deep Walker\nManaCost:3\nTypes:Legendary Planeswalker Ajani\nLoyalty:3\nA:AB$ Draw | Cost$ SubCounter<X/LOYALTY> | Planeswalker$ True | NumCards$ X | SpellDescription$ Draw X cards.\nSVar:X:Count$xPaid\nOracle:[−X]: Draw X cards.";
const SPROUT: &str = "Name:Test Deep Sprout\nManaCost:X G\nTypes:Creature Plant\nPT:1/1\nT:Mode$ SpellCast | ValidCard$ Card.Self | TriggerZones$ Stack | Execute$ Reward | TriggerDescription$ Text.\nSVar:Reward:DB$ GainLife | LifeAmount$ X\nSVar:X:Count$xPaid\nOracle:Text.";
fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::free_for_all(2),
        forge_test_catalog(&[GROVE, SEED, SUN, LAMP, STOP, WALKER, SPROUT], &[]),
        1271,
    );
    sc.turn(A, Step::PrecombatMain);
    sc.card(A, Battlefield, "Test Deep Grove");
    sc.cards(A, Battlefield, &["Forest"; 5]);
    sc.cards(A, Hand, &["Test Seed", "Test Sun"]);
    sc.card(B, Hand, "Test Break");
    for p in [A, B] {
        sc.library(p, "Forest", 6);
    }
    sc
}
#[test]
fn two_independent_resolutions_change_x_without_charging_again() {
    let mut sc = scene();
    let src = sc.card(A, Battlefield, "Test Deep Grove");
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(src)).join(" ");
    assert!(
        text.contains("double the value of X") && text.contains("copy that spell or ability"),
        "{text}"
    );
    s.cast("Test Seed").x(2).pay();
    assert_eq!(s.kind(), ChoiceKind::OrderTriggers);
    s.respond(Response::Order(vec![0, 1]));
    assert_eq!(s.st.stack[0].x, 2);
    s.pass_all();
    assert_eq!(s.st.stack[0].x, 4);
    assert_eq!(s.st.stack[1].facts.spell_mana_value, 9);
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.pass_all();
        assert_eq!(g.st.stack[0].x, 8);
        g.pass_all();
        let id = g.find(A, Battlefield, "Test Seed").unwrap();
        assert_eq!(g.st.object(id).counters_of(CounterKind::PlusOne), 8);
        assert!(g.st.stack.is_empty());
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
    assert_eq!(s.count(|e| matches!(e, Event::SpellXDoubled { .. })), 2);
}
#[test]
fn no_permanent_spell_to_change_after_countering() {
    let mut s = Script::new(scene().build());
    s.cast("Test Seed")
        .x(1)
        .pay()
        .pass()
        .cast("Test Break")
        .target("Test Seed")
        .pay()
        .pass_all()
        .pass_all();
    assert!(s.find(A, Graveyard, "Test Seed").is_some());
    assert_eq!(s.count(|e| matches!(e, Event::SpellXDoubled { .. })), 0);
    assert!(s.st.stack.is_empty());
}
#[test]
fn a_copy_can_use_the_countered_instants_last_x() {
    let mut s = Script::new(scene().build());
    s.cast("Test Sun")
        .x(3)
        .pay()
        .pass()
        .cast("Test Break")
        .target("Test Sun")
        .pay()
        .pass_all()
        .pass_all();
    assert_eq!(s.st.stack.len(), 1);
    assert_eq!(s.st.stack[0].x, 3);
    s.pass_all();
    assert_eq!(s.st.player(A).life, 23);
}
#[test]
fn zero_still_has_an_x_symbol() {
    let mut s = Script::new(scene().build());
    s.cast("Test Sun").x(0).pay().pass_all();
    assert_eq!(s.st.stack.len(), 2);
    assert!(s.st.stack.iter().all(|item| item.x == 0));
    s.pass_all().pass_all();
    assert_eq!(s.st.player(A).life, 20);
}
#[test]
fn an_activation_keeps_x_and_can_change_targets() {
    let mut sc = scene();
    sc.card(A, Battlefield, "Test Deep Lamp");
    let mut s = Script::new(sc.build());
    s.activate("Test Deep Lamp")
        .x(3)
        .target_player(A)
        .pay()
        .pass_all()
        .target_player(B);
    assert_eq!(s.st.stack.len(), 2);
    assert!(s.st.stack.iter().all(|item| item.x == 3));
    s.pass_all().pass_all();
    assert_eq!((s.st.player(A).life, s.st.player(B).life), (23, 23));
}
#[test]
fn reject_other_qualifiers_arithmetic_and_copy_instructions() {
    for bad in [
        GROVE.replace("ValidCard$ Permanent", "ValidCard$ Creature"),
        GROVE.replace("HasXManaCost$ True", "HasXManaCost$ False"),
        GROVE.replace(
            "ValidActivatingPlayer$ You",
            "ValidActivatingPlayer$ Opponent",
        ),
        GROVE.replace("/Twice", "/Plus.1"),
        GROVE.replace(",Activated", ""),
        GROVE.replace("MayChooseTarget$ True", "MayChooseTarget$ False"),
        GROVE.replace("DB$ ChangeX", "DB$ ChangeX | SubAbility$ Echo"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

#[test]
fn the_spells_cast_trigger_uses_x_when_it_resolves() {
    let mut gains = Vec::new();
    for order in [vec![0, 1], vec![1, 0]] {
        let mut sc = scene();
        sc.card(A, Hand, "Test Deep Sprout");
        let mut s = Script::new(sc.build());
        s.cast("Test Deep Sprout").x(2).pay();
        assert_eq!(s.kind(), ChoiceKind::OrderTriggers);
        s.respond(Response::Order(order)).pass_all().pass_all();
        assert_eq!(s.st.stack[0].x, 4);
        gains.push(s.st.player(A).life - 20);
        s.pass_all();
        assert!(s.st.stack.is_empty());
    }
    gains.sort_unstable();
    assert_eq!(gains, vec![2, 4]);
}

#[test]
fn loyalty_x_is_not_a_mana_symbol() {
    let mut sc = scene();
    let id = sc.card(A, Battlefield, "Test Deep Walker");
    sc.counters(id, CounterKind::LOYALTY, 3);
    let mut s = Script::new(sc.build());
    s.activate("Test Deep Walker").x(1).pay();
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all();
    assert!(s.st.stack.is_empty());
}

const BUD: &str = "Name:Test Bud\nManaCost:no cost\nTypes:Creature Plant\nPT:0/0\nOracle:";
const GARDEN: &str = "Name:Test Sun Garden\nManaCost:1\nTypes:Enchantment\n\
 T:Mode$ SpellCast | ValidCard$ Card.hasXCost | ValidActivatingPlayer$ You | TriggerZones$ Battlefield | Execute$ Make | TriggerDescription$ Text.\n\
 SVar:Make:DB$ Token | TokenScript$ test_bud | TokenOwner$ You | RememberTokens$ True | SubAbility$ Grow\n\
 SVar:Grow:DB$ PutCounter | Defined$ Remembered | CounterType$ P1P1 | CounterNum$ X | SubAbility$ Finish\n\
 SVar:Finish:DB$ Cleanup | ClearRemembered$ True\nSVar:X:Count$xPaid\nOracle:Text.";
const LEAF: &str = "Name:Test First Leaf\nManaCost:1\nTypes:Creature Plant\nPT:1/2\n\
 T:Mode$ SpellCast | ValidCard$ Card.hasXCost | ValidActivatingPlayer$ You | ActivatorThisTurnCast$ EQ1 | TriggerZones$ Battlefield | Execute$ Add | TriggerDescription$ Text.\n\
 SVar:Add:DB$ PutCounter | Defined$ Self | CounterType$ P1P1 | CounterNum$ X\nSVar:X:Count$xPaid\nOracle:Text.";
const ARCHIVE: &str = "Name:Test Moss Archive\nManaCost:1\nTypes:Artifact\n\
 T:Mode$ SpellCast | ValidCard$ Card.hasXCost | ValidActivatingPlayer$ You | TriggerZones$ Battlefield | Execute$ Look | TriggerDescription$ Text.\n\
 SVar:Look:DB$ Dig | DigNum$ X | ChangeNum$ 1 | NoReveal$ True | RestRandomOrder$ True\nSVar:X:Count$xPaid\nOracle:Put the rest on the bottom of your library in a random order.";

fn event_x_scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::free_for_all(2),
        forge_test_catalog(
            &[GROVE, SEED, SUN, STOP, GARDEN, LEAF, ARCHIVE],
            &[("test_bud", BUD)],
        ),
        1501,
    );
    sc.turn(A, Step::PrecombatMain);
    sc.cards(A, Battlefield, &["Forest"; 7]);
    sc.cards(A, Hand, &["Test Seed", "Test Sun", "Test Sun"]);
    sc.card(B, Hand, "Test Break");
    for p in [A, B] {
        sc.library(p, "Forest", 10);
    }
    sc
}

#[test]
fn cr_608_2h_a_cast_observer_sees_x_in_trigger_order_even_after_a_counter() {
    let mut quantities = Vec::new();
    for order in [vec![0, 1], vec![1, 0]] {
        let mut sc = event_x_scene();
        let garden = sc.card(A, Battlefield, "Test Sun Garden");
        sc.card(A, Battlefield, "Test Deep Grove");
        let mut s = Script::new(sc.build());
        let text = rules_text(s.st.card_def(garden)).join(" ");
        assert!(text.contains("value of X for that spell"), "{text}");
        s.cast("Test Seed").x(2).pay();
        assert_eq!(s.kind(), ChoiceKind::OrderTriggers);
        s.respond(Response::Order(order)).pass_all();
        if s.st.stack[0].x == 4 {
            s.pass()
                .cast("Test Break")
                .target("Test Seed")
                .pay()
                .pass_all();
            assert!(s.find(A, Graveyard, "Test Seed").is_some());
        }
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        for game in [&mut s, &mut saved] {
            game.pass_all();
            let bud = game.find(A, Battlefield, "Test Bud").unwrap();
            assert!(game.st.object(bud).is_token);
            quantities.push(game.st.object(bud).counters_of(CounterKind::PlusOne));
        }
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
    }
    quantities.sort_unstable();
    assert_eq!(quantities, [2, 2, 4, 4]);
}

#[test]
fn a_zero_cast_makes_a_zero_toughness_token_and_consumes_the_first_x_cast() {
    let mut sc = event_x_scene();
    sc.card(A, Battlefield, "Test Sun Garden");
    let mut s = Script::new(sc.build());
    s.cast("Test Sun").x(0).pay().pass_all();
    assert_eq!(s.count(|e| matches!(e, Event::TokenCreated { .. })), 1);
    assert!(s.find(A, Battlefield, "Test Bud").is_none());
    for first in [0, 2] {
        let mut sc = event_x_scene();
        let leaf = sc.card(A, Battlefield, "Test First Leaf");
        let mut s = Script::new(sc.build());
        s.cast("Test Sun").x(first).pay().pass_all().pass_all();
        assert_eq!(s.st.object(leaf).counters_of(CounterKind::PlusOne), first);
        s.cast("Test Sun").x(1).pay();
        assert_eq!(s.st.stack.len(), 1);
        s.pass_all();
        assert_eq!(s.st.object(leaf).counters_of(CounterKind::PlusOne), first);
    }
}
#[test]
fn a_double_x_spell_looks_at_x_cards_not_the_mana_value() {
    let mut sc = event_x_scene();
    sc.card(A, Battlefield, "Test Moss Archive");
    let mut s = Script::new(sc.build());
    s.cast("Test Seed").x(3).pay().pass_all();
    assert_eq!(s.options().len(), 3);
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for game in [&mut s, &mut saved] {
        game.respond(Response::Pick(vec![1]));
        assert_eq!(game.st.zones.list(Hand, A).len(), 3);
        game.pass_all();
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}

#[test]
fn reject_a_trigger_without_a_matching_spell_x() {
    for text in [
        GARDEN.replace("Card.hasXCost", "Card"),
        GARDEN.replace("Card.hasXCost", "Creature"),
        GARDEN.replace("SpellCast", "SpellCastOrCopy"),
        GARDEN.replace(
            "ValidActivatingPlayer$ You",
            "ValidActivatingPlayer$ Opponent",
        ),
    ] {
        assert!(!forge_test_blockers(&text).is_empty(), "{text}");
    }
}

// D-2381. CR 601.2g–i, 602.2b, 603.7 and 605.3.
use engine_core::mana::ManaType::Colorless;
const FONT_NAME: &str = "Test Mirror Font";
const FONT: &str = "Name:Test Mirror Font\nManaCost:3\nTypes:Artifact\n\
A:AB$ Mana | Cost$ T | Produced$ C | Amount$ 2 | SubAbility$ Watch | SpellDescription$ Text.\n\
SVar:Watch:DB$ Effect | Triggers$ Next\n\
SVar:Next:Mode$ SpellAbilityCast | ValidActivatingPlayer$ You | ValidSA$ Activated,Spell | OneOff$ True | HasXManaCost$ True | Execute$ Echo | TriggerDescription$ Text.\n\
SVar:Echo:DB$ CopySpellAbility | Defined$ TriggeredSpellAbility | MayChooseTarget$ True | AILogic$ Always\nOracle:You may choose new targets for the copy.";
const SHATTER: &str = "Name:Test Shatter\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Artifact | SpellDescription$ Text.\nOracle:Text.";
fn font_scene(step: Step) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::free_for_all(2),
        forge_test_catalog(&[FONT, SEED, LAMP, SUN, SHATTER, STOP], &[]),
        2381,
    );
    sc.turn(A, step);
    sc.cards(
        A,
        Battlefield,
        &[FONT_NAME, "Test Deep Lamp", "Forest", "Forest", "Forest"],
    );
    sc.cards(
        A,
        Hand,
        &["Test Seed", "Test Sun", "Test Sun", "Test Shatter"],
    );
    sc.card(B, Hand, "Test Break");
    for player in [A, B] {
        sc.library(player, "Forest", 6);
    }
    sc
}

#[test]
fn mana_while_casting_copies_the_permanent_with_the_chosen_x() {
    let mut s = Script::new(font_scene(Step::PrecombatMain).build());
    let text = rules_text(s.st.card_def(s.find(A, Battlefield, FONT_NAME).unwrap())).join(" ");
    assert!(
        text.contains("next cast a spell")
            && text.contains("activation cost this turn")
            && text.contains("copy that spell or ability"),
        "{text}"
    );
    s.cast("Test Seed")
        .x(1)
        .tap(FONT_NAME, Colorless)
        .pay()
        .pass_all();
    assert_eq!(s.st.stack.len(), 2);
    assert!(s.st.stack.iter().all(|item| item.x == 1));
    s.pass_all().pass_all();
    let seed =
        s.st.zones
            .battlefield
            .iter()
            .copied()
            .filter(|&id| s.name(id) == "Test Seed")
            .map(|id| s.st.object(id))
            .collect::<Vec<_>>();
    assert_eq!(seed.len(), 2);
    assert_eq!(seed.iter().filter(|s| s.is_token).count(), 1);
    assert!(
        seed.iter()
            .all(|s| s.counters_of(CounterKind::PlusOne) == 1)
    );
}

#[test]
fn paying_for_an_activation_arms_and_consumes_the_same_trigger() {
    let mut s = Script::new(font_scene(Step::PrecombatMain).build());
    s.activate("Test Deep Lamp")
        .x(2)
        .target_player(A)
        .tap(FONT_NAME, Colorless)
        .pay()
        .pass_all()
        .target_player(B)
        .pass_all()
        .pass_all();
    assert_eq!((s.st.player(A).life, s.st.player(B).life), (22, 22));
    s.cast("Test Sun").x(1).pay();
    assert_eq!(s.st.stack.len(), 1);
}

#[test]
fn the_delayed_copy_survives_its_source_and_the_countered_original() {
    let mut s = Script::new(font_scene(Step::PrecombatMain).build());
    s.tap(FONT_NAME, Colorless)
        .cast("Test Shatter")
        .target(FONT_NAME)
        .pay()
        .pass_all();
    assert!(s.find(A, Graveyard, FONT_NAME).is_some());
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.cast("Test Sun")
            .x(2)
            .pay()
            .pass()
            .cast("Test Break")
            .target("Test Sun")
            .pay()
            .pass_all()
            .pass_all();
        assert_eq!(g.st.stack.len(), 1);
        assert_eq!(g.st.stack[0].x, 2);
        g.pass_all();
        assert_eq!(g.st.player(A).life, 22);
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}

#[test]
fn zero_uses_every_registration_even_with_no_mana_from_the_fonts_spent() {
    let mut sc = font_scene(Step::PrecombatMain);
    sc.card(A, Battlefield, FONT_NAME);
    let mut s = Script::new(sc.build());
    s.tap(FONT_NAME, Colorless)
        .tap(FONT_NAME, Colorless)
        .cast("Test Sun")
        .x(0)
        .pay();
    assert_eq!(s.kind(), ChoiceKind::OrderTriggers);
    s.respond(Response::Order(vec![0, 1]))
        .pass_all()
        .pass_all()
        .pass_all()
        .pass_all()
        .pass_all();
    assert!(s.st.stack.is_empty());
    s.cast("Test Sun").x(1).pay();
    assert_eq!(s.st.stack.len(), 1);
}

#[test]
fn the_delayed_copy_expires_at_cleanup() {
    let mut s = Script::new(font_scene(Step::End).build());
    s.tap(FONT_NAME, Colorless)
        .pass_all()
        .pass()
        .cast("Test Sun")
        .x(0)
        .pay();
    assert_eq!(s.st.stack.len(), 1);
}

#[test]
fn reject_other_watch_conditions_or_copy_bodies() {
    for bad in [
        FONT.replace("OneOff$ True", "OneOff$ False"),
        FONT.replace("Activated,Spell", "Activated"),
        FONT.replace("HasXManaCost$ True", "HasXManaCost$ False"),
        FONT.replace("You", "Opponent"),
        FONT.replace("MayChooseTarget$ True", "MayChooseTarget$ False"),
        FONT.replace("DB$ CopySpellAbility", "DB$ CopySpellAbility | Amount$ 2"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

// D-2393. A spell-only listener uses that spell's current or last X.
const LENS_NAME: &str = "Test Counting Lens";
const LENS:&str="Name:Test Counting Lens
ManaCost:3
Types:Artifact
A:AB$ Mana | Cost$ T | Produced$ C | Amount$ 2 | SubAbility$ Watch | SpellDescription$ Text.
SVar:Watch:DB$ Effect | Triggers$ Next
SVar:Next:Mode$ SpellCast | ValidSA$ Spell | ValidActivatingPlayer$ You | OneOff$ True | HasXManaCost$ True | Execute$ Draw | TriggerDescription$ Text.
SVar:Draw:DB$ Draw | SubAbility$ Gain
SVar:Gain:DB$ GainLife | LifeAmount$ Half
SVar:Half:SVar$X/HalfDown
SVar:X:Count$xPaid
Oracle:Text.";

fn lens_scene(step: Step) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::free_for_all(2),
        forge_test_catalog(&[LENS, SEED, SUN, GROVE, STOP, LAMP, SHATTER], &[]),
        2393,
    );
    sc.turn(A, step);
    sc.cards(A, Battlefield, &[LENS_NAME, "Test Deep Lamp"]);
    sc.cards(A, Battlefield, &["Forest"; 6]);
    sc.cards(
        A,
        Hand,
        &["Test Sun", "Test Sun", "Test Seed", "Test Shatter"],
    );
    sc.cards(B, Hand, &["Test Sun", "Test Break"]);
    sc.card(B, Battlefield, "Forest");
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    sc
}

#[test]
fn paying_for_a_double_x_cast_draws_then_gains_half_of_x() {
    let mut s = Script::new(lens_scene(Step::PrecombatMain).build());
    let words = rules_text(s.st.card_def(s.find(A, Battlefield, LENS_NAME).unwrap())).join(" ");
    assert!(
        words.contains("next spell with {X} in its mana cost this turn")
            && words.contains("half the value of X for that spell, rounded down"),
        "{words}"
    );
    s.cast("Test Seed").x(3).tap(LENS_NAME, Colorless).pay();
    assert_eq!(s.st.stack.len(), 2);
    s.pass_all();
    let drew = s
        .events
        .iter()
        .position(|e| matches!(e, Event::Drew { player: A, .. }))
        .unwrap();
    let gained = s
        .events
        .iter()
        .position(|e| {
            matches!(
                e,
                Event::LifeChanged {
                    player: A,
                    delta: 1,
                    ..
                }
            )
        })
        .unwrap();
    assert!(drew < gained);
    assert_eq!(s.st.player(A).life, 21);
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all().cast("Test Sun").x(0).pay();
    assert_eq!(s.st.stack.len(), 1);
}

#[test]
fn the_lens_uses_the_last_doubled_x_even_after_the_spell_is_countered() {
    let mut totals = vec![];
    for order in [vec![0, 1], vec![1, 0]] {
        let mut sc = lens_scene(Step::PrecombatMain);
        sc.card(A, Battlefield, "Test Deep Grove");
        let mut s = Script::new(sc.build());
        s.cast("Test Seed").x(3).tap(LENS_NAME, Colorless).pay();
        assert_eq!(s.kind(), ChoiceKind::OrderTriggers);
        s.respond(Response::Order(order)).pass_all();
        if s.st.stack[0].x == 6 {
            s.pass()
                .cast("Test Break")
                .target("Test Seed")
                .pay()
                .pass_all();
            assert!(s.find(A, Graveyard, "Test Seed").is_some());
        }
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut saved] {
            g.pass_all();
            totals.push(g.st.player(A).life);
        }
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
    }
    totals.sort_unstable();
    assert_eq!(totals, [21, 21, 23, 23]);
}

#[test]
fn activations_other_players_and_non_x_spells_leave_the_watch_for_a_zero_cast() {
    let mut s = Script::new(lens_scene(Step::PrecombatMain).build());
    s.activate("Test Deep Lamp")
        .x(2)
        .target_player(A)
        .tap(LENS_NAME, Colorless)
        .pay();
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all().pass().cast("Test Sun").x(0).pay();
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all()
        .cast("Test Shatter")
        .target(LENS_NAME)
        .pay()
        .pass_all();
    assert!(s.find(A, Graveyard, LENS_NAME).is_some());
    s.cast("Test Sun").x(0).pay().pass_all();
    assert_eq!(s.count(|e| matches!(e, Event::Drew { player: A, .. })), 1);
    assert_eq!(s.st.player(A).life, 22);
    s.pass_all().cast("Test Sun").x(1).pay();
    assert_eq!(s.st.stack.len(), 1);
}

#[test]
fn the_unspent_spell_watch_expires_at_cleanup() {
    let mut s = Script::new(lens_scene(Step::End).build());
    s.tap(LENS_NAME, Colorless)
        .pass_all()
        .pass()
        .cast("Test Sun")
        .x(2)
        .pay();
    assert_eq!(s.st.stack.len(), 1);
}

#[test]
fn reject_nonmatching_x_watches_and_unrelated_amounts() {
    for bad in [
        LENS.replace("OneOff$ True", "OneOff$ False"),
        LENS.replace("ValidSA$ Spell", "ValidSA$ Activated,Spell"),
        LENS.replace("HasXManaCost$ True", "HasXManaCost$ False"),
        LENS.replace(
            "ValidActivatingPlayer$ You",
            "ValidActivatingPlayer$ Opponent",
        ),
        LENS.replace("DB$ Draw", "DB$ Draw | NumCards$ 2"),
        LENS.replace("HalfDown", "HalfUp"),
        LENS.replace("Count$xPaid", "Count$Valid Creature"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

// D-2636. CR 603.2c, 603.7, 707.10. One shared listener.
const DOUBLE_NAME: &str = "Test Twin Mirror";
const DOUBLE: &str = "Name:Test Twin Mirror\nManaCost:0\nTypes:Instant\n\
A:SP$ DelayedTrigger | Mode$ SpellAbilityCast | ValidSA$ Spell.Instant,Spell.Sorcery,Activated.Loyalty | ValidActivatingPlayer$ You | ThisTurn$ True | Execute$ Clone | SpellDescription$ Text.\n\
SVar:Clone:DB$ CopySpellAbility | Defined$ TriggeredSpellAbility | Amount$ 2 | MayChooseTarget$ True\nOracle:When you next cast or activate this turn, make two copies. You may choose new targets for the copies.";
const BLESS: &str = "Name:Test Blessing\nManaCost:0\nTypes:Sorcery\nA:SP$ GainLife | ValidTgts$ Player | LifeAmount$ 3 | SpellDescription$ Text.\nOracle:Text.";
fn twin(step: Step) -> Script {
    let mut sc = Scenario::new(
        GameConfig::free_for_all(2),
        forge_test_catalog(&[DOUBLE, BLESS, WALKER, SUN, SEED, LAMP, STOP], &[]),
        2636,
    );
    sc.turn(A, step);
    sc.cards(A, Battlefield, &["Forest"; 5]);
    sc.card(A, Battlefield, "Test Deep Lamp");
    let id = sc.card(A, Battlefield, "Test Deep Walker");
    sc.counters(id, CounterKind::LOYALTY, 3);
    sc.cards(
        A,
        Hand,
        &[
            DOUBLE_NAME,
            DOUBLE_NAME,
            "Test Blessing",
            "Test Sun",
            "Test Seed",
        ],
    );
    sc.cards(B, Hand, &["Test Break", "Test Sun"]);
    sc.card(B, Battlefield, "Forest");
    for p in [A, B] {
        sc.library(p, "Forest", 10);
    }
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(s.find(A, Hand, DOUBLE_NAME).unwrap())).join(" ");
    assert!(
        text.contains(
            "next cast an instant or sorcery spell or activate a loyalty ability this turn"
        ) && text.contains("copy that spell or ability twice")
            && text.contains("new targets for the copies"),
        "{text}"
    );
    s.cast(DOUBLE_NAME).pay().pass_all();
    s
}
#[test]
fn a_loyalty_activation_consumes_the_watch_once_and_pays_only_once() {
    let mut s = twin(Step::PrecombatMain);
    s.activate("Test Deep Lamp")
        .x(0)
        .target_player(A)
        .pay()
        .pass_all();
    s.pass().cast("Test Sun").x(0).pay().pass_all();
    s.cast("Test Seed").x(0).pay().pass_all();
    assert_eq!(s.st.delayed.len(), 1);
    s.activate("Test Deep Walker").x(1).pay();
    assert_eq!(s.st.stack.len(), 2);
    assert!(s.st.delayed.is_empty());
    s.cast("Test Sun").x(1).pay();
    assert_eq!(s.st.stack.len(), 3);
    s.pass_all().pass_all();
    assert_eq!(s.st.stack.len(), 3);
    assert!(s.st.stack.iter().all(|so| so.x == 1));
    s.pass_all().pass_all().pass_all();
    let id = s.find(A, Battlefield, "Test Deep Walker").unwrap();
    assert_eq!(s.st.object(id).counters_of(CounterKind::LOYALTY), 2);
    assert_eq!(s.count(|e| matches!(e, Event::Drew { player: A, .. })), 3);
}
#[test]
fn a_sorcery_copy_can_keep_or_change_its_own_target() {
    let mut s = twin(Step::PrecombatMain);
    s.cast("Test Blessing")
        .target_player(A)
        .pay()
        .pass_all()
        .target_player(B);
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.target_player(A);
        assert_eq!(g.st.stack.len(), 3);
        g.pass_all().pass_all().pass_all();
        assert_eq!((g.st.player(A).life, g.st.player(B).life), (26, 23));
        g.activate("Test Deep Walker").x(1).pay();
        assert_eq!(g.st.stack.len(), 1);
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
#[test]
fn the_instant_copies_keep_x_even_after_the_original_is_countered() {
    let mut s = twin(Step::PrecombatMain);
    s.cast("Test Sun")
        .x(2)
        .pay()
        .pass()
        .cast("Test Break")
        .target("Test Sun")
        .pay()
        .pass_all();
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all();
    assert_eq!(s.st.stack.len(), 2);
    assert!(s.st.stack.iter().all(|so| so.x == 2));
    s.pass_all().pass_all();
    assert_eq!(s.st.player(A).life, 24);
}
#[test]
fn an_unspent_shared_listener_expires_this_turn() {
    let mut s = twin(Step::End);
    s.pass_all().pass().cast("Test Sun").x(1).pay();
    assert_eq!(s.st.stack.len(), 1);
}
#[test]
fn reject_unrelated_events_durations_and_copy_instructions() {
    for invalid in [
        DOUBLE.replace("Activated.Loyalty", "Activated"),
        DOUBLE.replace("ThisTurn$ True", "ThisTurn$ False"),
        DOUBLE.replace("When you next cast", "Whenever you cast"),
        DOUBLE.replace("Amount$ 2", "Amount$ X"),
        DOUBLE.replace("MayChooseTarget$ True", "MayChooseTarget$ False"),
        DOUBLE.replace(
            "ValidActivatingPlayer$ You",
            "ValidActivatingPlayer$ Opponent",
        ),
    ] {
        assert!(!forge_test_blockers(&invalid).is_empty(), "{invalid}");
    }
}

#[test]
fn copied_setup_spells_arm_independent_listeners_and_copies_do_not_retrigger_them() {
    let mut s = twin(Step::PrecombatMain);
    s.cast(DOUBLE_NAME).pay().pass_all();
    assert_eq!(s.st.stack.len(), 3);
    s.pass_all().pass_all().pass_all();
    assert_eq!(s.st.delayed.len(), 3);
    s.cast("Test Sun").x(1).pay();
    if matches!(s.decision().prim, engine_core::Primitive::Order) {
        s.respond(Response::Order(vec![0, 1, 2]));
    }
    assert_eq!(s.st.stack.len(), 4);
    assert!(s.st.delayed.is_empty());
    for _ in 0..10 {
        s.pass_all();
    }
    assert!(s.st.stack.is_empty());
    assert_eq!(s.st.player(A).life, 27);
}
