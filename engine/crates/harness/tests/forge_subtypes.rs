//! Subtypes of more than one word (D-098). CR 205.3b (2026-11-06): "Subtypes of creature
//! cards are one or two words and are listed after a long dash. Each word or two-word
//! phrase, as listed in rule 205.3m, is a separate subtype." The only two-word creature type
//! is Time Lord. Rules text: docs/rules-notes/205.3-subtypes.md.

use engine_core::layers::chars;
use engine_core::stack::Target;
use engine_core::testing::Scenario;
use engine_core::zones::Zone;
use engine_core::{ChoiceKind, GameConfig, OptionDesc, PlayerId};
use harness::forge_test_catalog;
use harness::script::Script;

const P0: PlayerId = PlayerId(0);

const LORD: &str = "Name:Test Gallifreyan Sage\nManaCost:G\nTypes:Legendary Creature Time Lord Soldier\nPT:2/2\nOracle:Text.";
// Each has one of the two words as a subtype of its own, not "Time Lord".
const TIME: &str = "Name:Test Clockwork Imp\nManaCost:G\nTypes:Creature Time\nPT:1/1\nOracle:Text.";
const LORD_ONLY: &str =
    "Name:Test Manor Lord\nManaCost:G\nTypes:Creature Lord\nPT:1/1\nOracle:Text.";
const SOLDIER: &str =
    "Name:Test Plain Soldier\nManaCost:G\nTypes:Creature Soldier\nPT:1/1\nOracle:Text.";
const RAISE: &str = "Name:Test Lord Call\nManaCost:G\nTypes:Sorcery\n\
    A:SP$ ChangeZone | Origin$ Graveyard | Destination$ Hand | ValidTgts$ Time Lord.YouCtrl | TgtPrompt$ Select target Time Lord card in your graveyard | SpellDescription$ Text.\n\
    Oracle:Return target Time Lord card from your graveyard to your hand.";
const BANNER: &str = "Name:Test Lord Banner\nManaCost:3\nTypes:Artifact\n\
    K:ETBReplacement:Other:ChooseCT\n\
    SVar:ChooseCT:DB$ ChooseType | Defined$ You | Type$ Creature | AILogic$ MostProminentInComputerDeck | SpellDescription$ As CARDNAME enters, choose a creature type.\n\
    S:Mode$ Continuous | Affected$ Creature.ChosenType+YouCtrl | AddPower$ 1 | AddToughness$ 1 | Description$ Text.\n\
    Oracle:As this artifact enters, choose a creature type.\\nCreatures you control of the chosen type get +1/+1.";

fn scenario() -> Scenario {
    let cards = [LORD, TIME, LORD_ONLY, SOLDIER, RAISE, BANNER];
    let mut sc = Scenario::new(GameConfig::commander(2), forge_test_catalog(&cards, &[]), 5);
    for p in [P0, PlayerId(1)] {
        sc.library(p, "Forest", 20);
    }
    sc
}

// CR 205.3m (2026-11-06): "One creature type is two words long: Time Lord."
#[test]
fn cr_205_3m_a_two_word_creature_type_is_one_subtype() {
    let mut sc = scenario();
    let lord = sc.card(P0, Zone::Battlefield, "Test Gallifreyan Sage");
    let time = sc.card(P0, Zone::Battlefield, "Test Clockwork Imp");
    let s = Script::new(sc.build());
    let c = chars(&s.st, lord);
    assert!(c.has_subtype("Time Lord") && c.has_subtype("Soldier"));
    assert!(!c.has_subtype("Time") && !c.has_subtype("Lord"));
    assert!(!chars(&s.st, time).has_subtype("Time Lord"));
}

// An effect that looks for a Time Lord finds the Time Lord and not a creature that has only
// "Time" or only "Lord" among its subtypes. CR 205.3m (2026-11-06).
#[test]
fn cr_205_3m_an_effect_finds_the_two_word_type_and_nothing_else() {
    let mut sc = scenario();
    sc.cards(P0, Zone::Battlefield, &["Forest"]);
    sc.cards(
        P0,
        Zone::Graveyard,
        &[
            "Test Clockwork Imp",
            "Test Gallifreyan Sage",
            "Test Manor Lord",
            "Test Plain Soldier",
        ],
    );
    sc.card(P0, Zone::Hand, "Test Lord Call");
    let mut s = Script::new(sc.build());
    s.cast("Test Lord Call");
    let targets: Vec<String> = s
        .options()
        .iter()
        .filter_map(|o| match o {
            OptionDesc::Target {
                target: Target::Object(id),
            } => Some(s.name(*id)),
            _ => None,
        })
        .collect();
    assert_eq!(targets, ["Test Gallifreyan Sage"]);
    s.target("Test Gallifreyan Sage").pay().pass_all();
    assert!(s.find(P0, Zone::Hand, "Test Gallifreyan Sage").is_some());
}

// CR 205.3e: the player chooses one existing creature type; Time Lord is one, offered whole
// ("Time" and "Lord" are not).
#[test]
fn cr_205_3e_the_two_word_type_can_be_chosen() {
    let mut sc = scenario();
    sc.cards(P0, Zone::Battlefield, &["Forest"; 3]);
    let lord = sc.card(P0, Zone::Battlefield, "Test Gallifreyan Sage");
    let soldier = sc.card(P0, Zone::Battlefield, "Test Plain Soldier");
    sc.card(P0, Zone::Hand, "Test Lord Banner");
    let mut s = Script::new(sc.build());
    s.cast("Test Lord Banner").pay().pass_all();
    assert!(matches!(s.kind(), ChoiceKind::Choose { .. }));
    let names: Vec<&str> = s
        .options()
        .iter()
        .filter_map(|o| match o {
            OptionDesc::CreatureType { name } => Some(name.name()),
            _ => None,
        })
        .collect();
    assert!(names.contains(&"Time Lord"));
    assert!(!names.contains(&"Time") && !names.contains(&"Lord"));
    s.pick(
        "choose Time Lord",
        |_, o| matches!(o, OptionDesc::CreatureType { name } if name.name() == "Time Lord"),
    );
    s.pass_all();
    assert_eq!(chars(&s.st, lord).power, Some(3));
    assert_eq!(chars(&s.st, soldier).power, Some(1));
}
