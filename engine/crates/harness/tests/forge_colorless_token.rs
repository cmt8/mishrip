//! D-104 part 3: a token script that says `Colors:colorless` (Forge's Thopter, Servo, ...
//! tokens): invented token in Forge's format, created by an invented card and looked at.

use engine_core::layers::chars;
use engine_core::testing::Scenario;
use engine_core::turn::Step;
use engine_core::zones::Zone;
use engine_core::{GameConfig, PlayerId};
use harness::forge_test_catalog;
use harness::script::Script;

const P0: PlayerId = PlayerId(0);
const P1: PlayerId = PlayerId(1);

const THOPTER: [(&str, &str); 1] = [(
    "c_1_1_test_thopter_flying",
    "Name:Test Thopter Token\nManaCost:no cost\nColors:colorless\nTypes:Artifact Creature Thopter\nPT:1/1\nK:Flying\nOracle:Flying",
)];

// CR 105.2c, 111.4 (2026-11-06): a colorless token has no color; it is an artifact creature
// (CR 205.2a) with flying, and its name is "Test Thopter Token" (CR 111.4).
#[test]
fn a_colorless_token_has_no_color() {
    let make = "Name:Test Thopter Maker\nManaCost:1\nTypes:Sorcery\n\
        A:SP$ Token | TokenScript$ c_1_1_test_thopter_flying | SpellDescription$ Text.\nOracle:Text.";
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[make], &THOPTER),
        31,
    );
    for p in [P0, P1] {
        sc.library(p, "Forest", 20);
    }
    sc.turn(P0, Step::PrecombatMain);
    sc.cards(P0, Zone::Battlefield, &["Plains"]);
    sc.card(P0, Zone::Hand, "Test Thopter Maker");
    let mut s = Script::new(sc.build());
    s.cast("Test Thopter Maker").pay();
    for _ in 0..20 {
        s.pass_all();
        if s.st.stack.is_empty() {
            break;
        }
    }
    let id =
        s.st.zones
            .battlefield
            .iter()
            .copied()
            .find(|&id| chars(&s.st, id).name == "Test Thopter Token")
            .expect("the token");
    let c = chars(&s.st, id);
    assert!(c.colors.is_empty(), "{:?}", c.colors);
    assert!(c.is(card_model::CardType::Artifact) && c.is(card_model::CardType::Creature));
    assert!(c.has(card_model::Keyword::Flying));
    assert!(c.has_subtype("Thopter"));
    assert_eq!((c.power, c.toughness), (Some(1), Some(1)));
}
