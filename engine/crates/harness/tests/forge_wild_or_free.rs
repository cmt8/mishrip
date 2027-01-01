//! D-699. CR 701.38, 701.20, 701.24 and 608.2c.
use engine_core::{
    ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, Primitive, Response,
    decision::VoteWord::{self, *},
    player_view,
    testing::Scenario,
    turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const CALL: &str = "Name:Test Valley Assembly\nManaCost:0\nTypes:Sorcery\n\
A:SP$ Vote | Defined$ Player | Choices$ Roam,Release | StoreVoteNum$ True | SpellDescription$ Text.\n\
SVar:Roam:DB$ DigUntil | Valid$ Creature.YouOwn | Amount$ VoteNum | FoundDestination$ Battlefield | RevealedDestination$ Library | RevealedLibraryPosition$ 0 | Shuffle$ True\n\
SVar:Release:DB$ ChangeZone | Origin$ Hand | Destination$ Battlefield | ChangeNum$ VoteNum | ChangeType$ Permanent\nOracle:Reveal cards for the first vote and put permanent cards from your hand onto the battlefield for the second vote.";
const ELK: &str = "Name:Test Valley Elk\nManaCost:3\nTypes:Creature Elk\nPT:2/3\nOracle:Text.";
const BIRD: &str = "Name:Test Valley Bird\nManaCost:2\nTypes:Creature Bird\nPT:2/2\n\
T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ Song | TriggerDescription$ Text.\n\
SVar:Song:DB$ GainLife | LifeAmount$ 2\nOracle:Text.";
const RAIN: &str = "Name:Test Valley Rain\nManaCost:2\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";
fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[CALL, ELK, BIRD, RAIN], &[]),
        699,
    );
    sc.turn(A, Step::PrecombatMain);
    sc.cards(
        A,
        Hand,
        &[
            "Test Valley Assembly",
            "Test Valley Elk",
            "Forest",
            "Test Valley Rain",
        ],
    );
    sc
}
fn vote(s: &mut Script, w: VoteWord) {
    s.pick("vote", |_, o| *o == OptionDesc::Vote { word: w });
}
fn run(sc: Scenario, votes: [VoteWord; 3]) -> Script {
    let mut s = Script::new(sc.build());
    let source = s.find(A, Hand, "Test Valley Assembly").unwrap();
    let text = card_model::describe::rules_text(s.st.card_def(source)).join(" ");
    assert!(
        text.contains("wild or free") && text.contains("shuffle"),
        "{text}"
    );
    s.cast("Test Valley Assembly").pass_all();
    for (p, w) in [A, B, C].into_iter().zip(votes) {
        assert_eq!(s.who(), p);
        vote(&mut s, w);
    }
    assert_eq!(s.count(|e| matches!(e, Event::Shuffled { player: A })), 1);
    s
}
#[test]
fn finish_wild_then_choose_privately_and_let_triggers_wait() {
    let mut sc = scene();
    let cards = sc.cards(
        A,
        Library,
        &[
            "Test Valley Elk",
            "Test Valley Elk",
            "Forest",
            "Test Valley Bird",
            "Forest",
        ],
    );
    let mut s = run(sc, [Wild, Free, Wild]);
    assert_eq!(s.count(|e|matches!(e,Event::Revealed{player:A,cards:shown} if *shown==[cards[4],cards[3],cards[2],cards[1]])),1);
    assert!(s.find(A, Battlefield, "Test Valley Bird").is_some());
    assert!(s.find(A, Battlefield, "Test Valley Elk").is_some());
    assert_eq!(s.st.zones.list(Library, A).len(), 3);
    assert!(s.st.zones.list(Library, A).contains(&cards[0]));
    assert_eq!(s.st.player(A).life, 40);
    assert_eq!(s.kind(), ChoiceKind::ChooseCards);
    assert_eq!(s.decision().prim, Primitive::PickN { min: 0, max: 1 });
    assert_eq!(s.options().len(), 2);
    assert!(player_view(&s.st, B).decision.is_none());
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        let land = g.find(A, Hand, "Forest").unwrap();
        g.pick("land", |_, o| *o == OptionDesc::Card { card: land });
        assert!(g.find(A, Battlefield, "Forest").is_some());
        assert!(g.find(A, Hand, "Test Valley Rain").is_some());
        assert_eq!(g.st.stack.len(), 1);
        g.pass_all();
        assert_eq!(g.st.player(A).life, 42);
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
#[test]
fn free_only_still_shuffles_and_can_put_zero_one_or_both_permanents() {
    for n in 0..=2 {
        let mut sc = scene();
        sc.library(A, "Forest", 5);
        let mut s = run(sc, [Free; 3]);
        assert_eq!(s.count(|e| matches!(e, Event::Revealed { .. })), 0);
        assert_eq!(s.decision().prim, Primitive::PickN { min: 0, max: 2 });
        s.respond(Response::Pick((0..n).collect()));
        assert_eq!(s.st.zones.battlefield.len(), n);
        assert!(s.st.stack.is_empty());
    }
}
#[test]
fn wild_only_uses_all_creatures_available_and_never_offers_the_hand() {
    for n in [0, 1, 2] {
        let mut sc = scene();
        sc.library(A, "Test Valley Elk", n);
        let s = run(sc, [Wild; 3]);
        assert_eq!(s.st.zones.battlefield.len(), n);
        assert!(s.st.zones.list(Library, A).is_empty());
        assert!(s.st.stack.is_empty());
    }
}
#[test]
fn reject_changes_to_who_what_and_where() {
    for bad in [
        CALL.replace("Creature.YouOwn", "Creature.YouDontOwn"),
        CALL.replace("Shuffle$ True", "Shuffle$ False"),
        CALL.replace("ChangeNum$ VoteNum", "ChangeNum$ 2"),
        CALL.replace("ChangeType$ Permanent", "ChangeType$ Creature"),
        CALL.replace("Origin$ Hand", "Origin$ Graveyard"),
        CALL.replace("RevealedLibraryPosition$ 0", "RevealedLibraryPosition$ -1"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
