//! CR 702.56a-b. See docs/rules-notes/d2403-granted-replicate.md.
use engine_core::{GameConfig, PlayerId, testing::Scenario, turn::Step, zones::Zone::*};
use harness::{forge_test_catalog, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const FOX: &str = "Name:Test Birch Fox\nManaCost:G\nTypes:Creature Fox\nPT:1/1\nOracle:";
fn scene(spells: &[&str], lands: usize) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::free_for_all(2),
        forge_test_catalog(spells, &[]),
        2403,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 10);
    }
    for _ in 0..lands {
        sc.card(A, Battlefield, "Forest");
    }
    sc
}
#[test]
fn ordinary_stack_keeps_its_pre_extension_hash() {
    let mut sc = scene(&[FOX], 1);
    // The fixture predates the battlefield ordering question.
    sc.st.config.decision_version = engine_core::DecisionVersion::V1;
    sc.card(A, Hand, "Test Birch Fox");
    let mut s = Script::new(sc.build());
    s.cast("Test Birch Fox").pay();
    assert_eq!(s.st.stack.len(), 1);
    assert_eq!(s.st.state_hash(), 13_107_519_402_568_470_645);
}

use card_model::{OptionalCostKind::Replicate, describe::rules_text};
use engine_core::{ChoiceKind, Event, ObjectId, OptionDesc, Primitive, Response, player_view};
use harness::{forge_test_blockers, load_json, save_json};
const TUTOR: &str = "Test Birch Tutor";
const GRANT: &str = "Name:Test Birch Tutor\nManaCost:1 G\nTypes:Creature Elf\nPT:1/2\n\
 S:Mode$ Continuous | Affected$ Fox.YouCtrl+wasCast | AddKeyword$ Replicate:CardManaCost | AffectedZone$ Stack | EffectZone$ Battlefield | Description$ Text.\nOracle:Text.";
const VIXEN: &str = "Test Birch Fox";
const BIRD: &str = "Name:Test Birch Thrush\nManaCost:G\nTypes:Creature Bird\nPT:1/1\nOracle:";
const PRINTED: &str = "Name:Test Birch Fox\nManaCost:G\nTypes:Creature Fox\nPT:1/1\nK:Replicate:1\nOracle:Replicate {1}";
const LEAVE: &str = "Name:Test Birch End\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
fn choose(s: &mut Script, source: ObjectId, n: u32, max: u32) {
    let d = player_view(&s.st, A).decision.unwrap();
    assert_eq!(d.kind, ChoiceKind::PayOptionalCost(Replicate(0)));
    assert_eq!(d.options, [OptionDesc::Card { card: source }]);
    assert_eq!(d.prim, Primitive::PickNumber { min: 0, max });
    assert!(player_view(&s.st, B).decision.is_none());
    let before = s.st.state_hash();
    if let Some(too_many) = max.checked_add(1) {
        assert!(engine_core::step(&mut s.st, Response::Number(too_many)).is_err());
    }
    assert!(engine_core::step(&mut s.st, Response::Pick(vec![0])).is_err());
    assert_eq!(before, s.st.state_hash());
    s.respond(Response::Number(n));
}
fn resolve(s: &mut Script, objects: usize) {
    for _ in 0..objects {
        s.pass_all();
    }
    assert!(s.st.stack.is_empty());
}

#[test]
fn only_the_matching_spells_caster_may_pay_and_zero_never_triggers() {
    let mut sc = scene(&[FOX, BIRD, GRANT], 4);
    let source = sc.card(A, Battlefield, TUTOR);
    sc.cards(A, Hand, &[VIXEN, "Test Birch Thrush"]);
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(source)).join(" ");
    assert!(
        text.contains("Each Fox spell you cast has replicate"),
        "{text}"
    );
    s.cast("Test Birch Thrush");
    assert_eq!(s.kind(), ChoiceKind::PayMana);
    s.pay().pass_all().cast(VIXEN);
    choose(&mut s, source, 0, 2);
    s.pay();
    assert_eq!(s.st.stack.len(), 1);
    resolve(&mut s, 1);
    let mut sc = scene(&[FOX, GRANT], 2);
    sc.card(B, Battlefield, TUTOR);
    sc.card(A, Hand, VIXEN);
    let mut s = Script::new(sc.build());
    s.cast(VIXEN);
    assert_eq!(s.kind(), ChoiceKind::PayMana);
}

#[test]
fn each_printed_and_granted_instance_has_a_separate_count_after_reload() {
    let mut sc = scene(&[PRINTED, GRANT], 7);
    let first = sc.card(A, Battlefield, TUTOR);
    let second = sc.card(A, Battlefield, TUTOR);
    sc.card(A, Hand, VIXEN);
    let mut s = Script::new(sc.build());
    s.cast(VIXEN).respond(Response::Number(1));
    choose(&mut s, first, 2, 5);
    let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
    for game in [&mut s, &mut replay] {
        choose(game, second, 3, 3);
        game.pay();
        assert_eq!(game.kind(), ChoiceKind::OrderTriggers);
        game.respond(Response::Order(vec![0, 1, 2]));
        let mut counts: Vec<_> = game
            .st
            .stack
            .iter()
            .skip(1)
            .map(|t| t.facts.amount)
            .collect();
        counts.sort();
        assert_eq!(counts, [1, 2, 3]);
        assert_eq!(game.st.stack[0].optional, Some(Replicate(1)));
        assert_eq!(game.st.object(game.st.stack[0].id).spent_to_cast.total(), 7);
        resolve(game, 10);
        assert_eq!(game.count(|e| matches!(e, Event::SpellCast { .. })), 1);
        assert_eq!(game.count(|e| matches!(e, Event::CopiedOnStack { .. })), 6);
        assert_eq!(
            game.st
                .zones
                .battlefield
                .iter()
                .filter(|&&id| game.name(id) == VIXEN)
                .count(),
            7
        );
    }
    assert_eq!(s.st.state_hash(), replay.st.state_hash());
}

#[test]
fn leaving_while_paying_loses_only_that_grant_and_keeps_the_full_price() {
    let grant = GRANT.replace(
        "S:Mode",
        "A:AB$ Mana | Cost$ Sac<1/CARDNAME> | Produced$ G | SpellDescription$ Text.\nS:Mode",
    );
    let mut sc = scene(&[FOX, &grant], 3);
    let first = sc.card(A, Battlefield, TUTOR);
    let second = sc.card(A, Battlefield, TUTOR);
    sc.card(A, Hand, VIXEN);
    let mut s = Script::new(sc.build());
    s.cast(VIXEN);
    choose(&mut s, first, 1, 4);
    choose(&mut s, second, 2, 3);
    s.pick(
        "use the first tutor",
        |_, o| matches!(o,OptionDesc::TapForMana{source,..} if *source==first),
    );
    for _ in 0..3 {
        s.pick(
            "forest",
            |s, o| matches!(o,OptionDesc::TapForMana{source,..} if s.name(*source)=="Forest"),
        );
    }
    assert_eq!(s.st.stack.len(), 2);
    assert_eq!(s.st.stack[0].replicate_grants.len(), 2);
    assert_eq!(s.st.object(s.st.stack[0].id).spent_to_cast.total(), 4);
    assert_eq!(s.st.stack[1].facts.amount, 2);
    resolve(&mut s, 4);
    assert_eq!(s.count(|e| matches!(e, Event::CopiedOnStack { .. })), 2);
}

#[test]
fn leaving_after_cast_does_not_cancel_the_trigger_and_copies_retain_x() {
    let mut sc = scene(
        &[&FOX.replace("ManaCost:G", "ManaCost:X G"), GRANT, LEAVE],
        6,
    );
    let grant = sc.card(A, Battlefield, TUTOR);
    sc.card(A, Hand, VIXEN);
    sc.card(B, Hand, "Test Birch End");
    let mut s = Script::new(sc.build());
    s.cast(VIXEN).respond(Response::Number(2));
    choose(&mut s, grant, 1, 1);
    s.pay()
        .pass()
        .cast("Test Birch End")
        .target_object(grant)
        .pass_all()
        .pass_all();
    assert_eq!(s.st.stack.len(), 2);
    for spell in &s.st.stack {
        assert_eq!(spell.x, 2);
        assert_eq!(spell.replicate_grants[0].1, 1);
    }
    resolve(&mut s, 2);
}

#[test]
fn a_zero_cost_is_an_explicit_choice_with_no_repeated_symbols() {
    let mut sc = scene(&[&FOX.replace("ManaCost:G", "ManaCost:0"), GRANT], 0);
    let grant = sc.card(A, Battlefield, TUTOR);
    sc.card(A, Hand, VIXEN);
    let mut s = Script::new(sc.build());
    s.cast(VIXEN);
    choose(&mut s, grant, 2, u32::MAX);
    assert_eq!(s.st.stack.len(), 2);
    assert_eq!(s.st.stack[1].facts.amount, 2);
    resolve(&mut s, 4);
}
#[test]
fn malformed_scopes_and_wrong_prices_stay_blocked() {
    for card in [
        GRANT.replace("Fox.YouCtrl", "Creature.YouCtrl"),
        GRANT.replace("YouCtrl", "OppCtrl"),
        GRANT.replace("AffectedZone$ Stack", "AffectedZone$ Hand"),
        GRANT.replace("Replicate:CardManaCost", "Replicate:1"),
    ] {
        assert!(!forge_test_blockers(&card).is_empty(), "{card}");
    }
}
#[test]
fn agents_can_choose_free_copies_without_requesting_billions() {
    use engine_core::Agent;
    let mut sc = scene(&[&FOX.replace("ManaCost:G", "ManaCost:0"), GRANT], 0);
    sc.card(A, Battlefield, TUTOR);
    sc.card(A, Hand, VIXEN);
    let mut s = Script::new(sc.build());
    s.cast(VIXEN);
    let v = player_view(&s.st, A);
    let d = v.decision.as_ref().unwrap();
    let mut heuristic = ai::HeuristicAgent::new(2403, s.st.catalog.clone());
    let mut random = ai::RandomAgent::new(2403);
    assert_eq!(
        d.prim,
        Primitive::PickNumber {
            min: 0,
            max: u32::MAX
        }
    );
    for r in [heuristic.decide(&v, d), random.decide(&v, d)] {
        assert!(matches!(r, Response::Number(0..=3)), "{r:?}");
    }
    let mut largest = Script::new(load_json(&save_json(&s.st)).unwrap());
    largest.respond(Response::Number(u32::MAX));
    // No copies exist until the trigger resolves. Store just one count.
    assert_eq!(largest.st.stack[1].facts.amount, u32::MAX);
}

#[test]
fn kindred_spell_copies_are_retargetable_independently() {
    let spell = "Name:Test Birch Shade\nManaCost:G\nTypes:Kindred Instant Fox\nA:SP$ GainLife | ValidTgts$ Player | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";
    let mut sc = scene(&[spell, GRANT], 3);
    let grant = sc.card(A, Battlefield, TUTOR);
    sc.card(A, Hand, "Test Birch Shade");
    let mut s = Script::new(sc.build());
    let before = [A, B].map(|p| s.st.player(p).life);
    s.cast("Test Birch Shade");
    choose(&mut s, grant, 2, 2);
    s.target_player(A)
        .pay()
        .pass_all()
        .target_player(B)
        .target_player(A);
    resolve(&mut s, 3);
    assert_eq!(
        [A, B].map(|p| s.st.player(p).life),
        [before[0] + 2, before[1] + 1]
    );
}

#[test]
fn apply_a_reduction_once_to_the_combined_price() {
    let reduction = "Name:Test Birch Ring\nManaCost:1\nTypes:Artifact\nS:Mode$ ReduceCost | Type$ Spell | ValidCard$ Creature | Activator$ You | Amount$ 2 | Description$ Text.\nOracle:Text.";
    let mut sc = scene(
        &[&FOX.replace("ManaCost:G", "ManaCost:2 G"), GRANT, reduction],
        4,
    );
    let grant = sc.card(A, Battlefield, TUTOR);
    sc.card(A, Battlefield, "Test Birch Ring");
    sc.card(A, Hand, VIXEN);
    let mut s = Script::new(sc.build());
    s.cast(VIXEN);
    choose(&mut s, grant, 1, 1);
    s.pay();
    assert_eq!(s.st.object(s.st.stack[0].id).spent_to_cast.total(), 4);
    resolve(&mut s, 3);
}

#[test]
fn free_cast_keeps_its_granted_replicate_price_but_a_missing_cost_is_unpayable() {
    let free = "Name:Test Birch Gate\nManaCost:1\nTypes:Enchantment\nS:Mode$ Continuous | Affected$ Card.nonLand+YouOwn | MayPlay$ True | MayPlayWithoutManaCost$ True | AffectedZone$ Hand | Description$ Text.\nOracle:You may cast spells from your hand without paying their mana costs.";
    for (mana, cost) in [("G", 1), ("no cost\nColors:green\nK:Suspend:1:G", 0)] {
        let mut sc = scene(
            &[
                &FOX.replace("ManaCost:G", &format!("ManaCost:{mana}")),
                GRANT,
                free,
            ],
            1,
        );
        let grant = sc.card(A, Battlefield, TUTOR);
        sc.card(A, Battlefield, "Test Birch Gate");
        sc.card(A, Hand, VIXEN);
        let mut s = Script::new(sc.build());
        s.cast_with(VIXEN);
        if cost > 0 {
            choose(&mut s, grant, 1, 1);
            s.pay();
        }
        assert_eq!(s.st.object(s.st.stack[0].id).spent_to_cast.total(), cost);
        resolve(&mut s, if cost > 0 { 3 } else { 1 });
    }
}

#[test]
fn a_grant_does_not_apply_to_its_own_spell_from_the_stack() {
    let source = GRANT
        .replace("Creature Elf", "Creature Fox")
        .replace("S:Mode", "K:Replicate:1 G\nS:Mode")
        .replace("Oracle:Text.", "Oracle:Replicate {1}{G}\\nText.");
    let mut sc = scene(&[&source], 6);
    sc.card(A, Hand, TUTOR);
    let mut s = Script::new(sc.build());
    s.cast(TUTOR);
    assert!(s.options().is_empty());
    s.respond(Response::Number(1));
    assert_eq!(s.kind(), ChoiceKind::PayMana);
    s.pay();
    assert!(s.st.stack[0].replicate_grants.is_empty());
    resolve(&mut s, 3);
}
