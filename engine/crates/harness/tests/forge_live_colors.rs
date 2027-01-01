//! D-408. Invented scripts, see docs/rules-notes/d408-live-color-sources.md.
use engine_core::mana::ManaType::{self, Black, Green, Red};
use engine_core::testing::Scenario;
use engine_core::turn::Step;
use engine_core::zones::Zone::{Battlefield, Graveyard, Hand};
use engine_core::{GameConfig, ObjectId, OptionDesc, PlayerId};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const TOMB: &str = "Name:Test Prism Tomb\nManaCost:1\nTypes:Artifact\n\
A:AB$ ManaReflected | Cost$ T | Valid$ Defined.ValidGraveyard Creature.Legendary+YouOwn | ColorOrType$ Color | ReflectProperty$ Is | SpellDescription$ Text.\nOracle:Text.";
const MIRROR: &str = "Name:Test Prism Well\nManaCost:no cost\nTypes:Land\n\
A:AB$ ManaReflected | Cost$ T | Valid$ Artifact.YouCtrl | ColorOrType$ Color | ReflectProperty$ Produce | SpellDescription$ Text.\nOracle:Text.";
const PACK: &str = "Name:Test Prism Howl\nManaCost:2\nTypes:Enchantment\n\
S:Mode$ Continuous | Affected$ Creature.Wolf+YouCtrl | AddAbility$ Shine | Description$ Text.\n\
SVar:Shine:AB$ ManaReflected | Cost$ T | Valid$ Defined.Self | ColorOrType$ Color | ReflectProperty$ Is | SpellDescription$ Text.\nOracle:Text.";
const CUB: &str =
    "Name:Test Prism Cub\nManaCost:R G\nTypes:Legendary Creature Wolf\nPT:1/2\nOracle:";
const HAZE: &str = "Name:Test Prism Haze\nManaCost:B\nTypes:Enchantment Aura\nK:Enchant:Creature\n\
S:Mode$ Continuous | AffectedDefined$ Enchanted | Affected$ Creature | SetColor$ Black | Description$ Text.\nOracle:Enchant creature\\nEnchanted creature is black.";
const SPARK: &str = "Name:Test Prism Spark\nManaCost:R\nTypes:Instant\nK:Flashback:R\nA:SP$ GainLife | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";
const ELF: &str = "Name:Test Prism Elf\nManaCost:B\nTypes:Creature Elf\nPT:1/1\nOracle:";
fn setup(tomb: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(&[tomb, MIRROR, PACK, CUB, HAZE, SPARK, ELF], &[]),
        408,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 10);
    }
    sc.turn(A, Step::PrecombatMain);
    sc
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
fn cr_106_7_reflect_the_colors_matching_in_your_graveyard_even_if_tapped() {
    let mut sc = setup(TOMB);
    let tomb = sc.card(A, Battlefield, "Test Prism Tomb");
    let mirror = sc.card(A, Battlefield, "Test Prism Well");
    sc.cards(A, Graveyard, &["Test Prism Cub", "Test Prism Elf"]);
    sc.card(B, Graveyard, "Test Prism Cub");
    sc.card(A, Hand, "Test Prism Cub");
    let mut s = Script::new(sc.build());
    for id in [tomb, mirror] {
        assert_eq!(offered(&s, id), [Red, Green]);
    }
    s.cast("Test Prism Cub").tap("Test Prism Tomb", Green);
    let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut replay] {
        assert_eq!(offered(g, mirror), [Red]);
        g.tap("Test Prism Well", Red).pass_all();
        assert!(g.find(A, Battlefield, "Test Prism Cub").is_some());
    }
    assert_eq!(save_json(&s.st), save_json(&replay.st));
}
#[test]
fn cr_605_2_no_matching_color_allows_activation_without_payment_credit() {
    let mut sc = setup(TOMB);
    let tomb = sc.card(A, Battlefield, "Test Prism Tomb");
    sc.card(A, Graveyard, "Test Prism Elf");
    sc.card(B, Graveyard, "Test Prism Cub");
    sc.card(A, Hand, "Test Prism Spark");
    let mut s = Script::new(sc.build());
    assert!(offered(&s, tomb).is_empty());
    assert!(!s.can_cast("Test Prism Spark"));
    s.activate("Test Prism Tomb");
    assert!(s.st.object(tomb).tapped);
    assert_eq!(s.st.player(A).mana_pool.total(), 0);
}
#[test]
fn cr_601_2a_casting_the_only_red_card_removes_it_before_payment() {
    let prism = TOMB.replace("Creature.Legendary+YouOwn", "Card.YouOwn");
    for first in [true, false] {
        let mut sc = setup(&prism);
        let id = sc.card(
            A,
            Battlefield,
            if first {
                "Test Prism Tomb"
            } else {
                "Test Prism Well"
            },
        );
        if !first {
            let tomb = sc.card(A, Battlefield, "Test Prism Tomb");
            sc.tapped(tomb);
        }
        sc.card(A, Graveyard, "Test Prism Spark");
        let mut s = Script::new(sc.build());
        assert_eq!(offered(&s, id), [Red]);
        assert!(!s.can_cast_with("Test Prism Spark"));
        s.tap(
            if first {
                "Test Prism Tomb"
            } else {
                "Test Prism Well"
            },
            Red,
        );
        s.cast_with("Test Prism Spark").pay().pass_all();
        assert_eq!(s.st.player(A).life, 21);
    }
}
#[test]
fn cr_105_3_granted_abilities_use_the_bearers_live_colors() {
    for aura in [false, true] {
        let mut sc = setup(TOMB);
        sc.card(A, Battlefield, "Test Prism Howl");
        let wolf = sc.card(A, Battlefield, "Test Prism Cub");
        let other = sc.card(B, Battlefield, "Test Prism Cub");
        if aura {
            let id = sc.card(A, Battlefield, "Test Prism Haze");
            sc.attach(id, wolf);
        }
        let s = Script::new(sc.build());
        assert_eq!(
            offered(&s, wolf),
            if aura { vec![Black] } else { vec![Red, Green] }
        );
        assert!(offered(&s, other).is_empty());
    }
}
#[test]
fn reject_other_zones_counts_owners_and_properties() {
    for bad in [
        TOMB.replace("YouOwn", "OppOwn"),
        TOMB.replace("YouOwn", "YouOwn+OppCtrl"),
        TOMB.replace("YouOwn", "YouCtrl"),
        TOMB.replace("ValidGraveyard", "ValidHand"),
        TOMB.replace("ReflectProperty$ Is", "ReflectProperty$ Produce"),
        TOMB.replace("Cost$ T", "Cost$ T Sac<1/CARDNAME>"),
        PACK.replace("ColorOrType$ Color", "ColorOrType$ Type"),
        PACK.replace("ReflectProperty$ Is", "ReflectProperty$ Is | Amount$ 2"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
