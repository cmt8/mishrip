//! D-1792. Creature types as cumulative requirements on a single card.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, Response, player_view,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Star Beacon";
const SEARCH:&str="Name:Test Star Beacon\nManaCost:1\nTypes:Artifact
A:AB$ ChangeZone | Cost$ Sac<1/CARDNAME> | Origin$ Library | Destination$ Hand | ChangeType$ Bird.Wizard | SorcerySpeed$ True | SpellDescription$ Text.
Oracle:Sacrifice this artifact: Search your library for a Bird Wizard card, reveal it, put it into your hand, then shuffle. Activate only as a sorcery.";
const BIRD: &str = "Name:Test Wren\nManaCost:G\nTypes:Creature Bird\nPT:1/1\nOracle:";
const WIZARD: &str = "Name:Test Stargazer\nManaCost:1 U\nTypes:Creature Wizard\nPT:2/1\nOracle:";
const BOTH: &str =
    "Name:Test Sky Reader\nManaCost:2 U\nTypes:Creature Bird Wizard\nPT:2/3\nOracle:";
const CHANGER: &str = "Name:Test Wave\nManaCost:3\nTypes:Creature Shapeshifter\nPT:1/2\nK:Changeling\nOracle:Changeling";
const CHARM: &str =
    "Name:Test Feather Charm\nManaCost:2\nTypes:Kindred Artifact Wizard Bird\nOracle:";
fn search(filter: &str) -> (Script, Vec<ObjectId>) {
    let spell = SEARCH.replace("Bird.Wizard", filter);
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[&spell, BIRD, WIZARD, BOTH, CHANGER, CHARM], &[]),
        1792,
    );
    sc.turn(A, Step::PrecombatMain);
    sc.library(B, "Island", 5);
    let host = sc.card(A, Battlefield, NAME);
    let cards = sc.cards(
        A,
        Library,
        &[
            "Test Wren",
            "Test Stargazer",
            "Test Sky Reader",
            "Test Wave",
            "Test Feather Charm",
            "Island",
        ],
    );
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(host)).join(" ");
    if filter == "Bird.Wizard" {
        assert!(text.contains("Bird Wizard card"), "{text}");
    }
    s.activate(NAME).pay().pass_all();
    assert_eq!(s.kind(), ChoiceKind::SearchLibrary);
    assert!(player_view(&s.st, B).revealed.is_empty());
    (s, cards)
}
fn offered(s: &Script) -> Vec<ObjectId> {
    let mut ids = s
        .options()
        .iter()
        .filter_map(|o| {
            if let OptionDesc::Card { card } = o {
                Some(*card)
            } else {
                None
            }
        })
        .collect::<Vec<_>>();
    ids.sort();
    ids
}
#[test]
fn both_required_in_library_including_changeling_and_noncreature_kindred() {
    let (mut s, cards) = search("Bird.Wizard");
    assert_eq!(offered(&s), cards[2..5]);
    let mut save = Script::new(load_json(&save_json(&s.st)).unwrap());
    let mark = s.events.len();
    for g in [&mut s, &mut save] {
        g.pick("Kindred", |_, o| *o == OptionDesc::Card { card: cards[4] });
        assert!(g.find(A, Hand, "Test Feather Charm").is_some());
        assert_eq!(
            g.count(|e| matches!(e,Event::Revealed{player:A,cards:seen} if seen==&[cards[4]])),
            1
        );
        assert_eq!(g.count(|e| matches!(e, Event::Shuffled { player: A })), 1);
    }
    assert_eq!(&s.events[mark..], save.events);
    assert_eq!(s.st.state_hash(), save.st.state_hash());
}
#[test]
fn order_is_irrelevant_and_a_private_miss_still_shuffles() {
    let (mut s, cards) = search("Wizard.Bird");
    assert_eq!(offered(&s), cards[2..5]);
    s.respond(Response::Pick(vec![]));
    assert!(s.st.zones.hands[0].is_empty());
    assert_eq!(s.count(|e| matches!(e, Event::Revealed { .. })), 0);
    assert_eq!(s.count(|e| matches!(e, Event::Shuffled { player: A })), 1);
}
#[test]
fn alternatives_and_type_restrictions_keep_their_meanings() {
    let (s, cards) = search("Bird,Wizard");
    assert_eq!(offered(&s), cards[..5]);
    let (s, cards) = search("Creature.Wizard");
    assert_eq!(offered(&s), cards[1..4]);
    for bad in ["Bird.UnknownTag", "Bird.Wizard+UnknownTag", "Bird..Wizard"] {
        assert!(!forge_test_blockers(&SEARCH.replace("Bird.Wizard", bad)).is_empty());
    }
}
