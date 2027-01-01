//! D-2035. A mana ability resolves once, not once per unit.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    GameConfig, OptionDesc, PlayerId, Response, mana::ManaType::*, testing::Scenario, turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);

const GIFT: &str = "Name:Test Garden Song\nManaCost:1\nTypes:Enchantment\n\
S:Mode$ Continuous | Affected$ Creature.YouCtrl | AddTrigger$ Growth | Description$ Text.\n\
SVar:Growth:Mode$ AbilityResolves | ValidSource$ Card.Self | ValidSpellAbility$ SpellAbility.ManaAbility | TriggerZones$ Battlefield | ActivationLimit$ 1 | Execute$ Award | TriggerDescription$ Text.\n\
SVar:Award:DB$ PutCounter | CounterType$ P1P1 | CounterNum$ N\n\
SVar:N:TriggeredSpellAbility$AmountManaProduced\nOracle:Text.";
const BEE: &str = "Name:Test Honey Bee\nManaCost:2\nTypes:Creature Insect\nPT:2/2\n\
A:AB$ Mana | Cost$ T | Produced$ G | Amount$ 2 | SpellDescription$ Text.\nOracle:Text.";
const MOTH: &str = "Name:Test Moon Moth\nManaCost:3\nTypes:Creature Insect\nPT:2/3\n\
A:AB$ Mana | Cost$ SubCounter<1/CHARGE> | Produced$ U | SpellDescription$ Text.\nOracle:Text.";
const PLANT: &str = "Name:Test Rain Vine\nManaCost:2\nTypes:Creature Plant\nPT:1/2\n\
T:Mode$ TapsForMana | ValidCard$ Land | Execute$ Bonus | TriggerZones$ Battlefield | Static$ True | TriggerDescription$ Text.\n\
SVar:Bonus:DB$ Mana | Produced$ U | Amount$ 2\nOracle:Text.";
const TWICE: &str = "Name:Test Abundance Mirror\nManaCost:3\nTypes:Artifact\n\
R:Event$ ProduceMana | ActiveZones$ Battlefield | ValidActivator$ You | ValidCard$ Permanent | ReplaceWith$ Again | Description$ Text.\n\
SVar:Again:DB$ ReplaceMana | ReplaceAmount$ 2\nOracle:Text.";
const SPELL: &str = "Name:Test Garden Bell\nManaCost:4\nTypes:Artifact\nOracle:";
const BLINK: &str = "Name:Test Fleeting Song\nManaCost:0\nTypes:Instant\n\
A:SP$ ChangeZone | Origin$ Battlefield | Destination$ Exile | ValidTgts$ Enchantment | RememberChanged$ True | SubAbility$ Return | SpellDescription$ Text.\n\
SVar:Return:DB$ ChangeZone | Origin$ Exile | Destination$ Battlefield | Defined$ Remembered | SubAbility$ End\n\
SVar:End:DB$ Cleanup | ClearRemembered$ True\nOracle:Text.";
const WELL: &str = "Name:Test Lost Shell\nManaCost:2\nTypes:Creature Turtle\nPT:2/2\n\
A:AB$ Mana | Cost$ T SubCounter<1/CHARGE> | Produced$ Any | SubAbility$ Fall | SpellDescription$ Text.\n\
SVar:Fall:DB$ Sacrifice | SacValid$ Self | ConditionPresent$ Card.Self+counters_EQ0_CHARGE\nOracle:Text.";
const MOON: &str = "Name:Test Lunar Lotus\nManaCost:1\nTypes:Creature Plant\nPT:1/1\n\
A:AB$ ChooseColor | Cost$ T | SubAbility$ Light | SpellDescription$ Text.\n\
SVar:Light:DB$ Mana | Produced$ Chosen | Amount$ X | SubAbility$ End\n\
SVar:X:Count$Devotion.Chosen\nSVar:End:DB$ Cleanup | ClearChosenColor$ True\nOracle:Text.";

fn scene() -> Scenario {
    with_plant(PLANT)
}

fn with_plant(plant: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(
            &[GIFT, BEE, MOTH, plant, TWICE, SPELL, BLINK, WELL, MOON],
            &[],
        ),
        2035,
    );
    for p in [A, B] {
        sc.library(p, "Island", 5);
    }
    sc.turn(A, Step::PrecombatMain);
    sc.card(A, Battlefield, "Test Garden Song");
    sc
}

#[test]
fn the_whole_event_after_replacement_waits_above_the_spell() {
    let mut sc = scene();
    let bee = sc.card(A, Battlefield, "Test Honey Bee");
    sc.card(A, Battlefield, "Test Abundance Mirror");
    sc.card(A, Hand, "Test Garden Bell");
    let mut s = Script::new(sc.build());
    let gift = s.find(A, Battlefield, "Test Garden Song").unwrap();
    let text = rules_text(s.st.card_def(gift)).join(" ");
    assert!(
        text.contains("mana ability")
            && text.contains("mana it produced")
            && text.contains("once each turn"),
        "{text}"
    );
    s.cast("Test Garden Bell").pay();
    assert_eq!(s.st.stack.len(), 2);
    assert_eq!(s.st.object(bee).counters_of(CounterKind::PlusOne), 0);
    let mut s = Script::new(load_json(&save_json(&s.st)).unwrap());
    s.pass_all();
    assert_eq!(s.st.object(bee).counters_of(CounterKind::PlusOne), 4);
    assert!(s.find(A, Battlefield, "Test Garden Bell").is_none());
    s.pass_all();
    assert!(s.find(A, Battlefield, "Test Garden Bell").is_some());
}

#[test]
fn grants_are_limited_per_recipient_and_per_new_source() {
    let mut sc = scene();
    let moth = sc.card(A, Battlefield, "Test Moon Moth");
    let bee = sc.card(A, Battlefield, "Test Honey Bee");
    sc.counters(moth, CounterKind::CHARGE, 3);
    sc.card(A, Hand, "Test Fleeting Song");
    let mut s = Script::new(sc.build());
    s.tap("Test Moon Moth", Blue)
        .pass_all()
        .tap("Test Moon Moth", Blue);
    assert!(s.st.stack.is_empty());
    assert_eq!(s.st.object(moth).counters_of(CounterKind::PlusOne), 1);
    s.tap("Test Honey Bee", Green).pass_all();
    assert_eq!(s.st.object(bee).counters_of(CounterKind::PlusOne), 2);
    s.cast("Test Fleeting Song")
        .target("Test Garden Song")
        .pass_all();
    s.tap("Test Moon Moth", Blue).pass_all();
    assert_eq!(s.st.object(moth).counters_of(CounterKind::PlusOne), 2);
    assert!(!s.st.object(moth).tapped);
}

#[test]
fn triggered_mana_counts_its_own_units_separately_from_the_land() {
    let mut sc = scene();
    sc.card(A, Battlefield, "Forest");
    let vine = sc.card(A, Battlefield, "Test Rain Vine");
    sc.card(A, Battlefield, "Test Abundance Mirror");
    let mut s = Script::new(sc.build());
    s.tap("Forest", Green);
    assert_eq!(s.st.player(A).mana_pool.total(), 4);
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all();
    assert_eq!(s.st.object(vine).counters_of(CounterKind::PlusOne), 2);
}

#[test]
fn the_ability_must_finish_before_looking_for_a_trigger() {
    for n in [1, 2] {
        let mut sc = scene();
        let shell = sc.card(A, Battlefield, "Test Lost Shell");
        sc.counters(shell, CounterKind::CHARGE, n);
        sc.card(A, Battlefield, "Test Abundance Mirror");
        let mut s = Script::new(sc.build());
        s.tap("Test Lost Shell", Green);
        assert_eq!(s.st.player(A).mana_pool.total(), 2);
        if n == 1 {
            assert!(s.find(A, Graveyard, "Test Lost Shell").is_some());
            assert!(s.st.stack.is_empty());
        } else {
            s.pass_all();
            assert_eq!(s.st.object(shell).counters_of(CounterKind::PlusOne), 2);
        }
    }
}

#[test]
fn zero_output_is_still_a_resolution() {
    let mut sc = scene();
    let lotus = sc.card(A, Battlefield, "Test Lunar Lotus");
    let mut s = Script::new(sc.build());
    s.tap("Test Lunar Lotus", Red);
    assert_eq!(s.st.player(A).mana_pool.total(), 0);
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all();
    assert_eq!(s.st.object(lotus).counters_of(CounterKind::PlusOne), 0);
}

#[test]
fn two_grants_can_each_trigger_once() {
    let mut sc = scene();
    sc.card(A, Battlefield, "Test Garden Song");
    let bee = sc.card(A, Battlefield, "Test Honey Bee");
    let mut s = Script::new(sc.build());
    s.tap("Test Honey Bee", Green)
        .respond(Response::Order(vec![0, 1]));
    assert_eq!(s.st.stack.len(), 2);
    s.pass_all().pass_all();
    assert_eq!(s.st.object(bee).counters_of(CounterKind::PlusOne), 4);
}

#[test]
fn reject_other_sources_kinds_and_missing_event_context() {
    assert!(
        forge_test_blockers(GIFT).is_empty(),
        "{:?}",
        forge_test_blockers(GIFT)
    );
    for bad in [
        GIFT.replace("Card.Self","Creature.YouCtrl"),
        GIFT.replace("SpellAbility.ManaAbility","SpellAbility"),
        GIFT.replace("AmountManaProduced","AmountManaSpent"),
        GIFT.replace("Battlefield","Graveyard"),
        GIFT.replace("AbilityResolves | ValidSource$ Card.Self | ValidSpellAbility$ SpellAbility.ManaAbility","TapsForMana | ValidCard$ Artifact"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(),"{bad}");
    }
}
#[test]
fn save_between_color_choices_preserves_count_within_one_trigger() {
    let mut sc =
        with_plant(&PLANT.replace("Produced$ U | Amount$ 2", "Produced$ Combo Any | Amount$ 3"));
    sc.card(A, Battlefield, "Forest");
    let vine = sc.card(A, Battlefield, "Test Rain Vine");
    let mut s = Script::new(sc.build());
    s.tap("Forest", Green)
        .pick("first unit", |_, o| *o == OptionDesc::Mana { mana: Blue });
    assert_eq!(s.st.player(A).mana_pool.total(), 2);
    let mut s = Script::new(load_json(&save_json(&s.st)).unwrap());
    for mana in [Blue, Red] {
        s.pick("more mana", |_, o| *o == OptionDesc::Mana { mana });
    }
    assert_eq!(s.st.player(A).mana_pool.total(), 4);
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all();
    assert_eq!(s.st.object(vine).counters_of(CounterKind::PlusOne), 3);
}

#[test]
fn an_ordinary_trigger_adding_mana_is_not_a_mana_ability() {
    let plant = PLANT
        .replace(
            "TapsForMana | ValidCard$ Land",
            "ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Land",
        )
        .replace(" | Static$ True", "");
    let mut sc = with_plant(&plant);
    let vine = sc.card(A, Battlefield, "Test Rain Vine");
    let card = sc.card(A, Hand, "Forest");
    let mut s = Script::new(sc.build());
    s.pick("land", |_, o| *o == OptionDesc::PlayLand { card })
        .pass_all();
    assert_eq!(s.st.player(A).mana_pool.total(), 2);
    assert!(s.st.stack.is_empty());
    assert_eq!(s.st.object(vine).counters_of(CounterKind::PlusOne), 0);
}
