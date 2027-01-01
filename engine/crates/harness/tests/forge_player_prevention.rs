//! D-911. CR 603.2g and 615.5–7.
use card_model::{CounterKind::PlusOne, describe::rules_text};
use engine_core::{
    ChoiceKind, Event, GameConfig, PlayerId, Response, events::DamageTarget, player_view,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const GUARD: &str = "Name:Test Ridge Guard\nManaCost:0\nTypes:Creature Scout\nPT:2/3\nK:Flash\n\
 T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ Ward | TriggerDescription$ Text.\n\
 SVar:Ward:DB$ Effect | ReplacementEffects$ Shelter\n\
 SVar:Shelter:Event$ DamageDone | Prevent$ True | ActiveZones$ Command | ValidTarget$ You | Description$ Text.\n\
 T:Mode$ DamagePreventedOnce | ValidTarget$ You | TriggerZones$ Battlefield | Execute$ Gift | TriggerDescription$ Text.\n\
 SVar:Gift:DB$ PutCounter | Defined$ Self | CounterType$ P1P1 | CounterNum$ X\nSVar:X:TriggerCount$DamageAmount\n\
 Oracle:Flash\\nWhen Test Ridge Guard enters, prevent all damage that would be dealt to you this turn.\\nWhenever damage that would be dealt to you is prevented, put that many +1/+1 counters on Test Ridge Guard.";
const BIRD: &str = "Name:Test Ridge Bird\nManaCost:0\nTypes:Creature Bird\nPT:1/1\nOracle:";
const HIT: &str = "Name:Test Ridge Flare\nManaCost:0\nTypes:Instant\nA:SP$ DealDamage | ValidTgts$ Any | NumDmg$ 3 | SpellDescription$ Text.\nOracle:Text.";
const SHIELD: &str = "Name:Test Ridge Shelter\nManaCost:0\nTypes:Instant\nA:SP$ PreventDamage | ValidTgts$ Any | Amount$ 1 | SpellDescription$ Text.\nOracle:Text.";
const SWARM: &str = "Name:Test Ridge Wind\nManaCost:0\nTypes:Instant\n\
 A:SP$ RepeatEach | RepeatCards$ Creature | RepeatSubAbility$ Sting | DamageMap$ True | SpellDescription$ Text.\n\
 SVar:Sting:DB$ DealDamage | Defined$ RememberedController | DamageSource$ Remembered | NumDmg$ 1\nOracle:Text.";
fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[GUARD, BIRD, HIT, SHIELD, SWARM], &[]),
        911,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 9);
    }
    sc.cards(
        A,
        Hand,
        &[
            "Test Ridge Wind",
            "Test Ridge Shelter",
            "Test Ridge Shelter",
            "Test Ridge Flare",
        ],
    );
    sc
}
#[test]
fn prevention_from_the_enter_trigger_is_counted_once_per_batch() {
    let mut sc = scene();
    sc.card(A, Hand, "Test Ridge Guard");
    sc.cards(A, Battlefield, &["Test Ridge Bird"; 2]);
    sc.card(B, Battlefield, "Test Ridge Bird");
    let mut s = Script::new(sc.build());
    s.cast("Test Ridge Guard").pass_all().pass_all();
    let id = s.find(A, Battlefield, "Test Ridge Guard").unwrap();
    let text = rules_text(s.st.card_def(id)).join(" ");
    assert!(
        text.contains("Whenever damage that would be dealt to you is prevented"),
        "{text}"
    );
    s.cast("Test Ridge Wind").pass_all();
    assert_eq!(s.st.player(A).life, 40);
    assert_eq!(s.st.player(B).life, 39);
    assert_eq!(
        s.count(|e| matches!(
            e,
            Event::DamagePrevented {
                target: DamageTarget::Player(A),
                amount: 1
            }
        )),
        3
    );
    assert_eq!(s.st.stack.len(), 1);
    assert_eq!(s.st.object(id).counters_of(PlusOne), 0);
    s.pass_all();
    assert_eq!(s.st.object(id).counters_of(PlusOne), 3);
    s.cast("Test Ridge Flare")
        .target_player(A)
        .pass_all()
        .pass_all();
    assert_eq!(s.st.object(id).counters_of(PlusOne), 6);
    assert_eq!(s.st.player(A).life, 40);
}
#[test]
fn shields_for_simultaneous_sources_are_remembered_across_another_players_choice() {
    let mut sc = scene();
    let ids = [A, B].map(|p| {
        sc.card(p, Battlefield, "Test Ridge Bird");
        sc.card(p, Battlefield, "Test Ridge Guard")
    });
    let mut s = Script::new(sc.build());
    for p in [A, B] {
        s.cast("Test Ridge Shelter").target_player(p).pass_all();
    }
    s.cast("Test Ridge Wind").pass_all();
    assert!(matches!(
        s.kind(),
        ChoiceKind::PreventDamage {
            shield: Some(_),
            ..
        }
    ));
    let first = s.who();
    s.respond(Response::Allocate(vec![1, 0]));
    assert!(matches!(
        s.kind(),
        ChoiceKind::PreventDamage {
            shield: Some(_),
            ..
        }
    ));
    assert_ne!(s.who(), first);
    assert!(player_view(&s.st, first).decision.is_none());
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    let mark = s.events.len();
    for g in [&mut s, &mut saved] {
        g.respond(Response::Allocate(vec![0, 1]));
        for p in [A, B] {
            assert_eq!(g.st.player(p).life, 39);
        }
        assert_eq!(g.st.stack.len(), 2);
        g.pass_all();
        assert_eq!(g.st.object(ids[1]).counters_of(PlusOne), 1);
        assert_eq!(g.st.object(ids[0]).counters_of(PlusOne), 0);
        g.pass_all();
        assert_eq!(g.st.object(ids[0]).counters_of(PlusOne), 1);
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
    assert_eq!(&s.events[mark..], saved.events);
}
#[test]
fn damage_prevented_to_another_player_or_a_permanent_is_ignored() {
    for target in [Some(A), Some(B), None] {
        let mut sc = scene();
        let id = sc.card(A, Battlefield, "Test Ridge Guard");
        let mut s = Script::new(sc.build());
        for name in ["Test Ridge Shelter", "Test Ridge Flare"] {
            s.cast(name);
            if let Some(p) = target {
                s.target_player(p);
            } else {
                s.target_object(id);
            }
            s.pass_all();
        }
        assert_eq!(s.st.stack.len(), usize::from(target == Some(A)));
        if target == Some(A) {
            s.pass_all();
            assert_eq!(s.st.player(A).life, 38);
        }
        assert_eq!(
            s.st.object(id).counters_of(PlusOne),
            u32::from(target == Some(A))
        );
    }
}
#[test]
fn reject_other_targets_and_unimplemented_filters() {
    for bad in [
        GUARD.replace(
            "DamagePreventedOnce | ValidTarget$ You",
            "DamagePreventedOnce | ValidTarget$ Opponent",
        ),
        GUARD.replace(
            "DamagePreventedOnce",
            "DamagePreventedOnce | CombatDamage$ True",
        ),
        GUARD.replace(
            "DamagePreventedOnce",
            "DamagePreventedOnce | DamageAmount$ GE3",
        ),
        GUARD.replace(
            "DamagePreventedOnce",
            "DamagePreventedOnce | ValidSource$ Creature",
        ),
        GUARD.replace("TriggerCount$DamageAmount", "TriggerCount$LifeAmount"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
