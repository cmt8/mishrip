//! D-1407. A post-reveal opponent choice, without a target or a second search.
mod knowledge;
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, Primitive, Response,
    client::Seat, seat_view, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const SOURCE:&str="Name:Test Five Rivers
ManaCost:0
Types:Sorcery
A:SP$ ChangeZone | Origin$ Library | Destination$ Library | ChangeType$ Land | ChangeNum$ 5 | DifferentNames$ True | Reveal$ True | Shuffle$ False | RememberChanged$ True | SubAbility$ Divide | SpellDescription$ Text.
SVar:Divide:DB$ ChangeZone | Chooser$ Opponent | ChangeType$ Card.IsRemembered | Origin$ Library | Destination$ Graveyard | ChangeNum$ 2 | Mandatory$ True | NoLooking$ True | Shuffle$ False | SubAbility$ Keep
SVar:Keep:DB$ ChangeZone | Origin$ Library | Destination$ Hand | ChangeType$ Card.IsRemembered | ChangeNum$ 3 | Mandatory$ True | NoLooking$ True | SubAbility$ Clear
SVar:Clear:DB$ Cleanup | ClearRemembered$ True
Oracle:Find up to five land cards with different names and reveal them. An opponent chooses two for your graveyard. Put the rest in your hand. Shuffle.";
const SAFE: &str = "Name:Test Clean Air\nManaCost:1\nTypes:Enchantment\nS:Mode$ Continuous | Affected$ You | AddKeyword$ Hexproof | Description$ Text.\nOracle:Text.";
const DENY: &str = "Name:Test Barred Gate\nManaCost:2\nTypes:Artifact\nS:Mode$ Continuous | Affected$ Opponent | AddKeyword$ Spells and abilities you control can't cause you to search your library. | Description$ Text.\nOracle:Text.";
fn start(deny: bool) -> (Script, Vec<ObjectId>) {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[SOURCE, SAFE, DENY], &[]),
        1407,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [B, C] {
        sc.library(p, "Forest", 6);
        sc.card(p, Battlefield, "Test Clean Air");
    }
    if deny {
        sc.card(B, Battlefield, "Test Barred Gate");
    }
    let ids = sc.cards(
        A,
        Library,
        &[
            "Forest",
            "Island",
            "Swamp",
            "Mountain",
            "Plains",
            "Forest",
            "Test Clean Air",
        ],
    );
    let id = sc.card(A, Hand, "Test Five Rivers");
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(id)).join(" ");
    assert!(
        text.contains("up to five land cards with different names")
            && text.contains("An opponent chooses two")
            && !text.contains("target"),
        "{text}"
    );
    s.cast("Test Five Rivers").pass_all();
    (s, ids)
}
fn public(s: &Script, ids: &[ObjectId]) {
    for seat in [Seat::Player(B), Seat::Player(C), Seat::Spectator] {
        let view = seat_view(&s.st, seat);
        let mut m = knowledge::Model::new(&s.st, seat);
        for e in &s.events {
            if matches!(e, Event::Revealed { .. }) {
                m.apply(e)
            }
        }
        m.check_view(&s.st, &view);
        assert_eq!(view.revealed.len(), ids.len());
        assert!(view.revealed.iter().all(|o| ids.contains(&o.id)));
    }
}
#[test]
fn choose_an_opponent_with_hexproof_after_finishing_a_private_search() {
    let (mut s, ids) = start(false);
    assert_eq!(s.kind(), ChoiceKind::SearchLibrary);
    assert_eq!(s.options().len(), 6);
    assert!(!s.options().contains(&OptionDesc::Card { card: ids[6] }));
    for (i, &id) in ids[..5].iter().enumerate() {
        if i > 0 {
            assert!(!s.options().contains(&OptionDesc::Card { card: ids[5] }));
        }
        assert_eq!(s.decision().prim, Primitive::PickN { min: 0, max: 1 });
        public(&s, &[]);
        s.pick("found", |_, o| *o == OptionDesc::Card { card: id });
    }
    assert_eq!((s.kind(), s.who()), (ChoiceKind::ChoosePlayer, A));
    public(&s, &ids[..5]);
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    // The knowledge model checks the pre-save public reveal too.
    saved.events.extend_from_slice(&s.events);
    for g in [&mut s, &mut saved] {
        g.pick("opponent", |_, o| *o == OptionDesc::Player { player: C });
        assert_eq!(
            (g.kind(), g.who()),
            (ChoiceKind::ChooseFound { to_hand: false }, C)
        );
        assert_eq!(g.decision().prim, Primitive::PickN { min: 2, max: 2 });
        assert_eq!(g.options().len(), 5);
        public(g, &ids[..5]);
        g.respond(Response::Pick(vec![0, 1]));
        assert_eq!((g.kind(), g.who()), (ChoiceKind::OrderGraveyard, A));
        public(g, &[]);
        assert_eq!(g.st.zones.graveyards[0].len(), 2);
        assert_eq!(g.st.zones.hands[0].len(), 3);
        g.respond(Response::Order(vec![1, 0]));
        let gy = g.st.zones.list(Graveyard, A);
        assert_eq!([g.name(gy[0]), g.name(gy[1])], ["Island", "Forest"]);
        assert_eq!(g.st.zones.hands[0].len(), 3);
        assert_eq!(g.st.zones.libraries[0].len(), 2);
        assert_eq!(g.count(|e| matches!(e, Event::Shuffled { player: A })), 1);
        assert_eq!(
            g.count(|e| matches!(e, Event::SearchedLibrary { player: A })),
            1
        );
        assert!(seat_view(&g.st, Seat::Spectator).revealed.is_empty());
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
#[test]
fn choosing_an_opponent_cannot_expose_other_library_cards() {
    let (mut s, ids) = start(false);
    for &id in &ids[..3] {
        s.pick("found", |_, o| *o == OptionDesc::Card { card: id });
    }
    s.respond(Response::Pick(vec![]));
    assert_eq!(s.kind(), ChoiceKind::ChoosePlayer);
    let mut v = seat_view(&s.st, Seat::Spectator);
    let mut model = knowledge::Model::new(&s.st, Seat::Spectator);
    for e in &s.events {
        if matches!(e, Event::Revealed { .. }) {
            model.apply(e);
        }
    }
    model.check_view(&s.st, &v);
    v.revealed[0].id = ids[3];
    assert!(
        std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| model.check_view(&s.st, &v)))
            .is_err()
    );
}
#[test]
fn short_finds_leave_no_choice_of_cards() {
    for n in 0..=2 {
        let (mut s, ids) = start(false);
        for &id in &ids[..n] {
            s.pick("found", |_, o| *o == OptionDesc::Card { card: id });
        }
        s.respond(Response::Pick(vec![]));
        if n > 0 {
            s.pick("opponent", |_, o| *o == OptionDesc::Player { player: B });
        }
        if n == 2 {
            s.respond(Response::Order(vec![0, 1]));
        }
        assert!(s.st.stack.is_empty());
        assert_eq!(s.st.zones.graveyards[0].len(), n + 1);
        assert!(s.st.zones.hands[0].is_empty());
        assert_eq!(s.count(|e| matches!(e, Event::Shuffled { player: A })), 1);
    }
}
#[test]
fn a_prohibited_search_still_shuffles() {
    let (s, _) = start(true);
    assert!(s.st.stack.is_empty());
    assert_eq!(s.count(|e| matches!(e, Event::Shuffled { player: A })), 1);
    assert_eq!(
        s.count(|e| matches!(e, Event::Revealed { .. } | Event::SearchedLibrary { .. })),
        0
    );
}
#[test]
fn both_destinations_only_receive_cards_from_this_search() {
    for (old, new) in [
        ("ChangeNum$ 3", "ChangeNum$ 2"),
        ("ChangeNum$ 2", "ChangeNum$ 0"),
        ("NoLooking$ True", "NoLooking$ False"),
        ("Chooser$ Opponent", "Chooser$ Player"),
        ("Card.IsRemembered", "Card"),
        ("DifferentNames$ True", "DifferentNames$ False"),
    ] {
        assert!(
            !forge_test_blockers(&SOURCE.replace(old, new)).is_empty(),
            "{new}"
        );
    }
}
// D-1700. The rest of a land search can enter tapped.
fn land_split() -> String {
    SOURCE
        .replace(
            "Destination$ Hand",
            "Destination$ Battlefield | Tapped$ True",
        )
        .replace("in your hand", "onto the battlefield tapped")
}

fn choose_lands(n: usize) -> (Script, Vec<ObjectId>) {
    let cage = "Name:Test Narrow Path\nManaCost:1\nTypes:Artifact\n\
        R:Event$ Moved | ActiveZones$ Battlefield | Origin$ Graveyard,Library | Destination$ Battlefield | ValidLKI$ Creature.Other | Prevent$ True | Layer$ CantHappen | Description$ Text.\n\
        S:Mode$ CantBeCast | Origin$ Graveyard,Library | Description$ Text.\nOracle:Text.";
    let land =
        "Name:Test Walking Ridge\nManaCost:no cost\nTypes:Land Creature Giant\nPT:3/3\nOracle:";
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[&land_split(), SAFE, cage, land], &[]),
        1700,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [B, C] {
        sc.library(p, "Forest", 8);
    }
    sc.card(C, Battlefield, "Test Clean Air");
    sc.card(B, Battlefield, "Test Narrow Path");
    let ids = sc.cards(
        A,
        Library,
        &[
            "Forest",
            "Island",
            "Mountain",
            "Plains",
            "Test Walking Ridge",
            "Forest",
            "Swamp",
        ],
    );
    let spell = sc.card(A, Hand, "Test Five Rivers");
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(spell)).join(" ");
    assert!(
        text.contains("rest onto the battlefield tapped") && text.contains("different names"),
        "{text}"
    );
    s.cast("Test Five Rivers").pay().pass_all();
    for &id in &ids[..n] {
        public(&s, &[]);
        s.pick("land", |_, o| *o == OptionDesc::Card { card: id });
        if s.kind() == ChoiceKind::SearchLibrary {
            assert!(!s.options().contains(&OptionDesc::Card { card: ids[5] }));
        }
    }
    if n < 5 {
        s.respond(Response::Pick(Vec::new()));
    }
    if n > 0 {
        public(&s, &ids[..n]);
        s.pick("opponent", |_, o| *o == OptionDesc::Player { player: C });
    }
    (s, ids)
}

#[test]
fn cr_608_2f_assign_the_revealed_cards_once_even_when_an_entry_is_prevented() {
    let (mut s, ids) = choose_lands(5);
    assert_eq!(
        (s.who(), s.kind()),
        (C, ChoiceKind::ChooseFound { to_hand: false })
    );
    public(&s, &ids[..5]);
    // Options sort by name. Forest and Island go to the graveyard.
    s.respond(Response::Pick(vec![0, 1]));
    // Only the prevented entry is still in the library.
    public(&s, &ids[4..5]);
    assert_eq!(s.st.zones.graveyards[0].len(), 2);
    assert_eq!(s.kind(), ChoiceKind::OrderGraveyard);
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for game in [&mut s, &mut saved] {
        game.respond(Response::Order(vec![1, 0]));
        assert_eq!(game.st.zones.graveyards[0].len(), 3);
        assert_eq!(game.name(game.st.zones.graveyards[0][0]), "Island");
        for name in ["Mountain", "Plains"] {
            let id = game.find(A, Battlefield, name).unwrap();
            assert!(game.st.object(id).tapped);
        }
        assert!(game.find(A, Library, "Test Walking Ridge").is_some());
        assert!(game.st.zones.hands[0].is_empty());
        assert!(seat_view(&game.st, Seat::Spectator).revealed.is_empty());
        assert_eq!(
            game.count(|e| matches!(e, Event::Shuffled { player: A })),
            1
        );
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}

#[test]
fn short_lands_leave_only_the_actual_remainder_and_still_shuffle() {
    for n in 0..=4 {
        let (mut s, _) = choose_lands(n);
        if n > 2 {
            s.respond(Response::Pick(vec![0, 1]));
        }
        if n >= 2 {
            s.respond(Response::Order(vec![0, 1]));
        }
        assert!(s.st.stack.is_empty());
        assert_eq!(s.st.zones.graveyards[0].len(), n.min(2) + 1);
        assert_eq!(s.st.zones.battlefield.len(), 2 + n.saturating_sub(2));
        assert_eq!(s.count(|e| matches!(e, Event::Shuffled { player: A })), 1);
    }
}

#[test]
fn reject_unchecked_entry_destinations_and_additional_qualifiers() {
    let valid = land_split();
    for bad in [
        valid.replace("Tapped$ True", "Tapped$ False"),
        valid.replace("ChangeType$ Land", "ChangeType$ Creature"),
        valid.replace("Tapped$ True", "Tapped$ True | GainControl$ True"),
        valid.replace("ChangeNum$ 3", "ChangeNum$ 1"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
