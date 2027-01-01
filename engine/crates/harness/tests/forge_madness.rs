//! D-220. Invented Forge scripts. See docs/rules-notes/d220-madness.md.

use card_model::{AbilityDef, AltKind, CounterKind};
use engine_core::client::{EventView, Seat};
use engine_core::testing::Scenario;
use engine_core::turn::Step;
use engine_core::zones::Zone;
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, Response, player_view,
};
use harness::script::Script;
use harness::{forge_test_blockers, forge_test_catalog};

const P0: PlayerId = PlayerId(0);
const P1: PlayerId = PlayerId(1);
const TOSS: &str = "Name:Test Quick Toss\nManaCost:0\nTypes:Instant\n\
    A:SP$ GainLife | Cost$ 0 Discard<1/Card> | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";
const BOLT: &str = "Name:Test Bright Temper\nManaCost:3 R\nTypes:Sorcery\nK:Madness:R\n\
    A:SP$ DealDamage | ValidTgts$ Any | NumDmg$ 2 | SpellDescription$ Text.\nOracle:Text.";
const DOG: &str = "Name:Test Keen Pup\nManaCost:3 G\nTypes:Creature Dog\nPT:2/2\nK:Madness:0\nK:Cycling:0\nOracle:Text.";
const QUIET: &str = "Name:Test Silence the Noise\nManaCost:0\nTypes:Instant\n\
    A:SP$ Counter | ValidTgts$ Card,Emblem | TargetType$ Triggered | SpellDescription$ Text.\nOracle:Text.";
const COPY: &str = "Name:Test Ripple Lens\nManaCost:1\nTypes:Artifact\nA:AB$ CopySpellAbility | Cost$ T | TargetType$ Triggered.YouCtrl | ValidTgts$ Card,Emblem | MayChooseTarget$ True | SpellDescription$ Text.\nOracle:Copy target triggered ability you control. You may choose new targets for the copy.";

fn scenario(extra: &[&str]) -> Scenario {
    let mut cards = vec![TOSS, BOLT, DOG, QUIET, COPY];
    cards.extend_from_slice(extra);
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&cards, &[]),
        220,
    );
    for p in [P0, P1] {
        sc.library(p, "Forest", 12);
    }
    sc.turn(P0, Step::PrecombatMain);
    sc
}

fn madness(s: &Script, id: ObjectId) {
    assert!(matches!(s.kind(), ChoiceKind::PlayNow { free: false, .. }));
    assert_eq!(s.options().len(), 1);
    assert!(
        matches!(s.options()[0],OptionDesc::CastWith {card,ability,..}
        if card==id && matches!(s.st.catalog.ability(ability),AbilityDef::AlternativeCost(a) if matches!(a.kind,AltKind::Madness{..})))
    );
}

#[test]
fn discard_as_a_cost_then_cast_a_sorcery_during_the_opponents_turn() {
    let mut sc = scenario(&[]);
    sc.turn(P1, Step::Upkeep);
    let mana = sc.card(P0, Zone::Battlefield, "Mountain");
    sc.card(P0, Zone::Hand, "Test Quick Toss");
    let hand = sc.card(P0, Zone::Hand, "Test Bright Temper");
    let start = sc.build();
    let mut s = Script::new(start.clone());
    let words = card_model::describe::rules_text(s.st.card_def(hand)).join(" ");
    assert!(
        words.contains("Madness {R}") && words.contains("exile"),
        "{words}"
    );
    s.pass();
    assert!(!s.can_cast_with("Test Bright Temper"));
    s.cast("Test Quick Toss");
    assert_eq!(s.kind(), ChoiceKind::Discard);
    s.respond(Response::Pick(vec![0])).pay();
    let exiled = s.find(P0, Zone::Exile, "Test Bright Temper").unwrap();
    assert_eq!(s.st.stack.len(), 2);
    assert_eq!(
        s.count(|e| matches!(e,Event::Discarded{player:P0,card} if *card==exiled)),
        1
    );
    let trigger = s.st.stack[1].id;
    s.pass_all();
    madness(&s, exiled);
    assert!(player_view(&s.st, P1).decision.is_none());
    let public = EventView::new(&start, Seat::Player(P1)).redact(&s.events);
    assert!(
        public
            .iter()
            .any(|e| matches!(e,Event::Discarded{card,..} if *card==exiled))
    );
    assert!(
        !public
            .iter()
            .any(|e| matches!(e,Event::Identified{object,..} if *object==hand))
    );
    let mut saved = Script::new(harness::load_json(&harness::save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.respond(Response::Pick(vec![0])).target_player(P1).pay();
        assert!(g.st.object(mana).tapped);
        assert_eq!(g.st.stack.len(), 2);
        let spell = g.st.stack[1].id;
        assert_eq!(g.st.object(spell).arrived.cast.unwrap().from, Zone::Exile);
        assert_eq!(g.count(|e|matches!(e,Event::CastWhileResolving{spell:id,by,free:false} if *id==spell && *by==trigger)),1);
        assert_eq!(g.st.player(P0).life, 40);
        g.pass_all().pass_all();
        assert_eq!(g.st.player(P0).life, 41);
        assert_eq!(g.st.player(P1).life, 38);
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}

#[test]
fn a_zero_madness_cost_is_still_optional_and_cycling_still_draws() {
    for cast in [true, false] {
        let mut sc = scenario(&[]);
        sc.card(P0, Zone::Hand, "Test Keen Pup");
        let mut s = Script::new(sc.build());
        assert!(!s.can_cast_with("Test Keen Pup"));
        s.activate("Test Keen Pup").pay();
        let id = s.find(P0, Zone::Exile, "Test Keen Pup").unwrap();
        assert_eq!(
            s.count(|e| matches!(e,Event::Cycled{card,..} if *card==id)),
            1
        );
        assert_eq!(
            s.count(|e| matches!(e,Event::Discarded{card,..} if *card==id)),
            1
        );
        s.pass_all();
        madness(&s, id);
        if cast {
            s.respond(Response::Pick(vec![0])).pay().pass_all();
            assert!(s.find(P0, Zone::Battlefield, "Test Keen Pup").is_some());
        } else {
            s.respond(Response::Pick(vec![]));
            assert!(s.find(P0, Zone::Graveyard, "Test Keen Pup").is_some());
        }
        assert!(s.st.zones.hands[0].is_empty());
        s.pass_all();
        assert_eq!(s.st.zones.hands[0].len(), 1);
    }
}

#[test]
fn countering_madness_leaves_the_card_exiled_but_a_copy_casts_only_once() {
    for counter in [true, false] {
        let mut sc = scenario(&[]);
        sc.cards(P0, Zone::Hand, &["Test Keen Pup", "Test Silence the Noise"]);
        sc.card(P0, Zone::Battlefield, "Test Ripple Lens");
        let mut s = Script::new(sc.build());
        s.activate("Test Keen Pup").pay();
        let id = s.find(P0, Zone::Exile, "Test Keen Pup").unwrap();
        let trigger = s.st.stack[1].id;
        if counter {
            s.cast("Test Silence the Noise")
                .target_object(trigger)
                .pay()
                .pass_all();
            assert_eq!(s.st.object(id).zone, Zone::Exile);
        } else {
            s.activate("Test Ripple Lens")
                .target_object(trigger)
                .pay()
                .pass_all()
                .pass_all();
            madness(&s, id);
            s.respond(Response::Pick(vec![0]))
                .pay()
                .pass_all()
                .pass_all();
            assert_eq!(
                s.count(|e| matches!(e, Event::CastWhileResolving { .. })),
                1
            );
            assert!(s.find(P0, Zone::Battlefield, "Test Keen Pup").is_some());
        }
        assert_eq!(s.st.stack.len(), 1);
        s.pass_all();
        assert!(!s.can_cast_with("Test Keen Pup"));
    }
}

#[test]
fn another_discard_replacement_exiling_the_card_does_not_grant_madness() {
    let both=DOG.replace("Keen Pup","Silent Mutt").replace("K:Madness:0","K:Madness:0\n\
        R:Event$ Moved | ValidCard$ Card.Self | Destination$ Graveyard | ReplaceWith$ Move | Description$ Text.\n\
        SVar:Move:DB$ ChangeZone | Defined$ ReplacedCard | Origin$ All | Destination$ Exile");
    for use_madness in [false, true] {
        let mut sc = scenario(&[&both]);
        let hand = sc.card(P0, Zone::Hand, "Test Silent Mutt");
        let mut s = Script::new(sc.build());
        s.activate("Test Silent Mutt").pay();
        assert_eq!(s.kind(), ChoiceKind::ChooseReplacement);
        assert_eq!(s.options().len(), 2);
        s.pick("replacement",|g,o|matches!(o,OptionDesc::Replacement{source,ability,..}
            if *source==hand && matches!(g.st.catalog.ability(*ability),AbilityDef::AlternativeCost(_))==use_madness));
        let exiled = s.find(P0, Zone::Exile, "Test Silent Mutt").unwrap();
        assert_eq!(
            s.count(|e| matches!(e,Event::Discarded{card,..} if *card==exiled)),
            1
        );
        assert_eq!(s.st.stack.len(), 1 + usize::from(use_madness));
        if use_madness {
            s.pass_all();
            madness(&s, exiled);
        }
    }
}

#[test]
fn connive_counts_the_discard_and_finishes_before_madness_goes_on_stack() {
    let ruse = "Name:Test Keen Plan\nManaCost:0\nTypes:Sorcery\nA:SP$ Connive | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
    let mut sc = scenario(&[ruse]);
    let spy = sc.card(P0, Zone::Battlefield, "Test Keen Pup");
    sc.card(P0, Zone::Hand, "Test Keen Plan");
    let hand = sc.card(P0, Zone::Hand, "Test Bright Temper");
    let mut s = Script::new(sc.build());
    s.cast("Test Keen Plan").target_object(spy).pay().pass_all();
    assert_eq!(s.kind(), ChoiceKind::Discard);
    s.pick(
        "discard",
        |_, o| matches!(o,OptionDesc::Card{card} if *card==hand),
    );
    assert_eq!(s.st.stack.len(), 1);
    assert_eq!(
        s.st.object(spy).counters.get(&CounterKind::PlusOne),
        Some(&1)
    );
    let id = s.find(P0, Zone::Exile, "Test Bright Temper").unwrap();
    s.pass_all();
    // No red mana. No prompt and the spell goes to the graveyard.
    assert_eq!(s.kind(), ChoiceKind::Priority);
    assert!(s.st.stack.is_empty());
    let grave = s.find(P0, Zone::Graveyard, "Test Bright Temper").unwrap();
    assert_ne!(grave, id);
}

#[test]
fn no_legal_targets_and_prohibitions_send_the_uncast_card_to_the_graveyard() {
    let lock = "Name:Test Red Lock\nManaCost:0\nTypes:Artifact\nS:Mode$ CantBeCast | ValidCard$ Card.nonCreature | Caster$ Player | Description$ Text.\nOracle:Text.";
    let single = BOLT
        .replace("Bright Temper", "Quiet Temper")
        .replace("ValidTgts$ Any", "ValidTgts$ Creature")
        .replace("K:Madness:R", "K:Madness:R\nK:Cycling:0");
    for banned in [true, false] {
        let mut sc = scenario(&[lock, &single]);
        if banned {
            sc.card(P1, Zone::Battlefield, "Test Red Lock");
            sc.card(P1, Zone::Battlefield, "Test Keen Pup");
        }
        sc.card(P0, Zone::Battlefield, "Mountain");
        sc.card(P0, Zone::Hand, "Test Quiet Temper");
        let mut s = Script::new(sc.build());
        s.activate("Test Quiet Temper").pay().pass_all();
        assert_eq!(s.kind(), ChoiceKind::Priority);
        assert!(s.find(P0, Zone::Graveyard, "Test Quiet Temper").is_some());
    }
}

#[test]
fn reject_malformed_variable_or_duplicate_keywords() {
    for k in [
        "Madness",
        "Madness:",
        "Madness:no cost",
        "Madness:0:extra",
        "Madness:X R",
        "Madness:T",
        "Madness:1\nK:Madness:0",
    ] {
        let text = DOG.replace("Madness:0", k);
        assert!(!forge_test_blockers(&text).is_empty(), "{k}");
    }
    assert!(
        !forge_test_blockers(
            "Name:Test Mad Land\nManaCost:no cost\nTypes:Land\nK:Madness:1\nOracle:Text."
        )
        .is_empty()
    );
}

// CR 400.7k. The other cycling trigger can find the card if
// madness put it into the graveyard, but cannot follow a cast.
#[test]
fn a_cycle_trigger_can_follow_only_the_uncast_discard() {
    let watch = DOG.replace("Keen Pup", "Keen Hound").replace(
        "Oracle:Text.",
        "\
       T:Mode$ Cycled | ValidCard$ Card.Self | Execute$ Mark | TriggerDescription$ Text.\n\
       SVar:Mark:DB$ GainLife | LifeAmount$ 2\nOracle:Text.",
    );
    for cast in [false, true] {
        let mut sc = scenario(&[&watch]);
        sc.card(P0, Zone::Hand, "Test Keen Hound");
        let mut s = Script::new(sc.build());
        s.activate("Test Keen Hound").pay();
        assert_eq!(s.kind(), ChoiceKind::OrderTriggers);
        assert_eq!(s.options().len(), 2);
        let i=s.options().iter().position(|o|matches!(o,OptionDesc::Trigger{ability,..}
            if matches!(s.st.catalog.ability(*ability),AbilityDef::Triggered{when:card_model::Trigger::Madness,..}))).unwrap();
        s.respond(Response::Order(vec![1 - i, i])).pass_all();
        if cast {
            s.respond(Response::Pick(vec![0])).pay().pass_all();
            assert!(s.st.stack[1].facts.moved.is_none());
        } else {
            s.respond(Response::Pick(vec![]));
            let grave = s.find(P0, Zone::Graveyard, "Test Keen Hound").unwrap();
            assert_eq!(s.st.stack[1].facts.moved, Some(grave));
        }
        s.pass_all().pass_all();
        assert_eq!(s.st.player(P0).life, 42);
    }
}

#[test]
fn madness_pays_its_life_component_and_is_never_a_normal_cast_option() {
    let life = DOG
        .replace("Keen Pup", "Keen Scent")
        .replace("Madness:0", "Madness:G PayLife<3>");
    let mut sc = scenario(&[&life]);
    sc.cards(P0, Zone::Battlefield, &["Forest"; 4]);
    sc.card(P0, Zone::Hand, "Test Keen Scent");
    let mut s = Script::new(sc.build());
    assert!(s.can_cast("Test Keen Scent") && !s.can_cast_with("Test Keen Scent"));
    s.activate("Test Keen Scent").pay().pass_all();
    s.respond(Response::Pick(vec![0])).pay();
    assert_eq!(s.st.player(P0).life, 37);
    assert_eq!(
        s.st.zones
            .battlefield
            .iter()
            .filter(|l| s.st.object(**l).tapped)
            .count(),
        1
    );
}
