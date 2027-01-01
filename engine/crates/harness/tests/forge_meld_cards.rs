//! D-692. A physical meld card has an ordinary independent front.
use card_model::{Layout, color_identity};
use engine_core::{GameConfig, OptionDesc, PlayerId, testing::Scenario, turn::Step, zones::Zone};
use harness::{forge_test_blockers, forge_test_catalog, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const MATE: &str = "Name:Test Lunar Herald\nManaCost:0\nTypes:Creature Angel\nPT:2/3\nK:Flying\n\
    MeldPair:Test Lunar Gate\nAlternateMode:Meld\nOracle:Flying";

#[test]
fn the_counterpart_is_its_own_card_and_can_be_cast_alone() {
    let cat = forge_test_catalog(&[MATE], &[]);
    let def = cat.get(cat.find("Test Lunar Herald").unwrap());
    assert_eq!(def.layout, Layout::Meld);
    assert!(!def.layout.double_faced());
    assert_eq!(def.meld_partner.as_deref(), Some("Test Lunar Gate"));
    assert!(def.faces.is_empty());
    assert!(color_identity(def).is_empty());
    let mut sc = Scenario::new(GameConfig::commander(2), cat, 692);
    for p in [A, B] {
        sc.library(p, "Forest", 12);
    }
    let card = sc.card(A, Zone::Hand, "Test Lunar Herald");
    sc.turn(A, Step::PrecombatMain);
    let mut s = Script::new(sc.build());
    assert!(!s.has(|_, o| matches!(o,OptionDesc::CastFace{card:c,..} if *c==card)));
    s.cast("Test Lunar Herald").pass_all();
    let id = s.find(A, Zone::Battlefield, "Test Lunar Herald").unwrap();
    assert_eq!(s.st.object(id).face, 0);
    assert_eq!(s.st.card_def(id).name, "Test Lunar Herald");
}

#[test]
fn the_pair_must_be_declared_once_on_a_physical_permanent_card() {
    for bad in [
        MATE.replace("MeldPair:Test Lunar Gate\n", ""),
        MATE.replace(
            "MeldPair:Test Lunar Gate\n",
            "MeldPair:Test Lunar Gate\nMeldPair:Test Star\n",
        ),
        MATE.replace("AlternateMode:Meld\n", ""),
        MATE.replace("Test Lunar Gate", "Test Lunar Herald"),
        MATE.replace("Test Lunar Gate", ""),
        MATE.replace("Test Lunar Gate", "Test Lunar Gate | Target$ You"),
        MATE.replace(
            "AlternateMode:Meld",
            "AlternateMode:DoubleFaced\nAlternateMode:Meld",
        ),
        MATE.replace("K:Flying", "K:AnUnsupportedKeyword"),
        format!("{MATE}\nALTERNATE\nName:Test Invalid\nTypes:Creature Angel\nPT:9/9"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
