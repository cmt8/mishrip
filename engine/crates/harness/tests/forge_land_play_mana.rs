//! D-527. See docs/rules-notes/d527-land-play-mana.md.
use card_model::Color;
use engine_core::mana::ManaType::{self, Black, Blue};
use engine_core::testing::Scenario;
use engine_core::turn::Step;
use engine_core::zones::Zone::{Battlefield, Hand};
use engine_core::{GameConfig, ObjectId, OptionDesc, PlayerId};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const LAND: &str = "Name:Test Delta\nManaCost:no cost\nTypes:Land\n\
A:AB$ Mana | Cost$ T | Produced$ U | ConditionCheckSVar$ X | ConditionSVarCompare$ EQ0 | SubAbility$ Late | SpellDescription$ Text.\n\
SVar:Late:DB$ Mana | Produced$ B | ConditionCheckSVar$ X | ConditionSVarCompare$ GE1\n\
SVar:X:PlayerCountPropertyYou$LandsPlayed\nOracle:Text.";
const GLASS: &str = "Name:Test Bay\nManaCost:no cost\nTypes:Land\n\
A:AB$ ManaReflected | Cost$ T | ColorOrType$ Type | Valid$ Land.YouCtrl | ReflectProperty$ Produce | SpellDescription$ Text.\nOracle:Text.";
const SPELL: &str = "Name:Test Call\nManaCost:U\nTypes:Instant\nA:SP$ Draw | NumCards$ 1 | SpellDescription$ Text.\nOracle:Text.";

fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(&[LAND, GLASS, SPELL], &[]),
        527,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 6);
    }
    sc.turn(A, Step::PrecombatMain);
    sc.card(A, Hand, "Test Call");
    sc
}
fn can(s: &Script, id: ObjectId, t: ManaType) -> bool {
    s.has(|_, o| matches!(o,OptionDesc::TapForMana{source,mana,..} if *source==id&&*mana==t))
}

#[test]
fn cr_305_2a_the_new_land_counts_itself() {
    let mut sc = scene();
    let id = sc.card(A, Hand, "Test Delta");
    let mut s = Script::new(sc.build());
    let colors = card_model::color_identity(s.st.card_def(id));
    assert!(colors.contains(&Color::Blue) && colors.contains(&Color::Black));
    s.pick("play", |_, o| *o == OptionDesc::PlayLand { card: id });
    let delta = s.find(A, Battlefield, "Test Delta").unwrap();
    assert!(can(&s, delta, Black) && !can(&s, delta, Blue));
    assert!(!s.can_cast("Test Call"));
}

#[test]
fn cr_106_7_planning_and_reflection_check_this_turn() {
    let mut sc = scene();
    let delta = sc.card(A, Battlefield, "Test Delta");
    let bay = sc.card(A, Battlefield, "Test Bay");
    let forest = sc.card(A, Hand, "Forest");
    let mut s = Script::new(sc.build());
    for id in [delta, bay] {
        assert!(can(&s, id, Blue) && !can(&s, id, Black));
    }
    assert!(s.can_cast("Test Call"));
    s.pick("play", |_, o| *o == OptionDesc::PlayLand { card: forest });
    let mut copy = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut copy] {
        for id in [delta, bay] {
            assert!(can(g, id, Black) && !can(g, id, Blue));
        }
        assert!(!g.can_cast("Test Call"));
        g.tap("Test Delta", Black).tap("Test Bay", Black);
        assert_eq!(g.st.player(A).mana_pool.amounts[Black.index()], 2);
    }
    assert_eq!(save_json(&s.st), save_json(&copy.st));
}

#[test]
fn refuse_unpaired_conditions() {
    for bad in [
        LAND.replace("GE1", "GT1"),
        LAND.replace("LandsPlayed", "LandsEntered"),
        LAND.replace("Produced$ B", "Produced$ Any"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
