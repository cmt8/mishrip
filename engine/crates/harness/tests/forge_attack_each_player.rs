//! D-616. See docs/rules-notes/d616-attack-each-player.md.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, Response, player_view,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const NAME: &str = "Test Line Keeper";
const WATCH: &str = "Name:Test Line Keeper\nManaCost:3\nTypes:Artifact\n\
 T:Mode$ AttackersDeclaredOneTarget | ValidAttackers$ Creature.YouCtrl | AttackedTarget$ Player | TriggerZones$ Battlefield | Execute$ Mark | TriggerDescription$ Text.\n\
 SVar:Mark:DB$ PutCounter | Defined$ Self | CounterType$ CHARGE | CounterNum$ 1\n\
 Oracle:Whenever you attack a player, put a charge counter on Test Line Keeper.";
const ECHO: &str = "Name:Test Line Echo\nManaCost:3\nTypes:Enchantment\nS:Mode$ Panharmonicon | ValidMode$ Attacks,AttackersDeclared,AttackersDeclaredOneTarget | ValidCard$ Permanent.YouCtrl | ValidCause$ Fox | Description$ Text.\nOracle:Text.";
const FOX: &str = "Name:Test Brave Fox\nManaCost:1\nTypes:Creature Fox\nPT:1/1\nOracle:";
const BEAR: &str = "Name:Test Brave Bear\nManaCost:1\nTypes:Creature Bear\nPT:2/2\nOracle:";
const PW: &str = "Name:Test Line Captain\nManaCost:3 W\nTypes:Legendary Planeswalker Ajani\nLoyalty:4\n\
 A:AB$ GainLife | Cost$ AddCounter<1/LOYALTY> | Planeswalker$ True | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";
fn attack(watch: &str, defenders: &[Option<PlayerId>], echo: bool) -> (Script, ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[watch, ECHO, FOX, BEAR, PW], &[]),
        616,
    );
    sc.turn(A, Step::BeginningOfCombat);
    for p in [A, B, C] {
        sc.library(p, "Forest", 12);
    }
    let id = sc.card(A, Battlefield, NAME);
    sc.card(C, Battlefield, NAME);
    if echo {
        sc.card(A, Battlefield, "Test Line Echo");
    }
    let walker = sc.card(B, Battlefield, "Test Line Captain");
    sc.counters(walker, CounterKind::LOYALTY, 4);
    let attackers: Vec<_> = (0..defenders.len())
        .map(|i| {
            sc.card(
                A,
                Battlefield,
                if i == 0 {
                    "Test Brave Fox"
                } else {
                    "Test Brave Bear"
                },
            )
        })
        .collect();
    let mut s = Script::new(sc.build());
    s.pass_all();
    for (attacker, defender) in attackers.into_iter().zip(defenders) {
        s.pick("declare", |_, o| {
            *o == match defender {
                Some(p) => OptionDesc::Attack {
                    attacker,
                    defender: *p,
                },
                None => OptionDesc::AttackPlaneswalker {
                    attacker,
                    planeswalker: walker,
                },
            }
        });
    }
    assert!(s.st.pending_triggers.is_empty());
    if s.kind() == ChoiceKind::OrderTriggers {
        assert_eq!(s.who(), A);
        assert!(player_view(&s.st, C).decision.is_none());
        s.respond(Response::Order((0..s.options().len()).collect()));
    }
    assert!(s.st.stack.iter().all(|so| so.controller == A));
    (s, id)
}
#[test]
fn each_attacked_player_counts_once_and_the_planeswalker_does_not_count() {
    for (defenders, n) in [
        (vec![None], 0),
        (vec![Some(B), Some(B)], 1),
        (vec![Some(C), None], 1),
        (vec![Some(B), Some(B), Some(C), None], 2),
    ] {
        let (mut s, id) = attack(WATCH, &defenders, false);
        assert!(
            rules_text(s.st.card_def(id))
                .join(" ")
                .contains("Whenever you attack a player,")
        );
        assert_eq!(s.st.stack.len(), n);
        assert_eq!(
            s.count(|e| matches!(e,Event::Triggered{source,..}if *source==id)),
            n
        );
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        let start = s.events.len();
        for g in [&mut s, &mut saved] {
            for _ in 0..n {
                g.pass_all();
            }
            assert_eq!(g.st.object(id).counters_of(CounterKind::CHARGE), n as u32);
        }
        assert_eq!(&s.events[start..], saved.events);
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
    }
}
#[test]
fn thresholds_apply_to_each_group_separately() {
    let two = WATCH.replace(
        "AttackedTarget$ Player",
        "AttackedTarget$ Player | AttackingPlayer$ You | ValidAttackersAmount$ GE2",
    );
    for (defenders, n) in [
        (vec![Some(B), Some(C)], 0),
        (vec![Some(B), Some(B), Some(C)], 1),
        (vec![Some(C), Some(B), Some(B), Some(C)], 2),
    ] {
        let (s, id) = attack(&two, &defenders, false);
        assert_eq!(s.st.stack.len(), n);
        let text = rules_text(s.st.card_def(id)).join(" ");
        assert!(
            text.contains("two or more creatures you control attack a player"),
            "{text}"
        );
    }
}
#[test]
fn count_and_double_only_for_the_group_that_contains_a_matching_creature() {
    let without_fox = WATCH.replace("Creature.YouCtrl", "Creature.YouCtrl+!Fox");
    let (s, id) = attack(&without_fox, &[Some(B), Some(C)], true);
    assert_eq!(s.st.stack.len(), 1);
    let text = rules_text(s.st.card_def(id)).join(" ");
    assert!(
        text.contains("one or more non-Fox creatures you control attack a player"),
        "{text}"
    );
    let (s, _) = attack(WATCH, &[Some(B), Some(C)], true);
    assert_eq!(s.st.stack.len(), 3);
}
#[test]
fn keep_other_attack_shapes_blocked() {
    for bad in [
        WATCH.replace("Creature.YouCtrl", "Creature.OppCtrl"),
        WATCH.replace(
            "AttackedTarget$ Player",
            "AttackedTarget$ Player,Planeswalker",
        ),
        WATCH.replace(
            "AttackedTarget$ Player",
            "AttackedTarget$ Player | ValidAttackersAmount$ EQ1",
        ),
        WATCH.replace(
            "AttackedTarget$ Player",
            "AttackedTarget$ Player | AttackingPlayer$ Opponent",
        ),
        WATCH.replace("Defined$ Self", "Defined$ TriggeredAttackers"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
