//! D-1132. See docs/rules-notes/d1132-combat-recipient-groups.md.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, Response, stack::Target,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const NAME: &str = "Test Battle Song";
const GOAD: &str = "Name:Test Battle Song\nManaCost:2\nTypes:Enchantment\n\
T:Mode$ DamageDoneOnce | CombatDamage$ True | ValidSource$ Creature.Fox+YouCtrl | ValidTarget$ Player | TriggerZones$ Battlefield | Execute$ Provoke | TriggerDescription$ Text.\n\
SVar:Provoke:DB$ Goad | ValidTgts$ Creature | TargetsWithDefinedController$ TriggeredTarget\nOracle:Whenever one or more Foxes you control deal combat damage to a player, goad target creature that player controls.";
const CHEER: &str = "Name:Test Battle Song\nManaCost:3\nTypes:Enchantment\n\
T:Mode$ DamageDoneOnce | CombatDamage$ True | ValidSource$ Creature.YouCtrl+HasCounters | TriggerZones$ Battlefield | ValidTarget$ Player | ResolvedLimit$ 1 | OptionalDecider$ You | Execute$ Cheer | TriggerDescription$ Text.\n\
SVar:Cheer:DB$ Draw | SubAbility$ Grow\nSVar:Grow:DB$ Proliferate\nOracle:Whenever one or more creatures you control with counters on them deal combat damage to a player, you may draw a card and proliferate. Do this only once each turn.";
const FOX: &str = "Name:Test Fox\nManaCost:1\nTypes:Creature Fox\nPT:1/1\nOracle:";
const MOVE: &str = "Name:Test Hijack\nManaCost:0\nTypes:Instant\nA:SP$ GainControl | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Gain control of target creature.";
fn game(watch: &str, defenders: &[PlayerId], marked: bool) -> (Script, ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[watch, FOX, MOVE], &[]),
        1132,
    );
    sc.turn(A, Step::BeginningOfCombat);
    for p in [A, B, C] {
        sc.library(p, "Forest", 8);
    }
    sc.card(A, Battlefield, NAME);
    sc.card(A, Hand, "Test Hijack");
    let victim = sc.card(B, Battlefield, "Test Fox");
    sc.card(C, Battlefield, "Test Fox");
    let attackers: Vec<_> = defenders
        .iter()
        .map(|_| {
            let id = sc.card(A, Battlefield, "Test Fox");
            if marked {
                sc.counters(id, CounterKind::PlusOne, 1);
            }
            id
        })
        .collect();
    let mut g = Script::new(sc.build());
    g.pass_all();
    for (id, &defender) in attackers.into_iter().zip(defenders) {
        g.pick("attack", |_, o| {
            *o == OptionDesc::Attack {
                attacker: id,
                defender,
            }
        });
    }
    g.pass_all();
    while g.kind() == ChoiceKind::DeclareBlockers {
        g.respond(Response::Pick(vec![]));
    }
    g.pass_all();
    if g.kind() == ChoiceKind::OrderTriggers {
        g.respond(Response::Order((0..g.options().len()).collect()));
    }
    (g, victim)
}
#[test]
fn one_target_for_two_attackers_and_control_is_rechecked() {
    let (mut g, victim) = game(GOAD, &[B, B], false);
    assert_eq!(g.count(|e| matches!(e, Event::Triggered { .. })), 1);
    assert_eq!(
        g.options(),
        [OptionDesc::Target {
            target: Target::Object(victim)
        }]
    );
    let text = rules_text(g.st.card_def(g.find(A, Battlefield, NAME).unwrap())).join(" ");
    assert!(
        text.contains("one or more") && text.contains("target creature that player controls"),
        "{text}"
    );
    let mut stolen = Script::new(load_json(&save_json(&g.st)).unwrap());
    g.target_object(victim).pass_all();
    assert!(g.st.object(victim).goaded.contains(&A));
    stolen
        .target_object(victim)
        .cast("Test Hijack")
        .target_object(victim)
        .pass_all()
        .pass_all();
    assert!(!stolen.st.object(victim).goaded.contains(&A));
}
#[test]
fn two_players_make_two_offers_but_only_one_draw_and_proliferation() {
    for decline in [false, true] {
        let (mut g, _) = game(CHEER, &[B, B, C], true);
        assert_eq!(g.st.stack.len(), 2);
        let text = rules_text(g.st.card_def(g.find(A, Battlefield, NAME).unwrap())).join(" ");
        assert!(
            text.contains("proliferate") && text.contains("only once each turn"),
            "{text}"
        );
        g.pass_all();
        if decline {
            g.pick("decline", |_, o| *o == OptionDesc::Decline);
            assert!(g.st.actions_taken_this_turn.is_empty());
            g.pass_all();
        }
        g.pick("accept", |_, o| *o == OptionDesc::Accept);
        assert_eq!(g.kind(), ChoiceKind::Proliferate);
        assert_eq!(g.st.zones.hands[0].len(), 2);
        assert_eq!(g.st.actions_taken_this_turn.len(), 1);
        let mut saved = Script::new(load_json(&save_json(&g.st)).unwrap());
        let n = g.events.len();
        for s in [&mut g, &mut saved] {
            s.respond(Response::Pick(vec![]));
            if !decline {
                s.pass_all();
            }
            assert_eq!(s.kind(), ChoiceKind::Priority);
            assert!(s.st.stack.is_empty());
            assert_eq!(s.st.zones.hands[0].len(), 2);
        }
        assert_eq!(g.st.state_hash(), saved.st.state_hash());
        assert_eq!(&g.events[n..], saved.events);
    }
}
#[test]
fn unmarked_attackers_and_unsupported_controls() {
    let (g, _) = game(CHEER, &[B, C], false);
    assert!(g.st.stack.is_empty());
    for bad in [
        GOAD.replace("DamageDoneOnce", "DamageDealtOnce"),
        GOAD.replace("True", "False"),
        GOAD.replace("TriggeredTarget", "TriggeredSource"),
        CHEER.replace("ResolvedLimit$ 1", "ResolvedLimit$ 2"),
        CHEER.replace("DB$ Proliferate", "DB$ GainLife | LifeAmount$ 1"),
        CHEER.replace("ValidTarget$ Player", "ValidTarget$ Creature"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
