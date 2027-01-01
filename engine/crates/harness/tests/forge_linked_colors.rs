//! D-409. Invented scripts, see docs/rules-notes/d409-linked-graveyard-colors.md.
use engine_core::mana::ManaType::{self, Blue, Green, Red};
use engine_core::objects::SpecialExile;
use engine_core::testing::Scenario;
use engine_core::turn::Step;
use engine_core::zones::Zone::{Battlefield, Exile, Graveyard, Hand};
use engine_core::{GameConfig, ObjectId, OptionDesc, PlayerId, Response, player_view};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const STONE: &str = "Test Memory Prism";
const PRISM: &str = "Name:Test Memory Prism\nManaCost:0\nTypes:Artifact\n\
T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ Take | TriggerDescription$ Text.\n\
SVar:Take:DB$ ChangeZone | TargetMin$ 0 | TargetMax$ 3 | ValidTgts$ Card | Origin$ Graveyard | Destination$ Exile\n\
A:AB$ ManaReflected | Cost$ T | Valid$ Defined.ExiledWith | ColorOrType$ Color | ReflectProperty$ Is | SpellDescription$ Text.\nOracle:Text.";
const CUB: &str = "Name:Test Memory Cub\nManaCost:R G\nTypes:Creature Wolf\nPT:1/2\nOracle:";
const EEL: &str = "Name:Test Memory Eel\nManaCost:U\nTypes:Creature Fish\nPT:2/1\nOracle:";
const PULL: &str = "Name:Test Pull\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Graveyard | Destination$ Exile | ValidTgts$ Card | SpellDescription$ Text.\nOracle:Text.";
const LIFT: &str = "Name:Test Lift\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Battlefield | Destination$ Hand | ValidTgts$ Artifact | SpellDescription$ Text.\nOracle:Text.";

fn start() -> (Script, ObjectId, ObjectId, ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(&[PRISM, CUB, EEL, PULL, LIFT], &[]),
        409,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 10);
    }
    sc.turn(A, Step::PrecombatMain);
    sc.cards(A, Hand, &[STONE, "Test Lift", "Test Pull"]);
    let cub = sc.card(A, Graveyard, "Test Memory Cub");
    let eel = sc.card(B, Graveyard, "Test Memory Eel");
    sc.card(B, Graveyard, "Forest");
    let mut s = Script::new(sc.build());
    s.cast(STONE).pass_all();
    let prism = s.find(A, Battlefield, STONE).unwrap();
    (s, prism, cub, eel)
}
fn offered(s: &Script, id: ObjectId) -> Vec<ManaType> {
    s.options()
        .iter()
        .filter_map(|o| match o {
            OptionDesc::TapForMana { source, mana, .. } if *source == id => Some(*mana),
            _ => None,
        })
        .collect()
}
#[test]
fn cr_607_2a_each_card_exiled_by_that_trigger_supplies_its_colors() {
    let (mut s, prism, cub, eel) = start();
    let text = card_model::describe::rules_text(s.st.card_def(prism)).join(" ");
    assert!(
        text.contains("up to three target cards from graveyards"),
        "{text}"
    );
    s.target_object(eel);
    let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut replay] {
        g.target_object(cub)
            .respond(Response::Pick(vec![]))
            .pass_all();
        assert_eq!(offered(g, prism), [Blue, Red, Green]);
        for p in [A, B] {
            let view = player_view(&g.st, p);
            assert_eq!(view.exile.len(), 2);
            assert!(view.exile.iter().all(
                |c| matches!(c.special_exile,Some(SpecialExile::Linked{source,..})if source==prism)
            ));
        }
        g.tap(STONE, Green);
        assert_eq!(g.st.player(A).mana_pool.total(), 1);
    }
    assert_eq!(save_json(&s.st), save_json(&replay.st));
}
#[test]
fn cr_608_2b_a_card_exiled_in_response_has_no_link() {
    let (mut s, prism, cub, eel) = start();
    s.target_object(cub)
        .target_object(eel)
        .respond(Response::Pick(vec![]))
        .cast("Test Pull")
        .target_object(cub)
        .pass_all()
        .pass_all();
    assert!(s.find(A, Exile, "Test Memory Cub").is_some());
    assert!(s.find(B, Exile, "Test Memory Eel").is_some());
    assert_eq!(offered(&s, prism), [Blue]);
}
#[test]
fn cr_400_7_a_recast_source_with_zero_targets_has_no_link() {
    let (mut s, prism, cub, _) = start();
    s.target_object(cub)
        .respond(Response::Pick(vec![]))
        .pass_all();
    assert_eq!(offered(&s, prism), [Red, Green]);
    s.cast("Test Lift")
        .target_object(prism)
        .pass_all()
        .cast(STONE)
        .pass_all()
        .respond(Response::Pick(vec![]))
        .pass_all();
    let fresh = s.find(A, Battlefield, STONE).unwrap();
    assert_ne!(fresh, prism);
    assert!(offered(&s, fresh).is_empty());
    s.activate(STONE);
    assert!(s.st.object(fresh).tapped);
    assert_eq!(s.st.player(A).mana_pool.total(), 0);
    assert!(s.find(A, Exile, "Test Memory Cub").is_some());
}
#[test]
fn reject_unpaired_exile_and_wrong_zones() {
    for bad in [
        PRISM.replace("TargetMin$ 0", "TargetMin$ 1"),
        PRISM.replace("Origin$ Graveyard", "Origin$ Battlefield"),
        PRISM.replace("Destination$ Exile", "Destination$ Hand"),
        PRISM.replace("Defined.ExiledWith", "Defined.Imprinted"),
        PRISM.replace("Cost$ T", "Cost$ 1 T"),
        PRISM.replace("ValidCard$ Card.Self", "ValidCard$ Creature"),
        PRISM.replace("ReflectProperty$ Is", "ReflectProperty$ Produce"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
