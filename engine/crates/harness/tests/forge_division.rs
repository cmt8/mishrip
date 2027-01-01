//! D-174. Announcing a division with the targets. Invented cards.
//! See docs/rules-notes/d174-division.md.

use ai::{HeuristicAgent, RandomAgent};
use card_model::{CounterKind, DivisionKind};
use engine_core::stack::Target;
use engine_core::testing::Scenario;
use engine_core::turn::Step;
use engine_core::zones::Zone;
use engine_core::{
    Agent, ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, Primitive, Response, player_view,
};
use harness::script::Script;
use harness::{forge_test_blockers, forge_test_catalog};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);

const SPLIT: &str = "Name:Test Sharp Sparks\nManaCost:R\nTypes:Instant\n\
    A:SP$ DealDamage | ValidTgts$ Any | NumDmg$ 4 | TargetMin$ 1 | TargetMax$ 3 | DividedAsYouChoose$ 4 | SubAbility$ Draw | SpellDescription$ Text.\n\
    SVar:Draw:DB$ Draw | NumCards$ 1\nOracle:Text.";
const MIRROR: &str = "Name:Test Hot Mirror\nManaCost:0\nTypes:Instant\n\
    A:SP$ CopySpellAbility | ValidTgts$ Instant,Sorcery | TargetType$ Spell | MayChooseTarget$ True | SpellDescription$ Text.\nOracle:Copy target spell. You may choose new targets for the copy.";
const BODY: &str = "Name:Test Target Dummy\nManaCost:0\nTypes:Creature Construct\nPT:0/6\nOracle:";
const BOUNCE: &str = "Name:Test Evacuate\nManaCost:0\nTypes:Instant\n\
    A:SP$ ChangeZone | Origin$ Battlefield | Destination$ Hand | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";

fn scenario(cards: &[&str]) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(cards, &[]),
        174,
    );
    sc.turn(A, Step::PrecombatMain);
    sc.card(A, Zone::Battlefield, "Mountain");
    for p in [A, B, C] {
        sc.library(p, "Forest", 10);
    }
    sc
}

fn stop(s: &mut Script) {
    assert!(matches!(s.kind(), ChoiceKind::ChooseTargets { .. }));
    s.respond(Response::Pick(vec![]));
}

#[test]
fn allocation_is_announced_before_payment_and_is_public() {
    let mut sc = scenario(&[SPLIT]);
    sc.card(A, Zone::Hand, "Test Sharp Sparks");
    let mut s = Script::new(sc.build());
    s.cast("Test Sharp Sparks").target_player(A);
    assert!(!s.has(|_, o| *o
        == OptionDesc::Target {
            target: Target::Player(A)
        }));
    s.target_player(B);
    stop(&mut s);
    assert_eq!(
        s.kind(),
        ChoiceKind::Divide {
            kind: DivisionKind::Damage
        }
    );
    assert_eq!(
        s.decision().prim,
        Primitive::Allocate {
            total: 4,
            per_min: vec![1, 1],
            per_max: vec![3, 3]
        }
    );
    assert_eq!(
        s.options(),
        &[
            OptionDesc::Target {
                target: Target::Player(A)
            },
            OptionDesc::Target {
                target: Target::Player(B)
            }
        ]
    );
    let view = player_view(&s.st, A);
    let mut bot = HeuristicAgent::new(1, s.st.catalog.clone());
    assert_eq!(
        bot.decide(&view, s.decision()),
        Response::Allocate(vec![1, 3])
    );
    for seed in 0..12 {
        let r = RandomAgent::new(seed).decide(&view, s.decision());
        assert!(s.decision().validate(&r).is_ok());
    }
    for v in [
        vec![],
        vec![0, 4],
        vec![2, 1],
        vec![3, 3],
        vec![1, 1, 2],
        vec![u32::MAX, 5],
    ] {
        let hash = s.st.state_hash();
        assert!(engine_core::step(&mut s.st, Response::Allocate(v)).is_err());
        assert_eq!(s.st.state_hash(), hash);
    }
    let mut saved = Script::new(harness::load_json(&harness::save_json(&s.st)).unwrap());
    for game in [&mut s, &mut saved] {
        game.respond(Response::Allocate(vec![1, 3]));
        assert_eq!(game.kind(), ChoiceKind::PayMana);
        game.pay();
        for p in [A, B, C] {
            let view = player_view(&game.st, p);
            assert_eq!(view.stack[0].shares, [1, 3]);
        }
        game.pass_all();
        assert_eq!(game.st.player(A).life, 39);
        assert_eq!(game.st.player(B).life, 37);
        assert_eq!(game.st.zones.hands[0].len(), 1);
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
    assert_eq!(s.count(|e| matches!(e, Event::DivisionChosen { .. })), 1);
}

#[test]
fn one_recipient_and_forced_unit_shares_need_no_decision() {
    let split = SPLIT
        .replace("NumDmg$ 4", "NumDmg$ 3")
        .replace("DividedAsYouChoose$ 4", "DividedAsYouChoose$ 3");
    for three in [true, false] {
        let mut sc = scenario(&[&split]);
        sc.card(A, Zone::Hand, "Test Sharp Sparks");
        let mut s = Script::new(sc.build());
        s.cast("Test Sharp Sparks").target_player(B);
        if three {
            s.target_player(C).target_player(A);
        } else {
            stop(&mut s);
        }
        assert_eq!(s.kind(), ChoiceKind::PayMana);
        s.pay().pass_all();
        assert_eq!(s.st.player(B).life, if three { 39 } else { 37 });
        assert_eq!(s.st.player(C).life, if three { 39 } else { 40 });
        assert_eq!(s.st.player(A).life, if three { 39 } else { 40 });
    }
}

#[test]
fn zero_targets_preserve_the_rest_of_the_instruction() {
    let split = SPLIT.replace("TargetMin$ 1", "TargetMin$ 0");
    let mut sc = scenario(&[&split]);
    sc.card(A, Zone::Hand, "Test Sharp Sparks");
    let mut s = Script::new(sc.build());
    s.cast("Test Sharp Sparks");
    stop(&mut s);
    s.pay().pass_all();
    assert_eq!(s.st.zones.hands[0].len(), 1);
    assert_eq!(
        s.count(|e| matches!(
            e,
            Event::DamageDealt { .. } | Event::DivisionChosen { .. } | Event::Fizzled { .. }
        )),
        0
    );
}

#[test]
fn illegal_shares_are_lost_and_all_illegal_targets_stop_the_draw() {
    for another in [false, true] {
        let mut sc = scenario(&[SPLIT, BODY, BOUNCE]);
        let bear = sc.card(B, Zone::Battlefield, "Test Target Dummy");
        sc.cards(A, Zone::Hand, &["Test Sharp Sparks", "Test Evacuate"]);
        let mut s = Script::new(sc.build());
        s.cast("Test Sharp Sparks").target_object(bear);
        if another {
            s.target_player(C);
        }
        stop(&mut s);
        if another {
            s.respond(Response::Allocate(vec![3, 1]));
        }
        s.pay()
            .cast("Test Evacuate")
            .target_object(bear)
            .pass_all()
            .pass_all();
        assert_eq!(s.st.player(C).life, if another { 39 } else { 40 });
        assert_eq!(s.st.zones.hands[0].len(), usize::from(another));
        assert_eq!(
            s.count(|e| matches!(e, Event::Fizzled { .. })),
            usize::from(!another)
        );
    }
}

#[test]
fn new_targets_of_a_copy_keep_the_shares() {
    let mut sc = scenario(&[SPLIT, MIRROR]);
    sc.cards(A, Zone::Hand, &["Test Sharp Sparks", "Test Hot Mirror"]);
    let mut s = Script::new(sc.build());
    s.cast("Test Sharp Sparks")
        .target_player(B)
        .target_player(C);
    stop(&mut s);
    s.respond(Response::Allocate(vec![3, 1])).pay();
    let id = s.st.stack[0].id;
    s.cast("Test Hot Mirror").target_object(id).pass_all();
    assert!(matches!(s.kind(), ChoiceKind::NewTarget { slot: 0, .. }));
    s.target_player(A).target_player(B);
    assert_eq!(s.st.stack[0].divisions, s.st.stack[1].divisions);
    assert_eq!(player_view(&s.st, C).stack[1].shares, [3, 1]);
    assert_eq!(
        player_view(&s.st, C).stack[1].targets,
        [Target::Player(A), Target::Player(B)]
    );
    let mut saved = Script::new(harness::load_json(&harness::save_json(&s.st)).unwrap());
    for game in [&mut s, &mut saved] {
        game.pass_all().pass_all();
        assert_eq!(game.st.player(A).life, 37);
        assert_eq!(game.st.player(B).life, 36);
        assert_eq!(game.st.player(C).life, 39);
        assert_eq!(game.st.zones.hands[0].len(), 2);
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}

#[test]
fn a_trigger_distributes_counters_as_it_goes_on_the_stack() {
    let card = "Name:Test Elder\nManaCost:0\nTypes:Creature Druid\nPT:1/1\n\
        T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ Gifts | TriggerDescription$ Text.\n\
        SVar:Gifts:DB$ PutCounter | ValidTgts$ Creature.YouCtrl | TargetMin$ 1 | TargetMax$ 3 | CounterType$ P1P1 | CounterNum$ 3 | DividedAsYouChoose$ 3\nOracle:Distribute three +1/+1 counters among one to three target creatures you control.";
    let mut sc = scenario(&[card, BODY]);
    let bear = sc.card(A, Zone::Battlefield, "Test Target Dummy");
    let other = sc.card(B, Zone::Battlefield, "Test Target Dummy");
    sc.card(A, Zone::Hand, "Test Elder");
    let mut s = Script::new(sc.build());
    s.cast("Test Elder").pass_all();
    let elder = s.find(A, Zone::Battlefield, "Test Elder").unwrap();
    assert!(!s.has(|_, o| *o
        == OptionDesc::Target {
            target: Target::Object(other)
        }));
    s.target_object(bear).target_object(elder);
    assert_eq!(
        s.kind(),
        ChoiceKind::Divide {
            kind: DivisionKind::Counters(CounterKind::PlusOne)
        }
    );
    s.respond(Response::Allocate(vec![1, 2]));
    assert_eq!(s.kind(), ChoiceKind::Priority);
    assert_eq!(s.st.object(elder).counters_of(CounterKind::PlusOne), 0);
    s.pass_all();
    assert_eq!(s.st.object(elder).counters_of(CounterKind::PlusOne), 2);
    assert_eq!(s.st.object(bear).counters_of(CounterKind::PlusOne), 1);
}

#[test]
fn activated_damage_divides_before_sacrificing_the_source() {
    let card = "Name:Test Flares\nManaCost:0\nTypes:Artifact\n\
        A:AB$ DealDamage | Cost$ Sac<1/CARDNAME> | ValidTgts$ Any | TargetMin$ 1 | TargetMax$ 2 | NumDmg$ 5 | DividedAsYouChoose$ 5 | SpellDescription$ Text.\nOracle:Text.";
    let mut sc = scenario(&[card]);
    let source = sc.card(A, Zone::Battlefield, "Test Flares");
    let mut s = Script::new(sc.build());
    s.activate("Test Flares").target_player(B).target_player(C);
    assert!(s.st.objects.contains_key(&source));
    s.respond(Response::Allocate(vec![2, 3]));
    assert!(!s.st.objects.contains_key(&source));
    s.pass_all();
    assert_eq!(s.st.player(B).life, 38);
    assert_eq!(s.st.player(C).life, 37);
    assert_eq!(
        s.count(|e| matches!(e,Event::DamageDealt{source:id,..} if *id==source)),
        2
    );
}

#[test]
fn prevention_is_a_separate_shield_on_each_recipient() {
    let card = "Name:Test Divide Guard\nManaCost:0\nTypes:Instant\n\
        A:SP$ PreventDamage | ValidTgts$ Any | TargetMin$ 0 | TargetMax$ 3 | Amount$ 3 | DividedAsYouChoose$ 3 | SpellDescription$ Text.\nOracle:Text.";
    let mut sc = scenario(&[card, SPLIT]);
    sc.cards(A, Zone::Hand, &["Test Divide Guard", "Test Sharp Sparks"]);
    let mut s = Script::new(sc.build());
    s.cast("Test Divide Guard")
        .target_player(B)
        .target_player(C);
    stop(&mut s);
    assert_eq!(
        s.kind(),
        ChoiceKind::Divide {
            kind: DivisionKind::Prevention
        }
    );
    s.respond(Response::Allocate(vec![2, 1])).pass_all();
    s.cast("Test Sharp Sparks")
        .target_player(B)
        .target_player(C);
    stop(&mut s);
    s.respond(Response::Allocate(vec![1, 3])).pay().pass_all();
    assert_eq!(s.st.player(B).life, 40);
    assert_eq!(s.st.player(C).life, 38);
}

#[test]
fn division_requires_its_own_fixed_group_and_matching_amount() {
    for card in [
        SPLIT.replace("DividedAsYouChoose$ 4", "DividedAsYouChoose$ 3"),
        SPLIT.replace("DividedAsYouChoose$ 4", "DividedAsYouChoose$ X"),
        SPLIT.replace("NumDmg$ 4", "NumDmg$ 2"),
        SPLIT.replace("TargetMax$ 3", "TargetMax$ 1"),
        SPLIT.replace("TargetMax$ 3", "TargetMax$ 5"),
        SPLIT.replace("TargetMax$ 3", "TargetMax$ X"),
        SPLIT.replace(
            "ValidTgts$ Any | NumDmg$ 4 | TargetMin$ 1 | TargetMax$ 3",
            "Defined$ You | NumDmg$ 4",
        ),
        SPLIT.replace(
            "DealDamage | ValidTgts$ Any | NumDmg$ 4",
            "Destroy | ValidTgts$ Creature",
        ),
        SPLIT.replace("SubAbility$ Draw", "DividedUpTo$ True | SubAbility$ Draw"),
        SPLIT.replace(
            "SubAbility$ Draw",
            "DamageSource$ TriggeredCard | SubAbility$ Draw",
        ),
    ] {
        assert!(!forge_test_blockers(&card).is_empty(), "{card}");
    }
}

#[test]
fn each_mode_has_its_own_division_after_all_targets_are_chosen() {
    let card = "Name:Test Crossing Lights\nManaCost:0\nTypes:Instant\n\
        A:SP$ Charm | Choices$ First,Second | CharmNum$ 2\n\
        SVar:First:DB$ DealDamage | ValidTgts$ Any | NumDmg$ 4 | TargetMin$ 1 | TargetMax$ 2 | DividedAsYouChoose$ 4 | SpellDescription$ Text.\n\
        SVar:Second:DB$ DealDamage | ValidTgts$ Any | NumDmg$ 3 | TargetMin$ 1 | TargetMax$ 2 | DividedAsYouChoose$ 3 | SpellDescription$ Text.\nOracle:Text.";
    let mut sc = scenario(&[card]);
    sc.card(A, Zone::Hand, "Test Crossing Lights");
    let mut s = Script::new(sc.build());
    s.cast("Test Crossing Lights");
    if s.kind() == ChoiceKind::ChooseModes {
        s.respond(Response::Pick(vec![0, 1]));
    }
    s.target_player(A)
        .target_player(B)
        .target_player(B)
        .target_player(C);
    s.respond(Response::Allocate(vec![1, 3]));
    assert_eq!(
        s.kind(),
        ChoiceKind::Divide {
            kind: DivisionKind::Damage
        }
    );
    s.respond(Response::Allocate(vec![2, 1]));
    assert_eq!(player_view(&s.st, B).stack[0].shares, [1, 3, 2, 1]);
    s.pass_all();
    assert_eq!(s.st.player(A).life, 39);
    assert_eq!(s.st.player(B).life, 35);
    assert_eq!(s.st.player(C).life, 39);
}
