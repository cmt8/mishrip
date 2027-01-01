//! D-520. See docs/rules-notes/d520-mana-tests.md.
use engine_core::testing::Scenario;
use engine_core::turn::Step;
use engine_core::zones::Zone::{Battlefield, Graveyard, Hand, Library};
use engine_core::{GameConfig, OptionDesc, PlayerId, player_view};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const SEEK: &str = "Name:Test Expedition\nManaCost:0\nTypes:Sorcery\n\
A:SP$ ChangeZone | Origin$ Library | Destination$ Hand | ChangeType$ Artifact.hasManaAbility,Land.Basic | ChangeNum$ 1 | ShuffleNonMandatory$ True | SpellDescription$ Text.\n\
Oracle:Search your library for an artifact card with a mana ability or a basic land card, reveal it, put it into your hand, then shuffle.";
const MANA: &str = "Name:Test Prism Gate\nManaCost:2\nTypes:Artifact\nA:AB$ Mana | Cost$ 2 T | Produced$ G | SpellDescription$ Text.\nOracle:Text.";
const WATCH: &str = "Name:Test Lens\nManaCost:1\nTypes:Artifact\n\
T:Mode$ TapsForMana | ValidCard$ Land | Activator$ You | Execute$ Extra | TriggerZones$ Battlefield | Static$ True | TriggerDescription$ Text.\n\
SVar:Extra:DB$ ManaReflected | ColorOrType$ Type | ReflectProperty$ Produced | Defined$ You\nOracle:Text.";
const LAND: &str = "Name:Test Ridge\nManaCost:no cost\nTypes:Artifact Land Mountain\nOracle:";
const RELIC: &str = "Name:Test Ring\nManaCost:2\nTypes:Artifact\nA:AB$ GainLife | Cost$ T | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";
const MDFC: &str = "Name:Test Pin\nManaCost:2\nTypes:Artifact\nAlternateMode:Modal\nOracle:\n\nALTERNATE\n\nName:Test Sky\nManaCost:no cost\nTypes:Land\nA:AB$ Mana | Cost$ T | Produced$ U | SpellDescription$ Text.\nOracle:Text.";
const X: &str = "Name:Test Drake\nManaCost:X G\nTypes:Creature Drake\nPT:1/1\nOracle:";
const Y: &str = "Name:Test Wizard\nManaCost:G\nTypes:Creature Elf\nPT:1/1\nA:AB$ GainLife | Cost$ X | LifeAmount$ X | SpellDescription$ Text.\nSVar:X:Count$xPaid\nOracle:You gain X life.";
const Z: &str = "Name:Test Cat\nManaCost:4 G\nTypes:Creature Cat\nPT:3/3\nOracle:";
const PRICE: &str = "Name:Test Glass\nManaCost:2\nTypes:Artifact\n\
A:AB$ Mana | Cost$ T | Produced$ Any | Amount$ 5 | RestrictValid$ Spell.Creature+cmcGE4,Spell.Creature+hasXCost | SpellDescription$ Text.\nOracle:Text.";
const STOP: &str = "Name:Test Stop\nManaCost:0\nTypes:Instant\nA:SP$ Counter | TargetType$ Spell | ValidTgts$ Card.hasXCost | SpellDescription$ Text.\nOracle:Counter target spell with {X} in its mana cost.";
fn scene(defs: &[&str]) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(defs, &[]),
        520,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 4);
    }
    sc.turn(A, Step::PrecombatMain);
    sc
}
#[test]
fn cr_605_1_abilities_on_cards_in_a_library() {
    let mut sc = scene(&[SEEK, MANA, WATCH, LAND, RELIC, MDFC]);
    sc.card(A, Hand, "Test Expedition");
    sc.cards(
        A,
        Library,
        &[
            "Test Prism Gate",
            "Test Lens",
            "Test Ridge",
            "Test Ring",
            "Test Pin",
        ],
    );
    let mut s = Script::new(sc.build());
    s.cast("Test Expedition").pass_all();
    let mut choices: Vec<_> = s
        .options()
        .iter()
        .filter_map(|o| {
            if let OptionDesc::Card { card } = o {
                Some(s.name(*card))
            } else {
                None
            }
        })
        .collect();
    choices.sort();
    assert_eq!(
        choices,
        [
            "Forest",
            "Forest",
            "Forest",
            "Forest",
            "Test Lens",
            "Test Prism Gate",
            "Test Ridge"
        ]
    );
    assert!(player_view(&s.st, B).decision.is_none());
    let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut replay] {
        g.pick(
            "mana",
            |s, o| matches!(o,OptionDesc::Card{card}if s.name(*card)=="Test Prism Gate"),
        );
        assert!(g.find(A, Hand, "Test Prism Gate").is_some());
    }
    assert_eq!(save_json(&s.st), save_json(&replay.st));
}
#[test]
fn cr_202_1_the_symbol_is_in_the_mana_cost_even_when_zero() {
    let mut sc = scene(&[X, Y, Z, PRICE, STOP]);
    sc.cards(
        A,
        Hand,
        &["Test Drake", "Test Wizard", "Test Cat", "Test Stop"],
    );
    sc.card(A, Battlefield, "Test Glass");
    let mut s = Script::new(sc.build());
    assert!(s.can_cast("Test Drake"));
    assert!(s.can_cast("Test Cat"));
    assert!(!s.can_cast("Test Wizard"));
    s.cast("Test Drake").x(0).pay();
    let spell = s.st.stack[0].id;
    s.cast("Test Stop").target_object(spell).pass_all();
    assert!(s.find(A, Graveyard, "Test Drake").is_some());
}
#[test]
fn no_x_in_the_mana_cost() {
    let mut sc = scene(&[Y, STOP]);
    sc.cards(A, Hand, &["Test Wizard", "Test Stop"]);
    sc.card(A, Battlefield, "Forest");
    let mut s = Script::new(sc.build());
    s.cast("Test Wizard").pay();
    assert!(!s.can_cast("Test Stop"));
}
#[test]
fn block_unsupported_filters() {
    for bad in [
        SEEK.replace("hasManaAbility", "hasManaAbility+Blue"),
        STOP.replace("hasXCost", "hasManaAbility"),
        PRICE.replace("hasXCost", "hasYCost"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
