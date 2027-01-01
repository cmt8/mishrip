//! "An artifact card with mana cost {0} or {1}" (D-111, Forge's `ManaCost<N>`): the mana cost
//! itself, not the mana value. Invented cards in Forge's format. Rules text:
//! docs/rules-notes/d111-modes-and-life.md (CR 202.1, 202.1b, 107.3).

use engine_core::testing::Scenario;
use engine_core::turn::Step;
use engine_core::zones::Zone;
use engine_core::{ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId};
use harness::forge_test_catalog;
use harness::script::Script;

const P0: PlayerId = PlayerId(0);

fn artifact(name: &str, cost: &str) -> String {
    format!("Name:{name}\nManaCost:{cost}\nTypes:Artifact\nOracle:")
}

const TUTOR: &str = "Name:Test Saga Tutor\nManaCost:U\nTypes:Sorcery\n\
    A:SP$ ChangeZone | Origin$ Library | Destination$ Battlefield | ChangeType$ Artifact.ManaCost0,Artifact.ManaCost1 | ChangeNum$ 1 | SpellDescription$ Text.\n\
    Oracle:Search your library for an artifact card with mana cost {0} or {1}, put it onto the battlefield, then shuffle.";

// CR 202.1: a card's mana cost is its mana symbols; CR 202.1b: a card with no mana symbols
// there has no mana cost (a land); an {X} is not {0} (CR 107.3), though its mana value in the
// library is 0; {W} has mana value 1 but is not {1}. Only {0} and {1} are offered.
#[test]
fn cr_202_1_the_mana_cost_not_the_mana_value() {
    let cards = [
        artifact("Test Zero Trinket", "0"),
        artifact("Test One Trinket", "1"),
        artifact("Test X Trinket", "X"),
        artifact("Test White Trinket", "W"),
        artifact("Test Two Trinket", "2"),
        TUTOR.to_string(),
    ];
    let refs: Vec<&str> = cards.iter().map(String::as_str).collect();
    let mut sc = Scenario::new(GameConfig::commander(2), forge_test_catalog(&refs, &[]), 5);
    sc.library(PlayerId(1), "Forest", 10);
    sc.cards(
        P0,
        Zone::Library,
        &[
            "Test Zero Trinket",
            "Test One Trinket",
            "Test X Trinket",
            "Test White Trinket",
            "Test Two Trinket",
            "Forest",
        ],
    );
    sc.card(P0, Zone::Battlefield, "Island");
    sc.card(P0, Zone::Hand, "Test Saga Tutor");
    sc.turn(P0, Step::PrecombatMain);
    let mut s = Script::new(sc.build());
    s.cast("Test Saga Tutor").pay();
    for _ in 0..10 {
        if s.kind() == ChoiceKind::Priority {
            s.pass();
        } else {
            break;
        }
    }
    let offered: Vec<ObjectId> = s
        .options()
        .iter()
        .filter_map(|o| match o {
            OptionDesc::Card { card } => Some(*card),
            _ => None,
        })
        .collect();
    let mut names: Vec<String> = offered.iter().map(|&c| s.name(c)).collect();
    names.sort();
    assert_eq!(
        names,
        ["Test One Trinket", "Test Zero Trinket"],
        "{:?}",
        s.options()
    );
    let cat = forge_test_catalog(&refs, &[]);
    assert_eq!(
        card_model::describe::rules_text(cat.get(cat.find("Test Saga Tutor").unwrap())),
        [
            "Search your library for an artifact card with mana cost {0} or {1}, put it onto the \
          battlefield, then shuffle."
        ]
    );
}
