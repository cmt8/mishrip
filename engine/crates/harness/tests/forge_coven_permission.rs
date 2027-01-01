//! D-540. See docs/rules-notes/d540-coven-permission.md.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    GameConfig, OptionDesc, PlayerId, player_view, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Grove Elder";
const ELDER: &str = "Name:Test Grove Elder
ManaCost:1
Types:Creature Elf
PT:2/3
S:Mode$ Continuous | Affected$ Card.TopLibrary+YouCtrl | AffectedZone$ Library | MayLookAt$ You | Description$ Text.
S:Mode$ Continuous | Affected$ Land.TopLibrary+YouCtrl | AffectedZone$ Library | MayPlay$ True | Description$ Text.
S:Mode$ Continuous | CheckSVar$ X | SVarCompare$ GE3 | Affected$ Creature.TopLibrary+nonLand+YouCtrl | AffectedZone$ Library | MayPlay$ True | Description$ Text.
SVar:X:Count$Valid Creature.YouCtrl$DifferentCardPower
Oracle:Text.";
const FOX: &str = "Name:Test Grove Fox\nManaCost:0\nTypes:Creature Fox\nPT:1/1\nOracle:";
const BOOST: &str = "Name:Test Grove Wind\nManaCost:0\nTypes:Instant\nA:SP$ Pump | ValidTgts$ Creature | NumAtt$ +1 | SpellDescription$ Text.\nOracle:Text.";
fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[ELDER, FOX, BOOST], &[]),
        540,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    sc.turn(A, Step::PrecombatMain);
    sc
}
#[test]
fn cr_613_11_permissions_follow_current_power_and_keep_the_top_private() {
    let mut sc = scene();
    let elder = sc.card(A, Battlefield, NAME);
    let foxes = sc.cards(A, Battlefield, &["Test Grove Fox"; 2]);
    let foe = sc.card(B, Battlefield, "Test Grove Fox");
    sc.counters(foe, CounterKind::PlusOne, 2);
    sc.counters(foxes[0], CounterKind::PlusOne, 1);
    let top = sc.card(A, Library, "Test Grove Fox");
    sc.card(A, Hand, "Test Grove Wind");
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(elder)).join(" ");
    assert!(text.contains("different powers"), "{text}");
    let can_cast = |s: &Script| s.has(|_, o| *o == OptionDesc::CastSpell { card: top });
    assert_eq!(
        player_view(&s.st, A).players[0]
            .library_top
            .as_ref()
            .map(|o| o.id),
        Some(top)
    );
    assert!(player_view(&s.st, B).players[0].library_top.is_none());
    assert!(!can_cast(&s));
    s.cast("Test Grove Wind")
        .target_object(foxes[0])
        .pay()
        .pass_all();
    let mut restored = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut restored] {
        assert!(can_cast(g));
        g.pick("cast from library", |_, o| {
            *o == OptionDesc::CastSpell { card: top }
        })
        .pay()
        .pass_all();
        assert!(g.has(|_, o| matches!(o, OptionDesc::PlayLand { .. })));
    }
    assert_eq!(s.st.state_hash(), restored.st.state_hash());
}
#[test]
fn cr_613_4_do_not_admit_a_self_referential_stat_change() {
    let unsupported = ELDER.replace(
        "Creature.TopLibrary+nonLand+YouCtrl | AffectedZone$ Library | MayPlay$ True",
        "Creature.YouCtrl | AddPower$ 1",
    );
    assert!(!forge_test_blockers(&unsupported).is_empty());
}
#[test]
fn cr_401_5_a_land_does_not_require_the_creature_condition() {
    let mut sc = scene();
    sc.card(A, Battlefield, NAME);
    let s = Script::new(sc.build());
    assert!(s.has(|_, o| matches!(o, OptionDesc::PlayLand { .. })));
}
