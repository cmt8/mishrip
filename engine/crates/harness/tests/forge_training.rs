//! D-1252. CR 702.149. Invented printed, granted and token instances.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, Response, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const STUDENT: &str =
    "Name:Test Academy Pupil\nManaCost:1\nTypes:Creature Fox\nPT:2/2\nK:Training\nOracle:Training";
const COACH: &str = "Name:Test Academy Coach\nManaCost:2\nTypes:Creature Bear\nPT:3/4\nOracle:";
const GRANT: &str = "Name:Test Academy Book\nManaCost:1\nTypes:Artifact\nS:Mode$ Continuous | Affected$ Fox.YouCtrl | AddKeyword$ Training | Description$ Text.\nOracle:Text.";
const HELP: &str = "Name:Test Hard Study\nManaCost:0\nTypes:Instant\nA:SP$ Pump | ValidTgts$ Creature | NumAtt$ +4 | NumDef$ +1\nOracle:Text.";
const REMOVE: &str = "Name:Test Study Break\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature\nOracle:Text.";
const ARMY: &str = "Name:Test Academy Roster\nManaCost:0\nTypes:Sorcery\nA:SP$ Token | TokenScript$ test_speedy_student\nOracle:Text.";
const TOKEN: (&str, &str) = (
    "test_speedy_student",
    "Name:Test Speedy Student\nManaCost:no cost\nColors:white\nTypes:Creature Fox\nPT:1/1\nK:Haste\nK:Training\nOracle:Text.",
);
const PUPIL: &str = "Test Academy Pupil";
const BEAR: &str = "Test Academy Coach";
fn scene(pupil: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[pupil, COACH, GRANT, HELP, REMOVE, ARMY], &[TOKEN]),
        1252,
    );
    sc.turn(A, Step::BeginningOfCombat);
    for p in [A, B, C] {
        sc.library(p, "Forest", 7);
    }
    sc.cards(B, Hand, &["Test Hard Study", "Test Study Break"]);
    sc
}
fn attack(s: &mut Script, attacker: ObjectId, defender: PlayerId) {
    s.pick("attack", |_, o| {
        *o == OptionDesc::Attack { attacker, defender }
    });
}

#[test]
fn cr_702_149a_many_larger_attackers_one_trigger_and_no_intervening_condition() {
    for leave in [false, true] {
        let mut sc = scene(STUDENT);
        let id = sc.card(A, Battlefield, PUPIL);
        let bear = sc.card(A, Battlefield, BEAR);
        let second = (!leave).then(|| sc.card(A, Battlefield, BEAR));
        let mut s = Script::new(sc.build());
        let text = rules_text(s.st.card_def(id)).join(" ");
        assert!(
            text.contains("at least one other creature with greater power")
                && text.contains("+1/+1 counter"),
            "{text}"
        );
        s.pass_all();
        attack(&mut s, id, B);
        attack(&mut s, bear, C);
        if let Some(second) = second {
            attack(&mut s, second, C);
        }
        assert_eq!(s.st.stack.len(), 1);
        s.pass();
        if leave {
            s.cast("Test Study Break").target_object(bear);
        } else {
            s.cast("Test Hard Study").target_object(id);
        }
        s.pass_all();
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        let mark = s.events.len();
        for g in [&mut s, &mut saved] {
            g.pass_all();
            assert_eq!(g.st.object(id).counters_of(CounterKind::PlusOne), 1);
        }
        assert_eq!(saved.st.state_hash(), s.st.state_hash());
        assert_eq!(saved.events, &s.events[mark..]);
    }
}

#[test]
fn cr_508_3a_neither_an_equal_attacker_nor_an_uncommitted_larger_creature_qualifies() {
    let mut sc = scene(STUDENT);
    let pupil = sc.card(A, Battlefield, PUPIL);
    let peer = sc.card(A, Battlefield, PUPIL);
    sc.card(A, Battlefield, BEAR);
    let mut s = Script::new(sc.build());
    s.pass_all();
    attack(&mut s, pupil, B);
    attack(&mut s, peer, B);
    s.respond(Response::Pick(vec![]));
    assert!(s.st.stack.is_empty());
}

#[test]
fn cr_702_149b_each_instance_on_a_token_triggers_once() {
    let mut sc = scene(STUDENT);
    sc.turn(A, Step::PrecombatMain);
    let bear = sc.card(A, Battlefield, BEAR);
    sc.card(A, Battlefield, "Test Academy Book");
    sc.card(A, Hand, "Test Academy Roster");
    let mut s = Script::new(sc.build());
    s.cast("Test Academy Roster")
        .pass_all()
        .pass_all()
        .pass_all();
    let token = s.find(A, Battlefield, "Test Speedy Student").unwrap();
    attack(&mut s, bear, B);
    attack(&mut s, token, C);
    assert_eq!(s.kind(), ChoiceKind::OrderTriggers);
    s.respond(Response::Order(vec![1, 0])).pass_all().pass_all();
    assert_eq!(s.st.object(token).counters_of(CounterKind::PlusOne), 2);
    assert_eq!(s.st.object(bear).counters_of(CounterKind::PlusOne), 0);
    assert!(!forge_test_blockers(&STUDENT.replace("K:Training", "K:Training:3")).is_empty());
    assert!(!forge_test_blockers(&STUDENT.replace("K:Training","T:Mode$ Trains | ValidCard$ Card.Self | Execute$ Gain\nSVar:Gain:DB$ GainLife | LifeAmount$ 1")).is_empty());
}
