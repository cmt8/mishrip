//! D-627. Targeting a player who searches their own hidden library.
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, Primitive, Response,
    player_view, stack::Target, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const TOP:&str="Name:Test Shared Forecast
ManaCost:0
Types:Sorcery
A:SP$ ChangeZone | Origin$ Library | Destination$ Library | ChangeType$ Card | DefinedPlayer$ Targeted | ValidTgts$ Player | TargetMin$ 2 | TargetMax$ 2 | LibraryPosition$ 0 | ChangeNum$ 1 | SpellDescription$ Text.
Oracle:Choose two target players. Each of them searches their library for a card, then shuffles and puts that card on top.";
const LAND:&str="Name:Test Path Party
ManaCost:0
Types:Sorcery
A:SP$ ChangeZone | ValidTgts$ Player | TargetMin$ 0 | TargetMax$ Seats | DefinedPlayer$ Targeted | ChangeNum$ 1 | ChangeType$ Land.Basic | Origin$ Library | Destination$ Battlefield | Optional$ True | ShuffleNonMandatory$ True | SpellDescription$ Text.
SVar:Seats:PlayerCountPlayers$Amount
Oracle:Any number of target players may each search their library for a basic land card, put it onto the battlefield under their control, then shuffle.";
const EXIT: &str = "Name:Test Early Departure\nManaCost:0\nTypes:Instant\nA:SP$ LosesGame | ValidTgts$ Player | SpellDescription$ Text.\nOracle:Text.";
fn scene() -> Script {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[TOP, LAND, EXIT], &[]),
        627,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B, C] {
        sc.cards(
            p,
            Library,
            &["Plains", "Island", "Forest", "Test Early Departure"],
        );
    }
    sc.cards(
        A,
        Hand,
        &[
            "Test Shared Forecast",
            "Test Path Party",
            "Test Early Departure",
        ],
    );
    Script::new(sc.build())
}
fn targets(s: &mut Script, players: &[PlayerId]) {
    assert_eq!(s.kind(), ChoiceKind::ChooseTargets { slot: 0 });
    let ids = players
        .iter()
        .map(|&p| {
            s.options()
                .iter()
                .position(|o| {
                    *o == OptionDesc::Target {
                        target: Target::Player(p),
                    }
                })
                .unwrap()
        })
        .collect();
    s.respond(Response::Pick(ids));
}
fn take(s: &mut Script, p: PlayerId, name: &str) -> ObjectId {
    assert_eq!((s.who(), s.kind()), (p, ChoiceKind::SearchLibrary));
    for q in [A, B, C] {
        let v = player_view(&s.st, q);
        assert_eq!(v.decision.is_some(), q == p);
        if p == q {
            assert!(v.revealed.iter().all(|o| o.owner == p));
        } else {
            assert!(v.revealed.is_empty());
        }
    }
    let id = s.find(p, Library, name).unwrap();
    assert!(
        s.options()
            .iter()
            .all(|o| matches!(o,OptionDesc::Card{card} if s.st.object(*card).owner==p))
    );
    s.pick("my own card", |_, o| *o == OptionDesc::Card { card: id });
    id
}
#[test]
fn two_players_choose_privately_in_turn_order_then_both_shuffle_and_place_on_top() {
    let mut s = scene();
    s.cast("Test Shared Forecast");
    assert_eq!(s.decision().prim, Primitive::PickN { min: 1, max: 1 });
    for bad in [vec![], vec![0, 0], vec![0, 1, 2]] {
        let before = s.st.state_hash();
        assert!(engine_core::step(&mut s.st, Response::Pick(bad)).is_err());
        assert_eq!(s.st.state_hash(), before);
    }
    s.target_player(C);
    assert!(!s.options().contains(&OptionDesc::Target {
        target: Target::Player(C)
    }));
    s.target_player(B);
    s.pass_all();
    assert_eq!(s.decision().prim, Primitive::PickN { min: 1, max: 1 });
    let b = take(&mut s, B, "Island");
    assert_eq!(s.count(|e| matches!(e, Event::Shuffled { .. })), 0);
    let mut resume = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut resume] {
        let c = take(g, C, "Test Early Departure");
        for (p, id) in [(B, b), (C, c)] {
            assert_eq!(g.st.zones.list(Library, p).last(), Some(&id));
        }
        assert_eq!(g.count(|e| matches!(e, Event::Shuffled { .. })), 2);
        assert!(g.st.stack.is_empty());
    }
    assert_eq!(s.st.state_hash(), resume.st.state_hash());
    assert_eq!(s.count(|e| matches!(e, Event::SearchedLibrary { .. })), 2);
    assert_eq!(s.count(|e| matches!(e, Event::Revealed { .. })), 0);
}
#[test]
fn one_departed_target_does_not_cancel_the_other_search() {
    let mut s = scene();
    s.cast("Test Shared Forecast");
    s.target_player(B).target_player(C);
    s.cast("Test Early Departure")
        .target_player(B)
        .pass_all()
        .pass_all();
    let id = take(&mut s, C, "Plains");
    assert_eq!(s.st.zones.list(Library, C).last(), Some(&id));
    assert_eq!(s.count(|e| matches!(e, Event::SearchedLibrary { .. })), 1);
    assert_eq!(s.count(|e| matches!(e, Event::Shuffled { .. })), 1);
}
#[test]
fn declining_each_search_differs_from_accepting_and_finding_nothing() {
    let mut s = scene();
    s.cast("Test Path Party");
    targets(&mut s, &[C, B, A]);
    s.pass_all();
    assert_eq!((s.who(), s.kind()), (A, ChoiceKind::MayAbility));
    s.pick("decline", |_, o| *o == OptionDesc::Decline);
    assert_eq!((s.who(), s.kind()), (B, ChoiceKind::MayAbility));
    s.pick("search", |_, o| *o == OptionDesc::Accept);
    assert_eq!(s.options().len(), 3);
    s.respond(Response::Pick(vec![]));
    assert_eq!((s.who(), s.kind()), (C, ChoiceKind::MayAbility));
    s.pick("also search", |_, o| *o == OptionDesc::Accept);
    take(&mut s, C, "Forest");
    let forest = s.find(C, Battlefield, "Forest").unwrap();
    assert_eq!(engine_core::layers::chars(&s.st, forest).controller, C);
    assert_eq!(s.count(|e| matches!(e, Event::SearchedLibrary { .. })), 2);
    assert_eq!(s.count(|e| matches!(e, Event::Shuffled { .. })), 2);
    assert!(s.st.stack.is_empty());
}
#[test]
fn no_target_is_legal_for_optional_basic_searches() {
    let mut s = scene();
    s.cast("Test Path Party");
    targets(&mut s, &[]);
    s.pass_all();
    assert_eq!(
        s.count(|e| matches!(e, Event::Shuffled { .. } | Event::Fizzled { .. })),
        0
    );
    assert!(s.st.stack.is_empty());
}
#[test]
fn other_deciders_and_disclosures_are_rejected() {
    for bad in [
        TOP.replace("DefinedPlayer$ Targeted", "DefinedPlayer$ You"),
        TOP.replace(
            "DefinedPlayer$ Targeted",
            "DefinedPlayer$ Targeted | Chooser$ You",
        ),
        TOP.replace("ChangeType$ Card", "ChangeType$ Card | Reveal$ True"),
        TOP.replace("LibraryPosition$ 0", "LibraryPosition$ 1"),
        LAND.replace("PlayerCountPlayers$Amount", "PlayerCountOpponents$Amount"),
        LAND.replace("Optional$ True", "Optional$ False"),
        LAND.replace("Land.Basic", "Land"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
