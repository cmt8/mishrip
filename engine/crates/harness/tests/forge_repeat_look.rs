//! D-691. See docs/rules-notes/d691-repeat-look.md.
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, Response, player_view,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Stairwell";
const LOOK: &str = "Name:Test Stairwell\nManaCost:0\nTypes:Instant\n\
 A:SP$ PeekAndReveal | PeekAmount$ 3 | NoReveal$ True | RememberPeeked$ True | SubAbility$ Start | SpellDescription$ Text.\n\
 SVar:Start:DB$ Repeat | RepeatSubAbility$ Offer | RepeatCheckSVar$ Done | RepeatSVarCompare$ EQ0 | SubAbility$ Keep\n\
 SVar:Offer:DB$ StoreSVar | SVar$ Done | Type$ Number | Expression$ 1 | UnlessPayer$ You | UnlessCost$ PayLife<1> | UnlessResolveSubs$ WhenPaid | SubAbility$ Clear\n\
 SVar:Clear:DB$ Cleanup | ClearRemembered$ True | SubAbility$ Down\n\
 SVar:Down:DB$ Dig | DigNum$ 3 | ChangeNum$ All | DestinationZone$ Library | LibraryPosition$ -1 | NoLooking$ True | SubAbility$ Next\n\
 SVar:Next:DB$ PeekAndReveal | PeekAmount$ 3 | NoReveal$ True | RememberPeeked$ True\n\
 SVar:Keep:DB$ ChangeZone | Origin$ Library | Destination$ Library | LibraryPosition$ 0 | ChangeType$ Card.IsRemembered | ChangeNum$ 3 | SubAbility$ Reset | Hidden$ True | Mandatory$ True | NoReveal$ True | NoLooking$ True | Reorder$ True\n\
 SVar:Reset:DB$ StoreSVar | SVar$ Done | Type$ Number | Expression$ 0 | SubAbility$ End\n\
 SVar:End:DB$ Cleanup | ClearRemembered$ True\nSVar:Done:Number$0\nOracle:Text.";
const LOCK: &str = "Name:Test Stairwell Gate\nManaCost:1\nTypes:Artifact\nS:Mode$ CantChangeLife | ValidPlayer$ You | Description$ Text.\nOracle:Your life total can't change.";
fn start(n: usize, locked: bool) -> (Script, Vec<ObjectId>) {
    let b = forge_test_blockers(LOOK);
    assert!(b.is_empty(), "{b:?}");
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[LOOK, LOCK], &[]),
        691,
    );
    sc.turn(A, Step::PrecombatMain);
    sc.card(A, Hand, NAME);
    if locked {
        sc.card(A, Battlefield, "Test Stairwell Gate");
    }
    sc.library(B, "Mountain", 4);
    let mut cards = sc.cards(
        A,
        Library,
        &[
            "Forest", "Island", "Swamp", "Mountain", "Plains", "Forest", "Swamp",
        ][..n],
    );
    cards.reverse();
    let mut s = Script::new(sc.build());
    s.cast(NAME).pay().pass_all();
    (s, cards)
}
fn group(s: &Script) -> Vec<ObjectId> {
    assert_eq!(s.kind(), ChoiceKind::PayToLookAgain);
    assert!(player_view(&s.st, B).revealed.is_empty());
    assert!(player_view(&s.st, B).decision.is_none());
    player_view(&s.st, A)
        .revealed
        .into_iter()
        .map(|v| v.id)
        .collect()
}
fn pay(s: &mut Script) {
    s.pick("pay", |_, x| matches!(x, OptionDesc::PayCost { .. }));
}
fn keep(s: &mut Script) {
    s.pick("keep", |_, x| matches!(x, OptionDesc::Decline));
}
fn library(s: &Script) -> Vec<ObjectId> {
    s.st.zones.libraries[A.index()]
        .iter()
        .rev()
        .copied()
        .collect()
}
#[test]
fn overlap_after_two_bottom_orders_and_preserve_the_last_group_through_shuffle() {
    let (mut s, c) = start(7, false);
    assert_eq!(group(&s), c[..3]);
    pay(&mut s);
    assert_eq!(s.kind(), ChoiceKind::OrderBottom);
    assert_eq!(s.st.player(A).life, 39);
    assert!(player_view(&s.st, B).revealed.is_empty());
    s.respond(Response::Order(vec![2, 1, 0]));
    assert_eq!(group(&s), c[3..6]);
    pay(&mut s);
    s.respond(Response::Order(vec![1, 0, 2]));
    assert_eq!(group(&s), [c[6], c[2], c[1]]);
    let mut copy = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut copy] {
        keep(g);
        assert_eq!(g.kind(), ChoiceKind::ScryOrder);
        assert_eq!(g.count(|e| matches!(e, Event::Shuffled { player: A })), 1);
        assert_eq!(g.options().len(), 3);
        g.respond(Response::Order(vec![1, 2, 0]));
        assert_eq!(&library(g)[..3], &[c[2], c[1], c[6]]);
        assert_eq!(g.st.player(A).life, 38);
        assert_eq!(g.st.zones.libraries[A.index()].len(), 7);
        assert!(g.st.stack.is_empty());
    }
    assert_eq!(s.st.state_hash(), copy.st.state_hash());
}
#[test]
fn refusing_immediately_and_a_prohibition_both_shuffle_the_rest() {
    for locked in [true, false] {
        let (mut s, c) = start(6, locked);
        if !locked {
            assert_eq!(group(&s), c[..3]);
            keep(&mut s);
        }
        assert_eq!(s.kind(), ChoiceKind::ScryOrder);
        s.respond(Response::Order(vec![1, 0, 2]));
        assert_eq!(&library(&s)[..3], &[c[1], c[0], c[2]]);
        assert_eq!(s.count(|e| matches!(e, Event::Shuffled { player: A })), 1);
        assert_eq!(s.st.player(A).life, 40);
    }
}
#[test]
fn no_minimum_library_size_and_only_one_shuffle() {
    for n in 0..=3 {
        let (mut s, c) = start(n, false);
        assert_eq!(group(&s), c);
        pay(&mut s);
        if n >= 2 {
            s.respond(Response::Order((0..n).rev().collect()));
        }
        assert_eq!(group(&s), c.iter().rev().copied().collect::<Vec<_>>());
        keep(&mut s);
        if n >= 2 {
            s.respond(Response::Order((0..n).rev().collect()));
        }
        assert_eq!(library(&s), c);
        assert_eq!(s.st.player(A).life, 39);
        assert_eq!(s.count(|e| matches!(e, Event::Shuffled { player: A })), 1);
        assert!(s.st.stack.is_empty());
    }
}
#[test]
fn reject_incomplete_or_mismatched_loops() {
    for bad in [
        LOOK.replace("DigNum$ 3", "DigNum$ 5"),
        LOOK.replace("PayLife<1>", "PayLife<0>"),
        LOOK.replace("WhenPaid", "Always"),
        LOOK.replace("Expression$ 0", "Expression$ 1"),
        LOOK.replace("ClearRemembered$ True", "ClearRemembered$ False"),
        LOOK.replace("ChangeNum$ 3", "ChangeNum$ 1"),
        LOOK.replace("NoLooking$ True", "NoLooking$ False"),
        LOOK.replace("Done:Number$0", "Done:Number$1"),
        LOOK.replace(
            "RememberPeeked$ True",
            "RememberPeeked$ True | Reveal$ True",
        ),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
