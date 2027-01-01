//! D-820. Player speed. CR 702.178–179, 704.5aa.
use card_model::{AbilityId, CardDefId};
use engine_core::{
    ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, player_view, testing::Scenario,
    turn::Step, zones::Zone,
};
use harness::{forge_test_blockers, forge_test_catalog, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const TRACK: &str = "Name:Test Drift Track\nManaCost:0\nTypes:Artifact\n\
K:Start your engines\n\
S:Mode$ Continuous | AffectedDefined$ Self | Condition$ MaxSpeed | AddAbility$ Boost | Description$ Text.\n\
SVar:Boost:AB$ Mana | PrecostDesc$ Max speed — | Cost$ T | Produced$ C | Amount$ 2 | Secondary$ True | SpellDescription$ Text.\nOracle:Start your engines!\\nMax speed — {T}: Add {C}{C}.";
const TOLL: &str = "Name:Test Car Toll\nManaCost:0\nTypes:Instant\nA:SP$ LoseLife | Defined$ Opponent | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Each opponent loses 1 life.";
const HUSH: &str = "Name:Test Speed Bump\nManaCost:0\nTypes:Instant\nA:SP$ Counter | TargetType$ Triggered | ValidTgts$ Card,Emblem | SpellDescription$ Text.\nOracle:Text.";
const COPY: &str = "Name:Test Spare Tire\nManaCost:1\nTypes:Artifact\nA:AB$ CopySpellAbility | Cost$ T | TargetType$ Triggered | ValidTgts$ Card,Emblem | SpellDescription$ Text.\nOracle:Text.";
const STEAL: &str = "Name:Test Driver Change\nManaCost:0\nTypes:Instant\nA:SP$ GainControl | ValidTgts$ Artifact | SpellDescription$ Text.\nOracle:Gain control of target artifact.";
const REMOVE: &str = "Name:Test Crash\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Artifact | SpellDescription$ Text.\nOracle:Destroy target artifact.";

fn scene(extra: &[&str]) -> Scenario {
    let mut scripts = vec![TRACK, TOLL, HUSH, COPY, STEAL, REMOVE];
    scripts.extend_from_slice(extra);
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&scripts, &[]),
        820,
    );
    for p in [A, B, C] {
        sc.library(p, "Island", 12);
    }
    sc.turn(A, Step::PrecombatMain);
    sc
}

fn next_main(s: &mut Script, player: PlayerId) {
    s.pass_all();
    for _ in 0..100 {
        if s.st.turn.step == Step::PrecombatMain && s.st.turn.active == player {
            return;
        }
        assert_eq!(s.kind(), ChoiceKind::Priority);
        s.pass_all();
    }
    panic!("main phase");
}
fn lose(s: &mut Script) {
    s.cast("Test Car Toll").pay().pass_all();
}
#[test]
fn one_start_per_player_and_one_automatic_trigger_even_when_countered() {
    let mut sc = scene(&[]);
    sc.cards(
        A,
        Zone::Battlefield,
        &["Test Drift Track", "Test Drift Track"],
    );
    sc.cards(
        A,
        Zone::Hand,
        &[
            "Test Car Toll",
            "Test Car Toll",
            "Test Car Toll",
            "Test Speed Bump",
        ],
    );
    let mut s = Script::new(sc.build());
    assert_eq!(s.st.player(A).speed, 1);
    assert_eq!(s.st.player(B).speed, 0);
    lose(&mut s);
    let view = player_view(&s.st, C);
    assert_eq!(view.players[0].speed, 1);
    assert!(view.players[0].speed_triggered_this_turn);
    assert_eq!(view.stack.len(), 1);
    assert_eq!(view.stack[0].ability, Some(AbilityId::SPEED_TRIGGER));
    assert_eq!(view.stack[0].card, CardDefId::SPEED);
    assert_eq!(view.stack[0].ability_of, None);
    assert!(harness::text::board(&view).contains("Speed 1"));
    let trigger = s.st.stack[0].id;
    s.cast("Test Speed Bump")
        .target_object(trigger)
        .pay()
        .pass_all();
    lose(&mut s);
    assert!(s.st.stack.is_empty());
    assert_eq!(s.st.player(A).speed, 1);
    next_main(&mut s, A);
    lose(&mut s);
    let mut replay = Script::new(harness::load_json(&harness::save_json(&s.st)).unwrap());
    let index = s.events.len();
    for g in [&mut s, &mut replay] {
        g.pass_all();
        assert_eq!(g.st.player(A).speed, 2);
        assert_eq!(g.st.player(B).speed, 0);
    }
    assert_eq!(s.st.state_hash(), replay.st.state_hash());
    assert_eq!(&s.events[index..], &replay.events);
}

#[test]
fn max_speed_grants_only_the_current_controllers_ability() {
    let mut sc = scene(&[]);
    sc.card(A, Zone::Battlefield, "Test Drift Track");
    sc.cards(A, Zone::Hand, &["Test Car Toll"; 4]);
    sc.card(B, Zone::Hand, "Test Driver Change");
    let mut s = Script::new(sc.build());
    let fast = |s: &Script| {
        s.options().iter().any(|o| {
            matches!(
                o,
                OptionDesc::TapForMana {
                    ability: Some(_),
                    ..
                }
            )
        })
    };
    for goal in 2..=4 {
        if goal > 2 {
            next_main(&mut s, A);
        }
        assert!(!fast(&s));
        lose(&mut s);
        s.pass_all();
        assert_eq!(s.st.player(A).speed, goal);
    }
    assert!(fast(&s));
    s.pick("boost", |_, o| {
        matches!(
            o,
            OptionDesc::TapForMana {
                ability: Some(_),
                ..
            }
        )
    });
    assert_eq!(s.st.player(A).mana_pool.total(), 2);
    next_main(&mut s, A);
    lose(&mut s);
    assert!(s.st.stack.is_empty());
    assert!(fast(&s));
    s.pass()
        .cast("Test Driver Change")
        .target("Test Drift Track")
        .pay()
        .pass_all()
        .pass();
    assert!(!fast(&s));
    assert_eq!((s.st.player(A).speed, s.st.player(B).speed), (4, 1));
}
#[test]
fn speed_follows_the_player_after_control_changes_and_departures() {
    let mut sc = scene(&[]);
    sc.card(A, Zone::Battlefield, "Test Drift Track");
    sc.cards(A, Zone::Hand, &["Test Car Toll", "Test Crash"]);
    sc.cards(B, Zone::Hand, &["Test Driver Change", "Test Car Toll"]);
    sc.life(C, 1);
    let mut s = Script::new(sc.build());
    s.pass()
        .cast("Test Driver Change")
        .target("Test Drift Track")
        .pay()
        .pass_all();
    assert_eq!((s.st.player(A).speed, s.st.player(B).speed), (1, 1));
    s.cast("Test Crash")
        .target("Test Drift Track")
        .pay()
        .pass_all();
    lose(&mut s);
    assert!(!s.st.in_game(C));
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all();
    assert_eq!((s.st.player(A).speed, s.st.player(B).speed), (2, 1));
    next_main(&mut s, B);
    lose(&mut s);
    s.pass_all();
    assert_eq!((s.st.player(A).speed, s.st.player(B).speed), (2, 2));
}
#[test]
fn no_retroactive_loss_and_the_copy_increases_its_controllers_speed() {
    let mut sc = scene(&[]);
    sc.cards(
        A,
        Zone::Hand,
        &["Test Drift Track", "Test Car Toll", "Test Car Toll"],
    );
    sc.card(B, Zone::Battlefield, "Test Spare Tire");
    let mut s = Script::new(sc.build());
    lose(&mut s);
    s.cast("Test Drift Track").pay().pass_all();
    assert!(s.st.stack.is_empty());
    assert_eq!(s.st.player(A).speed, 1);
    lose(&mut s);
    let trigger = s.st.stack[0].id;
    s.pass()
        .activate("Test Spare Tire")
        .target_object(trigger)
        .pay()
        .pass_all()
        .pass_all();
    assert_eq!(s.st.player(B).speed, 1);
    s.pass_all();
    assert_eq!(s.st.player(A).speed, 2);
    assert!(s.events.contains(&Event::SpeedIncreased {
        player: B,
        speed: 1
    }));
}
#[test]
fn a_dying_starter_still_starts_during_the_same_state_based_check() {
    let weak = "Name:Test Slow Car\nManaCost:0\nTypes:Creature Construct\nPT:0/0\nK:Start your engines\nOracle:Start your engines!";
    let mut sc = scene(&[weak]);
    sc.card(A, Zone::Battlefield, "Test Slow Car");
    let s = Script::new(sc.build());
    assert_eq!(s.st.player(A).speed, 1);
    assert_eq!(s.st.zones.graveyards[0].len(), 1);
}
#[test]
fn reject_other_speed_conditions_and_unverified_grants() {
    for bad in [
        TRACK.replace("Condition$ MaxSpeed", "Condition$ MinSpeed"),
        TRACK.replace("Secondary$ True", "Secondary$ False"),
        TRACK.replace("Start your engines\n", "Start your engines:3\n"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
const CHART: &str = "Name:Test Pilot Chart\nManaCost:1\nTypes:Artifact\nK:Start your engines\n\
S:Mode$ Continuous | Condition$ MaxSpeed | AffectedDefined$ Self | AddStaticAbility$ Price | Description$ Text.\n\
SVar:Price:Mode$ ReduceCost | ValidCard$ Card | Activator$ You | Type$ Spell | Amount$ 2 | Secondary$ True | Description$ Text.\nOracle:Start your engines!";
const PRICE: &str = "Name:Test Race Flag\nManaCost:2\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 3 | SpellDescription$ Text.\nOracle:Text.";

#[test]
fn a_granted_discount_requires_its_controllers_current_max_speed() {
    let mut sc = scene(&[CHART, PRICE]);
    sc.st.players[0].speed = 3;
    let chart = sc.card(A, Zone::Battlefield, "Test Pilot Chart");
    sc.cards(
        A,
        Zone::Hand,
        &["Test Race Flag", "Test Race Flag", "Test Car Toll"],
    );
    sc.card(B, Zone::Hand, "Test Race Flag");
    sc.card(B, Zone::Hand, "Test Driver Change");
    let mut s = Script::new(sc.build());
    let text = card_model::describe::rules_text(s.st.card_def(chart)).join(" ");
    assert!(
        text.contains("Max speed —") && text.contains("{2} less"),
        "{text}"
    );
    assert!(!s.can_cast("Test Race Flag"));
    lose(&mut s);
    assert!(!s.can_cast("Test Race Flag"));
    s.pass_all();
    assert_eq!(s.st.player(A).speed, 4);
    s.cast("Test Race Flag").pass_all().pass();
    assert!(!s.can_cast("Test Race Flag"));
    s.cast("Test Driver Change").target_object(chart).pass_all();
    assert_eq!(s.st.player(B).speed, 1);
    assert!(!s.can_cast("Test Race Flag"));
}

#[test]
fn the_display_flag_does_not_override_granted_reduction_rules() {
    for bad in [
        CHART.replace("Secondary$ True", "Secondary$ Maybe"),
        CHART.replace("MaxSpeed", "NotYetSpeed"),
        CHART.replace(
            "Secondary$ True",
            "Secondary$ True | NonemptyRestriction$ True",
        ),
        CHART.replace("Amount$ 2", "Amount$ Invalid"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
