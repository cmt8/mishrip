//! D-747. See docs/rules-notes/d747-one-per-filter.md.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, Response, player_view, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const PORT: &str = "Name:Test Hidden Port\nManaCost:no cost\nTypes:Land\n\
 A:AB$ ChangeZone | Cost$ 1 T Sac<1/CARDNAME> | Origin$ Library | Destination$ Battlefield | ChangeType$ EACH Island & Mountain | Tapped$ True | SpellDescription$ Text.\n\
 Oracle:{1}, {T}, Sacrifice Test Hidden Port: Search your library for an Island card and a Mountain card, put them onto the battlefield tapped, then shuffle.";
const DUAL: &str = "Name:Test Hidden Gulf\nManaCost:no cost\nTypes:Land Island Mountain\nOracle:";
const BAY: &str = "Test Hidden Gulf";
const PATH: &str = "Name:Test Hidden Road\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Library | Destination$ Hand | ChangeType$ EACH Island & Mountain & Forest | SpellDescription$ Text.\nOracle:Search your library for an Island card, a Mountain card, and a Forest card. Reveal those cards, put them into your hand, then shuffle.";
fn setup() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(
            &[
                PORT,
                DUAL,
                PATH,
                "Name:Test Hidden Grove\nManaCost:no cost\nTypes:Land Forest\nOracle:",
            ],
            &[],
        ),
        747,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Swamp", 9);
    }
    sc.cards(
        A,
        Library,
        &["Island", "Island", "Mountain", "Mountain", BAY],
    );
    sc
}
fn start() -> Script {
    let mut sc = setup();
    sc.card(A, Battlefield, "Forest");
    let port = sc.card(A, Battlefield, "Test Hidden Port");
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(port)).join(" ");
    assert!(
        text.contains("an Island card and a Mountain card"),
        "{text}"
    );
    s.activate("Test Hidden Port").pay().pass_all();
    assert!(s.find(A, Graveyard, "Test Hidden Port").is_some());
    assert_eq!(s.kind(), ChoiceKind::SearchLibrary);
    assert_eq!(s.options().len(), 5);
    s
}
fn take(s: &mut Script, want: &str) {
    s.pick(
        "search",
        |s, o| matches!(o,OptionDesc::Card{card} if s.name(*card)==want),
    );
}
#[test]
fn a_dual_chosen_first_can_fill_either_slot() {
    for second in ["Island", "Mountain"] {
        let mut s = start();
        take(&mut s, BAY);
        assert_eq!(s.options().len(), 4);
        assert!(s.find(A, Library, BAY).is_some());
        assert!(player_view(&s.st, B).decision.is_none());
        assert!(player_view(&s.st, B).revealed.is_empty());
        let cut = s.events.len();
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut saved] {
            take(g, second);
            assert_eq!(g.st.zones.battlefield.len(), 3);
            for name in [BAY, second] {
                let id = g.find(A, Battlefield, name).unwrap();
                assert!(g.st.object(id).tapped);
            }
        }
        assert_eq!(&s.events[cut..], saved.events);
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
        assert_eq!(
            s.count(|e| matches!(e, Event::SearchedLibrary { player: A })),
            1
        );
        assert_eq!(s.count(|e| matches!(e, Event::Shuffled { .. })), 1);
        assert_eq!(s.count(|e| matches!(e, Event::Revealed { .. })), 0);
    }
}
#[test]
fn decline_some_or_all_never_use_a_slot_twice() {
    for one in [true, false] {
        let mut s = start();
        if one {
            take(&mut s, "Island");
            assert_eq!(s.options().len(), 3);
            assert!(!s.has(|s, o| matches!(o,OptionDesc::Card{card} if s.name(*card)=="Island")));
        }
        s.respond(Response::Pick(vec![]));
        assert_eq!(s.st.zones.battlefield.len(), 1 + usize::from(one));
        assert_eq!(s.count(|e| matches!(e, Event::Shuffled { .. })), 1);
    }
}
#[test]
fn reveal_the_whole_selection_at_once() {
    let mut sc = setup();
    let forest = sc.card(A, Library, "Forest");
    sc.card(A, Hand, "Test Hidden Road");
    let mut s = Script::new(sc.build());
    s.cast("Test Hidden Road").pay().pass_all();
    take(&mut s, BAY);
    take(&mut s, "Island");
    assert_eq!(s.options(), [OptionDesc::Card { card: forest }]);
    assert!(s.st.zones.list(Hand, A).is_empty());
    take(&mut s, "Forest");
    assert_eq!(s.st.zones.list(Hand, A).len(), 3);
    assert_eq!(
        s.count(|e| matches!(e,Event::Revealed{cards,..} if cards.len()==3)),
        1
    );
    assert_eq!(s.count(|e| matches!(e, Event::SearchedLibrary { .. })), 1);
    assert_eq!(s.count(|e| matches!(e, Event::Shuffled { .. })), 1);
}
#[test]
fn unsupported_choices_and_quantities_remain_blocked() {
    for find in [
        "Island",
        "Island & ",
        "Island & Card",
        "Island & Forest | Mandatory$ True",
        "Island & Forest | ChangeNum$ 2",
        "Island & Forest | DifferentNames$ True",
        "Island & Forest | NoShuffle$ True",
    ] {
        let bad = PATH.replace("Island & Mountain & Forest", find);
        assert!(!forge_test_blockers(&bad).is_empty(), "{find}");
    }
}
