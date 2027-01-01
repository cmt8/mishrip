//! D-1508. See docs/rules-notes/d1508-damaged-player-reflexive.md.
use card_model::{CounterKind as K, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, Response, stack::Target,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const SCOUT:&str="Name:Test Reed Scout
ManaCost:0
Types:Creature Bird
PT:2/3
K:Flying
T:Mode$ DamageDone | ValidSource$ Card.Self | ValidTarget$ Player | CombatDamage$ True | Execute$ Pay | TriggerDescription$ Text.
SVar:Pay:AB$ ImmediateTrigger | Cost$ RemoveAnyCounter<1/Any/NICKNAME> | Execute$ Break | TriggerDescription$ Text.
SVar:Break:DB$ Destroy | ValidTgts$ Artifact.ControlledBy Spawner>TriggeredTarget,Enchantment.ControlledBy Spawner>TriggeredTarget
Oracle:Whenever this creature deals combat damage to a player, you may remove a counter from it. When you do, destroy target artifact or enchantment that player controls.";
const ROCK: &str = "Name:Test Reed Pillar\nManaCost:0\nTypes:Artifact\nOracle:";
const VEIL: &str = "Name:Test Reed Veil\nManaCost:0\nTypes:Enchantment\nOracle:";
const KILL: &str = "Name:Test Reed Fall\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const TAKE: &str = "Name:Test Reed Prize\nManaCost:0\nTypes:Instant\nA:SP$ GainControl | ValidTgts$ Artifact | SpellDescription$ Text.\nOracle:Text.";
fn hit(counters: &[K], has_targets: bool) -> (Script, ObjectId, Vec<ObjectId>) {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[SCOUT, ROCK, VEIL, KILL, TAKE], &[]),
        1508,
    );
    sc.turn(A, Step::BeginningOfCombat);
    let attacker = sc.card(A, Battlefield, "Test Reed Scout");
    for &k in counters {
        sc.counters(attacker, k, 1);
    }
    for p in [A, B, C] {
        sc.library(p, "Island", 8);
        if p != C {
            let rock = sc.card(p, Battlefield, "Test Reed Pillar");
            sc.counters(rock, K::CHARGE, 2);
        }
    }
    sc.cards(A, Hand, &["Test Reed Fall", "Test Reed Prize"]);
    let targets = if has_targets {
        sc.cards(C, Battlefield, &["Test Reed Veil", "Test Reed Pillar"])
    } else {
        vec![]
    };
    let mut s = Script::new(sc.build());
    s.pass_all().pick("attack", |_, o| {
        *o == OptionDesc::Attack {
            attacker,
            defender: C,
        }
    });
    if s.kind() == ChoiceKind::DeclareAttackers {
        s.respond(Response::Pick(vec![]));
    }
    s.pass_all().pass_all();
    assert_eq!(s.st.player(C).life, 38);
    assert_eq!(s.st.stack.len(), 1);
    assert_eq!(s.kind(), ChoiceKind::Priority);
    (s, attacker, targets)
}
fn accept(s: &mut Script) {
    s.pass_all();
    assert_eq!(s.kind(), ChoiceKind::PayUnlessCost);
    s.pick("pay", |_, o| {
        matches!(o, OptionDesc::Accept | OptionDesc::PayCost { .. })
    });
}
#[test]
fn only_the_damaged_players_permanents_after_payment_and_resume() {
    let (mut s, id, targets) = hit(
        &[
            K::CHARGE,
            K::of_keyword(card_model::Keyword::Trample).unwrap(),
        ],
        true,
    );
    let text = rules_text(s.st.card_def(id)).join(" ");
    assert!(
        text.contains("target artifact or enchantment that player controls"),
        "{text}"
    );
    accept(&mut s);
    assert_eq!(s.kind(), ChoiceKind::RemoveCounters);
    assert_eq!(s.options().len(), 2);
    let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut replay] {
        let shares = g
            .options()
            .iter()
            .map(|o| {
                let OptionDesc::CounterShare {
                    from: Target::Object(card),
                    kind: Some(k),
                } = o
                else {
                    panic!("{o:?}")
                };
                assert_eq!(*card, id);
                u32::from(*k == K::CHARGE)
            })
            .collect();
        g.respond(Response::Allocate(shares));
        assert_eq!(
            g.st.object(id)
                .counters_of(K::of_keyword(card_model::Keyword::Trample).unwrap()),
            1
        );
        assert_eq!(g.st.object(id).counters_of(K::CHARGE), 0);
        assert_eq!(g.options().len(), 2);
        for &card in &targets {
            assert!(g.options().contains(&OptionDesc::Target {
                target: Target::Object(card)
            }));
        }
        g.target_object(targets[0]);
        g.cast("Test Reed Fall")
            .target_object(id)
            .pay()
            .pass_all()
            .pass_all();
        assert!(g.find(C, Graveyard, "Test Reed Veil").is_some());
        assert!(g.st.stack.is_empty());
    }
    assert_eq!(s.st.state_hash(), replay.st.state_hash());
}

#[test]
fn declining_or_losing_the_source_or_lacking_counters_keeps_the_second_trigger_off_the_stack() {
    for (have, kill) in [(true, true), (false, false), (true, false)] {
        let (mut s, id, _) = hit(if have { &[K::CHARGE] } else { &[] }, true);
        if kill {
            s.cast("Test Reed Fall").target_object(id).pay().pass_all();
        }
        s.pass_all();
        if have && !kill {
            s.pick("decline", |_, o| *o == OptionDesc::Decline);
            assert_eq!(s.st.object(id).counters_of(K::CHARGE), 1);
        }
        assert!(s.st.stack.is_empty());
        assert_eq!(s.kind(), ChoiceKind::Priority);
    }
}
#[test]
fn missing_or_later_illegal_targets_do_not_refund_payment() {
    for valid in [false, true] {
        let (mut s, id, targets) = hit(&[K::CHARGE], valid);
        accept(&mut s);
        if valid {
            s.target_object(targets[1])
                .cast("Test Reed Prize")
                .target_object(targets[1])
                .pay()
                .pass_all()
                .pass_all();
            assert!(s.find(C, Graveyard, "Test Reed Pillar").is_none());
            assert!(s.st.zones.battlefield.contains(&targets[1]));
            assert_eq!(engine_core::layers::chars(&s.st, targets[1]).controller, A);
        }
        assert_eq!(s.st.object(id).counters_of(K::CHARGE), 0);
        assert!(s.st.stack.is_empty());
        assert_eq!(s.kind(), ChoiceKind::Priority);
    }
}
#[test]
fn require_a_single_matching_player_in_the_damage_event() {
    for bad in [
        SCOUT.replace("CombatDamage$ True", "CombatDamage$ False"),
        SCOUT.replace("ValidTarget$ Player", "ValidTarget$ Creature"),
        SCOUT.replace("Spawner>TriggeredTarget", "Spawner>TriggeredSource"),
        SCOUT.replace("DB$ Destroy", "DB$ Destroy | TargetMax$ 2"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
