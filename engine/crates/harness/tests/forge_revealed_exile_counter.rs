//! CR 608.2d, 701.20a, 122.2. A public choice and an independent retrieval.
use card_model::{CounterKind, CounterName, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, player_view,
    testing::Scenario,
    turn::Step,
    zones::Zone::{Battlefield, Exile, Hand, Library},
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const NAME: &str = "Test Field Notes";
const READER: &str = "Test Field Reader";
const MARK:&str="Name:Test Field Notes
ManaCost:0
Types:Artifact
A:AB$ Dig | Cost$ T | Reveal$ True | DigNum$ 2 | Choser$ Player.Opponent | ChangeNum$ 1 | ChangeValid$ Card | DestinationZone$ Hand | DestinationZone2$ Exile | ExileWithCounters$ INK | SpellDescription$ Text.
Oracle:Reveal the pair.";
const GET:&str="Name:Test Field Reader
ManaCost:0
Types:Artifact
A:AB$ ChangeZone | Cost$ T | Origin$ Exile | Destination$ Hand | Hidden$ True | ChangeType$ Card.YouOwn+counters_GE1_INK | SpellDescription$ Text.
Oracle:Text.";

fn scene(players: u8) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(players),
        forge_test_catalog(&[MARK, GET], &[]),
        1749,
    );
    sc.turn(A, Step::PrecombatMain);
    sc.cards(A, Battlefield, &[NAME, READER]);
    sc
}
fn ink() -> CounterKind {
    CounterKind::Named(CounterName::new("ink").unwrap())
}
#[test]
fn cr_701_20a_reveal_before_picking_an_opponent_and_keep_both_cards_public() {
    let mut sc = scene(3);
    let first = sc.card(A, Library, "Forest");
    let second = sc.card(A, Library, "Island");
    let mut s = Script::new(sc.build());
    for (name, phrase) in [
        (NAME, "an opponent chooses one of them"),
        (READER, "a card you own with an ink counter"),
    ] {
        let id = s.find(A, Battlefield, name).unwrap();
        let text = rules_text(s.st.card_def(id)).join(" ").to_lowercase();
        assert!(text.contains(phrase), "{text}");
    }
    s.activate(NAME);
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all();
    assert_eq!((s.kind(), s.who()), (ChoiceKind::ChoosePlayer, A));
    assert_eq!(s.options().len(), 2);
    for p in [A, B, C] {
        assert_eq!(player_view(&s.st, p).revealed.len(), 2);
    }
    s.pick("opponent", |_, o| *o == OptionDesc::Player { player: C });
    assert_eq!((s.kind(), s.who()), (ChoiceKind::ChooseCards, C));
    assert_eq!(s.options().len(), 2);
    for p in [A, B, C] {
        assert_eq!(player_view(&s.st, p).revealed.len(), 2);
    }
    for (id, hand, exile) in [(first, "Forest", "Island"), (second, "Island", "Forest")] {
        let mut g = Script::new(load_json(&save_json(&s.st)).unwrap());
        g.pick("one for hand", |_, o| *o == OptionDesc::Card { card: id });
        let held = g.find(A, Hand, hand).unwrap();
        let marked = g.find(A, Exile, exile).unwrap();
        assert_eq!(g.st.object(held).counters_of(ink()), 0);
        assert_eq!(g.st.object(marked).counters_of(ink()), 1);
        assert!(player_view(&g.st, B).revealed.is_empty());
        g.activate(READER).pass_all();
        let returned = g.find(A, Hand, exile).unwrap();
        assert_eq!(g.st.object(returned).counters_of(ink()), 0);
    }
}
#[test]
fn cr_608_2d_only_the_owners_marked_cards_are_choices_from_any_source() {
    let mut sc = scene(3);
    let a = sc.card(A, Exile, "Forest");
    let b = sc.card(A, Exile, "Island");
    let c = sc.card(B, Exile, "Swamp");
    let d = sc.card(A, Exile, "Mountain");
    for (id, n) in [(a, 1), (b, 3), (c, 1)] {
        sc.counters(id, ink(), n);
    }
    sc.counters(d, CounterKind::TIME, 1);
    let mut s = Script::new(sc.build());
    s.activate(READER).pass_all();
    assert_eq!(s.options().len(), 2);
    for card in [a, b] {
        assert!(s.has(|_, o| *o == OptionDesc::Card { card }));
    }
    s.pick("take one", |_, o| *o == OptionDesc::Card { card: b });
    assert!(s.find(A, Hand, "Island").is_some());
    assert_eq!(s.st.object(a).counters_of(ink()), 1);
    assert_eq!(s.st.object(c).counters_of(ink()), 1);
}

#[test]
fn cr_101_3_empty_or_short_library_and_no_matching_exiled_card() {
    for n in [0, 1] {
        let mut sc = scene(2);
        sc.library(A, "Forest", n);
        let mut s = Script::new(sc.build());
        s.activate(NAME).pass_all();
        assert!(s.st.stack.is_empty());
        assert_eq!(s.st.zones.hands[0].len(), n);
        assert!(s.st.zones.exile.is_empty());
        s.activate(READER).pass_all();
        assert!(s.st.stack.is_empty());
    }
}

#[test]
fn reject_other_populations_or_unmodeled_instructions() {
    for bad in [
        MARK.replace("Player.Opponent", "You"),
        MARK.replace("Reveal$ True", "Reveal$ False"),
        MARK.replace("DigNum$ 2", "DigNum$ 4"),
        MARK.replace("ChangeValid$ Card", "ChangeValid$ Creature"),
        MARK.replace("DestinationZone2$ Exile", "DestinationZone2$ Graveyard"),
        MARK.replace("INK", "INK | SubAbility$ Other"),
        GET.replace("GE1_", "GE2_"),
        GET.replace("YouOwn", "OppOwn"),
        GET.replace("Hidden$ True", "Hidden$ False"),
        GET.replace("INK", "INK | Optional$ True"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
