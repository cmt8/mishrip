//! D-245. CR 702.49, 509.1h and 508.4. Invented cards.
//! See docs/rules-notes/d245-ninjutsu.md.

mod knowledge;
use engine_core::client::{EventView, HIDDEN, Seat};
use engine_core::events::DamageTarget;
use engine_core::testing::Scenario;
use engine_core::turn::Step;
use engine_core::zones::Zone;
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, Response, seat_view,
};
use harness::script::Script;
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const SPY: &str = "Name:Test Silk Spy\nManaCost:4 U\nTypes:Creature Ninja\nPT:3/3\nK:Ninjutsu:U\n\
    T:Mode$ Attacks | ValidCard$ Card.Self | Execute$ Gain | TriggerDescription$ Text.\n\
    SVar:Gain:DB$ GainLife | Defined$ You | LifeAmount$ 4\nOracle:Ninjutsu {U}\\nWhenever Test Silk Spy attacks, you gain 4 life.";
const CHIEF: &str = "Name:Test Silk Chief\nManaCost:6 U\nTypes:Legendary Creature Ninja\nPT:3/3\nK:Ninjutsu:1 U:Commander\nOracle:Commander ninjutsu {1}{U}";
const BUG: &str = "Name:Test Silk Beetle\nManaCost:1\nTypes:Creature Insect\nPT:1/1\nOracle:";
const WARDEN: &str = "Name:Test Silk Shield\nManaCost:1\nTypes:Legendary Planeswalker Ajani\nLoyalty:5\nA:AB$ GainLife | Cost$ AddCounter<1/LOYALTY> | Planeswalker$ True | LifeAmount$ 2 | SpellDescription$ Text.\nOracle:Text.";
const BREAK: &str = "Name:Test Silk Cut\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Permanent | SpellDescription$ Text.\nOracle:Text.";
const STOP: &str = "Name:Test Silk Stop\nManaCost:0\nTypes:Instant\nA:SP$ Counter | TargetType$ Activated | ValidTgts$ Card | SpellDescription$ Text.\nOracle:Text.";
const MIRROR: &str = "Name:Test Silk Mirror\nManaCost:1\nTypes:Artifact\nA:AB$ CopySpellAbility | Cost$ T | TargetType$ Activated | ValidTgts$ Card,Emblem | SpellDescription$ Text.\nOracle:Copy target activated ability.";
const BOUNCE: &str = "Name:Test Silk Wind\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Battlefield | Destination$ Hand | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";

fn scenario(extra: &[&str], mana: usize) -> Scenario {
    let mut cards = vec![SPY, CHIEF, BUG, WARDEN, BREAK, STOP, MIRROR, BOUNCE];
    cards.extend_from_slice(extra);
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&cards, &[]),
        245,
    );
    for p in [A, B, C] {
        sc.library(p, "Forest", 12);
    }
    sc.cards(A, Zone::Battlefield, &vec!["Island"; mana]);
    sc.turn(A, Step::BeginningOfCombat);
    sc
}
fn can(s: &Script, source: ObjectId) -> bool {
    s.has(|_, o| matches!(o,OptionDesc::ActivateAbility{source:id,..} if *id==source))
}
fn attack(s: &mut Script, defender: PlayerId) {
    assert_eq!(s.kind(), ChoiceKind::DeclareAttackers);
    s.pick(
        "attack",
        |_, o| matches!(o,OptionDesc::Attack{defender:p,..}if *p==defender),
    );
}
fn pay(s: &mut Script, what: &str, returned: ObjectId) {
    s.activate(what).pay();
    assert_eq!(s.kind(), ChoiceKind::ReturnToHand);
    s.pick("return attacker", |_, o| {
        *o == OptionDesc::Card { card: returned }
    });
    assert!(!s.st.objects.contains_key(&returned));
}
fn visible(s: &Script, card: ObjectId) -> bool {
    seat_view(&s.st, Seat::Spectator)
        .revealed
        .iter()
        .any(|o| o.id == card)
}

#[test]
fn return_is_paid_after_blockers_and_no_attack_trigger_fires() {
    let mut sc = scenario(&[], 1);
    let runner = sc.card(A, Zone::Battlefield, "Test Silk Beetle");
    let card = sc.card(A, Zone::Hand, "Test Silk Spy");
    let mut s = Script::new(sc.build());
    assert!(!can(&s, card) && !visible(&s, card));
    s.pass_all();
    attack(&mut s, C);
    assert_eq!(s.st.turn.step, Step::DeclareAttackers);
    assert!(!can(&s, card));
    s.pass_all();
    assert_eq!(s.st.turn.step, Step::DeclareBlockers);
    assert!(can(&s, card));
    s.activate("Test Silk Spy");
    assert!(visible(&s, card));
    s.pay();
    assert_eq!(s.options(), [OptionDesc::Card { card: runner }]);
    s.respond(Response::Pick(vec![0]));
    assert!(visible(&s, card));
    assert!(s.find(A, Zone::Hand, "Test Silk Beetle").is_some());
    assert_eq!(s.st.stack.len(), 1);
    assert!(s.st.stack[0].all_targets().next().is_none());
    let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
    assert!(visible(&replay, card));
    for game in [&mut s, &mut replay] {
        game.pass_all();
        let ninja = game.find(A, Zone::Battlefield, "Test Silk Spy").unwrap();
        assert!(game.st.object(ninja).tapped);
        assert!(!visible(game, card));
        let attack = &game.st.combat.as_ref().unwrap().attackers[0];
        assert_eq!(attack.attacker, ninja);
        assert_eq!(attack.defender, C);
        assert!(!attack.blocked);
        assert!(game.st.stack.is_empty());
        assert_eq!(game.st.player(A).attackers_declared_this_turn.len(), 1);
        game.pass_all();
        assert_eq!(game.st.player(C).life, 37);
        assert_eq!(game.st.player(B).life, 40);
    }
    assert_eq!(s.st.state_hash(), replay.st.state_hash());
}

#[test]
fn blocked_status_survives_the_last_blocker_and_mana_must_be_payable() {
    for mana in [0, 1] {
        let mut sc = scenario(&[], mana);
        let runner = sc.card(A, Zone::Battlefield, "Test Silk Beetle");
        let blocker = sc.card(B, Zone::Battlefield, "Test Silk Beetle");
        let card = sc.card(A, Zone::Hand, "Test Silk Spy");
        sc.card(A, Zone::Hand, "Test Silk Cut");
        let mut s = Script::new(sc.build());
        s.pass_all();
        attack(&mut s, B);
        s.pass_all();
        assert_eq!(s.kind(), ChoiceKind::DeclareBlockers);
        if mana == 1 {
            s.pick("block", |_, o| {
                *o == OptionDesc::Block {
                    attacker: runner,
                    blocker,
                }
            });
            assert!(!can(&s, card));
            s.cast("Test Silk Cut")
                .target_object(blocker)
                .pay()
                .pass_all();
            let a = &s.st.combat.as_ref().unwrap().attackers[0];
            assert!(a.blocked && a.blockers.is_empty());
        } else {
            s.respond(Response::Pick(vec![]));
        }
        assert!(!can(&s, card));
    }
}

#[test]
fn commander_variant_works_in_either_zone_without_tax() {
    for zone in [Zone::Command, Zone::Hand] {
        let mut sc = scenario(&[], 2);
        let runner = sc.card(A, Zone::Battlefield, "Test Silk Beetle");
        let card = sc.commander(A, zone, "Test Silk Chief");
        let normal = sc.commander(A, Zone::Command, "Test Silk Spy");
        let instance = sc.st.object(card).card_instance;
        sc.st.players[0].commander_casts.insert(instance, 3);
        let mut s = Script::new(sc.build());
        s.pass_all();
        attack(&mut s, B);
        s.pass_all();
        assert!(!can(&s, normal));
        assert!(can(&s, card));
        pay(&mut s, "Test Silk Chief", runner);
        assert_eq!(visible(&s, card), zone == Zone::Hand);
        s.pass_all();
        let ninja = s.find(A, Zone::Battlefield, "Test Silk Chief").unwrap();
        assert!(s.st.is_commander(ninja));
        assert_eq!(s.st.player(A).commander_casts[&instance], 3);
        assert!(s.st.player(A).cast_this_turn.is_empty());
    }
}

#[test]
fn the_planeswalker_is_fixed_even_if_it_leaves_before_resolution() {
    for gone in [true, false] {
        let mut sc = scenario(&[], 1);
        let runner = sc.card(A, Zone::Battlefield, "Test Silk Beetle");
        let walker = sc.card(C, Zone::Battlefield, "Test Silk Shield");
        sc.counters(walker, card_model::CounterKind::LOYALTY, 5);
        sc.cards(A, Zone::Hand, &["Test Silk Spy", "Test Silk Cut"]);
        let mut s = Script::new(sc.build());
        s.pass_all();
        s.pick("attack planeswalker", |_, o| {
            *o == OptionDesc::AttackPlaneswalker {
                attacker: runner,
                planeswalker: walker,
            }
        });
        s.pass_all();
        pay(&mut s, "Test Silk Spy", runner);
        if gone {
            s.cast("Test Silk Cut")
                .target_object(walker)
                .pay()
                .pass_all();
        }
        s.pass_all();
        let ninja = s.find(A, Zone::Battlefield, "Test Silk Spy").unwrap();
        assert!(s.st.object(ninja).tapped);
        let attacks = &s.st.combat.as_ref().unwrap().attackers;
        assert_eq!(attacks.len(), usize::from(!gone));
        if !gone {
            assert_eq!(attacks[0].planeswalker, Some(walker));
            assert_eq!(attacks[0].defender, C);
        }
    }
}

#[test]
fn double_activations_keep_the_card_visible_until_the_last_one_is_countered() {
    let mut sc = scenario(&[], 2);
    let runners = sc.cards(A, Zone::Battlefield, &["Test Silk Beetle"; 2]);
    let card = sc.card(A, Zone::Hand, "Test Silk Spy");
    sc.cards(A, Zone::Hand, &["Test Silk Stop"; 2]);
    let mut s = Script::new(sc.build());
    s.pass_all();
    attack(&mut s, B);
    attack(&mut s, C);
    s.pass_all();
    pay(&mut s, "Test Silk Spy", runners[0]);
    let first = s.st.stack[0].id;
    assert!(can(&s, card));
    pay(&mut s, "Test Silk Spy", runners[1]);
    let second = s.st.stack[1].id;
    assert!(!can(&s, card));
    let mut s = Script::new(load_json(&save_json(&s.st)).unwrap());
    let mut observer = EventView::new(&s.st, Seat::Player(B));
    s.cast("Test Silk Stop")
        .target_object(second)
        .pay()
        .pass_all();
    assert!(visible(&s, card));
    assert_eq!(s.count(|e| matches!(e, Event::NoLongerRevealed { .. })), 0);
    s.cast("Test Silk Stop")
        .target_object(first)
        .pay()
        .pass_all();
    assert!(!visible(&s, card));
    assert!(
        observer
            .redact(&s.events)
            .contains(&Event::NoLongerRevealed { cards: vec![card] })
    );
    assert_eq!(s.find(A, Zone::Hand, "Test Silk Spy"), Some(card));
    assert!(s.st.combat.as_ref().unwrap().attackers.is_empty());
}

#[test]
fn a_copy_keeps_the_same_defender_and_the_original_cannot_find_the_bounced_card() {
    let mut sc = scenario(&[], 1);
    let runner = sc.card(A, Zone::Battlefield, "Test Silk Beetle");
    sc.card(A, Zone::Battlefield, "Test Silk Mirror");
    let card = sc.card(A, Zone::Hand, "Test Silk Spy");
    sc.card(A, Zone::Hand, "Test Silk Wind");
    let mut s = Script::new(sc.build());
    s.pass_all();
    attack(&mut s, C);
    s.pass_all();
    pay(&mut s, "Test Silk Spy", runner);
    let first = s.st.stack[0].id;
    s.activate("Test Silk Mirror")
        .target_object(first)
        .pass_all();
    assert_eq!(s.st.stack.len(), 2);
    s.pass_all();
    let ninja = s.find(A, Zone::Battlefield, "Test Silk Spy").unwrap();
    assert_eq!(s.st.combat.as_ref().unwrap().attackers[0].defender, C);
    s.cast("Test Silk Wind")
        .target_object(ninja)
        .pay()
        .pass_all();
    let returned = s.find(A, Zone::Hand, "Test Silk Spy").unwrap();
    assert_ne!(card, returned);
    assert!(!visible(&s, returned));
    s.pass_all();
    assert_eq!(s.find(A, Zone::Hand, "Test Silk Spy"), Some(returned));
}

#[test]
fn between_damage_steps_a_fresh_attacker_can_deal_regular_combat_damage() {
    let first = BUG
        .replace("Silk Beetle", "Silk Moth")
        .replace("Oracle:", "K:First Strike\nOracle:First strike");
    let mut sc = scenario(&[&first], 1);
    let runner = sc.card(A, Zone::Battlefield, "Test Silk Moth");
    sc.card(A, Zone::Hand, "Test Silk Spy");
    let mut s = Script::new(sc.build());
    s.pass_all();
    attack(&mut s, B);
    s.pass_all().pass_all();
    assert_eq!(s.st.turn.step, Step::CombatDamage);
    assert_eq!(s.st.player(B).life, 39);
    pay(&mut s, "Test Silk Spy", runner);
    s.pass_all().pass_all();
    assert_eq!(s.st.turn.step, Step::CombatDamage);
    assert_eq!(s.st.player(B).life, 36);
}

#[test]
fn an_unblocked_attacker_remains_eligible_through_end_of_combat() {
    let mut sc = scenario(&[], 1);
    let runner = sc.card(A, Zone::Battlefield, "Test Silk Beetle");
    let card = sc.card(A, Zone::Hand, "Test Silk Spy");
    let mut s = Script::new(sc.build());
    s.pass_all();
    attack(&mut s, B);
    s.pass_all().pass_all();
    assert!(can(&s, card));
    s.pass_all();
    assert_eq!(s.st.turn.step, Step::EndOfCombat);
    pay(&mut s, "Test Silk Spy", runner);
    s.pass_all().pass_all();
    assert_eq!(s.st.turn.step, Step::PostcombatMain);
    assert_eq!(s.st.player(B).life, 39);
    assert!(s.st.combat.is_none());
}

#[test]
fn guard_bad_costs_mismatched_symbols_and_special_zones() {
    for bad in [
        "Ninjutsu",
        "Ninjutsu:",
        "Ninjutsu:X",
        "Ninjutsu:U:Other",
        "Ninjutsu:B",
        "Ninjutsu:U:Commander",
        "Ninjutsu:U U",
        "Ninjutsu:U Sac<1/Creature>",
    ] {
        assert!(
            !forge_test_blockers(&SPY.replace("Ninjutsu:U", bad)).is_empty(),
            "{bad}"
        );
    }
    assert!(!forge_test_blockers(&CHIEF.replace("1 U:Commander", "1 U")).is_empty());
}

#[test]
fn a_copied_ability_outliving_the_activation_does_not_keep_the_card_revealed() {
    let mut sc = scenario(&[], 1);
    let runner = sc.card(A, Zone::Battlefield, "Test Silk Beetle");
    sc.card(A, Zone::Battlefield, "Test Silk Mirror");
    let card = sc.card(A, Zone::Hand, "Test Silk Spy");
    sc.card(A, Zone::Hand, "Test Silk Stop");
    let st = sc.build();
    let seat = Seat::Spectator;
    let mut watcher = EventView::new(&st, seat);
    let mut model = knowledge::Model::new(&st, seat);
    let mut s = Script::new(st);
    let mut checked = 0;
    let mut check = |s: &Script| {
        for event in &s.events[checked..] {
            model.check(event, &watcher.redact(std::slice::from_ref(event)));
        }
        checked = s.events.len();
        model.check_view(&s.st, &seat_view(&s.st, seat));
    };
    s.pass_all();
    attack(&mut s, C);
    s.pass_all();
    pay(&mut s, "Test Silk Spy", runner);
    let first = s.st.stack[0].id;
    s.activate("Test Silk Mirror")
        .target_object(first)
        .pass_all();
    check(&s);
    let view = seat_view(&s.st, seat);
    assert_eq!(view.stack.len(), 2);
    assert_eq!(view.revealed.len(), 1);
    for so in view.stack {
        assert_eq!(so.ninjutsu_defender, Some(DamageTarget::Player(C)));
        assert_eq!(so.ability_of, Some(card));
    }
    s.cast("Test Silk Stop")
        .target_object(first)
        .pay()
        .pass_all();
    check(&s);
    let view = seat_view(&s.st, seat);
    assert!(view.revealed.is_empty());
    assert_eq!(view.stack[0].ability_of, Some(HIDDEN));
    assert_eq!(
        seat_view(&s.st, Seat::Player(A)).stack[0].ability_of,
        Some(card)
    );
    s.pass_all();
    check(&s);
    assert!(s.find(A, Zone::Battlefield, "Test Silk Spy").is_some());
    assert_eq!(s.st.combat.as_ref().unwrap().attackers[0].defender, C);
}

#[test]
fn a_commander_returned_to_the_command_zone_still_pays_the_cost() {
    let mut sc = scenario(&[], 1);
    let runner = sc.commander(A, Zone::Battlefield, "Test Silk Chief");
    sc.card(A, Zone::Hand, "Test Silk Spy");
    let mut s = Script::new(sc.build());
    s.pass_all();
    attack(&mut s, C);
    s.pass_all();
    s.activate("Test Silk Spy")
        .pay()
        .pick("return commander", |_, o| {
            *o == OptionDesc::Card { card: runner }
        });
    assert_eq!(s.kind(), ChoiceKind::ChooseReplacement);
    let mut s = Script::new(load_json(&save_json(&s.st)).unwrap());
    s.pick("command zone", |_, o| *o == OptionDesc::Accept);
    assert!(s.find(A, Zone::Command, "Test Silk Chief").is_some());
    s.pass_all();
    assert!(s.find(A, Zone::Battlefield, "Test Silk Spy").is_some());
    assert_eq!(s.st.combat.as_ref().unwrap().attackers[0].defender, C);
}

#[test]
fn the_only_attacker_cannot_pay_both_for_mana_and_for_ninjutsu() {
    let altar = "Name:Test Silk Altar\nManaCost:2\nTypes:Artifact\nA:AB$ Mana | Cost$ Sac<1/Creature> | Produced$ U | SpellDescription$ Add {U}.\nOracle:Sacrifice a creature: Add {U}.";
    for spare in [false, true] {
        let mut sc = scenario(&[altar], 0);
        sc.card(A, Zone::Battlefield, "Test Silk Altar");
        let runner = sc.card(A, Zone::Battlefield, "Test Silk Beetle");
        let other = spare.then(|| sc.card(A, Zone::Battlefield, "Test Silk Beetle"));
        let card = sc.card(A, Zone::Hand, "Test Silk Spy");
        let mut s = Script::new(sc.build());
        s.pass_all();
        attack(&mut s, B);
        if spare {
            s.respond(Response::Pick(vec![]));
        }
        s.pass_all();
        assert_eq!(can(&s, card), spare);
        if let Some(other) = other {
            s.activate("Test Silk Spy").pay();
            assert_eq!(s.kind(), ChoiceKind::Sacrifice);
            assert_eq!(s.options(), [OptionDesc::Card { card: other }]);
            s.respond(Response::Pick(vec![0])).pay();
            assert_eq!(s.kind(), ChoiceKind::ReturnToHand);
            assert_eq!(s.options(), [OptionDesc::Card { card: runner }]);
        }
    }
}

#[test]
fn overlapping_hand_reveal_ends_without_hiding_the_pending_activation() {
    let peek = "Name:Test Silk Peek\nManaCost:0\nTypes:Instant\nA:SP$ Discard | ValidTgts$ Opponent | Mode$ RevealYouChoose | DiscardValid$ Card.nonLand | NumCards$ 1 | SpellDescription$ Text.\nOracle:Target opponent reveals their hand. You choose a nonland card from it. That player discards that card.";
    let mut sc = scenario(&[peek], 1);
    let runner = sc.card(A, Zone::Battlefield, "Test Silk Beetle");
    let card = sc.card(A, Zone::Hand, "Test Silk Spy");
    sc.card(B, Zone::Hand, "Test Silk Peek");
    let mut s = Script::new(sc.build());
    s.pass_all();
    attack(&mut s, B);
    s.pass_all();
    pay(&mut s, "Test Silk Spy", runner);
    let beetle = s.find(A, Zone::Hand, "Test Silk Beetle").unwrap();
    s.pass()
        .cast("Test Silk Peek")
        .target_player(A)
        .pay()
        .pass_all();
    s.pick("discard beetle", |_, o| {
        *o == OptionDesc::Card { card: beetle }
    });
    assert!(visible(&s, card));
    assert_eq!(
        s.count(|e| matches!(e,Event::NoLongerRevealed{cards} if cards.contains(&card))),
        0
    );
    s.pass_all();
    assert!(s.find(A, Zone::Battlefield, "Test Silk Spy").is_some());
}

#[test]
fn planeswalker_ninjutsu_checks_creature_status_after_loyalty_entry() {
    const ANIMATE: &str = "S:Mode$ Continuous | AffectedDefined$ Self | Affected$ Permanent.counters_GE1_LOYALTY | Condition$ PlayerTurn | AddType$ Creature & Ninja | RemoveCardTypes$ True | SetPower$ 5 | SetToughness$ 3 | AddKeyword$ Hexproof | Description$ Text.\n";
    for animate in [true, false] {
        let walker = WARDEN
            .replace("Test Silk Shield", "Test Silk Actor")
            .replace(
                "Oracle:Text.",
                &format!(
                    "K:Ninjutsu:U\n{}Oracle:Ninjutsu {{U}}\\nText.",
                    if animate { ANIMATE } else { "" }
                ),
            );
        assert!(
            !forge_test_blockers(
                &walker
                    .replace("Ninjutsu:U", "Ninjutsu:U:Commander")
                    .replace("Ninjutsu {U}", "Commander ninjutsu {U}")
            )
            .is_empty()
        );
        let mut sc = scenario(&[&walker], 1);
        let runner = sc.card(A, Zone::Battlefield, "Test Silk Beetle");
        let card = sc.card(A, Zone::Hand, "Test Silk Actor");
        let mut s = Script::new(sc.build());
        s.pass_all();
        attack(&mut s, B);
        assert!(!can(&s, card));
        s.pass_all();
        pay(&mut s, "Test Silk Actor", runner);
        s.pass_all();
        let actor = s.find(A, Zone::Battlefield, "Test Silk Actor").unwrap();
        assert!(s.st.object(actor).tapped);
        assert_eq!(
            s.st.object(actor)
                .counters_of(card_model::CounterKind::LOYALTY),
            5
        );
        let attackers = &s.st.combat.as_ref().unwrap().attackers;
        assert_eq!(attackers.len(), usize::from(animate));
        if animate {
            assert_eq!(attackers[0].attacker, actor);
            assert_eq!(attackers[0].defender, B);
            s.pass_all();
            assert_eq!(s.st.player(B).life, 35);
        }
    }
}
