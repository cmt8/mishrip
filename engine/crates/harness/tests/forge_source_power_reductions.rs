//! D-2520. Source power at the time a spell's total cost is fixed.
use card_model::{CounterKind::PlusOne, describe::rules_text};
use engine_core::{
    GameConfig, OptionDesc, PlayerId,
    layers::chars,
    testing::Scenario,
    turn::Step,
    zones::Zone::{Battlefield, Graveyard, Hand},
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const WIZARD: &str = "Name:Test Reach Reader\nManaCost:2 G\nTypes:Creature Wizard\nPT:1/3\n\
S:Mode$ ReduceCost | ValidCard$ Instant,Sorcery | Type$ Spell | Activator$ You | Amount$ X | Description$ Text.\n\
SVar:X:Count$CardPower\nOracle:Text.";
const SPELL: &str = "Name:Test Reach\nManaCost:3 G\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 2 | SpellDescription$ Text.\nOracle:Text.";
const FLEX: &str = "Name:Test Stretch\nManaCost:X G\nTypes:Sorcery\nA:SP$ GainLife | LifeAmount$ X | SpellDescription$ Text.\nSVar:X:Count$xPaid\nOracle:Text.";
const FOG: &str = "Name:Test Quiet Mist\nManaCost:0\nTypes:Instant\nA:SP$ Animate | ValidTgts$ Creature | RemoveAllAbilities$ True | SpellDescription$ Text.\nOracle:Text.";
const AURA: &str = "Name:Test Low Cloud\nManaCost:3 G\nTypes:Enchantment Aura\nK:Enchant:Creature\nOracle:Enchant creature";
const GEAR: &str =
    "Name:Test Long Glove\nManaCost:3 G\nTypes:Artifact Equipment\nK:Equip:1\nOracle:Equip {1}";

fn scene(source: &str, forests: usize) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[source, SPELL, FLEX, FOG, GEAR, AURA], &[]),
        2520,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 10);
    }
    for _ in 0..forests {
        sc.card(A, Battlefield, "Forest");
    }
    sc.card(A, Hand, "Test Reach");
    sc
}

#[test]
fn cr_613_4_the_source_needs_the_ability_and_its_controller_gets_the_current_discount() {
    let mut sc = scene(WIZARD, 1);
    let ours = sc.card(A, Battlefield, "Test Reach Reader");
    let theirs = sc.card(B, Battlefield, "Test Reach Reader");
    sc.counters(ours, PlusOne, 2);
    sc.counters(theirs, PlusOne, 4);
    sc.cards(A, Hand, &["Test Long Glove", "Test Quiet Mist"]);
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(ours)).join(" ");
    assert!(text.contains("where X is this creature's power"), "{text}");
    assert!(s.can_cast("Test Reach"));
    assert!(!s.can_cast("Test Long Glove"));
    s.cast("Test Quiet Mist").target_object(ours).pass_all();
    assert_eq!(chars(&s.st, ours).power, Some(3));
    assert!(!s.can_cast("Test Reach"));
}

#[test]
fn cr_107_1b_each_discount_is_nonnegative_and_cannot_pay_green() {
    let wizard = WIZARD.replace("PT:1/3", "PT:-2/3");
    for forests in [0, 1] {
        let mut sc = scene(&wizard, forests);
        sc.card(A, Battlefield, "Test Reach Reader");
        let other = sc.card(A, Battlefield, "Test Reach Reader");
        sc.counters(other, PlusOne, 6);
        let mut s = Script::new(sc.build());
        assert_eq!(s.can_cast("Test Reach"), forests == 1);
        if forests == 1 {
            s.cast("Test Reach").pay().pass_all();
            assert_eq!(s.st.player(A).life, 42);
        }
    }
}

#[test]
fn cr_601_2a_project_hand_size_before_offering_the_spell() {
    let wizard=WIZARD.replace("PT:1/3","PT:*/3\nS:Mode$ Continuous | CharacteristicDefining$ True | SetPower$ N | Description$ Text.\nSVar:N:Count$CardsInYourHand");
    for extra in [2, 3] {
        let mut sc = scene(&wizard, 1);
        sc.card(A, Battlefield, "Test Reach Reader");
        for _ in 0..extra {
            sc.card(A, Hand, "Forest");
        }
        let mut s = Script::new(sc.build());
        assert_eq!(s.can_cast("Test Reach"), extra == 3);
        if extra == 3 {
            s.cast("Test Reach").pay().pass_all();
            assert_eq!(s.st.player(A).life, 42);
        }
    }
}

#[test]
fn cr_601_2b_only_announced_values_of_x_over_the_threshold_get_the_discount() {
    let wizard = WIZARD.replace("Instant,Sorcery", "Instant.cmcGE4,Sorcery.cmcGE4");
    let mut sc = scene(&wizard, 1);
    let source = sc.card(A, Battlefield, "Test Reach Reader");
    sc.counters(source, PlusOne, 2);
    sc.card(A, Hand, "Test Stretch");
    let mut s = Script::new(sc.build());
    s.cast("Test Stretch");
    assert_eq!(
        s.options(),
        [
            OptionDesc::AnnounceX { value: 0 },
            OptionDesc::AnnounceX { value: 3 }
        ]
    );
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for game in [&mut s, &mut saved] {
        game.x(3).pay().pass_all();
        assert_eq!(game.st.player(A).life, 43);
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}

#[test]
fn cr_601_2f_price_stays_fixed_when_the_reducer_pays_for_the_spell() {
    let wizard = WIZARD.replace(
        "PT:1/3",
        "PT:3/3\nA:AB$ Mana | Cost$ Sac<1/CARDNAME> | Produced$ G | SpellDescription$ Text.",
    );
    let mut sc = scene(&wizard, 0);
    sc.card(A, Battlefield, "Test Reach Reader");
    let mut s = Script::new(sc.build());
    s.cast("Test Reach").pay();
    assert!(s.find(A, Graveyard, "Test Reach Reader").is_some());
    s.pass_all();
    assert_eq!(s.st.player(A).life, 42);
}

#[test]
fn cr_118_7a_discount_can_also_filter_on_a_permanent_subtype() {
    let wizard = WIZARD.replace("Instant,Sorcery", "Aura,Equipment");
    let mut sc = scene(&wizard, 1);
    let source = sc.card(A, Battlefield, "Test Reach Reader");
    sc.counters(source, PlusOne, 2);
    sc.cards(A, Hand, &["Test Long Glove", "Test Low Cloud"]);
    let mut s = Script::new(sc.build());
    assert!(!s.can_cast("Test Reach"));
    assert!(s.can_cast("Test Low Cloud"));
    s.cast("Test Long Glove").pay().pass_all();
    assert!(s.find(A, Battlefield, "Test Long Glove").is_some());
}

#[test]
fn reject_unmodeled_sources_scopes_and_expressions() {
    for bad in [
        WIZARD.replace("Activator$ You", "Activator$ Opponent"),
        WIZARD.replace("Type$ Spell", "Type$ Spell | EffectZone$ Command"),
        WIZARD.replace("Type$ Spell", "Type$ Spell | Condition$ OpponentTurn"),
        WIZARD.replace("Count$CardPower", "Count$CardPower/Plus.1"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
