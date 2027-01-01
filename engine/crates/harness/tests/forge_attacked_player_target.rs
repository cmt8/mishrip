//! D-850. Public targeting decisions for attacks on different players.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, Response, stack::Target,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const NAME: &str = "Test Harbor Bell";
const BELL: &str = "Name:Test Harbor Bell\nManaCost:3\nTypes:Artifact\n\
T:Mode$ AttackersDeclaredOneTarget | ValidAttackers$ Creature.YouCtrl | AttackedTarget$ Player | Execute$ Slow | TriggerZones$ Battlefield | TriggerDescription$ Text.\n\
SVar:Slow:DB$ Tap | ValidTgts$ Creature | TargetsWithDefinedController$ TriggeredAttackedTarget | SubAbility$ Provoke\n\
SVar:Provoke:DB$ Goad | Defined$ Targeted\n\
T:Mode$ AttackersDeclaredOneTarget | AttackingPlayer$ Player.Opponent | AttackedTarget$ Opponent | Execute$ Read | TriggerZones$ Battlefield | TriggerDescription$ Text.\n\
SVar:Read:DB$ Draw | Defined$ TriggeredAttackingPlayer & You | SubAbility$ Tax\n\
SVar:Tax:DB$ LoseLife | Defined$ TriggeredAttackingPlayer & You | LifeAmount$ 2\nOracle:Text.";
const RAT: &str = "Name:Test Harbor Rat\nManaCost:2\nTypes:Creature Rat\nPT:2/2\nOracle:";
const FOX: &str = "Name:Test Harbor Fox\nManaCost:2\nTypes:Creature Fox\nPT:2/1\nOracle:";
const TAKE: &str = "Name:Test Harbor Raid\nManaCost:0\nTypes:Instant\nA:SP$ GainControl | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
fn scene(card: &str, owner: PlayerId) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[card, RAT, FOX, TAKE], &[]),
        850,
    );
    sc.turn(A, Step::BeginningOfCombat);
    for p in [A, B, C] {
        sc.library(p, "Forest", 8);
    }
    sc.card(owner, Battlefield, NAME);
    sc
}
fn attack(mut sc: Scenario, defenders: &[PlayerId]) -> Script {
    let attackers: Vec<_> = defenders
        .iter()
        .enumerate()
        .map(|(i, _)| {
            sc.card(
                A,
                Battlefield,
                if i == 0 {
                    "Test Harbor Rat"
                } else {
                    "Test Harbor Fox"
                },
            )
        })
        .collect();
    let mut s = Script::new(sc.build());
    s.pass_all();
    for (attacker, &defender) in attackers.into_iter().zip(defenders) {
        s.pick("declare", |_, o| {
            *o == OptionDesc::Attack { attacker, defender }
        });
    }
    if s.kind() == ChoiceKind::OrderTriggers {
        s.respond(Response::Order(vec![1, 0]));
    }
    s
}
fn target(id: ObjectId) -> OptionDesc {
    OptionDesc::Target {
        target: Target::Object(id),
    }
}
#[test]
fn distinct_defenders_each_provide_their_own_creatures() {
    let mut sc = scene(BELL, A);
    let b = sc.card(B, Battlefield, "Test Harbor Rat");
    let c = sc.card(C, Battlefield, "Test Harbor Fox");
    sc.tapped(c);
    let mut s = attack(sc, &[B, B, C]);
    let text = rules_text(s.st.card_def(s.find(A, Battlefield, NAME).unwrap())).join(" ");
    assert!(
        text.contains("target creature that player controls")
            && (text.contains("the attacking player") || text.contains("that attacking player")),
        "{text}"
    );
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    let mark = s.events.len();
    for g in [&mut s, &mut saved] {
        let first = if g.options() == [target(b)] { b } else { c };
        let second = if first == b { c } else { b };
        assert_eq!(g.options(), [target(first)]);
        g.target_object(first);
        assert_eq!(g.options(), [target(second)]);
        g.target_object(second);
        assert_eq!(g.st.stack.len(), 2);
        g.pass_all().pass_all();
        for id in [b, c] {
            assert!(g.st.object(id).tapped && g.st.object(id).goaded.contains(&A));
        }
    }
    assert_eq!(&s.events[mark..], saved.events.as_slice());
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
#[test]
fn control_change_makes_the_target_illegal_and_absent_creatures_cannot_be_substituted() {
    for eligible in [true, false] {
        let mut sc = scene(BELL, A);
        sc.card(A, Hand, "Test Harbor Raid");
        let rat = sc.card(if eligible { B } else { C }, Battlefield, "Test Harbor Rat");
        let mut s = attack(sc, &[B]);
        if eligible {
            s.target_object(rat)
                .cast("Test Harbor Raid")
                .target_object(rat)
                .pass_all()
                .pass_all();
            assert_eq!(s.count(|e| matches!(e, Event::Fizzled { .. })), 1);
        }
        assert!(s.st.stack.is_empty());
        assert!(!s.st.object(rat).tapped && s.st.object(rat).goaded.is_empty());
    }
}
#[test]
fn opponent_attacks_another_opponent_both_affected_players_draw_before_losing_life() {
    for defender in [B, C] {
        let mut s = attack(scene(BELL, C), &[defender, defender]);
        if defender == C {
            assert!(s.st.stack.is_empty());
            continue;
        }
        assert_eq!(s.st.stack.len(), 1);
        let before = s.events.len();
        s.pass_all();
        let order: Vec<_> = s.events[before..]
            .iter()
            .filter_map(|event| match event {
                Event::Drew { player, .. } => Some((true, *player)),
                Event::LifeChanged { player, .. } => Some((false, *player)),
                _ => None,
            })
            .collect();
        assert_eq!(order, [(true, A), (true, C), (false, A), (false, C)]);
        for p in [A, B, C] {
            assert_eq!(s.st.player(p).life, if p == B { 40 } else { 38 });
        }
    }
}
#[test]
fn attack_with_a_subtype_groups_only_the_matching_attackers() {
    let card = BELL
        .replace("Creature.YouCtrl", "Rat.YouCtrl")
        .replace("AttackedTarget$ Player", "AttackedTarget$ Opponent")
        .replace("Tap | ValidTgts", "Goad | ValidTgts")
        .replace(
            " | SubAbility$ Provoke\nSVar:Provoke:DB$ Goad | Defined$ Targeted",
            "",
        );
    let mut sc = scene(&card, A);
    let b = sc.card(B, Battlefield, "Test Harbor Rat");
    sc.card(C, Battlefield, "Test Harbor Rat");
    let mut s = attack(sc, &[B, C]);
    assert_eq!(s.options(), [target(b)]);
    s.target_object(b).pass_all();
    assert!(s.st.stack.is_empty());
    assert!(s.st.object(b).goaded.contains(&A));
    assert!(!s.st.object(b).tapped);
}
#[test]
fn incompatible_groups_and_extra_filters_are_rejected() {
    for bad in [
        BELL.replace("TriggeredAttackedTarget", "TriggeredAttackingPlayer"),
        BELL.replace("ValidTgts$ Creature", "ValidTgts$ Creature.YouCtrl"),
        BELL.replace("Player.Opponent", "Player"),
        BELL.replace(
            "TriggeredAttackingPlayer & You",
            "TriggeredAttackedTarget & You",
        ),
        BELL.replace(
            "TargetsWithDefinedController$",
            "TargetMax$ 2 | TargetsWithDefinedController$",
        ),
        BELL.replace("Creature.YouCtrl", "Dragon.OppCtrl"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
