//! D-2391. A paid exception to a search prohibition (CR 116.2d).
use card_model::PlayerRule;
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, Response, player_view,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Gate Inspector";
const PATROL:&str="Name:Test Gate Inspector
ManaCost:0
Types:Creature Cat
PT:1/2
S:Mode$ Continuous | Affected$ Player | AddKeyword$ CantSearchLibrary | IgnoreEffectCost$ 2 | Description$ Text.
Oracle:Players can't search libraries. Any player may pay {2}. If they do, that player ignores this restriction until end of turn.";
const MAP: &str = "Test Lost Map";
const FIND:&str="Name:Test Lost Map
ManaCost:0
Types:Instant
A:SP$ ChangeZone | Origin$ Library | Destination$ Hand | ChangeType$ Card | ChangeNum$ 1 | Mandatory$ True | SpellDescription$ Text.
Oracle:Search your library for a card, put it into your hand, then shuffle.";
const RETURN:&str="Name:Test Rewind
ManaCost:0
Types:Instant
A:SP$ ChangeZone | ValidTgts$ Creature | Origin$ Battlefield | Destination$ Hand | SpellDescription$ Text.
Oracle:Return target creature to its owner's hand.";

fn scene(step: Step) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::free_for_all(2),
        forge_test_catalog(&[PATROL, FIND, RETURN], &[]),
        2391,
    );
    sc.turn(A, step);
    for p in [A, B] {
        sc.cards(p, Hand, &[MAP, MAP]);
        sc.library(p, "Forest", 5);
    }
    sc
}

fn ignore(s: &mut Script, id: ObjectId) {
    s.pick(
        "ignore a particular restriction",
        |_, o| matches!(o,OptionDesc::IgnoreSearchBan {source,cost:2,..} if *source==id),
    );
}
fn offered(s: &Script) -> Vec<ObjectId> {
    s.options()
        .iter()
        .filter_map(|o| match o {
            OptionDesc::IgnoreSearchBan { source, .. } => Some(*source),
            _ => None,
        })
        .collect()
}
fn bans(s: &Script, p: PlayerId) -> usize {
    player_view(&s.st, A).players[p.index()]
        .rules
        .iter()
        .filter(|r| **r == PlayerRule::SearchBanUntilPaid(2))
        .count()
}
fn search(s: &mut Script) {
    s.pass_all();
    assert_eq!(s.kind(), ChoiceKind::SearchLibrary);
    assert!(offered(s).is_empty());
    s.respond(Response::Pick(vec![0]));
}

#[test]
fn a_payment_in_response_survives_save_and_covers_two_searches() {
    let mut sc = scene(Step::PrecombatMain);
    let source = sc.card(B, Battlefield, NAME);
    sc.cards(A, Battlefield, &["Island"; 4]);
    let mut s = Script::new(sc.build());
    s.cast(MAP).pay();
    assert_eq!(s.st.stack.len(), 1);
    ignore(&mut s, source);
    assert_eq!(s.kind(), ChoiceKind::PayMana);
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.pay();
        assert_eq!((g.who(), g.kind()), (A, ChoiceKind::Priority));
        assert_eq!(g.st.stack.len(), 1);
        assert_eq!((bans(g, A), bans(g, B)), (0, 1));
        assert!(offered(g).is_empty());
        assert_eq!(
            g.count(|e| matches!(e,Event::SearchBanIgnored {player:A,source:id,..} if *id==source)),
            1
        );
        search(g);
        g.cast(MAP).pay();
        search(g);
        assert_eq!(
            g.count(|e| matches!(e, Event::SearchedLibrary { player: A })),
            2
        );
        assert_eq!(g.st.zones.list(Hand, A).len(), 2);
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}

#[test]
fn the_player_who_pays_is_the_only_one_exempt() {
    let mut sc = scene(Step::PrecombatMain);
    let source = sc.card(A, Battlefield, NAME);
    sc.card(A, Battlefield, "Island");
    sc.cards(B, Battlefield, &["Island"; 2]);
    let mut s = Script::new(sc.build());
    assert!(offered(&s).is_empty());
    s.cast(MAP).pay().pass();
    ignore(&mut s, source);
    s.pay();
    assert_eq!((s.who(), s.kind()), (B, ChoiceKind::Priority));
    assert_eq!((bans(&s, A), bans(&s, B)), (1, 0));
    s.cast(MAP).pay();
    search(&mut s);
    s.pass_all();
    assert!(s.st.stack.is_empty());
    assert_eq!(s.count(|e| matches!(e, Event::Shuffled { player: A })), 1);
    assert!(!s.st.player(A).searched_own_library_this_turn);
    assert!(s.st.player(B).searched_own_library_this_turn);
}

#[test]
fn two_copies_require_two_payments_even_under_different_controllers() {
    let mut sc = scene(Step::PrecombatMain);
    let own = sc.card(A, Battlefield, NAME);
    let other = sc.card(B, Battlefield, NAME);
    sc.cards(A, Battlefield, &["Island"; 4]);
    let mut s = Script::new(sc.build());
    assert_eq!(offered(&s), [own, other]);
    ignore(&mut s, other);
    s.pay().cast(MAP).pay().pass_all();
    assert!(!s.st.player(A).searched_own_library_this_turn);
    assert_eq!(offered(&s), [own]);
    let mut restored = Script::new(load_json(&save_json(&s.st)).unwrap());
    assert_eq!(offered(&restored), [own]);
    ignore(&mut restored, own);
    restored.pay().cast(MAP).pay();
    search(&mut restored);
    assert!(restored.st.player(A).searched_own_library_this_turn);
}

#[test]
fn the_same_card_returning_to_play_is_a_new_source() {
    let mut sc = scene(Step::PrecombatMain);
    let original = sc.card(A, Battlefield, NAME);
    sc.cards(A, Battlefield, &["Island"; 4]);
    sc.card(A, Hand, "Test Rewind");
    let mut s = Script::new(sc.build());
    ignore(&mut s, original);
    s.pay()
        .cast("Test Rewind")
        .target_object(original)
        .pay()
        .pass_all();
    s.cast(NAME).pay().pass_all();
    let current = s.find(A, Battlefield, NAME).unwrap();
    assert_ne!(original, current);
    assert_eq!(offered(&s), [current]);
    s.cast(MAP).pay().pass_all();
    assert!(!s.st.player(A).searched_own_library_this_turn);
}

#[test]
fn the_exception_ends_at_cleanup() {
    let mut sc = scene(Step::End);
    let source = sc.card(B, Battlefield, NAME);
    sc.cards(A, Battlefield, &["Island"; 4]);
    let mut s = Script::new(sc.build());
    ignore(&mut s, source);
    s.pay();
    assert_eq!(bans(&s, A), 0);
    s.pass_all();
    assert_eq!(s.st.turn.active, B);
    assert_eq!(bans(&s, A), 1);
    s.pass();
    assert_eq!(offered(&s), [source]);
}

#[test]
fn reject_different_scope_payment_and_conditions() {
    for bad in [
        PATROL.replace("Affected$ Player", "Affected$ Opponent"),
        PATROL.replace("IgnoreEffectCost$ 2", "IgnoreEffectCost$ X"),
        PATROL.replace("IgnoreEffectCost$ 2", "IgnoreEffectCost$ 0"),
        PATROL.replace("IgnoreEffectCost$ 2", "IgnoreEffectCost$ 1 G"),
        PATROL.replace(
            "IgnoreEffectCost$ 2",
            "IgnoreEffectCost$ 2 | Condition$ Threshold",
        ),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
