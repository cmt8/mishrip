//! D-621. Search once, reveal the selected cards, then divide them.
mod knowledge;
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, Primitive, Response,
    client::Seat, seat_view, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const DIVIDE:&str="Name:Test Forked Path
ManaCost:0
Types:Instant
A:SP$ ChangeZone | ChangeType$ Card | Origin$ Library | Destination$ Library | DifferentNames$ True | ChangeNum$ 4 | Reveal$ True | Shuffle$ False | RememberChanged$ True | SubAbility$ Decide | SpellDescription$ Text.
SVar:Decide:DB$ ChangeZone | Origin$ Library | ValidTgts$ Opponent | Destination$ Graveyard | Chooser$ Targeted | NoLooking$ True | Hidden$ True | Mandatory$ True | ChangeType$ Card.IsRemembered | ChangeNum$ 2 | DefinedPlayer$ You | Shuffle$ False | SubAbility$ Rest
SVar:Rest:DB$ ChangeZoneAll | Origin$ Library | Destination$ Hand | ChangeType$ Card.IsRemembered | Shuffle$ True | SubAbility$ Clear
SVar:Clear:DB$ Cleanup | ClearRemembered$ True
Oracle:Search for up to four cards with different names. Target opponent chooses two. Reveal the cards.";
const NAME: &str = "Test Forked Path";
const LOSS: &str = "Name:Test Exit Early\nManaCost:0\nTypes:Instant\nA:SP$ LosesGame | ValidTgts$ Player | SpellDescription$ Text.\nOracle:Text.";
fn fixed() -> String {
    DIVIDE
        .replace(
            "DifferentNames$ True | ChangeNum$ 4",
            "Mandatory$ True | ChangeNum$ 3",
        )
        .replace("ChangeNum$ 2", "ChangeNum$ 1")
        .replace(
            "Destination$ Graveyard | Chooser",
            "Destination$ Hand | Chooser",
        )
        .replace(
            "Destination$ Hand | ChangeType",
            "Destination$ Graveyard | ChangeType",
        )
        .replace(
            "up to four cards with different names. Target opponent chooses two.",
            "three cards. Target opponent chooses one.",
        )
}
fn cast(spell: &str, library: &[&str]) -> (Script, Vec<ObjectId>) {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[spell, LOSS], &[]),
        621,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [B, C] {
        sc.library(p, "Forest", 6);
    }
    let ids = sc.cards(A, Library, library);
    sc.cards(A, Hand, &[NAME, "Test Exit Early"]);
    let mut s = Script::new(sc.build());
    let card = s.find(A, Hand, NAME).unwrap();
    let text = card_model::describe::rules_text(s.st.card_def(card)).join(" ");
    assert!(
        text.contains("Target opponent") && text.contains("shuffle"),
        "{text}"
    );
    s.cast(NAME).target_player(C).pay();
    (s, ids)
}
fn public(s: &Script, ids: &[ObjectId]) {
    for seat in [
        Seat::Player(A),
        Seat::Player(B),
        Seat::Player(C),
        Seat::Spectator,
        Seat::Everyone,
    ] {
        let v = seat_view(&s.st, seat);
        let mut m = knowledge::Model::new(&s.st, seat);
        for e in &s.events {
            if matches!(e, Event::Revealed { .. }) {
                m.apply(e);
            }
        }
        m.check_view(&s.st, &v);
        m.check_view_with_public_library(&s.st, &v, ids);
        assert_eq!(v.revealed.len(), ids.len());
        assert!(v.revealed.iter().all(|o| ids.contains(&o.id)));
    }
}
fn one_search(s: &Script) {
    assert_eq!(
        s.count(|e| matches!(e, Event::SearchedLibrary { player: A })),
        1
    );
    assert_eq!(s.count(|e| matches!(e, Event::Shuffled { .. })), 1);
    assert_eq!(s.count(|e| matches!(e, Event::Drew { .. })), 0);
    assert!(seat_view(&s.st, Seat::Spectator).revealed.is_empty());
}
#[test]
fn only_the_selected_cards_become_public_and_the_owner_orders_the_graveyard() {
    let (mut s, ids) = cast(
        DIVIDE,
        &["Plains", "Island", "Swamp", "Mountain", "Island", "Forest"],
    );
    s.pass_all();
    assert_eq!((s.who(), s.kind()), (A, ChoiceKind::SearchLibrary));
    for &id in &ids[..4] {
        assert!(seat_view(&s.st, Seat::Player(C)).revealed.is_empty());
        if id == ids[2] {
            assert!(!s.options().contains(&OptionDesc::Card { card: ids[4] }));
        }
        s.pick("found", |_, o| *o == OptionDesc::Card { card: id });
    }
    assert_eq!(
        (s.who(), s.kind()),
        (C, ChoiceKind::ChooseFound { to_hand: false })
    );
    assert_eq!(s.decision().prim, Primitive::PickN { min: 2, max: 2 });
    public(&s, &ids[..4]);
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.respond(Response::Pick(vec![0, 1]));
        assert_eq!((g.who(), g.kind()), (A, ChoiceKind::OrderGraveyard));
        assert!(seat_view(&g.st, Seat::Spectator).revealed.is_empty());
        assert_eq!(g.st.zones.list(Graveyard, A).len(), 2);
        // The two new cards join the uncast instant.
        assert_eq!(g.st.zones.list(Hand, A).len(), 3);
        assert!(g.find(A, Hand, "Test Exit Early").is_some());
        g.respond(Response::Order(vec![1, 0]));
        assert_eq!(g.st.zones.list(Library, A).len(), 2);
        assert!(g.find(A, Hand, "Plains").is_some() && g.find(A, Hand, "Swamp").is_some());
        let gy = g.st.zones.list(Graveyard, A);
        assert_eq!([g.name(gy[0]), g.name(gy[1])], ["Mountain", "Island"]);
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
    one_search(&s);
}
#[test]
fn short_or_empty_finds_do_not_offer_an_impossible_split() {
    for n in 0..=2 {
        let (mut s, ids) = cast(DIVIDE, &["Plains", "Forest", "Island"]);
        s.pass_all();
        for &id in &ids[..n] {
            s.pick("found", |_, o| *o == OptionDesc::Card { card: id });
        }
        s.respond(Response::Pick(vec![]));
        if n == 2 {
            assert_eq!(s.kind(), ChoiceKind::OrderGraveyard);
            s.respond(Response::Order(vec![0, 1]));
        }
        assert!(s.st.stack.is_empty());
        assert_eq!(s.st.zones.list(Graveyard, A).len(), n + 1);
        assert_eq!(s.st.zones.list(Library, A).len(), 3 - n);
        one_search(&s);
    }
}
#[test]
fn a_plain_quantity_is_mandatory_and_the_opponent_selects_for_the_hand() {
    let (mut s, ids) = cast(&fixed(), &["Forest", "Forest", "Plains", "Island"]);
    s.pass_all();
    assert_eq!(s.decision().prim, Primitive::PickN { min: 3, max: 3 });
    let options = s
        .options()
        .iter()
        .enumerate()
        .filter_map(|(i, o)| {
            matches!(o,OptionDesc::Card{card} if ids[..3].contains(card)).then_some(i)
        })
        .collect();
    s.respond(Response::Pick(options));
    assert_eq!(
        (s.who(), s.kind()),
        (C, ChoiceKind::ChooseFound { to_hand: true })
    );
    public(&s, &ids[..3]);
    s.pick("to hand", |_, o| *o == OptionDesc::Card { card: ids[2] });
    s.respond(Response::Order(vec![0, 1]));
    assert!(s.find(A, Hand, "Plains").is_some());
    one_search(&s);
}
#[test]
fn short_library_still_requires_each_available_card() {
    for n in 0..=2 {
        let (mut s, _) = cast(&fixed(), &["Plains", "Island"][..n]);
        s.pass_all();
        assert_eq!(s.decision().prim, Primitive::PickN { min: n, max: n });
        s.respond(Response::Pick((0..n).collect()));
        if n == 2 {
            assert_eq!(s.who(), C);
            s.respond(Response::Pick(vec![0]));
        }
        assert!(s.st.stack.is_empty());
        assert_eq!(s.st.zones.list(Hand, A).len(), 1 + n.min(1));
        assert!(s.st.zones.list(Library, A).is_empty());
        one_search(&s);
    }
}
#[test]
fn losing_the_target_prevents_the_search_and_shuffle() {
    let (mut s, _) = cast(DIVIDE, &["Forest", "Swamp"]);
    s.cast("Test Exit Early")
        .target_player(C)
        .pass_all()
        .pass_all();
    assert_eq!(s.count(|e| matches!(e, Event::Fizzled { .. })), 1);
    assert_eq!(
        s.count(|e| matches!(e, Event::SearchedLibrary { .. } | Event::Shuffled { .. })),
        0
    );
}
#[test]
fn wrong_chooser_hidden_scope_or_destinations_are_blocked() {
    for bad in [
        DIVIDE.replace("Chooser$ Targeted", "Chooser$ You"),
        DIVIDE.replace("NoLooking$ True | ", ""),
        DIVIDE.replace("Destination$ Hand", "Destination$ Graveyard"),
        DIVIDE.replace("ChangeType$ Card.IsRemembered", "ChangeType$ Card"),
        DIVIDE.replace("Reveal$ True", "Reveal$ False"),
        DIVIDE.replace("Shuffle$ True", "Shuffle$ False"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
