//! D-2180. See docs/rules-notes/d2180-subtype-mana-trigger.md.
use card_model::describe::rules_text;
use engine_core::{
    Event, GameConfig, OptionDesc, PlayerId, mana::ManaType::Green, testing::Scenario, turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const AURA: &str = "Name:Test Grove Lantern\nManaCost:1 G\nTypes:Enchantment Aura\nK:Enchant:Land\n\
T:Mode$ TapsForMana | ValidCard$ Card.AttachedBy | Execute$ Share | Static$ True | TriggerDescription$ Text.\n\
SVar:Share:DB$ Mana | Produced$ G | Amount$ Scale | Defined$ TriggeredCardController\nSVar:Scale:Count$Valid Elf\nOracle:Text.";
const ELF: &str = "Name:Test Grove Archer\nManaCost:G\nTypes:Creature Elf Archer\nPT:1/1\nOracle:";
const KINDRED: &str = "Name:Test Grove Banner\nManaCost:1\nTypes:Kindred Enchantment Elf\nOracle:";
const FOX: &str = "Name:Test Grove Fox\nManaCost:G\nTypes:Creature Fox\nPT:1/1\nOracle:";
const SHIFT: &str = "Name:Test Grove Mist\nManaCost:G\nTypes:Creature Shapeshifter\nPT:2/1\nK:Changeling\nOracle:Changeling";
const LAND: &str = "Name:Test Grove Mine\nManaCost:no cost\nTypes:Land\nA:AB$ Mana | Cost$ T Sac<1/Creature> | Produced$ G | SpellDescription$ Add {G}.\nOracle:Text.";
const DUO: &str = "Name:Test Double Leaf\nManaCost:G G\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";
const FOUR: &str = "Name:Test Four Leaves\nManaCost:G G G G\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";
fn scene(land: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(&[AURA, ELF, KINDRED, FOX, SHIFT, LAND, DUO, FOUR], &[]),
        2180,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 7);
    }
    let host = sc.card(A, Battlefield, land);
    let aura = sc.card(B, Battlefield, "Test Grove Lantern");
    sc.attach(aura, host);
    sc.cards(A, Hand, &["Test Double Leaf", "Test Four Leaves"]);
    sc
}
fn pool(s: &Script, p: PlayerId) -> u32 {
    s.st.player(p).mana_pool.amounts[Green.index()]
}
#[test]
fn cr_205_3m_all_matching_permanents_count_for_the_land_controller() {
    let mut sc = scene("Forest");
    sc.card(A, Battlefield, "Test Grove Archer");
    sc.cards(
        B,
        Battlefield,
        &["Test Grove Mist", "Test Grove Banner", "Test Grove Fox"],
    );
    let mut s = Script::new(sc.build());
    let id = s.find(B, Battlefield, "Test Grove Lantern").unwrap();
    let text = rules_text(s.st.card_def(id)).join(" ");
    assert!(
        text.contains("{G} for each Elf on the battlefield"),
        "{text}"
    );
    assert!(s.can_cast("Test Four Leaves"));
    s.tap("Forest", Green);
    assert!(s.st.stack.is_empty());
    assert_eq!((pool(&s, A), pool(&s, B)), (4, 0));
    assert_eq!(
        s.count(|e| matches!(e,Event::ManaBundleAdded{source:Some(src),amount:3,..} if *src==id)),
        1
    );
    s.cast("Test Four Leaves").pay().pass_all();
    assert_eq!(pool(&s, A), 0);
}
#[test]
fn cr_605_4a_sacrificing_the_contributor_removes_its_mana() {
    let mut sc = scene("Test Grove Mine");
    let id = sc.card(A, Battlefield, "Test Grove Archer");
    let mut s = Script::new(sc.build());
    assert!(!s.can_cast("Test Double Leaf"));
    s.tap("Test Grove Mine", Green);
    s.pick("sacrifice", |_, o| *o == OptionDesc::Card { card: id });
    assert_eq!(pool(&s, A), 1);
    assert!(s.find(A, Graveyard, "Test Grove Archer").is_some());
}
#[test]
fn only_a_noncontributor_can_pay_when_the_extra_unit_is_needed() {
    let mut sc = scene("Test Grove Mine");
    sc.card(A, Battlefield, "Test Grove Archer");
    let id = sc.card(A, Battlefield, "Test Grove Fox");
    let mut s = Script::new(sc.build());
    assert!(s.can_cast("Test Double Leaf"));
    s.cast("Test Double Leaf").tap("Test Grove Mine", Green);
    assert_eq!(s.options(), [OptionDesc::Card { card: id }]);
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.pick("sacrifice", |_, o| *o == OptionDesc::Card { card: id });
        g.pay().pass_all();
        assert_eq!(pool(g, A), 0);
        assert!(g.find(A, Graveyard, "Test Grove Fox").is_some());
    }
}
#[test]
fn unsupported_counts_and_multiple_outputs_stay_blocked() {
    for (a, b) in [
        ("Valid Elf", "Valid Elf.YouCtrl"),
        ("Valid Elf", "Valid Creature"),
        ("Valid Elf", "Valid Elf/Twice"),
        ("Produced$ G", "Produced$ G U"),
    ] {
        assert!(!forge_test_blockers(&AURA.replace(a, b)).is_empty());
    }
}
