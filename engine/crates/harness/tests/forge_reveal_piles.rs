//! D-471. See docs/rules-notes/d471-piles.md.
mod knowledge;

use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, Response,
    client::Seat,
    seat_view,
    testing::Scenario,
    turn::Step,
    zones::Zone::{self, *},
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const NAME: &str = "Test Crossroads";
const SPELL:&str="Name:Test Crossroads
ManaCost:0
Types:Instant
A:SP$ PeekAndReveal | PeekAmount$ 5 | RememberRevealed$ True | NoPeek$ True | SubAbility$ Divide
SVar:Divide:DB$ TwoPiles | Defined$ You | DefinedCards$ Remembered | Separator$ Opponent | ChosenPile$ Keep | UnchosenPile$ Rest
SVar:Keep:DB$ ChangeZone | Defined$ Remembered | Origin$ Library | Destination$ Hand
SVar:Rest:DB$ ChangeZone | Defined$ Remembered | Origin$ Library | Destination$ Graveyard";

fn setup(players: u8, names: &[&str]) -> (Script, Vec<ObjectId>) {
    setup_for(players, names, engine_core::DecisionVersion::CURRENT)
}

fn setup_for(
    players: u8,
    names: &[&str],
    version: engine_core::DecisionVersion,
) -> (Script, Vec<ObjectId>) {
    let mut sc = Scenario::new(
        GameConfig::commander(players),
        forge_test_catalog(&[SPELL], &[]),
        471,
    );
    sc.st.config.decision_version = version;
    sc.turn(A, Step::PrecombatMain);
    let cards = sc.cards(A, Library, names);
    for i in 1..players {
        sc.library(PlayerId(i), "Forest", 6);
    }
    sc.card(A, Hand, NAME);
    let mut s = Script::new(sc.build());
    assert!(seat_view(&s.st, Seat::Spectator).revealed.is_empty());
    s.cast(NAME).pay().pass_all();
    (s, cards)
}

fn names(s: &Script, z: Zone) -> Vec<String> {
    s.st.zones.list(z, A).iter().map(|&id| s.name(id)).collect()
}

// Each nondeciding player and spectator can reconstruct the whole
// split. They never get the chooser's private decision message.
fn visibility(s: &Script, cards: &[ObjectId], chosen: &[(PlayerId, Vec<ObjectId>)]) {
    for seat in [
        Seat::Player(A),
        Seat::Player(B),
        Seat::Player(C),
        Seat::Spectator,
        Seat::Everyone,
    ] {
        if matches!(seat, Seat::Player(p) if p.index() >= s.st.players.len()) {
            continue;
        }
        let v = seat_view(&s.st, seat);
        let mut m = knowledge::Model::new(&s.st, seat);
        for e in &s.events {
            if matches!(e, Event::Revealed { .. }) {
                m.apply(e);
            }
        }
        m.check_view(&s.st, &v);
        m.check_view_with_public_library(&s.st, &v, cards);
        assert_eq!(v.revealed.iter().map(|o| o.id).collect::<Vec<_>>(), cards);
        assert_eq!(&v.public_choices, chosen);
    }
}

#[test]
fn choose_an_opponent_then_publish_the_partition_and_order_the_rest() {
    // The first card is below the revealed five, and stays hidden.
    let (mut s, ids) = setup(
        3,
        &["Forest", "Plains", "Swamp", "Forest", "Mountain", "Island"],
    );
    let sorted = [ids[3], ids[5], ids[4], ids[1], ids[2]];
    assert_eq!((s.who(), s.kind()), (A, ChoiceKind::ChoosePlayer));
    assert_eq!(
        s.options(),
        [
            OptionDesc::Player { player: B },
            OptionDesc::Player { player: C }
        ]
    );
    visibility(&s, &sorted, &[]);
    s.pick("C makes piles", |_, o| {
        *o == OptionDesc::Player { player: C }
    });
    assert_eq!((s.who(), s.kind()), (C, ChoiceKind::SeparatePiles));
    assert!(s.decision().validate(&Response::Pick(vec![0, 0])).is_err());
    assert!(s.decision().validate(&Response::Pick(vec![5])).is_err());
    visibility(&s, &sorted, &[]);
    s.respond(Response::Pick(vec![3, 0]));
    let first = vec![ids[3], ids[1]];
    assert_eq!((s.who(), s.kind()), (A, ChoiceKind::TakePile));
    assert_eq!(
        s.options(),
        [
            OptionDesc::Pile {
                cards: first.clone()
            },
            OptionDesc::Pile {
                cards: vec![ids[5], ids[4], ids[2]]
            }
        ]
    );
    visibility(&s, &sorted, &[(C, first.clone())]);
    assert_eq!(s.st.zones.list(Library, A), &ids);
    let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
    for run in [&mut s, &mut replay] {
        run.respond(Response::Pick(vec![0]));
        assert_eq!((run.who(), run.kind()), (A, ChoiceKind::OrderGraveyard));
        assert!(
            run.decision()
                .validate(&Response::Order(vec![1, 1, 2]))
                .is_err()
        );
    }
    // When the owner orders actual arrivals, the library reveal
    // and the public pile choices have both ended.
    visibility(&s, &[], &[]);
    assert_eq!(names(&s, Hand), ["Forest", "Plains"]);
    assert_eq!(names(&s, Graveyard), ["Island", "Mountain", "Swamp"]);
    for run in [&mut s, &mut replay] {
        run.respond(Response::Order(vec![1, 2, 0]));
        assert_eq!(names(run, Hand), ["Forest", "Plains"]);
        assert_eq!(names(run, Graveyard), ["Mountain", "Swamp", "Island", NAME]);
        assert_eq!(run.st.zones.list(Library, A), &[ids[0]]);
        let v = seat_view(&run.st, Seat::Spectator);
        assert!(v.revealed.is_empty() && v.public_choices.is_empty());
    }
    assert_eq!(save_json(&s.st), save_json(&replay.st));
}

#[test]
fn historical_pile_order_keeps_the_original_reveal_through_save() {
    use engine_core::DecisionVersion;
    for version in [DecisionVersion::V1, DecisionVersion::V2] {
        let (mut s, ids) = setup_for(
            3,
            &["Forest", "Plains", "Swamp", "Forest", "Mountain", "Island"],
            version,
        );
        s.pick("C separates", |_, o| *o == OptionDesc::Player { player: C })
            .respond(Response::Pick(vec![3, 0]))
            .respond(Response::Pick(vec![0]));
        assert_eq!(s.kind(), ChoiceKind::OrderGraveyard);
        assert_eq!(s.st.zones.list(Library, A), &ids);
        visibility(
            &s,
            &[ids[3], ids[5], ids[4], ids[1], ids[2]],
            &[(A, vec![ids[3], ids[1]])],
        );
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        for game in [&mut s, &mut saved] {
            game.respond(Response::Order(vec![1, 2, 0]));
            assert_eq!(
                names(game, Graveyard),
                ["Mountain", "Swamp", "Island", NAME]
            );
        }
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
    }
}

#[test]
fn short_libraries_and_empty_piles_are_legal_in_either_order() {
    for (separate, take, keeps) in [
        (vec![], 0, false),
        (vec![0], 0, true),
        (vec![], 1, true),
        (vec![0], 1, false),
    ] {
        let (mut s, _) = setup(2, &["Island"]);
        assert_eq!((s.who(), s.kind()), (B, ChoiceKind::SeparatePiles));
        s.respond(Response::Pick(separate));
        assert_eq!(s.options().len(), 2);
        s.respond(Response::Pick(vec![take]));
        assert_eq!(s.kind(), ChoiceKind::Priority);
        if keeps {
            assert_eq!(names(&s, Hand), ["Island"]);
            assert_eq!(names(&s, Graveyard), [NAME]);
        } else {
            assert!(names(&s, Hand).is_empty());
            assert_eq!(names(&s, Graveyard), ["Island", NAME]);
        }
        assert!(s.st.in_game(A));
    }
}

#[test]
fn empty_library_does_not_attempt_a_draw() {
    let (s, _) = setup(2, &[]);
    assert_eq!(s.kind(), ChoiceKind::Priority);
    assert!(s.st.in_game(A));
    assert!(names(&s, Hand).is_empty());
    assert_eq!(names(&s, Graveyard), [NAME]);
    assert!(!s.events.iter().any(|e| matches!(e, Event::Revealed { .. })));
}

#[test]
fn other_number_separator_destination_and_extra_actions_do_not_sneak_through() {
    assert!(forge_test_blockers(&SPELL.replace("PeekAmount$ 5", "PeekAmount$ 1")).is_empty());
    for (a, b) in [
        ("PeekAmount$ 5", "PeekAmount$ 0"),
        ("PeekAmount$ 5", "PeekAmount$ X"),
        ("Opponent", "You"),
        ("NoPeek$ True", "NoPeek$ False"),
        ("Destination$ Hand", "Destination$ Exile"),
        (
            "Destination$ Graveyard",
            "Destination$ Graveyard | SubAbility$ Keep",
        ),
        ("DefinedCards$ Remembered", "DefinedCards$ Targeted"),
        ("Defined$ You", "Defined$ Each"),
    ] {
        assert!(!forge_test_blockers(&SPELL.replace(a, b)).is_empty(), "{b}");
    }
}

// D-2556. See docs/rules-notes/d2556-public-piles.md.
const DIVINER: &str="Name:Test Hill Diviner
ManaCost:0
Types:Planeswalker Toy
Loyalty:3
A:AB$ PeekAndReveal | Cost$ SubCounter<2/LOYALTY> | Planeswalker$ True | PeekAmount$ 3 | RememberRevealed$ True | NoPeek$ True | SubAbility$ Divide
SVar:Divide:DB$ TwoPiles | Defined$ You | DefinedCards$ Remembered | Separator$ Opponent | ChosenPile$ Keep | UnchosenPile$ Rest
SVar:Keep:DB$ ChangeZone | Defined$ Remembered | Origin$ Library | Destination$ Hand
SVar:Rest:DB$ ChangeZoneAll | ChangeType$ Card.IsRemembered | Origin$ Library | Destination$ Library | LibraryPosition$ -1";
const SURVEY: &str="Name:Test Rock Survey
ManaCost:0
Types:Creature Bird
PT:1/1
T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ Survey
SVar:Survey:DB$ PeekAndReveal | PeekAmount$ X | RememberRevealed$ True | NoPeek$ True | SubAbility$ Divide
SVar:Divide:DB$ TwoPiles | Defined$ You | DefinedCards$ Remembered | Separator$ Opponent | ChosenPile$ Keep | UnchosenPile$ Rest
SVar:Keep:DB$ ChangeZone | Defined$ Remembered | Origin$ Library | Destination$ Hand
SVar:Rest:DB$ ChangeZone | Defined$ Remembered | Origin$ Library | Destination$ Graveyard
SVar:X:Count$Domain";

fn bottom_scene(n: u8, group: &[&str]) -> (Script, Vec<ObjectId>) {
    let mut sc = Scenario::new(
        GameConfig::commander(n),
        forge_test_catalog(&[DIVINER], &[]),
        2556,
    );
    sc.turn(A, Step::PrecombatMain);
    let ids = sc.cards(A, Library, group);
    for i in 1..n {
        sc.library(PlayerId(i), "Forest", 5);
    }
    let id = sc.card(A, Battlefield, "Test Hill Diviner");
    sc.counters(id, card_model::CounterKind::LOYALTY, 3);
    let mut s = Script::new(sc.build());
    let text = card_model::describe::rules_text(s.st.card_def(id)).join(" ");
    assert!(
        text.contains("bottom of your library in any order"),
        "{text}"
    );
    s.activate("Test Hill Diviner").pay().pass_all();
    (s, ids)
}

#[test]
fn separate_in_public_put_the_unchosen_pile_on_the_bottom_in_private() {
    let (mut s, ids) = bottom_scene(3, &["Island", "Mountain", "Swamp", "Forest"]);
    let sorted = [ids[3], ids[1], ids[2]];
    assert_eq!((s.who(), s.kind()), (A, ChoiceKind::ChoosePlayer));
    visibility(&s, &sorted, &[]);
    s.pick("choose C", |_, o| *o == OptionDesc::Player { player: C });
    assert_eq!((s.who(), s.kind()), (C, ChoiceKind::SeparatePiles));
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for game in [&mut s, &mut saved] {
        game.respond(Response::Pick(vec![0]));
        assert_eq!((game.who(), game.kind()), (A, ChoiceKind::TakePile));
        game.respond(Response::Pick(vec![0]));
        assert_eq!((game.who(), game.kind()), (A, ChoiceKind::OrderBottom));
        assert_eq!(game.st.zones.list(Library, A), &ids);
    }
    visibility(&s, &sorted, &[(A, vec![ids[3]])]);
    let mut saved_again = Script::new(load_json(&save_json(&saved.st)).unwrap());
    let mut reverse = Script::new(load_json(&save_json(&saved.st)).unwrap());
    for game in [&mut s, &mut saved_again] {
        game.respond(Response::Order(vec![1, 0]));
        assert_eq!(names(game, Hand), ["Forest"]);
        assert_eq!(game.st.zones.list(Library, A), &[ids[1], ids[2], ids[0]]);
        assert!(names(game, Graveyard).is_empty());
        let view = seat_view(&game.st, Seat::Spectator);
        assert!(view.revealed.is_empty() && view.public_choices.is_empty());
    }
    assert_eq!(s.st.state_hash(), saved_again.st.state_hash());
    reverse.respond(Response::Order(vec![0, 1]));
    assert_eq!(reverse.st.zones.list(Library, A), &[ids[2], ids[1], ids[0]]);
    for seat in [Seat::Player(B), Seat::Player(C), Seat::Spectator] {
        assert_eq!(seat_view(&s.st, seat), seat_view(&reverse.st, seat));
    }
    assert_eq!(saved_again.events, reverse.events);
}

#[test]
fn empty_hand_pile_and_one_card_remainder_do_not_draw_or_move_the_card() {
    let (mut s, ids) = bottom_scene(2, &["Island"]);
    s.respond(Response::Pick(vec![]))
        .respond(Response::Pick(vec![0]));
    assert_eq!(s.kind(), ChoiceKind::Priority);
    assert!(names(&s, Hand).is_empty());
    assert_eq!(s.st.zones.list(Library, A), &ids);
    assert!(seat_view(&s.st, Seat::Spectator).revealed.is_empty());
    let (mut s, _) = bottom_scene(2, &["Forest", "Forest"]);
    s.respond(Response::Pick(vec![]))
        .respond(Response::Pick(vec![1]));
    assert_eq!(s.kind(), ChoiceKind::Priority);
    assert_eq!(names(&s, Hand), ["Forest", "Forest"]);
    assert!(s.st.zones.list(Library, A).is_empty());
}

#[test]
fn a_trigger_can_measure_domain_after_its_controller_loses_a_land() {
    const BOUNCE: &str = "Name:Test Rock Recall\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | ValidTgts$ Land | Origin$ Battlefield | Destination$ Hand";
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[SURVEY, BOUNCE], &[]),
        2556,
    );
    sc.turn(A, Step::PrecombatMain);
    sc.cards(A, Battlefield, &["Forest", "Forest", "Island", "Mountain"]);
    let ids = sc.cards(A, Library, &["Mountain", "Swamp", "Forest"]);
    sc.library(B, "Island", 6);
    sc.cards(A, Hand, &["Test Rock Survey", "Test Rock Recall"]);
    let mut s = Script::new(sc.build());
    s.cast("Test Rock Survey").pay().pass_all();
    s.cast("Test Rock Recall")
        .target("Island")
        .pay()
        .pass_all()
        .pass_all();
    assert_eq!((s.who(), s.kind()), (B, ChoiceKind::SeparatePiles));
    assert_eq!(s.options().len(), 2);
    visibility(&s, &[ids[2], ids[1]], &[]);
    s.respond(Response::Pick(vec![0]))
        .respond(Response::Pick(vec![1]));
    assert_eq!(names(&s, Hand), ["Island", "Swamp"]);
    assert_eq!(names(&s, Graveyard), ["Test Rock Recall", "Forest"]);
    assert_eq!(names(&s, Library), ["Mountain"]);
}

#[test]
fn fixed_trigger_uses_the_same_graveyard_pile_as_a_spell() {
    let rule = SURVEY
        .replace("PeekAmount$ X", "PeekAmount$ 2")
        .replace("\nSVar:X:Count$Domain", "");
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[&rule], &[]),
        2556,
    );
    sc.turn(A, Step::PrecombatMain);
    sc.cards(A, Library, &["Mountain", "Swamp", "Forest"]);
    sc.library(B, "Island", 6);
    sc.card(A, Hand, "Test Rock Survey");
    let mut s = Script::new(sc.build());
    s.cast("Test Rock Survey").pay().pass_all().pass_all();
    assert_eq!((s.who(), s.kind()), (B, ChoiceKind::SeparatePiles));
    s.respond(Response::Pick(vec![]))
        .respond(Response::Pick(vec![0]));
    assert_eq!(s.kind(), ChoiceKind::OrderGraveyard);
    s.respond(Response::Order(vec![1, 0]));
    assert_eq!(names(&s, Graveyard), ["Swamp", "Forest"]);
    assert_eq!(names(&s, Library), ["Mountain"]);
}

#[test]
fn a_different_group_position_or_count_is_not_silently_accepted() {
    for (rule, from, to) in [
        (DIVINER, "Position$ -1", "Position$ 0"),
        (DIVINER, "Card.IsRemembered", "Card"),
        (DIVINER, "ChangeZoneAll", "ChangeZone"),
        (DIVINER, "RememberRevealed$ True", "RememberRevealed$ False"),
        (SURVEY, "Count$Domain", "Count$LifeTotal"),
        (SURVEY, "Count$Domain", "Count$Domain/Plus.1"),
        (SURVEY, "Opponent", "Targeted"),
    ] {
        assert!(
            !forge_test_blockers(&rule.replace(from, to)).is_empty(),
            "{to}"
        );
    }
}
