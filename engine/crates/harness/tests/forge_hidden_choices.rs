//! One player choosing from another player's hidden zone, and random picks (decisions.md
//! D-117): "target player reveals their hand. You choose a nonland card from it. That player
//! discards that card", "look at target player's hand …", "discards a card at random",
//! "search target player's library …". Invented cards in Forge's script format, compiled the
//! way real ones are, then played with three players so that a third seat exists — and what
//! each seat is told is checked directly, and against the knowledge model of
//! `client_view.rs`. Rules text: docs/rules-notes/d117-hidden-choices.md.

mod knowledge;

use engine_core::client::{EventView, HIDDEN, Seat};
use engine_core::events::Event;
use engine_core::testing::Scenario;
use engine_core::view::ObjectView;
use engine_core::zones::Zone;
use engine_core::{Agent, ChoiceKind, GameConfig, GameState, ObjectId, OptionDesc, PlayerId};
use harness::script::Script;
use harness::{forge_test_blockers, forge_test_catalog};
use knowledge::Model;

const P0: PlayerId = PlayerId(0);
const P1: PlayerId = PlayerId(1);
const P2: PlayerId = PlayerId(2);

fn spell(name: &str, cost: &str, kind: &str, rest: &str, oracle: &str) -> String {
    format!("Name:{name}\nManaCost:{cost}\nTypes:{kind}\n{rest}\nOracle:{oracle}")
}

fn creature(name: &str, cost: &str, pt: &str) -> String {
    format!("Name:{name}\nManaCost:{cost}\nTypes:Creature Beast\nPT:{pt}\nOracle:")
}

fn bear() -> String {
    creature("Test Bear", "1 G", "2/2")
}

fn ox() -> String {
    creature("Test Ox", "3 G", "4/4")
}

/// "Target opponent reveals their hand. You choose a nonland card from it. That player
/// discards that card."
fn peek() -> String {
    spell(
        "Test Mind Peek",
        "B",
        "Sorcery",
        "A:SP$ Discard | ValidTgts$ Opponent | Mode$ RevealYouChoose | DiscardValid$ Card.nonLand | NumCards$ 1 | SpellDescription$ Text.",
        "Target opponent reveals their hand. You choose a nonland card from it. That player discards that card.",
    )
}

/// "Look at target player's hand and choose a card from it. That player discards that card."
fn glance() -> String {
    spell(
        "Test Mind Glance",
        "B",
        "Sorcery",
        "A:SP$ Discard | ValidTgts$ Player | Mode$ LookYouChoose | DiscardValid$ Card.nonLand | NumCards$ 1 | SpellDescription$ Text.",
        "Look at target player's hand and choose a nonland card from it. That player discards that card.",
    )
}

/// "Target player puts a card from their hand on top of their library" (D-116: the target
/// chooses, from their own hand).
fn tuck() -> String {
    spell(
        "Test Hand Tuck",
        "U",
        "Sorcery",
        "A:SP$ ChangeZone | Origin$ Hand | Destination$ Library | LibraryPosition$ 0 | ValidTgts$ Player | Chooser$ Targeted | ChangeNum$ 1 | Mandatory$ True | SpellDescription$ Text.",
        "Target player puts a card from their hand on top of their library.",
    )
}

/// Three players; P0 to play in their precombat main phase with Swamps and Islands.
fn build(cards: &[String], setup: impl FnOnce(&mut Scenario)) -> (GameState, Script) {
    build_seeded(7, cards, setup)
}

fn build_seeded(
    seed: u64,
    cards: &[String],
    setup: impl FnOnce(&mut Scenario),
) -> (GameState, Script) {
    let cards: Vec<&str> = cards.iter().map(String::as_str).collect();
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&cards, &[]),
        seed,
    );
    sc.cards(
        P0,
        Zone::Battlefield,
        &["Swamp", "Swamp", "Island", "Island"],
    );
    setup(&mut sc);
    for p in [P0, P1, P2] {
        sc.library(p, "Forest", 10);
    }
    let st = sc.build();
    (st.clone(), Script::new(st))
}

fn is_card(s: &Script, o: &OptionDesc, name: &str) -> bool {
    matches!(o, OptionDesc::Card { card } if s.name(*card) == name)
}

fn names(s: &Script, ids: &[ObjectId]) -> Vec<String> {
    let mut v: Vec<String> = ids.iter().map(|id| s.name(*id)).collect();
    v.sort();
    v
}

fn view_names(l: &[ObjectView]) -> Vec<String> {
    let mut v: Vec<String> = l.iter().map(|o| o.name.clone()).collect();
    v.sort();
    v
}

fn settle(s: &mut Script) {
    for _ in 0..20 {
        if s.st.stack.is_empty()
            || s.next
                .as_ref()
                .is_none_or(|d| d.kind != ChoiceKind::Priority)
        {
            return;
        }
        s.pass_all();
        if s.st.stack.is_empty() {
            return;
        }
    }
    panic!("the stack did not empty");
}

/// What `seat` was told of every event so far (its `EventView` from the start), each event
/// also checked against the knowledge model.
fn told(start: &GameState, s: &Script, seat: Seat) -> Vec<Event> {
    let mut v = EventView::new(start, seat);
    let mut m = Model::new(start, seat);
    let mut out = Vec::new();
    for e in &s.events {
        let t = v.redact(std::slice::from_ref(e));
        m.check(e, &t);
        out.extend(t);
    }
    m.check_view(&s.st, &engine_core::seat_view(&s.st, seat));
    out
}

fn identified(events: &[Event]) -> Vec<ObjectId> {
    events
        .iter()
        .filter_map(|e| match e {
            Event::Identified { object, .. } => Some(*object),
            _ => None,
        })
        .collect()
}

fn hand_of(s: &Script, p: PlayerId) -> Vec<ObjectId> {
    s.st.zones.hands[p.index()].clone()
}

// ---------------------------------------------------------------------------------------
// 1. Reveal a hand, another player chooses, discard

// CR 701.9b (2026-11-06): "Some effects … allow another player to choose which card is
// discarded"; 701.20a: revealing shows the card to all players. The whole hand is shown —
// the land the choice may not take too — and only nonland cards are offered.
#[test]
fn the_caster_chooses_a_nonland_card_from_the_revealed_hand() {
    let (_, mut s) = build(&[peek(), bear(), ox()], |sc| {
        sc.card(P0, Zone::Hand, "Test Mind Peek");
        sc.cards(P1, Zone::Hand, &["Test Bear", "Forest", "Test Ox"]);
    });
    let hand = hand_of(&s, P1);
    s.cast("Test Mind Peek").target_player(P1).pay().pass_all();
    assert_eq!(s.who(), P0, "the caster chooses");
    assert_eq!(s.kind(), ChoiceKind::DiscardFor { player: P1 });
    let offered: Vec<String> = s.options().iter().map(|o| s.describe(o)).collect();
    assert_eq!(offered, ["Test Bear", "Test Ox"], "nonland cards only");
    assert!(
        s.events.iter().any(
            |e| matches!(e, Event::Revealed { player, cards } if *player == P1 && *cards == hand)
        ),
        "P1 revealed their whole hand"
    );
    s.pick("Test Ox", |s, o| is_card(s, o, "Test Ox"));
    settle(&mut s);
    assert!(s.find(P1, Zone::Graveyard, "Test Ox").is_some());
    assert_eq!(
        names(&s, &hand_of(&s, P1)),
        ["Forest", "Test Bear"],
        "the rest stays"
    );
    // It is P1's discard (CR 701.9a: from its owner's hand to that player's graveyard).
    assert_eq!(
        s.count(|e| matches!(e, Event::Discarded { player, .. } if *player == P1)),
        1
    );
    // CR 701.20a: once discarded, the reveal is over for the cards still in the hand.
    let ended: Vec<ObjectId> = s
        .events
        .iter()
        .filter_map(|e| match e {
            Event::NoLongerRevealed { cards } => Some(cards.clone()),
            _ => None,
        })
        .flatten()
        .collect();
    assert_eq!(names(&s, &ended), ["Forest", "Test Bear"]);
}

// CR 701.20a: every player sees the revealed hand — a third player and a spectator are told
// each card (`Identified`), the land the choice can't take too; the decision itself goes to
// the chooser only, who sees the whole hand in `revealed`; every seat is told who decides.
#[test]
fn every_seat_sees_a_revealed_hand_and_only_the_chooser_gets_the_decision() {
    let (start, mut s) = build(&[peek(), bear(), ox()], |sc| {
        sc.card(P0, Zone::Hand, "Test Mind Peek");
        sc.cards(P1, Zone::Hand, &["Test Bear", "Forest", "Test Ox"]);
    });
    let hand = hand_of(&s, P1);
    s.cast("Test Mind Peek").target_player(P1).pay().pass_all();
    let d = s.decision().clone();
    for seat in [Seat::Player(P2), Seat::Spectator, Seat::Player(P0)] {
        let t = told(&start, &s, seat);
        let ids = identified(&t);
        for c in &hand {
            assert!(ids.contains(c), "{seat:?} is told {}", s.name(*c));
        }
        assert!(
            t.iter()
                .any(|e| matches!(e, Event::Revealed { cards, .. } if *cards == hand))
        );
        let v = engine_core::seat_view(&s.st, seat);
        assert_eq!(v.waiting, Some((P0, ChoiceKind::DiscardFor { player: P1 })));
        if seat == Seat::Player(P0) {
            assert_eq!(v.decision.as_ref(), Some(&d));
            assert_eq!(
                view_names(&v.revealed),
                ["Forest", "Test Bear", "Test Ox"],
                "the chooser sees all of it while choosing"
            );
        } else {
            assert!(v.decision.is_none(), "{seat:?} gets no options");
            assert!(v.revealed.is_empty());
        }
    }
}

// CR 701.20a, 402.3: the reveal lasts for the part of the effect the cards matter to. When it
// is over, a card left in the hand can't be followed: put on top of the library later, a
// third player — and the player who chose — are told that a card moved, not which.
#[test]
fn after_the_reveal_a_card_left_in_the_hand_is_hidden_again() {
    let (start, mut s) = build(&[peek(), tuck(), bear(), ox()], |sc| {
        sc.cards(P0, Zone::Hand, &["Test Mind Peek", "Test Hand Tuck"]);
        sc.cards(P1, Zone::Hand, &["Test Bear", "Test Ox"]);
    });
    s.cast("Test Mind Peek").target_player(P1).pay().pass_all();
    s.pick("Test Ox", |s, o| is_card(s, o, "Test Ox"));
    settle(&mut s);
    let bear = s.find(P1, Zone::Hand, "Test Bear").unwrap();
    s.cast("Test Hand Tuck").target_player(P1).pay().pass_all();
    // P1 chooses, from their own hidden hand (asked even with one card, D-117).
    s.pick("Test Bear", |s, o| is_card(s, o, "Test Bear"));
    settle(&mut s);
    assert_eq!(
        s.st.zones.libraries[1].last().map(|t| s.name(*t)),
        Some("Test Bear".into())
    );
    for seat in [Seat::Player(P2), Seat::Player(P0), Seat::Spectator] {
        let t = told(&start, &s, seat);
        let moved = t
            .iter()
            .rev()
            .find(|e| {
                matches!(
                    e,
                    Event::MovedUnseen {
                        from: Zone::Hand,
                        to: Zone::Library,
                        ..
                    }
                )
            })
            .unwrap_or_else(|| panic!("{seat:?} is told of the move"));
        assert!(
            matches!(moved, Event::MovedUnseen { old, new, .. } if *old == HIDDEN && *new == HIDDEN),
            "{seat:?} can't tell which card it was: {moved:?}"
        );
        assert!(
            !t.iter()
                .any(|e| object_named(e, bear) && matches!(e, Event::ZoneChange { .. }))
        );
    }
}

fn object_named(e: &Event, id: ObjectId) -> bool {
    engine_core::client::object_ids(e).contains(&id)
}

// CR 701.20a / 608.2d: with no card the choice may take, nothing is chosen or discarded —
// but the hand was revealed all the same.
#[test]
fn with_no_legal_card_the_hand_is_revealed_and_nothing_is_discarded() {
    let (start, mut s) = build(&[peek()], |sc| {
        sc.card(P0, Zone::Hand, "Test Mind Peek");
        sc.cards(P1, Zone::Hand, &["Forest", "Forest"]);
    });
    s.cast("Test Mind Peek").target_player(P1).pay().pass_all();
    settle(&mut s);
    assert_eq!(s.st.zones.hands[1].len(), 2);
    assert_eq!(s.count(|e| matches!(e, Event::Discarded { .. })), 0);
    assert_eq!(
        s.count(|e| matches!(e, Event::Revealed { player, .. } if *player == P1)),
        1
    );
    assert!(
        s.answered
            .iter()
            .all(|d| !matches!(d.kind, ChoiceKind::DiscardFor { .. })),
        "nothing to choose"
    );
    let t = told(&start, &s, Seat::Player(P2));
    assert_eq!(
        identified(&t)
            .iter()
            .filter(|c| s.st.zones.hands[1].contains(c))
            .count(),
        2
    );
}

// CR 701.20e: "look at" shows the cards only to the player who looks. A third player and a
// spectator learn how many (`LookedAt` with `HIDDEN` ids), not which: no `Identified`, no
// `revealed`, and nothing in the waiting decision's kind.
#[test]
fn a_hand_looked_at_is_shown_to_the_chooser_only() {
    let (start, mut s) = build(&[glance(), bear(), ox()], |sc| {
        sc.card(P0, Zone::Hand, "Test Mind Glance");
        sc.cards(P1, Zone::Hand, &["Test Bear", "Forest", "Test Ox"]);
    });
    let hand = hand_of(&s, P1);
    s.cast("Test Mind Glance")
        .target_player(P1)
        .pay()
        .pass_all();
    assert_eq!(s.kind(), ChoiceKind::DiscardFor { player: P1 });
    assert_eq!(
        s.count(|e| matches!(e, Event::Revealed { .. })),
        0,
        "not revealed"
    );
    let me = told(&start, &s, Seat::Player(P0));
    assert!(me.iter().any(
        |e| matches!(e, Event::LookedAt { player, cards } if *player == P0 && *cards == hand)
    ));
    for c in &hand {
        assert!(identified(&me).contains(c));
    }
    let v = engine_core::seat_view(&s.st, Seat::Player(P0));
    assert_eq!(view_names(&v.revealed), ["Forest", "Test Bear", "Test Ox"]);
    for seat in [Seat::Player(P2), Seat::Spectator] {
        let t = told(&start, &s, seat);
        let looked = t
            .iter()
            .find_map(|e| match e {
                Event::LookedAt { player, cards } => Some((*player, cards.clone())),
                _ => None,
            })
            .expect("told that P0 looked");
        assert_eq!(
            looked,
            (P0, vec![HIDDEN; 3]),
            "{seat:?}: how many, not which"
        );
        assert!(identified(&t).iter().all(|c| !hand.contains(c)), "{seat:?}");
        let v = engine_core::seat_view(&s.st, seat);
        assert!(v.decision.is_none() && v.revealed.is_empty());
        assert_eq!(v.waiting, Some((P0, ChoiceKind::DiscardFor { player: P1 })));
        let json = serde_json::to_string(&v).unwrap();
        assert!(
            !json.contains("Test Ox") && !json.contains("Test Bear"),
            "{seat:?}"
        );
    }
    // The owner of the hand knows their own cards, and is not told the chooser's options.
    let owner = engine_core::seat_view(&s.st, Seat::Player(P1));
    assert!(owner.decision.is_none() && owner.revealed.is_empty());
    s.pick("Test Bear", |s, o| is_card(s, o, "Test Bear"));
    settle(&mut s);
    // Discarded: public now, to everyone (CR 400.2).
    let bear = s.find(P1, Zone::Graveyard, "Test Bear").unwrap();
    let t = told(&start, &s, Seat::Player(P2));
    assert!(identified(&t).contains(&bear));
}

// CR 701.20e with nothing to choose: the chooser still looked (the event is the only place
// it learns the hand, since no decision is asked).
#[test]
fn looking_at_a_hand_with_nothing_to_take_still_shows_it_to_the_chooser() {
    let (start, mut s) = build(&[glance()], |sc| {
        sc.card(P0, Zone::Hand, "Test Mind Glance");
        sc.cards(P1, Zone::Hand, &["Forest", "Island"]);
    });
    let hand = hand_of(&s, P1);
    s.cast("Test Mind Glance")
        .target_player(P1)
        .pay()
        .pass_all();
    // Asked all the same, with nothing to pick (the hand is hidden from the others).
    assert_eq!(s.kind(), ChoiceKind::DiscardFor { player: P1 });
    assert!(s.options().is_empty());
    let me = told(&start, &s, Seat::Player(P0));
    for c in &hand {
        assert!(identified(&me).contains(c), "P0 saw {}", s.name(*c));
    }
    s.respond(engine_core::Response::Pick(vec![]));
    settle(&mut s);
    let other = told(&start, &s, Seat::Player(P2));
    assert!(identified(&other).iter().all(|c| !hand.contains(c)));
    assert_eq!(s.count(|e| matches!(e, Event::Discarded { .. })), 0);
}

// The heuristic agent answers a choice of another player's discard from its view alone: the
// options are in `revealed`; it takes the most expensive card.
#[test]
fn the_heuristic_agent_takes_the_most_expensive_card_of_a_revealed_hand() {
    let (_, mut s) = build(&[peek(), bear(), ox()], |sc| {
        sc.card(P0, Zone::Hand, "Test Mind Peek");
        sc.cards(P1, Zone::Hand, &["Test Bear", "Forest", "Test Ox"]);
    });
    s.cast("Test Mind Peek").target_player(P1).pay().pass_all();
    let view = engine_core::seat_view(&s.st, Seat::Player(P0));
    let d = s.decision().clone();
    let mut ai = ai::HeuristicAgent::new(1, s.st.catalog.clone());
    let r = ai.decide(&view, &d);
    s.respond(r);
    settle(&mut s);
    assert!(s.find(P1, Zone::Graveyard, "Test Ox").is_some());
}

// The compiled text says what the card does.
#[test]
fn the_text_of_a_reveal_and_a_look() {
    assert_eq!(
        text_of(&peek()),
        "Target opponent reveals their hand. You choose a nonland card from it. That player discards that card."
    );
    assert_eq!(
        text_of(&glance()),
        "Look at target player's hand and choose a nonland card from it. That player discards that card."
    );
}

fn text_of(card: &str) -> String {
    let cat = forge_test_catalog(&[card], &[]);
    let name = card.lines().next().unwrap().trim_start_matches("Name:");
    let id = cat.find(name).unwrap();
    card_model::describe::rules_text_in(cat.get(id), &|k| cat.find(k).map(|t| cat.get(t))).join(" ")
}

// D-089, D-117: the card's own text decides between revealing and looking; a script whose
// mode says the other is not compiled (Forge shows the hand to the chooser either way).
#[test]
fn a_script_that_reveals_where_the_card_looks_is_not_compiled() {
    let card = spell(
        "Test Mixed Peek",
        "B",
        "Sorcery",
        "A:SP$ Discard | ValidTgts$ Opponent | Mode$ RevealYouChoose | NumCards$ 1 | SpellDescription$ Text.",
        "Look at target opponent's hand and choose a card from it. That player discards that card.",
    );
    assert!(
        forge_test_blockers(&card)
            .iter()
            .any(|b| b == "Discard:look or reveal differs from the card"),
        "{:?}",
        forge_test_blockers(&card)
    );
}

// Forge's "reveal N cards from their hand" first (`RevealNumber$`) is not built: named.
#[test]
fn revealing_some_cards_of_a_hand_is_not_built() {
    let card = spell(
        "Test Partial Peek",
        "B",
        "Sorcery",
        "A:SP$ Discard | ValidTgts$ Player | Mode$ RevealYouChoose | RevealNumber$ 3 | NumCards$ 1 | SpellDescription$ Text.",
        "Target player reveals three cards from their hand and you choose one of them. That player discards that card.",
    );
    assert!(
        forge_test_blockers(&card)
            .iter()
            .any(|b| b == "param:Discard.RevealNumber"),
        "{:?}",
        forge_test_blockers(&card)
    );
}

// "Reveals their hand and discards all nonland cards" (Forge's `RevealDiscardAll`, CR
// 701.20a): every card shown, the nonland ones discarded at once, the rest hidden again.
#[test]
fn a_revealed_hand_discards_every_card_that_matches() {
    let purge = spell(
        "Test Purge",
        "3 U",
        "Sorcery",
        "A:SP$ Discard | ValidTgts$ Player | Mode$ RevealDiscardAll | DiscardValid$ Card.nonLand | SpellDescription$ Text.",
        "Target player reveals their hand and discards all nonland cards.",
    );
    assert_eq!(
        text_of(&purge),
        "Target player reveals their hand and discards all nonland cards."
    );
    let (start, mut s) = build(&[purge, bear(), ox()], |sc| {
        sc.card(P0, Zone::Hand, "Test Purge");
        sc.cards(P1, Zone::Hand, &["Test Bear", "Forest", "Test Ox"]);
    });
    let hand = hand_of(&s, P1);
    s.cast("Test Purge")
        .target_player(P1)
        .pay()
        .pass_all()
        .keep_graveyard_order();
    settle(&mut s);
    assert_eq!(names(&s, &hand_of(&s, P1)), ["Forest"]);
    assert_eq!(
        s.count(|e| matches!(e, Event::Discarded { player, .. } if *player == P1)),
        2
    );
    let t = told(&start, &s, Seat::Player(P2));
    for c in &hand {
        assert!(identified(&t).contains(c));
    }
    assert!(
        s.events
            .iter()
            .any(|e| matches!(e, Event::NoLongerRevealed { cards } if cards.len() == 1))
    );
}

// ---------------------------------------------------------------------------------------
// 2. Random picks

/// "Target player discards two cards at random."
fn hymn() -> String {
    spell(
        "Test Random Hymn",
        "B B",
        "Sorcery",
        "A:SP$ Discard | ValidTgts$ Player | NumCards$ 2 | Mode$ Random | SpellDescription$ Text.",
        "Target player discards two cards at random.",
    )
}

fn four_cards() -> Vec<String> {
    vec![
        hymn(),
        bear(),
        ox(),
        creature("Test Elk", "2 G", "3/3"),
        creature("Test Yak", "4 G", "5/5"),
    ]
}

/// P1's hand after "discards two cards at random", for a seed.
fn hymn_leaves(seed: u64) -> (Vec<String>, Script, GameState) {
    let (start, mut s) = build_seeded(seed, &four_cards(), |sc| {
        sc.card(P0, Zone::Hand, "Test Random Hymn");
        sc.cards(
            P1,
            Zone::Hand,
            &["Test Bear", "Test Ox", "Test Elk", "Test Yak"],
        );
    });
    s.cast("Test Random Hymn")
        .target_player(P1)
        .pay()
        .pass_all();
    settle(&mut s);
    (names(&s, &hand_of(&s, P1)), s, start)
}

// CR 701.9b (2026-11-06): "Some effects … require a random discard." Nobody chooses (no
// decision), nobody looks (no reveal, no look), and two of the four cards are discarded.
#[test]
fn a_random_discard_asks_nobody_and_shows_nothing_before_it() {
    assert_eq!(
        text_of(&hymn()),
        "Target player discards two cards at random."
    );
    let (left, s, start) = hymn_leaves(7);
    assert_eq!(left.len(), 2);
    assert_eq!(
        s.count(|e| matches!(e, Event::Discarded { player, .. } if *player == P1)),
        2
    );
    assert!(
        s.answered.iter().all(|d| matches!(
            d.kind,
            ChoiceKind::Priority | ChoiceKind::ChooseTargets { .. } | ChoiceKind::PayMana
        )),
        "nobody chooses: {:?}",
        s.answered.iter().map(|d| d.kind).collect::<Vec<_>>()
    );
    assert_eq!(
        s.count(|e| matches!(
            e,
            Event::Revealed { .. } | Event::LookedAt { .. } | Event::SearchedLibrary { .. }
        )),
        0
    );
    // A third seat learns the two cards only as they arrive in the graveyard (CR 400.2).
    let t = told(&start, &s, Seat::Player(P2));
    let gone: Vec<ObjectId> = s.st.zones.graveyards[1].clone();
    for (i, e) in t.iter().enumerate() {
        if let Event::Identified { object, .. } = e
            && gone.contains(object)
        {
            assert!(
                matches!(
                    t[i - 1],
                    Event::ZoneChange {
                        to: Zone::Graveyard,
                        ..
                    } | Event::MovedUnseen {
                        to: Zone::Graveyard,
                        ..
                    }
                ),
                "named only by the move that makes it public: {:?}",
                t[i - 1]
            );
        }
    }
    let still: Vec<ObjectId> = hand_of(&s, P1);
    assert!(
        identified(&t).iter().all(|c| !still.contains(c)),
        "the rest stays hidden"
    );
}

// Invariant 1 (D-117): the pick comes from the game's random stream only — the same seed
// picks the same cards, a saved and reloaded game picks them too, and other seeds pick
// others (it is not "the first two").
#[test]
fn a_random_pick_is_the_seeds_and_survives_save_and_load() {
    let (a, _, _) = hymn_leaves(11);
    let (b, _, _) = hymn_leaves(11);
    assert_eq!(a, b, "same seed, same pick");
    let picks: std::collections::BTreeSet<Vec<String>> =
        (0..12).map(|seed| hymn_leaves(seed).0).collect();
    assert!(
        picks.len() > 1,
        "different seeds pick differently: {picks:?}"
    );
    // Saved before the spell resolves and loaded again: the same cards are discarded.
    let (_, mut s) = build_seeded(5, &four_cards(), |sc| {
        sc.card(P0, Zone::Hand, "Test Random Hymn");
        sc.cards(
            P1,
            Zone::Hand,
            &["Test Bear", "Test Ox", "Test Elk", "Test Yak"],
        );
    });
    s.cast("Test Random Hymn").target_player(P1).pay();
    let saved = serde_json::to_string(&s.st).unwrap();
    let mut copy = s.st.clone();
    s.pass_all();
    settle(&mut s);
    let direct = names(&s, &hand_of(&s, P1));
    let mut loaded: GameState = serde_json::from_str(&saved).unwrap();
    loaded.catalog = s.st.catalog.clone();
    for st in [&mut loaded, &mut copy] {
        // Every player passes: the spell resolves.
        for _ in 0..3 {
            if st.stack.is_empty() {
                break;
            }
            engine_core::step(st, engine_core::Response::Pick(vec![0])).unwrap();
        }
        let left: Vec<String> = {
            let mut v: Vec<String> = st.zones.hands[1]
                .iter()
                .map(|c| st.card_def(*c).name.clone())
                .collect();
            v.sort();
            v
        };
        assert_eq!(left, direct, "loaded or cloned, the same pick");
    }
}

// CR 608.2e, 101.4: "each player discards a card at random" — every player's card is picked,
// then all are discarded at once.
#[test]
fn each_player_discards_at_random_at_once() {
    let inquiry = spell(
        "Test Random Inquiry",
        "R",
        "Sorcery",
        "A:SP$ Discard | Defined$ Player | Mode$ Random | NumCards$ 1 | SpellDescription$ Text.",
        "Each player discards a card at random.",
    );
    assert_eq!(text_of(&inquiry), "Each player discards a card at random.");
    let (_, mut s) = build(&[inquiry, bear(), ox()], |sc| {
        sc.cards(P0, Zone::Battlefield, &["Mountain"]);
        sc.cards(P0, Zone::Hand, &["Test Random Inquiry", "Test Bear"]);
        sc.cards(P1, Zone::Hand, &["Test Bear", "Test Ox"]);
        sc.cards(P2, Zone::Hand, &["Test Ox"]);
    });
    s.cast("Test Random Inquiry").pay().pass_all();
    settle(&mut s);
    for (p, left) in [(P0, 0), (P1, 1), (P2, 0)] {
        assert_eq!(s.st.zones.hands[p.index()].len(), left, "{p:?}");
    }
    let moves = s.count(|e| {
        matches!(
            e,
            Event::ZoneChange {
                from: Zone::Hand,
                to: Zone::Graveyard,
                ..
            }
        )
    });
    assert_eq!(moves, 3);
}

// "Return a creature card at random from your graveyard to your hand" (Forge's `AtRandom$`):
// among the cards that qualify only, nobody choosing.
#[test]
fn a_card_returned_at_random_is_one_that_qualifies() {
    let raise = spell(
        "Test Random Raise",
        "B",
        "Sorcery",
        "A:SP$ ChangeZone | Origin$ Graveyard | Destination$ Hand | ChangeType$ Creature.YouCtrl | Hidden$ True | AtRandom$ True | SpellDescription$ Text.",
        "Return a creature card at random from your graveyard to your hand.",
    );
    assert_eq!(
        text_of(&raise),
        "Put a creature card you own at random from your graveyard into your hand."
    );
    for seed in 0..6 {
        let (_, mut s) = build_seeded(seed, &[raise.clone(), bear(), ox()], |sc| {
            sc.card(P0, Zone::Hand, "Test Random Raise");
            sc.cards(
                P0,
                Zone::Graveyard,
                &["Forest", "Test Bear", "Island", "Test Ox"],
            );
        });
        s.cast("Test Random Raise").pay().pass_all();
        settle(&mut s);
        let back = names(&s, &hand_of(&s, P0));
        assert!(
            back == ["Test Bear"] || back == ["Test Ox"],
            "seed {seed}: a creature card came back: {back:?}"
        );
        assert!(s.answered.iter().all(|d| d.kind != ChoiceKind::ChooseCards));
    }
}

// "Exile a card at random from target opponent's hand": the activator picks nothing, sees
// nothing; the card is public once exiled.
#[test]
fn a_card_exiled_at_random_from_a_hand_is_seen_only_once_exiled() {
    let snatch = spell(
        "Test Random Snatch",
        "U",
        "Sorcery",
        "A:SP$ ChangeZone | Origin$ Hand | Destination$ Exile | ValidTgts$ Opponent | DefinedPlayer$ Targeted | Chooser$ You | ChangeType$ Card | ChangeNum$ 1 | AtRandom$ True | Hidden$ True | SpellDescription$ Text.",
        "Exile a card at random from target opponent's hand.",
    );
    assert_eq!(
        text_of(&snatch),
        "Exile a card at random from target opponent's hand."
    );
    let (start, mut s) = build(&[snatch, bear(), ox()], |sc| {
        sc.card(P0, Zone::Hand, "Test Random Snatch");
        sc.cards(P1, Zone::Hand, &["Test Bear", "Test Ox"]);
    });
    s.cast("Test Random Snatch")
        .target_player(P1)
        .pay()
        .pass_all();
    settle(&mut s);
    assert_eq!(s.st.zones.hands[1].len(), 1);
    assert_eq!(s.st.zones.exile.len(), 1);
    for seat in [Seat::Player(P0), Seat::Player(P2)] {
        let t = told(&start, &s, seat);
        let left = hand_of(&s, P1);
        assert!(identified(&t).iter().all(|c| !left.contains(c)), "{seat:?}");
        assert!(identified(&t).contains(&s.st.zones.exile[0]));
    }
}

// The card says "at random", or the script's random pick is not compiled.
#[test]
fn a_random_pick_the_card_doesnt_make_is_not_compiled() {
    let card = spell(
        "Test Odd Hymn",
        "B",
        "Sorcery",
        "A:SP$ Discard | ValidTgts$ Player | NumCards$ 1 | Mode$ Random | SpellDescription$ Text.",
        "Target player discards a card.",
    );
    assert!(
        forge_test_blockers(&card)
            .iter()
            .any(|b| b == "Discard:at random differs from the card")
    );
}

// ---------------------------------------------------------------------------------------
// 3. Choosing from another player's hand or library and moving the card elsewhere

/// "Target opponent reveals their hand. You choose a nonland card from it and exile that
/// card."
fn castigate() -> String {
    spell(
        "Test Castigation",
        "W B",
        "Sorcery",
        "A:SP$ ChangeZone | Origin$ Hand | Destination$ Exile | DefinedPlayer$ Targeted | ValidTgts$ Opponent | Chooser$ You | ChangeType$ Card.nonLand | ChangeNum$ 1 | IsCurse$ True | Mandatory$ True | SpellDescription$ Text.",
        "Target opponent reveals their hand. You choose a nonland card from it and exile that card.",
    )
}

// CR 701.20a, 608.2d: the hand is shown to every player, the caster chooses among its nonland
// cards (one must be chosen: nothing says "may"), and the card is exiled.
#[test]
fn the_caster_exiles_a_card_from_a_revealed_hand() {
    assert_eq!(
        text_of(&castigate()),
        "Target opponent reveals their hand. You choose a nonland card from it and exile that card."
    );
    let (start, mut s) = build(&[castigate(), bear(), ox()], |sc| {
        sc.cards(P0, Zone::Battlefield, &["Plains"]);
        sc.card(P0, Zone::Hand, "Test Castigation");
        sc.cards(P1, Zone::Hand, &["Test Bear", "Forest", "Test Ox"]);
    });
    let hand = hand_of(&s, P1);
    s.cast("Test Castigation")
        .target_player(P1)
        .pay()
        .pass_all();
    assert_eq!(s.who(), P0);
    assert_eq!(
        s.kind(),
        ChoiceKind::ChooseFrom {
            owner: P1,
            zone: Zone::Hand
        }
    );
    assert!(matches!(
        s.decision().prim,
        engine_core::Primitive::PickN { min: 1, max: 1 }
    ));
    let t = told(&start, &s, Seat::Player(P2));
    for c in &hand {
        assert!(identified(&t).contains(c), "P2 sees {}", s.name(*c));
    }
    s.pick("Test Ox", |s, o| is_card(s, o, "Test Ox"));
    settle(&mut s);
    let exiled: Vec<String> = s.st.zones.exile.iter().map(|c| s.name(*c)).collect();
    assert_eq!(exiled, ["Test Ox"]);
    assert_eq!(
        s.count(|e| matches!(e, Event::Discarded { .. })),
        0,
        "exiled, not discarded"
    );
}

// CR 701.20e: "look at target opponent's hand. You may exile a nonland card from it" — the
// chooser may take none; nobody else learns the hand.
#[test]
fn a_hand_looked_at_may_lose_a_card_to_exile() {
    let peek = spell(
        "Test Bat Peek",
        "1 B",
        "Sorcery",
        "A:SP$ ChangeZone | Origin$ Hand | Destination$ Exile | ValidTgts$ Opponent | Chooser$ You | ChangeType$ Card.nonLand | ChangeNum$ 1 | IsCurse$ True | SpellDescription$ Text.",
        "Look at target opponent's hand. You may exile a nonland card from it.",
    );
    assert_eq!(
        text_of(&peek),
        "Look at target opponent's hand. You may exile a nonland card from it."
    );
    let (start, mut s) = build(&[peek, bear(), ox()], |sc| {
        sc.card(P0, Zone::Hand, "Test Bat Peek");
        sc.cards(P1, Zone::Hand, &["Test Bear", "Test Ox"]);
    });
    let hand = hand_of(&s, P1);
    s.cast("Test Bat Peek").target_player(P1).pay().pass_all();
    assert!(matches!(
        s.decision().prim,
        engine_core::Primitive::PickN { min: 0, max: 1 }
    ));
    let t = told(&start, &s, Seat::Player(P2));
    assert!(identified(&t).iter().all(|c| !hand.contains(c)));
    assert!(t.iter().any(|e| matches!(
        e,
        Event::LookedAt { player, cards } if *player == P0 && cards.iter().all(|c| *c == HIDDEN)
    )));
    s.respond(engine_core::Response::Pick(vec![]));
    settle(&mut s);
    assert_eq!(s.st.zones.hands[1].len(), 2, "none taken");
}

// CR 701.20e, 401.4: "look at target player's hand and choose two cards from it. Put them on
// top of that player's library in any order" — the chooser orders them; a third player is
// told two cards moved from hand to library, not which.
#[test]
fn cards_looked_at_and_put_on_a_library_stay_hidden_from_others() {
    let memories = spell(
        "Test Painful Recall",
        "2 B B",
        "Sorcery",
        "A:SP$ ChangeZone | ValidTgts$ Player | Origin$ Hand | Destination$ Library | ChangeType$ Card | ChangeNum$ 2 | LibraryPosition$ 0 | IsCurse$ True | Mandatory$ True | SpellDescription$ Text.",
        "Look at target player's hand and choose two cards from it. Put them on top of that player's library in any order.",
    );
    assert_eq!(
        text_of(&memories),
        "Look at target player's hand. You choose two cards from it and put those cards on top of that player's library in any order."
    );
    let (start, mut s) = build(&[memories, bear(), ox()], |sc| {
        sc.cards(P0, Zone::Battlefield, &["Swamp"]);
        sc.card(P0, Zone::Hand, "Test Painful Recall");
        sc.cards(P1, Zone::Hand, &["Test Bear", "Forest", "Test Ox"]);
    });
    s.cast("Test Painful Recall")
        .target_player(P1)
        .pay()
        .pass_all();
    assert_eq!(
        s.kind(),
        ChoiceKind::ChooseFrom {
            owner: P1,
            zone: Zone::Hand
        }
    );
    let bear = s
        .options()
        .iter()
        .position(|o| is_card(&s, o, "Test Bear"))
        .unwrap();
    let ox = s
        .options()
        .iter()
        .position(|o| is_card(&s, o, "Test Ox"))
        .unwrap();
    s.respond(engine_core::Response::Pick(vec![bear, ox]));
    assert_eq!(s.who(), P0, "the chooser orders them");
    assert_eq!(s.kind(), ChoiceKind::ScryOrder);
    let first = s
        .options()
        .iter()
        .position(|o| is_card(&s, o, "Test Ox"))
        .unwrap();
    s.respond(engine_core::Response::Order(vec![first, 1 - first]));
    settle(&mut s);
    assert_eq!(
        s.st.zones.libraries[1].last().map(|c| s.name(*c)),
        Some("Test Ox".into())
    );
    let t = told(&start, &s, Seat::Player(P2));
    let unseen = t
        .iter()
        .filter(|e| {
            matches!(
                e,
                Event::MovedUnseen { old, new, from: Zone::Hand, to: Zone::Library, .. }
                    if *old == HIDDEN && *new == HIDDEN
            )
        })
        .count();
    assert_eq!(unseen, 2);
}

/// "Search target player's library for a card and exile it. Then that player shuffles."
fn extract() -> String {
    spell(
        "Test Extraction",
        "U",
        "Sorcery",
        "A:SP$ ChangeZone | Origin$ Library | Destination$ Exile | ValidTgts$ Player | ChangeType$ Card | ChangeNum$ 1 | IsCurse$ True | SpellDescription$ Text.",
        "Search target player's library for a card and exile it. Then that player shuffles.",
    )
}

fn found_by(t: &[Event]) -> Option<(PlayerId, Vec<ObjectId>)> {
    t.iter().find_map(|e| match e {
        Event::SearchFound { player, cards } => Some((*player, cards.clone())),
        _ => None,
    })
}

// CR 701.23a, 701.23d, 701.24a: the searcher looks at all of another player's library (in
// `revealed`, theirs alone), must find "a card" (a plain quantity), exiles it; the owner
// shuffles, which ends what the searcher knew of that library. A third seat is told who
// searched whose library and that one card was found — not which, until it is exiled.
#[test]
fn searching_another_players_library() {
    assert_eq!(
        text_of(&extract()),
        "Search target player's library for a card and exile it. Then that player shuffles."
    );
    let (start, mut s) = build(&[extract(), ox()], |sc| {
        sc.card(P0, Zone::Hand, "Test Extraction");
        sc.card(P1, Zone::Library, "Test Ox");
    });
    s.cast("Test Extraction").target_player(P1).pay().pass_all();
    let kind = ChoiceKind::ChooseFrom {
        owner: P1,
        zone: Zone::Library,
    };
    assert_eq!(s.who(), P0);
    assert_eq!(s.kind(), kind);
    assert!(matches!(
        s.decision().prim,
        engine_core::Primitive::PickN { min: 1, max: 1 }
    ));
    let me = engine_core::seat_view(&s.st, Seat::Player(P0));
    assert_eq!(
        me.revealed.len(),
        s.st.zones.libraries[1].len(),
        "the whole library"
    );
    for seat in [Seat::Player(P1), Seat::Player(P2), Seat::Spectator] {
        let v = engine_core::seat_view(&s.st, seat);
        assert!(v.revealed.is_empty() && v.decision.is_none(), "{seat:?}");
        assert_eq!(v.waiting, Some((P0, kind)));
    }
    assert!(s.events.iter().any(|e| matches!(
        e,
        Event::SearchedLibraryOf { player, owner } if *player == P0 && *owner == P1
    )));
    assert_eq!(
        s.count(|e| matches!(e, Event::SearchedLibrary { .. })),
        0,
        "not P0's own library"
    );
    s.pick("Test Ox", |s, o| is_card(s, o, "Test Ox"));
    settle(&mut s);
    let exiled: Vec<String> = s.st.zones.exile.iter().map(|c| s.name(*c)).collect();
    assert_eq!(exiled, ["Test Ox"]);
    assert!(
        s.events
            .iter()
            .any(|e| matches!(e, Event::Shuffled { player } if *player == P1))
    );
    // SearchFound: the searcher is told which card, the others a count.
    let found = found_by(&told(&start, &s, Seat::Player(P0)));
    assert!(matches!(found, Some((P0, ref c)) if c.len() == 1 && c[0] != HIDDEN));
    for seat in [Seat::Player(P1), Seat::Player(P2)] {
        let found = found_by(&told(&start, &s, seat));
        assert_eq!(found, Some((P0, vec![HIDDEN])), "{seat:?}");
    }
}

// CR 701.23b: a stated quality ("a creature card") needn't be found.
#[test]
fn a_search_of_another_library_for_a_quality_may_find_nothing() {
    let bribe = spell(
        "Test Bribe Search",
        "U",
        "Sorcery",
        "A:SP$ ChangeZone | Origin$ Library | Destination$ Exile | ValidTgts$ Opponent | ChangeType$ Creature | ChangeNum$ 1 | IsCurse$ True | SpellDescription$ Text.",
        "Search target opponent's library for a creature card and exile it. Then that player shuffles.",
    );
    let (_, mut s) = build(&[bribe, ox()], |sc| {
        sc.card(P0, Zone::Hand, "Test Bribe Search");
        sc.card(P1, Zone::Library, "Test Ox");
    });
    s.cast("Test Bribe Search")
        .target_player(P1)
        .pay()
        .pass_all();
    assert!(matches!(
        s.decision().prim,
        engine_core::Primitive::PickN { min: 0, max: 1 }
    ));
    assert_eq!(s.options().len(), 1, "only creature cards are offered");
    assert_eq!(s.describe(&s.options()[0]), "Test Ox");
    // The heuristic agent answers from its view: the library is in `revealed`.
    let view = engine_core::seat_view(&s.st, Seat::Player(P0));
    let d = s.decision().clone();
    let r = ai::HeuristicAgent::new(1, s.st.catalog.clone()).decide(&view, &d);
    s.respond(r);
    settle(&mut s);
    assert_eq!(s.st.zones.exile.len(), 1);
}

// D-117: Forge shows another player's hand to the chooser either way; a card that says
// neither "reveals" nor "look at" is not compiled.
#[test]
fn a_hand_neither_revealed_nor_looked_at_is_not_compiled() {
    let card = spell(
        "Test Quiet Theft",
        "U",
        "Sorcery",
        "A:SP$ ChangeZone | Origin$ Hand | Destination$ Exile | ValidTgts$ Opponent | Chooser$ You | ChangeType$ Card | ChangeNum$ 1 | Mandatory$ True | SpellDescription$ Text.",
        "You choose a card from target opponent's hand and exile it.",
    );
    assert!(
        forge_test_blockers(&card)
            .iter()
            .any(|b| b == "ChangeZone:another player's hand neither revealed nor looked at"),
        "{:?}",
        forge_test_blockers(&card)
    );
}

// ---------------------------------------------------------------------------------------
// 4. The rest of the Discard family

fn relic() -> String {
    "Name:Test Relic\nManaCost:1\nTypes:Artifact\nOracle:".to_string()
}

/// "Draw three cards. Then discard two cards unless you discard an artifact card."
fn thirst() -> String {
    spell(
        "Test Thirst",
        "2 U",
        "Instant",
        "A:SP$ Draw | NumCards$ 3 | SubAbility$ DBDiscard | SpellDescription$ Text.\nSVar:DBDiscard:DB$ Discard | Defined$ You | NumCards$ 2 | Mode$ TgtChoose | UnlessType$ Artifact",
        "Draw three cards. Then discard two cards unless you discard an artifact card.",
    )
}

// Forge's `UnlessType$` (docs/forge/effects.md §14): one card of the stated quality
// satisfies the whole discard. CR 608.2d: the player chooses which, as it resolves.
#[test]
fn one_artifact_card_instead_of_two_cards() {
    assert_eq!(
        text_of(&thirst()),
        "Draw three cards. Then discard two cards unless you discard an artifact card."
    );
    let (_, mut s) = build(&[thirst(), relic(), bear()], |sc| {
        sc.card(P0, Zone::Hand, "Test Thirst");
        sc.cards(P0, Zone::Hand, &["Test Relic", "Test Bear"]);
    });
    s.cast("Test Thirst").pay().pass_all();
    assert_eq!(s.who(), P0);
    assert_eq!(s.kind(), ChoiceKind::DiscardInstead { n: 2 });
    let offered: Vec<String> = s.options().iter().map(|o| s.describe(o)).collect();
    assert_eq!(
        offered,
        ["Test Relic", "Decline"],
        "artifact cards, or the two"
    );
    s.pick("Test Relic", |s, o| is_card(s, o, "Test Relic"));
    settle(&mut s);
    assert_eq!(s.st.zones.hands[0].len(), 4, "1 + 3 drawn - the artifact");
    let gone: Vec<String> = s.st.zones.graveyards[0]
        .iter()
        .map(|c| s.name(*c))
        .filter(|n| n != "Test Thirst")
        .collect();
    assert_eq!(gone, ["Test Relic"]);
}

#[test]
fn declining_the_artifact_discards_two_cards() {
    let (_, mut s) = build(&[thirst(), relic(), bear()], |sc| {
        sc.card(P0, Zone::Hand, "Test Thirst");
        sc.cards(P0, Zone::Hand, &["Test Relic", "Test Bear"]);
    });
    s.cast("Test Thirst").pay().pass_all();
    s.pick("Decline", |_, o| *o == OptionDesc::Decline);
    assert_eq!(s.kind(), ChoiceKind::Discard);
    assert!(matches!(
        s.decision().prim,
        engine_core::Primitive::PickN { min: 2, max: 2 }
    ));
    assert_eq!(s.options().len(), 5, "any two of the whole hand");
    s.respond(engine_core::Response::Pick(vec![0, 1]));
    settle(&mut s);
    assert_eq!(s.st.zones.hands[0].len(), 3);
}

// Without a card of that quality there is nothing to choose instead: two cards.
#[test]
fn without_the_quality_two_cards_are_discarded() {
    let (_, mut s) = build(&[thirst(), bear()], |sc| {
        sc.card(P0, Zone::Hand, "Test Thirst");
        sc.cards(P0, Zone::Hand, &["Test Bear"]);
    });
    s.cast("Test Thirst").pay().pass_all();
    // Still asked (only `Decline` offered): CR 402.3 — whether the hand holds an artifact is
    // the player's to know, and every seat sees which kind of decision is asked.
    assert_eq!(s.kind(), ChoiceKind::DiscardInstead { n: 2 });
    assert_eq!(s.options(), [OptionDesc::Decline]);
    s.pick("Decline", |_, o| *o == OptionDesc::Decline);
    assert_eq!(s.kind(), ChoiceKind::Discard);
    assert!(matches!(
        s.decision().prim,
        engine_core::Primitive::PickN { min: 2, max: 2 }
    ));
}

// CR 402.3: a third seat sees the same decisions, one after the other, whether or not the
// discarding player holds a card of the quality (and declines it).
#[test]
fn the_decisions_of_an_unless_discard_tell_nothing_of_the_hand() {
    let wrench = spell(
        "Test Wrench",
        "B B",
        "Sorcery",
        "A:SP$ Discard | ValidTgts$ Player | NumCards$ 2 | UnlessType$ Artifact | Mode$ TgtChoose | SpellDescription$ Text.",
        "Target player discards two cards unless they discard an artifact card.",
    );
    let seen = |third: &str| {
        let (_, mut s) = build(&[wrench.clone(), relic(), bear(), ox()], |sc| {
            sc.card(P0, Zone::Hand, "Test Wrench");
            sc.cards(P1, Zone::Hand, &[third, "Test Bear", "Test Ox"]);
        });
        s.cast("Test Wrench").target_player(P1).pay().pass_all();
        let mut waits = Vec::new();
        while s.who() == P1 {
            waits.push(engine_core::seat_view(&s.st, Seat::Player(P2)).waiting);
            match s.kind() {
                ChoiceKind::DiscardInstead { .. } => {
                    s.pick("Decline", |_, o| *o == OptionDesc::Decline);
                }
                _ => {
                    s.respond(engine_core::Response::Pick(vec![0, 1]))
                        .keep_graveyard_order();
                }
            }
        }
        waits
    };
    let with = seen("Test Relic");
    assert_eq!(with.len(), 2);
    assert_eq!(with, seen("Forest"));
}

// CR 701.9b with fewer cards than asked: "each player discards two cards" — a player with one
// discards it, and the next player still discards two (one player's short hand doesn't shrink
// the number for the next).
#[test]
fn each_player_discards_as_many_as_asked_after_a_short_hand() {
    let tithe = spell(
        "Test Mind Tithe",
        "B",
        "Sorcery",
        "A:SP$ Discard | Defined$ Player | NumCards$ 2 | Mode$ TgtChoose | SpellDescription$ Text.",
        "Each player discards two cards.",
    );
    let (_, mut s) = build(&[tithe, bear(), ox()], |sc| {
        sc.cards(P0, Zone::Hand, &["Test Mind Tithe", "Test Bear"]);
        sc.cards(P1, Zone::Hand, &["Test Bear", "Test Ox", "Forest"]);
        sc.cards(P2, Zone::Hand, &["Test Ox", "Forest"]);
    });
    s.cast("Test Mind Tithe").pay().pass_all();
    while s
        .next
        .as_ref()
        .is_some_and(|d| d.kind == ChoiceKind::Discard)
    {
        let n = match s.decision().prim {
            engine_core::Primitive::PickN { min, .. } => min,
            _ => unreachable!(),
        };
        s.respond(engine_core::Response::Pick((0..n).collect()));
    }
    settle(&mut s);
    for (p, left) in [(P0, 0), (P1, 1), (P2, 0)] {
        assert_eq!(s.st.zones.hands[p.index()].len(), left, "{p:?}");
    }
}

// `DiscardValidDesc$` is Forge's wording of the filter, nothing more: "a nonland card with
// mana value 3 or less" offers exactly those.
#[test]
fn a_filter_with_a_description_offers_what_the_filter_says() {
    let inquisition = spell(
        "Test Inquiry of Ages",
        "B",
        "Sorcery",
        "A:SP$ Discard | ValidTgts$ Player | Mode$ RevealYouChoose | DiscardValid$ Card.nonLand+cmcLE3 | DiscardValidDesc$ nonland card from it with mana value 3 or less | SpellDescription$ Text.",
        "Target player reveals their hand. You choose a nonland card from it with mana value 3 or less. That player discards that card.",
    );
    let elk = creature("Test Elk", "2 G", "3/3");
    let (_, mut s) = build(&[inquisition, bear(), ox(), elk], |sc| {
        sc.card(P0, Zone::Hand, "Test Inquiry of Ages");
        sc.cards(
            P1,
            Zone::Hand,
            &["Test Bear", "Forest", "Test Ox", "Test Elk"],
        );
    });
    s.cast("Test Inquiry of Ages")
        .target_player(P1)
        .pay()
        .pass_all();
    let offered: Vec<String> = s.options().iter().map(|o| s.describe(o)).collect();
    assert_eq!(
        offered,
        ["Test Bear", "Test Elk"],
        "the 4-mana Ox and the land are not"
    );
}

// "Look at target player's hand. You may choose a nonland card from it. If you do, that player
// reveals the chosen card, puts it on the bottom of their library, then draws a card"
// (`Optional$` from a hand: none or one; the chosen card is revealed on its way to a hidden
// zone, CR 701.20a).
fn clique() -> String {
    spell(
        "Test Clique Peek",
        "1 U",
        "Sorcery",
        "A:SP$ ChangeZone | ValidTgts$ Player | Origin$ Hand | Destination$ Library | LibraryPosition$ -1 | ChangeType$ Card.nonLand | ChangeNum$ 1 | Hidden$ True | RememberChanged$ True | Chooser$ You | Optional$ True | IsCurse$ True | SubAbility$ DBDraw | SpellDescription$ Text.\nSVar:DBDraw:DB$ Draw | Defined$ Targeted | NumCards$ 1 | SubAbility$ DBCleanup | ConditionDefined$ Remembered | ConditionPresent$ Card | ConditionCompare$ EQ1\nSVar:DBCleanup:DB$ Cleanup | ClearRemembered$ True",
        "Look at target player's hand. You may choose a nonland card from it. If you do, that player reveals the chosen card, puts it on the bottom of their library, then draws a card.",
    )
}

#[test]
fn a_card_chosen_from_a_hand_looked_at_may_be_revealed_and_put_back() {
    let (start, mut s) = build(&[clique(), bear(), ox()], |sc| {
        sc.card(P0, Zone::Hand, "Test Clique Peek");
        sc.cards(P1, Zone::Hand, &["Test Bear", "Forest", "Test Ox"]);
    });
    s.cast("Test Clique Peek")
        .target_player(P1)
        .pay()
        .pass_all();
    assert_eq!(
        s.kind(),
        ChoiceKind::ChooseFrom {
            owner: P1,
            zone: Zone::Hand
        }
    );
    assert!(matches!(
        s.decision().prim,
        engine_core::Primitive::PickN { min: 0, max: 1 }
    ));
    let ox = s.find(P1, Zone::Hand, "Test Ox").unwrap();
    s.pick("Test Ox", |s, o| is_card(s, o, "Test Ox"));
    settle(&mut s);
    assert_eq!(
        s.st.zones.libraries[1].first().map(|c| s.name(*c)),
        Some("Test Ox".into()),
        "on the bottom"
    );
    assert_eq!(s.st.zones.hands[1].len(), 3, "and that player drew a card");
    // The chosen card was revealed to everyone; the rest of the hand only looked at.
    let t = told(&start, &s, Seat::Player(P2));
    assert!(identified(&t).contains(&ox));
    let bear = s.find(P1, Zone::Hand, "Test Bear").unwrap();
    assert!(!identified(&t).contains(&bear));
}

#[test]
fn choosing_nothing_from_the_hand_does_nothing_else() {
    let (_, mut s) = build(&[clique(), bear()], |sc| {
        sc.card(P0, Zone::Hand, "Test Clique Peek");
        sc.cards(P1, Zone::Hand, &["Test Bear"]);
    });
    s.cast("Test Clique Peek")
        .target_player(P1)
        .pay()
        .pass_all();
    s.respond(engine_core::Response::Pick(vec![]));
    settle(&mut s);
    assert_eq!(names(&s, &hand_of(&s, P1)), ["Test Bear"], "no card drawn");
}

// "That player discards a card at random. If the player does, they draw a card" (Forge's
// `RememberDiscarded$` on a random discard): the card discarded through the hidden-zone
// choice is one of "those cards" (D-069), so the draw happens only if a card was discarded.
fn ogre_blow() -> String {
    spell(
        "Test Ogre Blow",
        "B",
        "Sorcery",
        "A:SP$ Discard | ValidTgts$ Player | NumCards$ 1 | Mode$ Random | RememberDiscarded$ True | SubAbility$ DBDraw | SpellDescription$ Text.\nSVar:DBDraw:DB$ Draw | Defined$ Targeted | NumCards$ 1 | ConditionDefined$ Remembered | ConditionPresent$ Card | ConditionCompare$ GE1 | SubAbility$ DBCleanup\nSVar:DBCleanup:DB$ Cleanup | ClearRemembered$ True",
        "Target player discards a card at random. If the player does, they draw a card.",
    )
}

#[test]
fn a_card_discarded_at_random_is_one_of_those_cards() {
    let (_, mut s) = build(&[ogre_blow(), bear()], |sc| {
        sc.card(P0, Zone::Hand, "Test Ogre Blow");
        sc.cards(P1, Zone::Hand, &["Test Bear"]);
    });
    s.cast("Test Ogre Blow").target_player(P1).pay().pass_all();
    settle(&mut s);
    assert!(s.find(P1, Zone::Graveyard, "Test Bear").is_some());
    assert_eq!(
        names(&s, &hand_of(&s, P1)),
        ["Forest"],
        "discarded, so drew"
    );
    // With an empty hand nothing is discarded, and nothing drawn.
    let (_, mut s) = build(&[ogre_blow()], |sc| {
        sc.card(P0, Zone::Hand, "Test Ogre Blow");
    });
    s.cast("Test Ogre Blow").target_player(P1).pay().pass_all();
    settle(&mut s);
    assert!(hand_of(&s, P1).is_empty(), "no discard, no draw");
}

// CR 701.20e: the end of a look is told to a third seat as cards it never knew — `HIDDEN`.
#[test]
fn the_end_of_a_look_names_nothing_to_others() {
    let (start, mut s) = build(&[glance(), bear(), ox()], |sc| {
        sc.card(P0, Zone::Hand, "Test Mind Glance");
        sc.cards(P1, Zone::Hand, &["Test Bear", "Forest", "Test Ox"]);
    });
    s.cast("Test Mind Glance")
        .target_player(P1)
        .pay()
        .pass_all();
    s.pick("Test Bear", |s, o| is_card(s, o, "Test Bear"));
    settle(&mut s);
    let ended = |seat| {
        told(&start, &s, seat)
            .into_iter()
            .find_map(|e| match e {
                Event::NoLongerRevealed { cards } => Some(cards),
                _ => None,
            })
            .expect("the look ends")
    };
    assert_eq!(ended(Seat::Player(P2)), vec![HIDDEN; 2]);
    assert_eq!(ended(Seat::Spectator), vec![HIDDEN; 2]);
    let mine = ended(Seat::Player(P0));
    assert_eq!(mine.len(), 2);
    assert!(mine.iter().all(|c| *c != HIDDEN), "the chooser knew them");
}

// ---------------------------------------------------------------------------------------
// 5. No tell from a skipped decision

/// What a third seat has seen up to the chooser's decision — its redacted events and the
/// `waiting` it is shown — plus the decision's kind and how many options it offers.
fn third_seat_until_the_choice(
    start: &GameState,
    s: &Script,
) -> (Vec<Event>, Option<(PlayerId, ChoiceKind)>) {
    let t = told(start, s, Seat::Player(P2));
    let v = engine_core::seat_view(&s.st, Seat::Player(P2));
    assert!(v.decision.is_none() && v.revealed.is_empty());
    (t, v.waiting)
}

/// Every card name of `hand` in P1's hand, the rest of the setup as `build` has it.
fn p1_hand(cards: &[String], hand: &[&str]) -> (GameState, Script) {
    let hand: Vec<String> = hand.iter().map(|c| c.to_string()).collect();
    build(cards, |sc| {
        sc.card(P0, Zone::Hand, "Test Mind Glance");
        let names: Vec<&str> = hand.iter().map(String::as_str).collect();
        sc.cards(P1, Zone::Hand, &names);
    })
}

// CR 402.3, 701.20e: "look at target player's hand" is asked whether no card, exactly one or
// several qualify — so a third seat, which sees only who decides and what kind of decision,
// can't tell which. The AI answers each, the empty one too.
#[test]
fn a_looked_at_hand_is_chosen_from_whatever_it_holds() {
    let cards = [glance(), bear(), ox()];
    let mut seen = Vec::new();
    for (hand, offered) in [
        (["Forest", "Island", "Forest"], 0),
        (["Forest", "Test Bear", "Island"], 1),
        (["Test Bear", "Test Ox", "Forest"], 2),
    ] {
        let (start, mut s) = p1_hand(&cards, &hand);
        s.cast("Test Mind Glance")
            .target_player(P1)
            .pay()
            .pass_all();
        assert_eq!(s.who(), P0, "{hand:?}");
        assert_eq!(s.kind(), ChoiceKind::DiscardFor { player: P1 });
        assert_eq!(s.options().len(), offered, "{hand:?}");
        seen.push(third_seat_until_the_choice(&start, &s));
        let view = engine_core::seat_view(&s.st, Seat::Player(P0));
        let d = s.decision().clone();
        let r = ai::HeuristicAgent::new(1, s.st.catalog.clone()).decide(&view, &d);
        s.respond(r);
        settle(&mut s);
        let discarded = s.count(|e| matches!(e, Event::Discarded { .. }));
        assert_eq!(discarded, offered.min(1), "{hand:?}");
    }
    assert_eq!(seen[0], seen[1]);
    assert_eq!(seen[1], seen[2]);
}

/// "Search target opponent's library for a creature card and exile it. Then that player
/// shuffles."
fn creature_extract() -> String {
    spell(
        "Test Creature Extraction",
        "U",
        "Sorcery",
        "A:SP$ ChangeZone | Origin$ Library | Destination$ Exile | ValidTgts$ Opponent | ChangeType$ Creature | ChangeNum$ 1 | IsCurse$ True | SpellDescription$ Text.",
        "Search target opponent's library for a creature card and exile it. Then that player shuffles.",
    )
}

/// "Search your library for a creature card, reveal it, put it into your hand, then
/// shuffle."
fn own_tutor() -> String {
    spell(
        "Test Own Tutor",
        "G",
        "Sorcery",
        "A:SP$ ChangeZone | Origin$ Library | Destination$ Hand | ChangeType$ Creature | ChangeNum$ 1 | SpellDescription$ Text.",
        "Search your library for a creature card, reveal it, put it into your hand, then shuffle.",
    )
}

// CR 701.23a/b: searching a library — another player's or one's own — for a card with a
// stated quality is asked whether or not the library holds one (it may find nothing): a
// third seat sees the same `waiting` and the same events up to the choice either way.
#[test]
fn a_library_search_is_asked_whatever_the_library_holds() {
    for (spell_name, owner, card) in [
        ("Test Creature Extraction", P1, creature_extract()),
        ("Test Own Tutor", P0, own_tutor()),
    ] {
        let mut seen = Vec::new();
        for creatures in [0, 1, 2] {
            let (start, mut s) = build(&[card.clone(), bear(), ox()], |sc| {
                sc.cards(P0, Zone::Battlefield, &["Forest"]);
                sc.card(P0, Zone::Hand, spell_name);
                for (i, c) in ["Test Bear", "Test Ox"].iter().enumerate() {
                    sc.card(
                        owner,
                        Zone::Library,
                        if i < creatures { c } else { "Forest" },
                    );
                }
            });
            s.cast(spell_name);
            if owner == P1 {
                s.target_player(P1);
            }
            s.pay().pass_all();
            assert_eq!(s.who(), P0, "{spell_name} {creatures}");
            assert!(
                matches!(
                    s.decision().prim,
                    engine_core::Primitive::PickN { min: 0, .. }
                ),
                "may find nothing (CR 701.23b)"
            );
            assert_eq!(s.options().len(), creatures, "{spell_name}");
            seen.push(third_seat_until_the_choice(&start, &s));
            // The random agent answers it, the empty one too.
            let view = engine_core::seat_view(&s.st, Seat::Player(P0));
            let d = s.decision().clone();
            let r = ai::RandomAgent::new(3).decide(&view, &d);
            s.respond(r);
            settle(&mut s);
            assert!(
                s.events
                    .iter()
                    .any(|e| matches!(e, Event::Shuffled { player } if *player == owner))
            );
        }
        assert_eq!(seen[0], seen[1], "{spell_name}");
        assert_eq!(seen[1], seen[2], "{spell_name}");
    }
}

// CR 402.3: "you may put a creature card from your hand onto the battlefield" is asked even
// with no creature card in the hand — the others can't tell from a missing decision.
#[test]
fn a_choice_from_ones_own_hand_is_asked_with_nothing_to_choose() {
    let drop = spell(
        "Test Quick Drop",
        "G",
        "Sorcery",
        "A:SP$ ChangeZone | Origin$ Hand | Destination$ Battlefield | ChangeType$ Creature | ChangeNum$ 1 | SpellDescription$ Text.",
        "You may put a creature card from your hand onto the battlefield.",
    );
    let mut seen = Vec::new();
    for creature in [false, true] {
        let (start, mut s) = build(&[drop.clone(), bear()], |sc| {
            sc.cards(P0, Zone::Battlefield, &["Forest"]);
            sc.cards(P0, Zone::Hand, &["Test Quick Drop", "Island"]);
            if creature {
                sc.card(P0, Zone::Hand, "Test Bear");
            }
        });
        s.cast("Test Quick Drop").pay().pass_all();
        assert_eq!(s.who(), P0);
        assert_eq!(s.kind(), ChoiceKind::ChooseCards);
        assert_eq!(s.options().len(), usize::from(creature));
        let (_, waiting) = third_seat_until_the_choice(&start, &s);
        seen.push(waiting);
        s.respond(engine_core::Response::Pick(vec![]));
        settle(&mut s);
    }
    assert_eq!(seen[0], seen[1]);
}

// A revealed hand needs nothing of the kind: everyone sees it, so a choice with nothing to
// take, or only one way, is not asked (unchanged).
#[test]
fn a_revealed_hand_with_one_way_to_choose_is_not_asked() {
    let (_, mut s) = build(&[castigate(), bear()], |sc| {
        sc.cards(P0, Zone::Battlefield, &["Plains"]);
        sc.card(P0, Zone::Hand, "Test Castigation");
        sc.cards(P1, Zone::Hand, &["Test Bear", "Forest"]);
    });
    s.cast("Test Castigation")
        .target_player(P1)
        .pay()
        .pass_all();
    settle(&mut s);
    assert!(s.find(P1, Zone::Exile, "Test Bear").is_some());
    assert!(
        s.answered
            .iter()
            .all(|d| !matches!(d.kind, ChoiceKind::ChooseFrom { .. }))
    );
}

// ---------------------------------------------------------------------------------------
// 6. With D-118's riders: a card taken from another player's library, then a delayed ability

// CR 603.7 (D-118) with D-117: "search target opponent's library for a creature card and put
// it onto the battlefield. Exile it at the beginning of the next end step" — the card the
// searcher chose is the one the delayed ability remembers (a new object on the battlefield,
// CR 400.7), and it is exiled at the next end step.
#[test]
fn a_card_from_another_players_library_is_exiled_at_the_end_step() {
    let borrow = spell(
        "Test Borrowed Beast",
        "U",
        "Sorcery",
        "A:SP$ ChangeZone | Origin$ Library | Destination$ Battlefield | ValidTgts$ Opponent | ChangeType$ Creature | ChangeNum$ 1 | AtEOT$ Exile | SpellDescription$ Text.",
        "Search target opponent's library for a creature card and put it onto the battlefield. Exile it at the beginning of the next end step. Then that player shuffles.",
    );
    let t = text_of(&borrow);
    assert!(t.contains("target opponent's library"), "{t}");
    assert!(
        t.contains("at the beginning of the next end step, exile"),
        "{t}"
    );
    let (_, mut s) = build(&[borrow, ox()], |sc| {
        sc.card(P0, Zone::Hand, "Test Borrowed Beast");
        sc.card(P1, Zone::Library, "Test Ox");
    });
    s.cast("Test Borrowed Beast")
        .target_player(P1)
        .pay()
        .pass_all();
    assert_eq!(
        s.kind(),
        ChoiceKind::ChooseFrom {
            owner: P1,
            zone: Zone::Library
        }
    );
    s.pick("Test Ox", |s, o| is_card(s, o, "Test Ox"));
    settle(&mut s);
    let ox = s
        .find(P1, Zone::Battlefield, "Test Ox")
        .expect("on the battlefield");
    assert_eq!(s.st.delayed.len(), 1);
    assert_eq!(s.st.delayed[0].objects, vec![ox]);
    // To the cleanup step: everyone passes, the end-step trigger resolves.
    let turn = s.st.turn.turn_number;
    for _ in 0..200 {
        if s.st.turn.turn_number != turn || s.st.turn.step == engine_core::turn::Step::Cleanup {
            break;
        }
        let r = match &s.decision().prim {
            engine_core::Primitive::PickN { min, .. } => {
                engine_core::Response::Pick((0..*min).collect())
            }
            engine_core::Primitive::Order => {
                engine_core::Response::Order((0..s.options().len()).collect())
            }
            p => panic!("unexpected {p:?}"),
        };
        s.respond(r);
    }
    assert!(
        s.find(P1, Zone::Exile, "Test Ox").is_some(),
        "exiled at the end step"
    );
}

const SCOUT: &str = "Name:Test Glass Scout\nManaCost:0\nTypes:Creature Scout\nPT:1/2\n\
 T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ Show | TriggerDescription$ Text.\n\
 SVar:Show:DB$ RevealHand | ValidTgts$ Opponent | SubAbility$ Take\n\
 SVar:Take:DB$ ChangeZone | Origin$ Hand | Destination$ Exile | DefinedPlayer$ Targeted | Chooser$ You | ChangeType$ Card.nonLand\n\
 T:Mode$ ChangesZone | Origin$ Battlefield | Destination$ Any | ValidCard$ Card.Self | Execute$ Pay | TriggerDescription$ Text.\n\
 SVar:Pay:DB$ Draw | ValidTgts$ Opponent\nOracle:Target opponent reveals their hand. You choose a nonland card from it and exile that card.";

#[test]
fn an_entry_reveal_is_public_but_only_the_controller_selects_the_exile() {
    let cut = spell(
        "Test Glass Shard",
        "0",
        "Instant",
        "A:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.",
        "Text.",
    );
    let (start, mut s) = build(&[SCOUT.into(), bear(), ox(), cut], |sc| {
        sc.cards(P0, Zone::Hand, &["Test Glass Scout", "Test Glass Shard"]);
        sc.cards(P1, Zone::Hand, &["Test Bear", "Forest", "Test Ox"]);
    });
    let hand = hand_of(&s, P1);
    s.cast("Test Glass Scout")
        .pass_all()
        .target_player(P1)
        .pass_all();
    assert_eq!(s.who(), P0);
    assert_eq!(
        s.kind(),
        ChoiceKind::ChooseFrom {
            owner: P1,
            zone: Zone::Hand
        }
    );
    assert_eq!(
        s.decision().prim,
        engine_core::Primitive::PickN { min: 1, max: 1 }
    );
    assert_eq!(s.options().len(), 2);
    assert!(!s.has(|s, o| is_card(s, o, "Forest")));
    for seat in [
        Seat::Player(P2),
        Seat::Spectator,
        Seat::Player(P0),
        Seat::Player(P1),
    ] {
        let events = told(&start, &s, seat);
        assert!(
            events
                .iter()
                .any(|e| matches!(e,Event::Revealed{player:P1,cards} if *cards==hand))
        );
        assert_eq!(
            engine_core::seat_view(&s.st, seat).decision.is_some(),
            seat == Seat::Player(P0)
        );
    }
    let mut saved = Script::new(harness::load_json(&harness::save_json(&s.st)).unwrap());
    for game in [&mut s, &mut saved] {
        game.pick("choose Test Ox", |g, o| is_card(g, o, "Test Ox"));
        assert!(game.find(P1, Zone::Exile, "Test Ox").is_some());
        assert_eq!(hand_of(game, P1).len(), 2);
        assert_eq!(game.count(|e| matches!(e, Event::Discarded { .. })), 0);
        game.cast("Test Glass Shard")
            .target("Test Glass Scout")
            .pass_all()
            .target_player(P2)
            .pass_all();
        assert_eq!(game.st.player(P1).drawn_this_turn, 0);
        assert_eq!(game.st.player(P2).drawn_this_turn, 1);
        assert!(game.find(P1, Zone::Exile, "Test Ox").is_some());
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}

#[test]
fn hand_with_no_nonland_is_still_revealed() {
    let (_, mut s) = build(&[SCOUT.into()], |sc| {
        sc.card(P0, Zone::Hand, "Test Glass Scout");
        sc.card(P1, Zone::Hand, "Forest");
    });
    s.cast("Test Glass Scout")
        .pass_all()
        .target_player(P1)
        .pass_all();
    assert_eq!(s.kind(), ChoiceKind::Priority);
    assert!(s.st.zones.exile.is_empty());
    assert_eq!(
        s.count(|e| matches!(e, Event::Revealed { player: P1, .. })),
        1
    );
}

#[test]
fn requiring_a_public_nonland_exile_blocks_other_instructions() {
    for bad in [
        SCOUT.replace("reveals their hand", "discards a card"),
        SCOUT.replace("Chooser$ You", "Chooser$ Targeted"),
        SCOUT.replace("DefinedPlayer$ Targeted", "DefinedPlayer$ You"),
        SCOUT.replace("Card.nonLand", "Card.nonLand | Optional$ True"),
        SCOUT.replace("Card.nonLand", "Card.nonLand | ChangeNum$ 2"),
        SCOUT.replace("Card.nonLand", "Card.nonLand | Hidden$ False"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
