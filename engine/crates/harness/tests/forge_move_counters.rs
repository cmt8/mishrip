//! D-316. CR 122.5 (2026-11-06). See docs/rules-notes/d316-move-counters.md.
use card_model::{CounterKind as C, Keyword};
use engine_core::testing::Scenario;
use engine_core::turn::Step;
use engine_core::zones::Zone::{Battlefield, Hand};
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, Response, player_view,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const CRAB: &str = "Name:Test Brass Crab\nManaCost:0\nTypes:Creature Crab\nPT:1/3\nOracle:";
const MIST: &str = "Name:Test Falling Mist\nManaCost:0\nTypes:Instant\n\
    A:SP$ ChangeZone | Origin$ Battlefield | Destination$ Hand | ValidTgts$ Permanent | SpellDescription$ Text.\nOracle:Text.";
const FERRY: &str = "Name:Test Ferry\nManaCost:0\nTypes:Artifact\n\
    A:AB$ MoveCounter | Cost$ T | ValidTgts$ Permanent.YouCtrl | TargetMin$ 2 | TargetMax$ 2 | CounterType$ Any | CounterNum$ Any | SpellDescription$ Text.\nOracle:{T}: Move any number of counters from target permanent you control onto another target permanent you control.";
const STONE: &str = "Name:Test Pearl Stone\nManaCost:0\nTypes:Artifact\n\
    T:Mode$ Phase | Phase$ BeginCombat | ValidPlayer$ You | TriggerZones$ Battlefield | IsPresent$ Card.Self+HasCounters | OptionalDecider$ You | Execute$ Give | TriggerDescription$ Text.\n\
    SVar:Give:DB$ MoveCounter | Source$ Self | ValidTgts$ Creature | CounterType$ All | CounterNum$ All\nOracle:Text.";
const TREE: &str = "Name:Test Pearl Tree\nManaCost:0\nTypes:Creature Treefolk\nPT:2/4\n\
    T:Mode$ Phase | Phase$ BeginCombat | ValidPlayer$ You | TriggerZones$ Battlefield | OptionalDecider$ You | Execute$ Give | TriggerDescription$ Text.\n\
    SVar:Give:DB$ MoveCounter | Source$ Self | ValidDefined$ Creature.Other | CounterType$ P1P1 | CounterNum$ Any\nOracle:Text.";
const GATHER: &str = "Name:Test River Call\nManaCost:0\nTypes:Instant\n\
    A:SP$ PutCounter | ValidTgts$ Creature | CounterType$ Hexproof | CounterNum$ 1 | SubAbility$ Take | SpellDescription$ Text.\n\
    SVar:Take:DB$ MoveCounter | Defined$ Targeted | ValidSource$ Creature.YouCtrl | CounterType$ All | CounterNum$ Any\nOracle:Text.";
const SCALE: &str = "Name:Test Scale\nManaCost:0\nTypes:Enchantment\n\
    R:Event$ AddCounter | ActiveZones$ Battlefield | ValidCard$ Creature.YouCtrl+inZoneBattlefield | EffectOnly$ True | ValidCounterType$ P1P1 | ReplaceWith$ Plus | Description$ Text.\n\
    SVar:Plus:DB$ ReplaceCounter | ChooseCounter$ True | Amount$ N\nSVar:N:ReplaceCount$CounterNum/Plus.1\nOracle:Text.";
fn scene(extra: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[CRAB, MIST, SCALE, extra], &[]),
        316,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 10);
    }
    sc
}
fn amount(s: &Script, id: ObjectId, kind: C) -> u32 {
    s.st.object(id).counters_of(kind)
}
fn distribute(s: &mut Script, from: ObjectId, kind: C, shares: &[(Option<ObjectId>, u32)]) {
    assert_eq!(s.kind(), ChoiceKind::MoveCounters);
    assert_eq!(s.who(), A);
    assert_eq!(s.options().len(), shares.len());
    for (i, &(to, _)) in shares.iter().enumerate() {
        assert_eq!(s.options()[i], OptionDesc::CounterMove { from, to, kind });
        assert!(
            harness::text::option_line(&player_view(&s.st, A), &s.options()[i])
                .contains(&s.name(from))
        );
    }
    s.respond(Response::Allocate(shares.iter().map(|(_, n)| *n).collect()));
}

#[test]
fn cr_122_5_move_every_kind_from_a_live_permanent_or_decline() {
    for take in [true, false] {
        let mut sc = scene(STONE);
        let from = sc.card(A, Battlefield, "Test Pearl Stone");
        let to = sc.card(B, Battlefield, "Test Brass Crab");
        sc.counters(from, C::PlusOne, 3);
        sc.counters(from, C::SHIELD, 1);
        let mut s = Script::new(sc.build());
        s.pass_all().target_object(to).pass_all();
        assert_eq!(s.kind(), ChoiceKind::MayAbility);
        s.pick("choice", |_, o| matches!(o, OptionDesc::Accept) == take);
        for (kind, n) in [(C::PlusOne, 3), (C::SHIELD, 1)] {
            assert_eq!(amount(&s, from, kind), if take { 0 } else { n });
            assert_eq!(amount(&s, to, kind), if take { n } else { 0 });
        }
    }
}

#[test]
fn cr_608_2d_distribute_without_targeting_and_keep_the_remainder() {
    let mut sc = scene(TREE);
    let from = sc.card(A, Battlefield, "Test Pearl Tree");
    let one = sc.card(B, Battlefield, "Test Brass Crab");
    let two = sc.card(A, Battlefield, "Test Brass Crab");
    sc.counters(from, C::PlusOne, 7);
    sc.counters(from, C::CHARGE, 3);
    let mut s = Script::new(sc.build());
    s.pass_all()
        .pass_all()
        .pick("give", |_, o| matches!(o, OptionDesc::Accept));
    assert!(
        s.decision()
            .validate(&Response::Allocate(vec![4, 4, 0]))
            .is_err()
    );
    distribute(
        &mut s,
        from,
        C::PlusOne,
        &[(Some(one), 2), (Some(two), 4), (None, 1)],
    );
    assert_eq!(amount(&s, one, C::PlusOne), 2);
    assert_eq!(amount(&s, two, C::PlusOne), 4);
    assert_eq!(amount(&s, from, C::PlusOne), 1);
    assert_eq!(amount(&s, from, C::CHARGE), 3);
    assert_eq!(s.count(|e| matches!(e, Event::TargetsChosen { .. })), 0);
    assert_eq!(
        s.count(|e| matches!(e, Event::CountersRemoved { n: 6, .. })),
        1
    );
}

#[test]
fn cr_608_2b_pair_is_ordered_and_requires_both_targets_at_resolution() {
    let mut sc = scene(FERRY);
    sc.card(A, Battlefield, "Test Ferry");
    let from = sc.card(A, Battlefield, "Test Brass Crab");
    let to = sc.card(A, Battlefield, "Test Brass Crab");
    sc.counters(from, C::CHARGE, 2);
    sc.card(A, Hand, "Test Falling Mist");
    let mut s = Script::new(sc.build());
    s.activate("Test Ferry").target_object(from);
    assert!(!s.has(|_,o| matches!(o,OptionDesc::Target{target:engine_core::stack::Target::Object(t)} if *t==from)));
    s.target_object(to)
        .pay()
        .cast("Test Falling Mist")
        .target_object(to)
        .pay()
        .pass_all()
        .pass_all();
    assert_eq!(amount(&s, from, C::CHARGE), 2);
    assert_eq!(s.count(|e| matches!(e, Event::CountersRemoved { .. })), 0);
    assert!(s.st.stack.is_empty());
}

#[test]
fn cr_122_5_choices_for_multiple_kinds_resume_without_partial_changes() {
    let mut sc = scene(FERRY);
    sc.card(A, Battlefield, "Test Ferry");
    let from = sc.card(A, Battlefield, "Test Brass Crab");
    let to = sc.card(A, Battlefield, "Test Brass Crab");
    sc.counters(from, C::PlusOne, 2);
    sc.counters(from, C::SHIELD, 1);
    let mut s = Script::new(sc.build());
    s.activate("Test Ferry")
        .target_object(from)
        .target_object(to)
        .pay()
        .pass_all();
    distribute(&mut s, from, C::PlusOne, &[(Some(to), 1), (None, 1)]);
    assert_eq!(amount(&s, from, C::PlusOne), 2);
    let mut copy = Script::new(load_json(&save_json(&s.st)).unwrap());
    for game in [&mut s, &mut copy] {
        distribute(game, from, C::SHIELD, &[(Some(to), 0), (None, 1)]);
        assert_eq!(amount(game, from, C::PlusOne), 1);
        assert_eq!(amount(game, to, C::PlusOne), 1);
        assert_eq!(amount(game, from, C::SHIELD), 1);
    }
    assert_eq!(s.st.state_hash(), copy.st.state_hash());
}

#[test]
fn cr_614_16_gather_once_per_kind_for_placement_replacements() {
    let mut sc = scene(GATHER);
    sc.card(A, Battlefield, "Test Scale");
    let one = sc.card(A, Battlefield, "Test Brass Crab");
    let two = sc.card(A, Battlefield, "Test Brass Crab");
    let enemy = sc.card(B, Battlefield, "Test Brass Crab");
    let dest = sc.card(A, Battlefield, "Test Brass Crab");
    for from in [one, two, enemy, dest] {
        sc.counters(from, C::PlusOne, 3);
    }
    sc.card(A, Hand, "Test River Call");
    let mut s = Script::new(sc.build());
    s.cast("Test River Call")
        .target_object(dest)
        .pay()
        .pass_all();
    assert!(engine_core::layers::chars(&s.st, dest).has(Keyword::Hexproof));
    for from in [one, two] {
        distribute(&mut s, from, C::PlusOne, &[(Some(dest), 2), (None, 1)]);
    }
    assert_eq!(s.kind(), ChoiceKind::Priority);
    assert_eq!(amount(&s, dest, C::PlusOne), 8);
    assert_eq!(amount(&s, enemy, C::PlusOne), 3);
    assert_eq!(s.count(|e| matches!(e, Event::CountersPut { n: 5, .. })), 1);
}

#[test]
fn reject_ambiguous_or_unimplemented_counter_moves() {
    for bad in [
        FERRY.replace("TargetMin$ 2", "TargetMin$ 1"),
        FERRY.replace("Any | CounterNum$ Any", "Any | CounterNum$ All"),
        FERRY.replace("CounterType$ Any", "CounterType$ EachNotOn"),
        FERRY.replace("CounterNum$ Any", "CounterNum$ 2"),
        FERRY.replace("CounterNum$ Any", "CounterNum$ Any | NonZero$ True"),
        FERRY.replace("Permanent.YouCtrl", "Player"),
        FERRY.replace("CounterType$ Any", "CounterType$ POISON"),
        STONE.replace("ValidTgts$ Creature", "ValidTgts$ Creature | TargetMax$ 2"),
        GATHER.replace("Defined$ Targeted", "Defined$ Self"),
        TREE.replace("CounterNum$ Any", "CounterNum$ All"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

#[test]
fn cr_122_5_same_object_and_wrong_kind_do_nothing() {
    let give = "Name:Test Riveter\nManaCost:0\nTypes:Creature Human\nPT:1/2\n\
        A:AB$ MoveCounter | Cost$ 0 | Source$ Self | ValidTgts$ Creature | CounterType$ SHIELD | SpellDescription$ Text.\nOracle:Text.";
    let mut sc = scene(give);
    let from = sc.card(A, Battlefield, "Test Riveter");
    let to = sc.card(B, Battlefield, "Test Brass Crab");
    sc.counters(from, C::CHARGE, 3);
    sc.counters(from, C::SHIELD, 1);
    let mut s = Script::new(sc.build());
    s.activate("Test Riveter")
        .target_object(from)
        .pay()
        .pass_all();
    assert_eq!(s.count(|e| matches!(e, Event::CountersRemoved { .. })), 0);
    s.activate("Test Riveter")
        .target_object(to)
        .pay()
        .pass_all();
    s.activate("Test Riveter")
        .target_object(to)
        .pay()
        .pass_all();
    assert_eq!(amount(&s, to, C::SHIELD), 1);
    assert_eq!(amount(&s, from, C::CHARGE), 3);
    assert_eq!(s.count(|e| matches!(e, Event::CountersRemoved { .. })), 1);
}

#[test]
fn cr_122_5_a_target_can_supply_the_counter_for_the_source() {
    let take = "Name:Test Collector\nManaCost:0\nTypes:Artifact\n\
        A:AB$ MoveCounter | Cost$ T | Defined$ Self | ValidTgts$ Creature | CounterType$ P1P1 | CounterNum$ 1 | SpellDescription$ Text.\nOracle:Text.";
    let mut sc = scene(take);
    let to = sc.card(A, Battlefield, "Test Collector");
    let from = sc.card(B, Battlefield, "Test Brass Crab");
    sc.counters(from, C::PlusOne, 2);
    let mut s = Script::new(sc.build());
    s.activate("Test Collector")
        .target_object(from)
        .pay()
        .pass_all();
    assert_eq!(amount(&s, from, C::PlusOne), 1);
    assert_eq!(amount(&s, to, C::PlusOne), 1);
}

#[test]
fn cr_122_5_triggered_recipient_must_still_be_there() {
    let giver = "Name:Test Shore Beacon\nManaCost:0\nTypes:Artifact\n\
        T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Creature.YouCtrl | TriggerZones$ Battlefield | OptionalDecider$ You | Execute$ Give | TriggerDescription$ Text.\n\
        SVar:Give:DB$ MoveCounter | Source$ Self | Defined$ TriggeredCardLKICopy | CounterType$ Any\nOracle:Text.";
    for missing in [false, true] {
        let mut sc = scene(giver);
        let from = sc.card(A, Battlefield, "Test Shore Beacon");
        sc.counters(from, C::SHIELD, 1);
        sc.counters(from, C::PlusOne, 3);
        sc.cards(A, Hand, &["Test Brass Crab", "Test Falling Mist"]);
        let mut s = Script::new(sc.build());
        s.cast("Test Brass Crab").pay().pass_all();
        let to = s.find(A, Battlefield, "Test Brass Crab").unwrap();
        if missing {
            s.cast("Test Falling Mist")
                .target_object(to)
                .pay()
                .pass_all();
        }
        s.pass_all();
        if !missing {
            s.pick("accept", |_, o| matches!(o, OptionDesc::Accept));
            assert_eq!(s.kind(), ChoiceKind::MoveCounters);
            assert_eq!(
                s.options(),
                &[
                    OptionDesc::CounterMove {
                        from,
                        to: Some(to),
                        kind: C::PlusOne
                    },
                    OptionDesc::CounterMove {
                        from,
                        to: Some(to),
                        kind: C::SHIELD
                    }
                ]
            );
            s.respond(Response::Allocate(vec![0, 1]));
            assert_eq!(amount(&s, to, C::SHIELD), 1);
        }
        assert_eq!(s.kind(), ChoiceKind::Priority);
        assert_eq!(amount(&s, from, C::SHIELD), u32::from(missing));
        assert_eq!(amount(&s, from, C::PlusOne), 3);
    }
}

// D-317. The carrier and its child name two distinct targets with
// independent restrictions. See docs/rules-notes/d317-distinct-targets.md.
const BRIDGE: &str = "Name:Test Brass Bridge\nManaCost:no cost\nTypes:Land\n\
    A:AB$ Pump | Cost$ T | ValidTgts$ Permanent.YouCtrl | SubAbility$ Move | SorcerySpeed$ True | SpellDescription$ Text.\n\
    SVar:Move:DB$ MoveCounter | Source$ ParentTarget | ValidTgts$ Permanent | TargetUnique$ True | CounterType$ Any | CounterNum$ 1\n\
    Oracle:{T}: Move a counter from target permanent you control onto another target permanent. Activate only as a sorcery.";
fn target(id: ObjectId) -> OptionDesc {
    OptionDesc::Target {
        target: engine_core::stack::Target::Object(id),
    }
}

#[test]
fn cr_601_2c_only_first_target_requires_control() {
    let mut sc = scene(BRIDGE);
    let land = sc.card(A, Battlefield, "Test Brass Bridge");
    let other = sc.card(B, Battlefield, "Test Brass Crab");
    sc.counters(land, C::PlusOne, 1);
    sc.counters(land, C::SHIELD, 2);
    let mut s = Script::new(sc.build());
    s.activate("Test Brass Bridge");
    assert_eq!(s.options(), &[target(land)]);
    s.target_object(land);
    assert_eq!(s.options(), &[target(other)]);
    s.target_object(other).pay().pass_all();
    assert_eq!(s.kind(), ChoiceKind::MoveCounters);
    s.respond(Response::Allocate(vec![0, 1]));
    assert_eq!(amount(&s, land, C::SHIELD), 1);
    assert_eq!(amount(&s, other, C::SHIELD), 1);
    assert_eq!(amount(&s, land, C::PlusOne), 1);
}

#[test]
fn cr_601_2c_reserve_the_only_legal_second_target() {
    let bridge = BRIDGE.replace("ValidTgts$ Permanent |", "ValidTgts$ Creature |");
    let mut sc = scene(&bridge);
    let land = sc.card(A, Battlefield, "Test Brass Bridge");
    let crab = sc.card(A, Battlefield, "Test Brass Crab");
    let mut s = Script::new(sc.build());
    s.activate("Test Brass Bridge");
    assert_eq!(s.options(), &[target(land)]);
    s.target_object(land);
    assert_eq!(s.options(), &[target(crab)]);
    s.target_object(crab).pay().pass_all();
    assert_eq!(s.count(|e| matches!(e, Event::CountersRemoved { .. })), 0);
}

#[test]
fn cr_602_2_skip_an_ability_without_a_complete_distinct_pair() {
    for script in [
        BRIDGE.to_string(),
        BRIDGE.replace("ValidTgts$ Permanent |", "ValidTgts$ Creature |"),
    ] {
        let mut sc = scene(&script);
        let land = sc.card(A, Battlefield, "Test Brass Bridge");
        let s = Script::new(sc.build());
        assert!(!s.has(|_, o| matches!(o,OptionDesc::ActivateAbility{source,..} if *source==land)));
    }
}

#[test]
fn reject_uncertain_parent_or_cross_link_uniqueness() {
    for bad in [
        BRIDGE.replace("TargetUnique$ True | ", ""),
        BRIDGE.replace("TargetUnique$ True", "TargetUnique$ False"),
        BRIDGE.replace("ParentTarget", "Targeted"),
        BRIDGE.replace("Permanent.YouCtrl", "Permanent.YouCtrl | TargetMin$ 0"),
        BRIDGE.replace("TargetUnique$ True", "TargetUnique$ True | TargetMax$ 2"),
        BRIDGE.replace("ValidTgts$ Permanent |", "ValidTgts$ Player |"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

// D-1378. Opposing controller requirements imply disjoint targets.
const SIPHON: &str = "Name:Test Canal Gate\nManaCost:1\nTypes:Artifact\n\
T:Mode$ CounterPlayerAddedAll | ValidObject$ Creature.inRealZoneBattlefield | ValidSource$ You | TriggerZones$ Battlefield | Execute$ Pass | TriggerDescription$ Text.\n\
SVar:Pass:DB$ Effect | RememberObjects$ TriggeredObjectLKICopy | StaticAbilities$ Slip\n\
SVar:Slip:Mode$ CantBlockBy | ValidAttacker$ Card.IsRemembered | ValidBlocker$ Creature.OppCtrl | Description$ Text.\n\
A:AB$ Pump | Cost$ T | ValidTgts$ Creature.OppCtrl | SorcerySpeed$ True | SubAbility$ Drain | SpellDescription$ Text.\n\
SVar:Drain:DB$ MoveCounter | Source$ ParentTarget | ValidTgts$ Creature.YouCtrl | CounterType$ Any | CounterNum$ 1\n\
Oracle:Whenever you put counters on a creature, opposing creatures can't block it this turn.\\n{T}: Move a counter from target creature an opponent controls onto target creature you control. Activate only as a sorcery.";

#[test]
fn cr_122_5_one_counter_moves_between_opposing_creatures_then_applies_evasion() {
    let mut sc = scene(SIPHON);
    let source = sc.card(A, Battlefield, "Test Canal Gate");
    sc.card(A, Battlefield, "Test Scale");
    let donor = sc.card(B, Battlefield, "Test Brass Crab");
    let to = sc.card(A, Battlefield, "Test Brass Crab");
    let other = sc.card(A, Battlefield, "Test Brass Crab");
    sc.counters(donor, C::PlusOne, 1);
    sc.counters(donor, C::SHIELD, 1);
    let mut s = Script::new(sc.build());
    s.activate("Test Canal Gate");
    assert_eq!(s.options(), &[target(donor)]);
    s.target_object(donor);
    assert_eq!(s.options(), &[target(to), target(other)]);
    s.target_object(to).pay().pass_all();
    assert_eq!(s.kind(), ChoiceKind::MoveCounters);
    s.respond(Response::Allocate(vec![1, 0]));
    assert_eq!(amount(&s, donor, C::PlusOne), 0);
    assert_eq!(amount(&s, donor, C::SHIELD), 1);
    assert_eq!(amount(&s, to, C::PlusOne), 2);
    assert_eq!(
        s.count(|e| matches!(e,Event::Triggered{source:id,..} if *id==source)),
        1
    );
    s.pass_all().pass_all().pass_all();
    for attacker in [to, other] {
        s.pick("attack", |_, o| {
            *o == OptionDesc::Attack {
                attacker,
                defender: B,
            }
        });
    }
    s.pass_all();
    assert_eq!(s.kind(), ChoiceKind::DeclareBlockers);
    assert!(!s.has(|_, o| *o
        == OptionDesc::Block {
            blocker: donor,
            attacker: to
        }));
    assert!(s.has(|_, o| *o
        == OptionDesc::Block {
            blocker: donor,
            attacker: other
        }));
}

#[test]
fn no_placement_if_either_end_is_illegal_or_donor_is_empty() {
    for miss in [None, Some(A), Some(B)] {
        let mut sc = scene(SIPHON);
        let source = sc.card(A, Battlefield, "Test Canal Gate");
        let donor = sc.card(B, Battlefield, "Test Brass Crab");
        let to = sc.card(A, Battlefield, "Test Brass Crab");
        sc.card(A, Hand, "Test Falling Mist");
        if miss.is_some() {
            sc.counters(donor, C::PlusOne, 1);
        }
        let mut s = Script::new(sc.build());
        s.activate("Test Canal Gate")
            .target_object(donor)
            .target_object(to)
            .pay();
        if let Some(player) = miss {
            s.cast("Test Falling Mist")
                .target_object(if player == A { to } else { donor })
                .pass_all();
        }
        s.pass_all();
        assert_eq!(
            s.count(|e| matches!(e,Event::Triggered{source:id,..} if *id==source)),
            0
        );
        if miss != Some(A) {
            assert_eq!(amount(&s, to, C::PlusOne), 0);
        }
        if miss == Some(A) {
            assert_eq!(amount(&s, donor, C::PlusOne), 1);
        }
    }
}

#[test]
fn cr_509_1b_the_triggers_controller_can_block_an_opponents_recipient() {
    const GIFT: &str = "Name:Test River Gift\nManaCost:0\nTypes:Instant\nA:SP$ PutCounter | ValidTgts$ Creature | CounterType$ P1P1 | CounterNum$ 2 | SpellDescription$ Text.\nOracle:Text.";
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(&[SIPHON, GIFT, CRAB], &[]),
        1378,
    );
    sc.turn(B, Step::BeginningOfCombat);
    sc.library(A, "Forest", 8);
    sc.library(B, "Forest", 8);
    let source = sc.card(A, Battlefield, "Test Canal Gate");
    let attacker = sc.card(B, Battlefield, "Test Brass Crab");
    let blocker = sc.card(A, Battlefield, "Test Brass Crab");
    sc.card(A, Hand, "Test River Gift");
    let mut s = Script::new(sc.build());
    s.pass()
        .cast("Test River Gift")
        .target_object(attacker)
        .pass_all();
    assert_eq!(
        s.count(|e| matches!(e,Event::Triggered{source:id,..} if *id==source)),
        1
    );
    s.pass_all().pass_all();
    s.pick("attack", |_, o| {
        *o == OptionDesc::Attack {
            attacker,
            defender: A,
        }
    });
    s.pass_all();
    assert!(s.has(|_, o| *o == OptionDesc::Block { blocker, attacker }));
}

#[test]
fn the_same_triggering_object_supplies_each_link_of_a_control_filtered_chain() {
    const CURRENT: &str = "Name:Test Sea Current\nManaCost:0\nTypes:Enchantment\n\
T:Mode$ CounterPlayerAddedAll | ValidObject$ Creature.YouDontCtrl+inRealZoneBattlefield | ValidSource$ You | TriggerZones$ Battlefield | Execute$ Wind | TriggerDescription$ Text.\n\
SVar:Wind:DB$ Tap | Defined$ TriggeredObjectLKICopy | SubAbility$ Provoke\n\
SVar:Provoke:DB$ Goad | Defined$ TriggeredObjectLKICopy | SubAbility$ Grow\n\
SVar:Grow:DB$ Pump | Defined$ TriggeredObjectLKICopy | KW$ Trample | Duration$ UntilYourNextTurn\nOracle:Text.";
    const DRIFT: &str = "Name:Test Blue Drift\nManaCost:0\nTypes:Instant\nA:SP$ PutCounterAll | ValidCards$ Creature | CounterType$ P1P1 | CounterNum$ 1 | SpellDescription$ Text.\nOracle:Text.";
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(&[CURRENT, DRIFT, CRAB], &[]),
        1378,
    );
    sc.turn(A, Step::PrecombatMain);
    let own = sc.card(A, Battlefield, "Test Brass Crab");
    let other = sc.card(B, Battlefield, "Test Brass Crab");
    sc.card(A, Battlefield, "Test Sea Current");
    sc.card(A, Hand, "Test Blue Drift");
    let mut s = Script::new(sc.build());
    s.cast("Test Blue Drift").pass_all();
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all();
    for id in [own, other] {
        let hit = id == other;
        assert_eq!(s.st.object(id).tapped, hit);
        assert_eq!(s.st.object(id).goaded.contains(&A), hit);
        assert_eq!(
            engine_core::layers::chars(&s.st, id)
                .keywords
                .contains(&Keyword::Trample),
            hit
        );
    }
}
