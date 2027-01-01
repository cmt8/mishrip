//! D-2121. See docs/rules-notes/d2121-mandatory-destruction.md.
use ai::HeuristicAgent;
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    Agent, ChoiceKind, GameConfig, OptionDesc, PlayerId, Primitive, Response, player_view,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const NAME: &str = "Test Public Ballot";
const BALLOT:&str="Name:Test Public Ballot
ManaCost:0
Types:Instant
A:SP$ ChooseCard | Choices$ Creature.YouDontCtrl | Reveal$ True | Defined$ Player | StartingWith$ Opponent | Mandatory$ True | ChoiceTitle$ Select one | SubAbility$ Remove | SpellDescription$ Text.
SVar:Remove:DB$ DestroyAll | ValidCards$ Card.ChosenCard
Oracle:Text.";
const BIRD: &str =
    "Name:Test Mist Bird\nManaCost:1\nTypes:Creature Bird\nPT:1/2\nK:Shroud\nOracle:Shroud";
const STONE: &str = "Name:Test Stone Cat\nManaCost:3\nTypes:Creature Cat\nPT:3/1\nK:Indestructible\nOracle:Indestructible";
const WATCH: &str = "Name:Test Tally Bell\nManaCost:1\nTypes:Artifact\nT:Mode$ ChangesZoneAll | ValidCards$ Creature | Origin$ Battlefield | Destination$ Graveyard | TriggerZones$ Battlefield | Execute$ Sound | TriggerDescription$ Whenever one or more creatures die, you gain life.\nSVar:Sound:DB$ GainLife | LifeAmount$ 1\nOracle:Whenever one or more creatures die, you gain 1 life.";
fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[BALLOT, BIRD, STONE, WATCH], &[]),
        2121,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B, C] {
        sc.library(p, "Island", 12);
    }
    sc.card(B, Hand, NAME);
    sc
}
#[test]
fn next_opponent_starts_and_everyone_sees_prior_choices_before_one_batch() {
    let mut sc = scene();
    let own = sc.card(B, Battlefield, "Test Mist Bird");
    let first = sc.card(C, Battlefield, "Test Mist Bird");
    let second = sc.card(A, Battlefield, "Test Mist Bird");
    let cat = sc.card(A, Battlefield, "Test Stone Cat");
    let bell = sc.card(C, Battlefield, "Test Tally Bell");
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(s.find(B, Hand, NAME).unwrap())).join(" ");
    assert!(
        text.contains(
            "next opponent in turn order, each player chooses a creature you don't control"
        ),
        "{text}"
    );
    s.pass().cast(NAME).pass_all();
    let pool = [first, second, cat].map(|card| OptionDesc::Card { card });
    assert_eq!((s.who(), s.kind()), (C, ChoiceKind::ChooseOneToDestroy));
    assert_eq!(s.decision().prim, Primitive::PickN { min: 1, max: 1 });
    assert_eq!(s.options(), pool);
    let before = s.st.state_hash();
    assert!(engine_core::step(&mut s.st, Response::Pick(vec![])).is_err());
    assert_eq!(before, s.st.state_hash());
    s.respond(Response::Pick(vec![1]));
    assert_eq!(s.who(), A);
    assert_eq!(s.options(), pool);
    assert_eq!(player_view(&s.st, A).public_choices, [(C, vec![second])]);
    s.respond(Response::Pick(vec![2]));
    assert_eq!(s.who(), B);
    assert_eq!(s.options(), pool);
    assert_eq!(
        player_view(&s.st, B).public_choices,
        [(C, vec![second]), (A, vec![cat])]
    );
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.respond(Response::Pick(vec![0]));
        assert_eq!(g.st.stack.len(), 1);
        assert_eq!(g.st.stack[0].facts.amount, 2);
        for id in [own, cat, bell] {
            assert!(g.st.still_there(id));
        }
        for id in [first, second] {
            assert!(!g.st.still_there(id));
        }
        g.pass_all();
        assert_eq!(g.st.player(C).life, 41);
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
#[test]
fn repeated_selection_destroys_only_once_even_if_all_choices_are_the_choosers_own() {
    let mut sc = scene();
    let first = sc.card(C, Battlefield, "Test Mist Bird");
    sc.counters(first, CounterKind::SHIELD, 1);
    let mut s = Script::new(sc.build());
    s.pass().cast(NAME).pass_all();
    for who in [C, A, B] {
        assert_eq!(s.who(), who);
        let view = player_view(&s.st, who);
        let reply = HeuristicAgent::new(1, s.st.catalog.clone()).decide(&view, s.decision());
        assert_eq!(reply, Response::Pick(vec![0]));
        s.respond(reply);
    }
    assert!(s.st.still_there(first));
    assert_eq!(s.st.object(first).counters_of(CounterKind::SHIELD), 0);
    assert!(s.st.stack.is_empty());
}
#[test]
fn no_choices_when_the_controller_has_the_only_creature() {
    let mut sc = scene();
    let own = sc.card(B, Battlefield, "Test Mist Bird");
    let mut s = Script::new(sc.build());
    s.pass().cast(NAME).pass_all();
    assert_eq!(s.kind(), ChoiceKind::Priority);
    assert!(s.st.still_there(own));
    assert!(s.st.stack.is_empty());
}
#[test]
fn reject_changed_pool_order_or_cardinality() {
    for text in [
        BALLOT.replace("Mandatory$ True", "Mandatory$ False"),
        BALLOT.replace("StartingWith$ Opponent", "StartingWith$ You"),
        BALLOT.replace("Creature.YouDontCtrl", "Creature.YouCtrl"),
        BALLOT.replace("Card.ChosenCard", "Card"),
        BALLOT.replace("Defined$ Player", "Defined$ Opponent"),
        BALLOT.replace("Reveal$ True", "Reveal$ True | Amount$ 2"),
    ] {
        assert!(!forge_test_blockers(&text).is_empty(), "{text}");
    }
}
