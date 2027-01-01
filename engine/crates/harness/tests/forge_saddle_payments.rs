//! D-1594. CR 113.7a, 400.7, 608.2h and 702.171 (2026-11-06).
//! See docs/rules-notes/d1594-saddle-payments.md. Invented scripts.
use card_model::CounterKind::PlusOne;
use engine_core::testing::Scenario;
use engine_core::turn::Step;
use engine_core::zones::Zone::{Battlefield, Graveyard, Hand};
use engine_core::{ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, Response, player_view};
use harness::script::Script;
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const MOUNT: &str = "Test Cliff Stag";
const RIDE: &str = "Name:Test Cliff Stag\nManaCost:0\nTypes:Creature Elk Mount\nPT:3/4\nK:Saddle:1\n\
 T:Mode$ DamageDone | ValidSource$ Card.Self | ValidTarget$ Player | CombatDamage$ True | Execute$ Reward | TriggerZones$ Battlefield | TriggerDescription$ Text.\n\
 SVar:Reward:AB$ Draw | Cost$ Sac<1/Creature.SaddledThisTurn/creature that saddled this> | NumCards$ Sacrificed$CardPower | SubAbility$ Land\n\
 SVar:Land:DB$ ChangeZone | ConditionDefined$ Sacrificed | ConditionPresent$ Card | Origin$ Hand | Destination$ Battlefield | ChangeType$ Land | ChangeNum$ Sacrificed$CardPower | Tapped$ True\nOracle:Text.";
const COUNTER: &str = "Name:Test Cliff Stag\nManaCost:0\nTypes:Creature Elk Mount\nPT:3/4\nK:Saddle:1\n\
 T:Mode$ Attacks | ValidCard$ Card.Self+IsSaddled | TriggerZones$ Battlefield | Execute$ Reward | TriggerDescription$ Text.\n\
 SVar:Reward:DB$ PutCounter | ValidTgts$ Creature.SaddledThisTurn | CounterType$ P1P1\nOracle:Text.";
const OTHER: &str =
    "Name:Test Fen Elk\nManaCost:0\nTypes:Creature Elk Mount\nPT:3/3\nK:Saddle:1\nOracle:Saddle 1";
const RIDER: &str = "Name:Test Trail Rider\nManaCost:0\nTypes:Creature Pilot\nPT:1/2\nK:Flash\n\
 S:Mode$ TapPowerValue | ValidSA$ Activated.Saddle+Mount,Activated.Crew+Vehicle | ValidCard$ Card.Self | Value$ 2 | Description$ Text.\nOracle:Text.";
const BOUNCE: &str = "Name:Test Exit\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Battlefield | Destination$ Hand | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
fn setup(mount: &str) -> (Script, ObjectId, ObjectId, ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[mount, OTHER, RIDER, BOUNCE], &[]),
        1594,
    );
    for p in [A, B] {
        sc.library(p, "Island", 15);
    }
    sc.turn(A, Step::PrecombatMain);
    let stag = sc.card(A, Battlefield, MOUNT);
    sc.card(A, Battlefield, "Test Fen Elk");
    let rider = sc.card(A, Battlefield, "Test Trail Rider");
    sc.counters(rider, PlusOne, 1);
    let other = sc.card(A, Battlefield, "Test Trail Rider");
    sc.cards(A, Hand, &["Test Exit", "Forest"]);
    (Script::new(sc.build()), stag, rider, other)
}
fn ride(s: &mut Script, name: &str, id: ObjectId) {
    s.activate(name)
        .pick("rider", |_, o| *o == OptionDesc::Card { card: id });
    if s.options().contains(&OptionDesc::Decline) {
        s.pick("done", |_, o| *o == OptionDesc::Decline);
    }
}
fn attack(s: &mut Script, stag: ObjectId) {
    s.pass_all().pass_all().pick("attack", |_, o| {
        *o == OptionDesc::Attack {
            attacker: stag,
            defender: B,
        }
    });
    while s.kind() == ChoiceKind::DeclareAttackers {
        s.respond(Response::Pick(Vec::new()));
    }
}
fn hit(s: &mut Script, stag: ObjectId) {
    attack(s, stag);
    for _ in 0..8 {
        if !s.st.stack.is_empty() {
            break;
        }
        match s.kind() {
            ChoiceKind::DeclareBlockers => s.respond(Response::Pick(Vec::new())),
            ChoiceKind::Priority => s.pass_all(),
            k => panic!("{k:?}"),
        };
    }
    assert_eq!(s.st.player(B).life, 37);
    assert_eq!(s.st.stack.len(), 1);
}
#[test]
fn saddle_payment_is_bound_to_one_source_and_last_power_limits_both_rewards() {
    let (mut s, stag, rider, other) = setup(RIDE);
    ride(&mut s, MOUNT, rider);
    assert!(!s.st.object(stag).saddled);
    assert_eq!(s.st.object(rider).mounts_saddled, [stag]);
    s.pass_all();
    ride(&mut s, "Test Fen Elk", other);
    s.pass_all();
    assert_eq!(
        player_view(&s.st, B)
            .battlefield
            .iter()
            .find(|o| o.id == rider)
            .unwrap()
            .mounts_saddled,
        [stag]
    );
    hit(&mut s, stag);
    s.cast("Test Exit")
        .target_object(stag)
        .pass_all()
        .pass_all();
    assert_eq!(s.kind(), ChoiceKind::PayUnlessCost);
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.pick("pay", |_, o| *o == OptionDesc::Accept);
        assert_eq!(g.options(), &[OptionDesc::Card { card: rider }]);
        g.respond(Response::Pick(vec![0]));
        assert_eq!((g.kind(), g.who()), (ChoiceKind::ChooseCards, A));
        assert_eq!(g.st.zones.hands[0].len(), 4);
        assert_eq!(g.options().len(), 3);
        assert_eq!(
            g.decision().prim,
            engine_core::Primitive::PickN { min: 0, max: 2 }
        );
        assert!(g.find(A, Graveyard, "Test Trail Rider").is_some());
        assert!(g.find(A, Hand, MOUNT).is_some());
        assert_eq!(g.find(A, Battlefield, "Test Trail Rider"), Some(other));
        g.respond(Response::Pick(vec![0, 1]));
        assert_eq!(g.st.zones.hands[0].len(), 2);
        assert_eq!(
            g.st.zones
                .battlefield
                .iter()
                .filter(|&&id| g.name(id) == "Island" || g.name(id) == "Forest")
                .inspect(|&&id| assert!(g.st.object(id).tapped))
                .count(),
            2
        );
        g.st.check_invariants().unwrap();
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
#[test]
fn declining_and_a_returned_rider_skip_both_rewards() {
    for bounce in [true, false] {
        let (mut s, stag, rider, _) = setup(RIDE);
        ride(&mut s, MOUNT, rider);
        s.pass_all();
        hit(&mut s, stag);
        if bounce {
            s.cast("Test Exit").target_object(rider).pass_all();
            s.cast("Test Trail Rider").pass_all();
            let new = s.st.zones.battlefield.last().copied().unwrap();
            assert_ne!(new, rider);
            assert!(s.st.object(new).mounts_saddled.is_empty());
        }
        s.pass_all();
        if !bounce {
            s.pick("decline", |_, o| *o == OptionDesc::Decline);
        }
        assert_eq!(s.kind(), ChoiceKind::Priority);
        assert!(s.find(A, Hand, "Island").is_none());
        assert!(s.find(A, Hand, "Forest").is_some());
        assert!(s.find(A, Graveyard, "Test Trail Rider").is_none());
    }
}
#[test]
fn a_rider_target_is_distinct_from_the_saddled_mount_and_expires_at_cleanup() {
    let (mut s, stag, rider, other) = setup(COUNTER);
    ride(&mut s, MOUNT, rider);
    s.pass_all();
    attack(&mut s, stag);
    assert_eq!(s.options().len(), 1);
    s.target_object(rider).pass_all();
    assert_eq!(s.st.object(rider).counters_of(PlusOne), 2);
    assert_eq!(s.st.object(other).counters_of(PlusOne), 0);
    for _ in 0..25 {
        if s.st.turn.active == B {
            break;
        }
        s.pass_all();
    }
    assert_eq!(s.st.turn.active, B);
    assert!(s.st.object(rider).mounts_saddled.is_empty());
}
#[test]
fn no_unrelated_payment_or_unchecked_destination() {
    for bad in [
        RIDE.replace("Creature.SaddledThisTurn", "Creature.SaddledThisTurn+Other"),
        RIDE.replace("Sac<1", "Sac<2"),
        RIDE.replace("ChangeNum$ Sacrificed$CardPower", "ChangeNum$ 2"),
        RIDE.replace("Tapped$ True", "Tapped$ False"),
        RIDE.replace(
            "ConditionDefined$ Sacrificed",
            "ConditionDefined$ Remembered",
        ),
        RIDE.replace("SubAbility$ Land", "SubAbility$ Land | Defined$ Opponent"),
        COUNTER.replace("Creature.SaddledThisTurn", "Creature.SaddledThisTurn+Other"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "compiled {bad}");
    }
}
