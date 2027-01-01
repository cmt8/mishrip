//! D-852. CR 702.91. Printed and granted battle cry.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, Response, layers::chars,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const LEADER: &str = "Name:Test Echo Knight\nManaCost:2 W\nTypes:Creature Knight\nPT:2/3\nK:Battle cry\nOracle:Battle cry";
const PATROL: &str = "Name:Test Echo Patrol\nManaCost:3 W\nTypes:Creature Knight\nPT:3/3\nK:Battle cry\n\
T:Mode$ Attacks | ValidCard$ Card.Self | Execute$ Call | TriggerDescription$ Text.\n\
SVar:Call:DB$ Token | TokenAmount$ 1 | TokenScript$ test_echo_dog | TokenOwner$ You | TokenTapped$ True | TokenAttacking$ True\nOracle:Battle cry";
const DOG: &str =
    "Name:Test Echo Dog\nManaCost:no cost\nTypes:Creature Dog\nColors:white\nPT:1/1\nOracle:";
const ALLY: &str = "Name:Test Echo Bird\nManaCost:1\nTypes:Creature Bird\nPT:1/2\nOracle:";
const WALKER: &str = "Name:Test Echo Hero\nManaCost:4\nTypes:Legendary Planeswalker Ajani\nLoyalty:3\nA:AB$ GainLife | Cost$ AddCounter<1/LOYALTY> | Planeswalker$ True | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";
const REMOVE: &str = "Name:Test Echo Cut\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const GRANT: &str = "Name:Test Echo Cheer\nManaCost:0\nTypes:Instant\nA:SP$ Pump | ValidTgts$ Creature | KW$ Battle cry | SpellDescription$ Text.\nOracle:Target creature gains battle cry until end of turn.";
const ANTHEM: &str = "Name:Test Echo Horn\nManaCost:2\nTypes:Enchantment\nS:Mode$ Continuous | Affected$ Creature.Knight+YouCtrl | AddKeyword$ Battle cry | Description$ Text.\nOracle:Knights you control have battle cry.";
fn scene(n: u8) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(n),
        forge_test_catalog(
            &[LEADER, PATROL, ALLY, WALKER, REMOVE, GRANT, ANTHEM],
            &[("test_echo_dog", DOG)],
        ),
        852,
    );
    for i in 0..n {
        sc.library(PlayerId(i), "Forest", 8);
    }
    sc.turn(A, Step::BeginningOfCombat);
    sc.cards(A, Hand, &["Test Echo Cut", "Test Echo Cheer"]);
    sc
}
fn attack(s: &mut Script, id: ObjectId, p: PlayerId) {
    s.pick("attack", |_, o| {
        *o == OptionDesc::Attack {
            attacker: id,
            defender: p,
        }
    });
}
fn pt(s: &Script, id: ObjectId, p: i32, t: i32) {
    let c = chars(&s.st, id);
    assert_eq!((c.power, c.toughness), (Some(p), Some(t)));
}
#[test]
fn timing_of_the_token_creation_determines_whether_it_gets_the_bonus() {
    let mut results = Vec::new();
    for order in [vec![0, 1], vec![1, 0]] {
        let mut sc = scene(2);
        let leader = sc.card(A, Battlefield, "Test Echo Patrol");
        let ally = sc.card(A, Battlefield, "Test Echo Bird");
        let mut s = Script::new(sc.build());
        let text = rules_text(s.st.card_def(leader)).join(" ");
        assert!(text.contains("Battle cry (Whenever this creature attacks, each other attacking creature gets +1/+0 until end of turn.)"),"{text}");
        s.pass_all();
        attack(&mut s, leader, B);
        attack(&mut s, ally, B);
        assert_eq!(s.kind(), ChoiceKind::OrderTriggers);
        s.respond(Response::Order(order));
        s.pass_all();
        let dog_first = s.find(A, Battlefield, "Test Echo Dog").is_some();
        results.push(dog_first);
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        let mark = s.events.len();
        for g in [&mut s, &mut saved] {
            g.pass_all();
            let dog = g.find(A, Battlefield, "Test Echo Dog").unwrap();
            pt(g, leader, 3, 3);
            pt(g, ally, 2, 2);
            pt(g, dog, 1 + i32::from(dog_first), 1);
            assert!(g.st.object(dog).tapped);
            assert!(g.st.stack.is_empty());
        }
        assert_eq!(&s.events[mark..], saved.events.as_slice());
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
    }
    assert_ne!(results[0], results[1]);
}
#[test]
fn source_removal_and_other_destinations_do_not_protect_other_attackers() {
    let mut sc = scene(3);
    let leader = sc.card(A, Battlefield, "Test Echo Knight");
    let ally = sc.card(A, Battlefield, "Test Echo Bird");
    let walker_attacker = sc.card(A, Battlefield, "Test Echo Bird");
    let stays = sc.card(A, Battlefield, "Test Echo Bird");
    let enemy = sc.card(B, Battlefield, "Test Echo Bird");
    let walker = sc.card(B, Battlefield, "Test Echo Hero");
    sc.counters(walker, CounterKind::LOYALTY, 3);
    let mut s = Script::new(sc.build());
    s.pass_all();
    attack(&mut s, leader, B);
    attack(&mut s, ally, C);
    s.pick("walker", |_, o| {
        *o == OptionDesc::AttackPlaneswalker {
            attacker: walker_attacker,
            planeswalker: walker,
        }
    });
    s.respond(Response::Pick(vec![]));
    s.cast("Test Echo Cut")
        .target_object(leader)
        .pass_all()
        .pass_all();
    pt(&s, ally, 2, 2);
    pt(&s, walker_attacker, 2, 2);
    pt(&s, stays, 1, 2);
    pt(&s, enemy, 1, 2);
}
#[test]
fn both_grants_trigger_separately_and_the_bonuses_expire() {
    let mut sc = scene(2);
    let leader = sc.card(A, Battlefield, "Test Echo Knight");
    sc.card(A, Battlefield, "Test Echo Horn");
    let ally = sc.card(A, Battlefield, "Test Echo Bird");
    let mut s = Script::new(sc.build());
    s.cast("Test Echo Cheer")
        .target_object(leader)
        .pass_all()
        .pass_all();
    attack(&mut s, leader, B);
    attack(&mut s, ally, B);
    assert_eq!(s.kind(), ChoiceKind::OrderTriggers);
    s.respond(Response::Order(vec![2, 1, 0]));
    for i in 1..=3 {
        s.pass_all();
        pt(&s, leader, 2, 3);
        pt(&s, ally, 1 + i, 2);
    }
    for _ in 0..50 {
        if s.st.turn.active == B {
            break;
        }
        if s.kind() == ChoiceKind::DeclareBlockers {
            s.respond(Response::Pick(vec![]));
        } else {
            s.pass_all();
        }
    }
    assert_eq!(s.st.turn.active, B);
    pt(&s, ally, 1, 2);
}
#[test]
fn no_attack_trigger_from_the_bearer_staying_home_or_an_invalid_parameter() {
    let mut sc = scene(2);
    sc.card(A, Battlefield, "Test Echo Knight");
    let ally = sc.card(A, Battlefield, "Test Echo Bird");
    let mut s = Script::new(sc.build());
    s.pass_all().respond(Response::Pick(vec![]));
    attack(&mut s, ally, B);
    assert!(s.st.stack.is_empty());
    pt(&s, ally, 1, 2);
    for card in [LEADER, GRANT, ANTHEM] {
        assert!(!forge_test_blockers(&card.replace("Battle cry", "Battle cry:2")).is_empty());
    }
}
