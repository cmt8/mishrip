//! D-1452. A found card stays in the library outside the shuffle.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, Response, testing::Scenario, turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Trail Mark";
const MARK:&str="Name:Test Trail Mark
ManaCost:0
Types:Instant
A:SP$ ChangeZone | Origin$ Library | Destination$ Library | LibraryPosition$ 2 | ChangeType$ Card | ChangeNum$ 1 | Mandatory$ True | SpellDescription$ Text.
Oracle:Search your library for a card, then shuffle and put that card third from the top.";
fn setup(script: &str, n: usize) -> Script {
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(&[script], &[]),
        1452,
    );
    sc.turn(A, Step::PrecombatMain);
    sc.library(B, "Forest", 8);
    for i in 0..n {
        sc.card(A, Library, if i % 2 == 0 { "Forest" } else { "Island" });
    }
    sc.card(A, Hand, NAME);
    let mut s = Script::new(sc.build());
    let id = s.find(A, Hand, NAME).unwrap();
    let text = rules_text(s.st.card_def(id)).join(" ");
    if script == MARK {
        assert!(text.contains("third from the top"), "{text}");
    }
    s.cast(NAME).pay().pass_all();
    s
}
#[test]
fn third_from_top_or_bottom_of_a_short_library() {
    for n in [1, 2, 3, 4, 10] {
        let mut s = setup(MARK, n);
        assert_eq!(s.kind(), ChoiceKind::SearchLibrary);
        assert_eq!(s.options().len(), n);
        let before = save_json(&s.st);
        assert!(engine_core::step(&mut s.st, Response::Pick(vec![])).is_err());
        assert_eq!(save_json(&s.st), before);
        let mut cards = s.st.zones.libraries[0].clone();
        let card = cards.remove(n / 2);
        let mut rng = s.st.rng.clone();
        rng.shuffle(&mut cards);
        cards.insert(cards.len().saturating_sub(2), card);
        let mark = s.events.len();
        let mut saved = Script::new(load_json(&before).unwrap());
        for g in [&mut s, &mut saved] {
            g.pick("find", |_, o| *o == OptionDesc::Card { card });
            assert_eq!(g.st.zones.libraries[0], cards);
            assert_eq!(g.st.rng, rng);
            assert_eq!(
                g.count(|e| matches!(e,Event::Shuffled{player} if *player==A)),
                1
            );
            assert_eq!(g.count(|e| matches!(e, Event::Revealed { .. })), 0);
            assert_eq!(
                g.count(
                    |e| matches!(e,Event::SearchFound{player,cards} if *player==A&&cards==&[card])
                ),
                1
            );
        }
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
        assert_eq!(s.events[mark..], saved.events);
    }
}
#[test]
fn an_empty_library_is_still_shuffled() {
    let mut s = setup(MARK, 0);
    if s.kind() == ChoiceKind::SearchLibrary {
        s.respond(Response::Pick(vec![]));
    }
    assert_eq!(
        s.count(|e| matches!(e,Event::Shuffled{player} if *player==A)),
        1
    );
    assert!(s.st.zones.libraries[0].is_empty());
}
#[test]
fn an_ordinary_top_search_also_randomizes_only_the_other_cards() {
    let mut s = setup(
        &MARK
            .replace("LibraryPosition$ 2", "LibraryPosition$ 0")
            .replace("third from the top", "on top"),
        9,
    );
    let mut cards = s.st.zones.libraries[0].clone();
    let card = cards.remove(3);
    let mut rng = s.st.rng.clone();
    rng.shuffle(&mut cards);
    cards.push(card);
    s.pick("find", |_, o| *o == OptionDesc::Card { card });
    assert_eq!(s.st.zones.libraries[0], cards);
    assert_eq!(s.st.rng, rng);
}
#[test]
fn reject_unrelated_counts_zones_and_partial_searches() {
    for (a, b) in [
        ("ChangeNum$ 1", "ChangeNum$ 2"),
        ("Mandatory$ True", "Mandatory$ False"),
        ("ChangeType$ Card", "ChangeType$ Creature"),
        ("LibraryPosition$ 2", "LibraryPosition$ X"),
        ("Mandatory$ True", "Mandatory$ True | Shuffle$ False"),
        ("Origin$ Library", "Origin$ Hand"),
    ] {
        assert!(!forge_test_blockers(&MARK.replace(a, b)).is_empty(), "{b}");
    }
}
