//! D-282. A single union of three different characteristics (CR 700.6).
//! All fixtures are invented.
use card_model::describe::rules_text;
use engine_core::{
    GameConfig, OptionDesc, PlayerId, stack::Target, testing::Scenario, turn::Step, zones::Zone,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const FIRST: &str = "Name:Test Guide\nManaCost:1\nTypes:Legendary Creature Scout\nPT:1/1\nOracle:";
const SECOND: &str = "Name:Test Ring\nManaCost:1\nTypes:Artifact\nOracle:";
const THIRD: &str = "Name:Test Story\nManaCost:1\nTypes:Enchantment Saga\n\
    K:Chapter:2:Pulse,Pulse\nSVar:Pulse:DB$ GainLife | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";
const TWO: &str =
    "Name:Test Twin\nManaCost:1\nTypes:Legendary Artifact Creature Construct\nPT:2/2\nOracle:";
const OTHER: &str = "Name:Test Page\nManaCost:1\nTypes:Creature Scout\nPT:1/1\nOracle:";
const NAMES: [&str; 5] = [
    "Test Guide",
    "Test Ring",
    "Test Story",
    "Test Twin",
    "Test Page",
];
const TALLY: &str = "Name:Test Tally\nManaCost:0\nTypes:Instant\n\
    A:SP$ GainLife | LifeAmount$ X | SpellDescription$ Text.\nSVar:X:Count$Valid Permanent.Historic+YouCtrl\nOracle:Text.";
const MARK: &str = "Name:Test Tag\nManaCost:0\nTypes:Instant\n\
    A:SP$ Tap | ValidTgts$ Permanent.Historic | SpellDescription$ Text.\nOracle:Text.";
const MOLD: &str = "Name:Test Foundry\nManaCost:1\nTypes:Enchantment\n\
    S:Mode$ Continuous | Affected$ Creature.YouCtrl | AddType$ Artifact | Description$ Text.\nOracle:Text.";

fn setup(extra: &[&str]) -> Scenario {
    let mut cards = vec![FIRST, SECOND, THIRD, TWO, OTHER];
    cards.extend_from_slice(extra);
    let mut sc = Scenario::new(
        GameConfig::free_for_all(2),
        forge_test_catalog(&cards, &[]),
        282,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 6);
    }
    sc
}

#[test]
fn three_paths_to_historic_but_one_count_per_permanent() {
    let mut sc = setup(&[TALLY]);
    sc.cards(A, Zone::Battlefield, &NAMES);
    sc.card(B, Zone::Battlefield, "Test Ring");
    let id = sc.card(A, Zone::Hand, "Test Tally");
    let mut s = Script::new(sc.build());
    assert!(rules_text(s.st.card_def(id))[0].contains("historic permanent"));
    s.cast("Test Tally").pass_all();
    assert_eq!(s.st.player(A).life, 24);
}

#[test]
fn filter_does_not_override_the_type_or_negation() {
    for (text, expected) in [
        ("Permanent.Historic", [true, true, true, true, false]),
        ("Permanent.!Historic", [false, false, false, false, true]),
        ("Creature.Historic", [true, false, false, true, false]),
    ] {
        let mark = MARK.replace("Permanent.Historic", text);
        let mut sc = setup(&[&mark]);
        let ids = sc.cards(A, Zone::Battlefield, &NAMES);
        sc.card(A, Zone::Hand, "Test Tag");
        let mut s = Script::new(sc.build());
        s.cast("Test Tag");
        for (id, allowed) in ids.into_iter().zip(expected) {
            assert_eq!(
                s.has(|_, o| matches!(o,OptionDesc::Target{target:Target::Object(t)} if *t==id)),
                allowed,
                "{text} {id:?}"
            );
        }
    }
}

#[test]
fn a_layered_type_is_rechecked_on_resolution() {
    let erase = "Name:Test Erase\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Enchantment | SpellDescription$ Text.\nOracle:Text.";
    let mut sc = setup(&[MARK, MOLD, erase]);
    let page = sc.card(A, Zone::Battlefield, "Test Page");
    let foundry = sc.card(A, Zone::Battlefield, "Test Foundry");
    sc.cards(A, Zone::Hand, &["Test Tag", "Test Erase"]);
    let mut s = Script::new(sc.build());
    s.cast("Test Tag").target_object(page);
    s.st = load_json(&save_json(&s.st)).unwrap();
    s.cast("Test Erase")
        .target_object(foundry)
        .pass_all()
        .pass_all();
    assert!(!s.st.object(page).tapped);
}

#[test]
fn historic_spells_receive_the_discount_including_a_saga() {
    let discount = "Name:Test Discount\nManaCost:1\nTypes:Artifact\nS:Mode$ ReduceCost | ValidCard$ Card.Historic | Type$ Spell | Activator$ You | Amount$ 1 | Description$ Text.\nOracle:Text.";
    let mut sc = setup(&[discount]);
    let disc = sc.card(A, Zone::Battlefield, "Test Discount");
    sc.cards(A, Zone::Hand, &NAMES);
    let s = Script::new(sc.build());
    assert!(rules_text(s.st.card_def(disc))[0].contains("istoric spells"));
    for name in NAMES {
        assert_eq!(s.can_cast(name), name != "Test Page", "{name}");
    }
}

#[test]
fn other_zones_use_their_own_characteristics() {
    let recall = "Name:Test Antiquary\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Graveyard | Destination$ Hand | TgtZone$ Graveyard | ValidTgts$ Card.Historic | SpellDescription$ Text.\nOracle:Text.";
    let graves = MOLD.replace(
        "Creature.YouCtrl",
        "Creature.YouOwn | AffectedZone$ Graveyard",
    );
    for (effect, accepts) in [(MOLD, false), (graves.as_str(), true)] {
        let mut sc = setup(&[recall, effect]);
        let foundry = sc.card(A, Zone::Battlefield, "Test Foundry");
        let page = sc.card(A, Zone::Graveyard, "Test Page");
        let id = sc.card(A, Zone::Hand, "Test Antiquary");
        let mut s = Script::new(sc.build());
        assert!(rules_text(s.st.card_def(id))[0].contains("historic card"));
        assert_eq!(s.can_cast("Test Antiquary"), accepts, "{foundry:?}");
        if accepts {
            s.cast("Test Antiquary").target_object(page).pass_all();
            assert!(s.find(A, Zone::Hand, "Test Page").is_some());
        }
    }
}

#[test]
fn do_not_overwrite_a_second_test_or_guess_a_misspelling() {
    for bad in [
        "Historic+!Historic",
        "!Historic+Historic",
        "Historic+Historic",
        "Historical",
    ] {
        assert!(
            !forge_test_blockers(&MARK.replace("Historic", bad)).is_empty(),
            "{bad}"
        );
    }
}

#[test]
fn affinity_and_cast_history_both_count_a_legendary_artifact_once() {
    let tally = TALLY.replace(
        "Valid Permanent.Historic+YouCtrl",
        "ThisTurnCast_Card.Historic+YouCtrl",
    );
    let discount = "Name:Test Old Key\nManaCost:2\nTypes:Enchantment\nK:Affinity:Historic\nOracle:Affinity for historic permanents";
    let relic = "Name:Test Copper Dish\nManaCost:0\nTypes:Artifact\nOracle:";
    let mut sc = setup(&[&tally, discount, relic]);
    sc.card(A, Zone::Battlefield, "Test Twin");
    sc.cards(
        A,
        Zone::Hand,
        &["Test Old Key", "Test Copper Dish", "Test Tally"],
    );
    let mut s = Script::new(sc.build());
    assert!(!s.can_cast("Test Old Key"));
    s.cast("Test Copper Dish").pass_all();
    s.cast("Test Old Key").pass_all();
    s.cast("Test Tally").pass_all();
    assert_eq!(s.st.player(A).life, 21);
}

#[test]
fn a_spell_cast_trigger_sees_a_historic_card_once() {
    let observer = "Name:Test Curator\nManaCost:2\nTypes:Creature Scout\nPT:2/1\n\
        T:Mode$ SpellCast | ValidCard$ Card.Historic | ValidActivatingPlayer$ You | TriggerZones$ Battlefield | Execute$ Gift | TriggerDescription$ Text.\n\
        SVar:Gift:DB$ GainLife | LifeAmount$ 2\nOracle:Whenever you cast a historic spell, you gain 2 life.";
    let historic = "Name:Test Crest\nManaCost:0\nTypes:Legendary Artifact\nOracle:";
    let ordinary = "Name:Test Friend\nManaCost:0\nTypes:Creature Scout\nPT:1/2\nOracle:";
    let mut sc = setup(&[observer, historic, ordinary]);
    sc.card(A, Zone::Battlefield, "Test Curator");
    sc.cards(A, Zone::Hand, &["Test Crest", "Test Friend"]);
    let mut s = Script::new(sc.build());
    s.cast("Test Friend");
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all().cast("Test Crest");
    assert_eq!(s.st.stack.len(), 2);
    s.pass_all();
    assert_eq!(s.st.player(A).life, 22);
}
