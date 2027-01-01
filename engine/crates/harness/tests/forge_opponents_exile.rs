//! D-1248. See docs/rules-notes/d1248-opponents-exile.md.
const GATE: &str = r#"Name:Test Borrowed Gate
ManaCost:1
Types:Artifact
T:Mode$ ChangesZone | Origin$ Battlefield | Destination$ Graveyard | ValidCard$ Creature.YouCtrl | TriggerZones$ Battlefield | Execute$ Depart | TriggerDescription$ Text.
SVar:Depart:DB$ ChangeZone | ChangeType$ Creature | Origin$ Battlefield | Destination$ Exile | Hidden$ True | Mandatory$ True | DefinedPlayer$ Opponent
T:Mode$ Phase | Phase$ End of Turn | ValidPlayer$ You | CheckSVar$ Least | SVarCompare$ EQ0 | TriggerZones$ Battlefield | Execute$ Lose | TriggerDescription$ Text.
SVar:Lose:DB$ Sacrifice | SacValid$ Self | SubAbility$ Arrive
SVar:Arrive:DB$ ChangeZone | ChangeType$ Creature.ExiledWithSource | GainControl$ True | Origin$ Exile | Hidden$ True | Mandatory$ True | Destination$ Battlefield | WithCountersType$ P1P1 | WithCountersAmount$ 3
SVar:Least:PlayerCountPlayers$LowestValid Creature.YouCtrl
Oracle:Whenever a creature you control dies, each opponent exiles a creature they control.\nAt your end step, if a player controls no creatures, sacrifice this artifact, then choose one of its exiled creature cards. Put it onto the battlefield under your control with three additional +1/+1 counters."#;

use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, Response, client::Seat, layers::chars,
    seat_view, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const NAME: &str = "Test Borrowed Gate";
const KIT: &str = "Test Nimble Cub";
const PET: &str = "Test Shy Pup";
const CUT: &str = "Test Paper Cut";
const CUB: &str =
    "Name:Test Nimble Cub\nManaCost:0\nTypes:Creature Cat\nPT:2/2\nK:Flash\nOracle:Flash";
const PUP: &str = "Name:Test Shy Pup\nManaCost:1\nTypes:Creature Dog\nPT:1/2\nK:Shroud\nK:etbCounter:P1P1:1\nOracle:Text.";
const KILL: &str = "Name:Test Paper Cut\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Permanent | SpellDescription$ Text.\nOracle:Text.";
fn scene() -> (Scenario, ObjectId, ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[GATE, CUB, PUP, KILL], &[]),
        1248,
    );
    sc.turn(A, Step::PostcombatMain);
    for p in [A, B, C] {
        sc.library(p, "Forest", 6);
    }
    let gate = sc.card(A, Battlefield, NAME);
    let victim = sc.card(A, Battlefield, KIT);
    sc.cards(A, Hand, &[CUT, CUT, KIT]);
    (sc, gate, victim)
}
fn die(s: &mut Script, victim: ObjectId) {
    s.cast(CUT).target_object(victim).pay().pass_all();
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all();
}
fn pick(s: &mut Script, id: ObjectId) {
    s.pick("card", |_, o| *o == OptionDesc::Card { card: id });
}
#[test]
fn opponents_choose_publicly_before_simultaneous_exile_then_the_trigger_controller_chooses_one() {
    let (mut sc, gate, victim) = scene();
    let other = sc.card(A, Exile, KIT);
    let pet = sc.card(B, Battlefield, PET);
    sc.card(B, Battlefield, KIT);
    let kitten = sc.card(C, Battlefield, KIT);
    sc.card(C, Battlefield, PET);
    let mut s = Script::new(sc.build());
    let words = rules_text(s.st.card_def(gate)).join(" ");
    assert!(
        words.contains("if a player controls no creatures")
            && words.contains("three additional +1/+1 counters")
            && words.contains("under your control"),
        "{words}"
    );
    die(&mut s, victim);
    assert_eq!((s.kind(), s.who()), (ChoiceKind::ChooseCards, B));
    assert_eq!(s.options().len(), 2);
    pick(&mut s, pet);
    assert_eq!((s.kind(), s.who()), (ChoiceKind::ChooseCards, C));
    assert_eq!(
        seat_view(&s.st, Seat::Player(C)).public_choices,
        [(B, vec![pet])]
    );
    assert_eq!(s.st.object(pet).zone, Battlefield);
    pick(&mut s, kitten);
    assert_eq!(s.st.zones.exile.len(), 3);
    s.pass_all().pass_all();
    assert_eq!((s.kind(), s.who()), (ChoiceKind::ChooseCards, A));
    assert!(s.find(A, Graveyard, NAME).is_some());
    assert_eq!(s.options().len(), 2);
    assert!(!s.options().contains(&OptionDesc::Card { card: other }));
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        let linked = g.find(B, Exile, PET).unwrap();
        pick(g, linked);
        let arrived = g.find(B, Battlefield, PET).unwrap();
        assert_eq!(g.st.object(arrived).counters_of(CounterKind::PlusOne), 4);
        assert_eq!(chars(&g.st, arrived).controller, A);
        assert!(g.find(C, Exile, KIT).is_some());
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
#[test]
fn sacrifice_is_separate_from_the_return_even_when_the_source_left_in_response() {
    let (mut sc, gate, victim) = scene();
    sc.card(B, Battlefield, KIT);
    let mut s = Script::new(sc.build());
    die(&mut s, victim);
    s.pass_all();
    assert_eq!(s.st.stack.len(), 1);
    s.cast(CUT).target_object(gate).pay().pass_all();
    assert!(s.find(A, Graveyard, NAME).is_some());
    s.pass_all();
    let arrived = s.find(B, Battlefield, KIT).unwrap();
    assert_eq!(s.st.object(arrived).counters_of(CounterKind::PlusOne), 3);
    assert_eq!(chars(&s.st, arrived).controller, A);
}
#[test]
fn exile_a_token_then_sacrifice_without_a_returnable_card() {
    let (mut sc, _, victim) = scene();
    let piece = sc.card(B, Battlefield, KIT);
    sc.st.objects.get_mut(&piece).unwrap().is_token = true;
    let mut s = Script::new(sc.build());
    die(&mut s, victim);
    assert!(s.st.zones.exile.is_empty());
    s.pass_all().pass_all();
    assert!(s.find(A, Graveyard, NAME).is_some());
    assert_eq!(s.kind(), ChoiceKind::Priority);
    assert!(s.find(B, Battlefield, KIT).is_none());
}
#[test]
fn every_player_has_a_creature_by_resolution() {
    let (mut sc, _, victim) = scene();
    for p in [B, C] {
        sc.cards(p, Battlefield, &[PET, KIT]);
    }
    let mut s = Script::new(sc.build());
    die(&mut s, victim);
    for _ in [B, C] {
        s.respond(Response::Pick(vec![0]));
    }
    s.pass_all();
    assert_eq!(s.st.stack.len(), 1);
    s.cast(KIT).pay().pass_all().pass_all();
    assert!(s.find(A, Battlefield, NAME).is_some());
    assert_eq!(s.st.zones.exile.len(), 2);
}
#[test]
fn no_end_step_trigger_if_every_player_has_a_creature() {
    let (mut sc, _, _) = scene();
    for p in [B, C] {
        sc.card(p, Battlefield, KIT);
    }
    let mut s = Script::new(sc.build());
    s.pass_all();
    assert!(s.st.stack.is_empty());
    assert!(s.find(A, Battlefield, NAME).is_some());
}
#[test]
fn mismatched_choice_and_counter_shapes_stay_blocked() {
    for bad in [
        GATE.replace("DefinedPlayer$ Opponent", "DefinedPlayer$ Player"),
        GATE.replace("GainControl$ True", "GainControl$ False"),
        GATE.replace("ExiledWithSource", "IsRemembered"),
        GATE.replace("WithCountersAmount$ 3", "WithCountersAmount$ 0"),
        GATE.replace(
            "WithCountersAmount$ 3",
            "WithCountersAmount$ 3 | Tapped$ True",
        ),
        GATE.replace("SacValid$ Self", "SacValid$ Artifact"),
        GATE.replace("Mandatory$ True", "Mandatory$ False"),
        GATE.replace("P1P1", "P1P1,Flying"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
#[test]
fn the_empty_player_can_change_between_trigger_and_resolution() {
    let (mut sc, _, victim) = scene();
    let other = sc.card(B, Battlefield, KIT);
    let chosen = sc.card(B, Battlefield, PET);
    sc.cards(C, Battlefield, &[KIT, KIT]);
    let mut s = Script::new(sc.build());
    die(&mut s, victim);
    pick(&mut s, chosen);
    s.respond(Response::Pick(vec![0])).pass_all();
    assert_eq!(s.st.stack.len(), 1);
    // Initially A has no creatures. Now give A one and remove B's
    // last creature. B's creature is not controlled by A.
    s.cast(KIT)
        .pay()
        .pass_all()
        .cast(CUT)
        .target_object(other)
        .pay()
        .pass_all();
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all();
    let pet = s.find(B, Exile, PET).unwrap();
    pick(&mut s, pet);
    assert!(s.find(A, Graveyard, NAME).is_some());
    assert!(s.find(B, Battlefield, PET).is_some());
}
