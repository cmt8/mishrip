//! D-744. See docs/rules-notes/d744-melee.md.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, Response, layers::chars, player_view,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const BIRD: &str =
    "Name:Test Crag Bird\nManaCost:1\nTypes:Creature Bird\nPT:2/3\nK:Melee\nOracle:Melee";
const FOX: &str = "Name:Test Crag Fox\nManaCost:1\nTypes:Creature Fox\nPT:1/1\nOracle:";
const LORD: &str = "Name:Test Crag King\nManaCost:3\nTypes:Legendary Creature Fox\nPT:2/4\nS:Mode$ Continuous | Affected$ Creature.Other+YouCtrl | IsPresent$ Card.IsCommander+YouOwn+YouCtrl | AddKeyword$ Melee | Description$ Text.\nOracle:As long as you control your commander, other creatures you control have melee.";
const PW: &str = "Name:Test Crag Hero\nManaCost:2\nTypes:Legendary Planeswalker Ajani\nLoyalty:3\nA:AB$ GainLife | Cost$ AddCounter<1/LOYALTY> | Planeswalker$ True | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";
const KILL: &str = "Name:Test Crag Bolt\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Destroy target creature.";
fn setup() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[BIRD, FOX, LORD, PW, KILL], &[]),
        744,
    );
    sc.turn(A, Step::BeginningOfCombat);
    for p in [A, B, C] {
        sc.library(p, "Forest", 9);
    }
    sc.card(A, Hand, "Test Crag Bolt");
    sc
}
#[test]
fn count_directly_attacked_players_once_even_when_an_attacking_creature_leaves() {
    for defender in [B, C] {
        let mut sc = setup();
        let bird = sc.card(A, Battlefield, "Test Crag Bird");
        let left = sc.card(A, Battlefield, "Test Crag Fox");
        let right = sc.card(A, Battlefield, "Test Crag Fox");
        let lord = sc.card(A, Battlefield, "Test Crag King");
        let walker = sc.card(B, Battlefield, "Test Crag Hero");
        sc.counters(walker, CounterKind::LOYALTY, 3);
        let mut s = Script::new(sc.build());
        let text = rules_text(s.st.card_def(bird)).join(" ");
        assert!(
            text.contains("each opponent you attacked this combat"),
            "{text}"
        );
        s.pass_all();
        for option in [
            OptionDesc::AttackPlaneswalker {
                attacker: bird,
                planeswalker: walker,
            },
            OptionDesc::Attack {
                attacker: left,
                defender: C,
            },
            OptionDesc::Attack {
                attacker: right,
                defender,
            },
        ] {
            s.pick("combat", |_, o| *o == option);
        }
        assert!(
            s.options()
                .iter()
                .any(|o| matches!(o,OptionDesc::Attack{attacker,..} if *attacker==lord))
        );
        s.respond(Response::Pick(vec![]));
        assert_eq!(s.st.stack.len(), 1);
        s.cast("Test Crag Bolt").target_object(right).pass_all();
        let cut = s.events.len();
        let mut copy = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut copy] {
            g.pass_all();
            let add = if defender == B { 2 } else { 1 };
            assert_eq!(chars(&g.st, bird).power, Some(2 + add));
            assert_eq!(chars(&g.st, bird).toughness, Some(3 + add));
            assert_eq!(chars(&g.st, left).power, Some(1));
        }
        assert_eq!(s.st.state_hash(), copy.st.state_hash());
        assert_eq!(&s.events[cut..], copy.events);
        assert_eq!(player_view(&s.st, A), player_view(&copy.st, A));
    }
}
#[test]
fn granted_instance_is_independent_and_a_planeswalker_alone_yields_zero() {
    for direct in [false, true] {
        let mut sc = setup();
        let bird = sc.card(A, Battlefield, "Test Crag Bird");
        sc.commander(A, Battlefield, "Test Crag King");
        let walker = sc.card(B, Battlefield, "Test Crag Hero");
        sc.counters(walker, CounterKind::LOYALTY, 3);
        let mut s = Script::new(sc.build());
        let option = if direct {
            OptionDesc::Attack {
                attacker: bird,
                defender: B,
            }
        } else {
            OptionDesc::AttackPlaneswalker {
                attacker: bird,
                planeswalker: walker,
            }
        };
        s.pass_all().pick("combat", |_, o| *o == option);
        s.respond(Response::Pick(vec![]));
        if s.kind() == ChoiceKind::OrderTriggers {
            s.respond(Response::Order(vec![0, 1]));
        }
        assert_eq!(s.st.stack.len(), 2);
        for n in [1, 2] {
            s.pass_all();
            assert_eq!(
                chars(&s.st, bird).power,
                Some(if direct { 2 + n } else { 2 })
            );
        }
    }
}
#[test]
fn parameterized_keyword_is_not_melee() {
    assert!(!forge_test_blockers(&BIRD.replace("K:Melee", "K:Melee:2")).is_empty());
}
