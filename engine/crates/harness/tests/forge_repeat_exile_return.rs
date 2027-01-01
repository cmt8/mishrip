//! D-1565. See docs/rules-notes/d1565-repeated-exile-return.md.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, Primitive, Response, layers::controller_of,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Tide Circles";
const WAVE: &str = "Name:Test Tide Circles\nManaCost:X X U\nTypes:Sorcery\n\
A:SP$ Repeat | MaxRepeat$ Times | RepeatSubAbility$ Away | SpellDescription$ Text.\n\
SVar:Away:DB$ ChangeZone | Origin$ Battlefield | Destination$ Exile | ChangeType$ Creature.YouCtrl | Hidden$ True | ChangeNum$ Group | RememberChanged$ True | SubAbility$ Back\n\
SVar:Back:DB$ ChangeZone | Defined$ Remembered | Origin$ Exile | Destination$ Battlefield | SubAbility$ Done\n\
SVar:Done:DB$ Cleanup | ClearRemembered$ True\n\
SVar:Group:Count$Valid Creature.YouCtrl\nSVar:Times:SVar$X/Plus.1\nSVar:X:Count$xPaid\nOracle:Text.";
const FOX: &str = "Name:Test Tide Fox\nManaCost:1\nTypes:Creature Fox\nPT:2/2\nOracle:";
const OWL: &str = "Name:Test Tide Owl\nManaCost:3\nTypes:Creature Bird\nPT:1/3\nK:Shroud\n\
T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ Heal | TriggerDescription$ Text.\nSVar:Heal:DB$ GainLife | LifeAmount$ 1\nOracle:Text.";
const TAKE: &str = "Name:Test Tide Loan\nManaCost:0\nTypes:Instant\nA:SP$ GainControl | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const MAKE: &str = "Name:Test Tide Hatch\nManaCost:0\nTypes:Instant\nA:SP$ Token | TokenScript$ test_tide_bug | SpellDescription$ Text.\nOracle:Text.";
const TOKEN: (&str, &str) = (
    "test_tide_bug",
    "Name:Test Tide Bug\nManaCost:no cost\nTypes:Creature Insect\nPT:1/1\nColors:blue\nOracle:",
);
fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[WAVE, FOX, OWL, TAKE, MAKE], &[TOKEN]),
        1565,
    );
    sc.turn(A, Step::PostcombatMain);
    for p in [A, B] {
        sc.library(p, "Island", 5);
    }
    sc.cards(A, Battlefield, &["Island"; 5]);
    sc.cards(A, Hand, &[NAME, "Test Tide Loan", "Test Tide Hatch"]);
    sc
}
#[test]
fn choosing_none_does_not_skip_a_later_pass_and_triggers_wait() {
    let mut sc = scene();
    let bird = sc.card(A, Battlefield, "Test Tide Owl");
    sc.tapped(bird);
    sc.counters(bird, CounterKind::PlusOne, 2);
    sc.card(B, Battlefield, "Test Tide Fox");
    let mut s = Script::new(sc.build());
    let words = rules_text(s.st.card_def(s.find(A, Hand, NAME).unwrap())).join(" ");
    assert!(
        words.contains("any number of creatures you control") && words.contains("X more times"),
        "{words}"
    );
    s.cast(NAME).x(2).pay().pass_all();
    assert_eq!(s.kind(), ChoiceKind::ChooseCards);
    assert_eq!(s.decision().prim, Primitive::PickN { min: 0, max: 1 });
    assert_eq!(s.options(), [OptionDesc::Card { card: bird }]);
    s.respond(Response::Pick(vec![0]));
    let next = s.find(A, Battlefield, "Test Tide Owl").unwrap();
    assert_ne!(next, bird);
    assert!(!s.st.object(next).tapped);
    assert!(s.st.object(next).counters.is_empty());
    assert_eq!(s.options(), [OptionDesc::Card { card: next }]);
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.respond(Response::Pick(vec![]));
        assert_eq!(g.options(), [OptionDesc::Card { card: next }]);
        assert_eq!(g.st.stack.len(), 1);
        g.respond(Response::Pick(vec![0]));
        assert_ne!(g.find(A, Battlefield, "Test Tide Owl"), Some(next));
        if g.kind() == ChoiceKind::OrderTriggers {
            g.respond(Response::Order(vec![0, 1]));
        }
        assert_eq!(g.st.stack.len(), 2);
        g.pass_all().pass_all();
        assert_eq!(g.st.player(A).life, 42);
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
#[test]
fn stolen_creatures_return_to_their_owners_and_tokens_stay_gone() {
    let mut sc = scene();
    let fox = sc.card(B, Battlefield, "Test Tide Fox");
    let mine = sc.card(A, Battlefield, "Test Tide Fox");
    let mut s = Script::new(sc.build());
    s.cast("Test Tide Loan").target_object(fox).pass_all();
    s.cast("Test Tide Hatch").pass_all();
    assert_eq!(controller_of(&s.st, fox), A);
    s.cast(NAME).x(1).pay().pass_all();
    assert_eq!(s.options().len(), 3);
    s.respond(Response::Pick(vec![0, 1, 2]));
    let theirs = s.find(B, Battlefield, "Test Tide Fox").unwrap();
    assert_ne!(theirs, fox);
    assert_eq!(controller_of(&s.st, theirs), B);
    let returned = s.find(A, Battlefield, "Test Tide Fox").unwrap();
    assert_ne!(mine, returned);
    assert_eq!(s.options(), [OptionDesc::Card { card: returned }]);
    s.respond(Response::Pick(vec![]));
    assert!(s.st.stack.is_empty());
    assert!(s.find(A, Battlefield, "Test Tide Bug").is_none());
    assert!(s.find(A, Exile, "Test Tide Bug").is_none());
}
#[test]
fn zero_still_offers_the_first_pass_but_an_empty_battlefield_needs_no_questions() {
    for present in [false, true] {
        let mut sc = scene();
        let fox = present.then(|| sc.card(A, Battlefield, "Test Tide Fox"));
        let mut s = Script::new(sc.build());
        s.cast(NAME).x(0).pay().pass_all();
        if let Some(old) = fox {
            s.respond(Response::Pick(vec![0]));
            assert_ne!(s.find(A, Battlefield, "Test Tide Fox").unwrap(), old);
        }
        assert!(s.st.stack.is_empty());
        assert!(s.find(A, Graveyard, NAME).is_some());
    }
}
#[test]
fn reject_different_limits_owners_and_memory_scopes() {
    for bad in [
        WAVE.replace("/Plus.1", "/Plus.2"),
        WAVE.replace(
            "Count$Valid Creature.YouCtrl",
            "Count$Valid Creature.OppCtrl",
        ),
        WAVE.replace(
            "Destination$ Battlefield",
            "Destination$ Battlefield | GainControl$ True",
        ),
        WAVE.replace("RememberChanged$ True", "RememberChanged$ False"),
        WAVE.replace("ClearRemembered$ True", "ClearRemembered$ False"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
