//! D-120. Static +X/+X and -X/-X. See docs/rules-notes/d120-static-pt.md.

use card_model::{CounterKind, CounterName};
use engine_core::decision::OptionDesc;
use engine_core::layers::chars;
use engine_core::testing::Scenario;
use engine_core::turn::Step;
use engine_core::zones::Zone;
use engine_core::{GameConfig, GameState, ObjectId, PlayerId};
use harness::script::Script;
use harness::{forge_test_blockers, forge_test_catalog};

const P: PlayerId = PlayerId(0);
const Q: PlayerId = PlayerId(1);

fn card(name: &str, types: &str, body: &str) -> String {
    format!("Name:Test {name}\nManaCost:1\nTypes:{types}\n{body}\nOracle:Text.")
}

fn creature(modifier: &str, expr: &str) -> String {
    card(
        "Scout",
        "Creature Scout",
        &format!(
            "PT:6/6\nS:Mode$ Continuous | AffectedDefined$ Self | {modifier} | Description$ Text.\nSVar:X:{expr}"
        ),
    )
}

fn scenario(cards: &[&str]) -> Scenario {
    let mut sc = Scenario::new(GameConfig::commander(2), forge_test_catalog(cards, &[]), 8);
    for p in [P, Q] {
        sc.library(p, "Forest", 10);
    }
    sc.turn(P, Step::PrecombatMain);
    sc.cards(P, Zone::Battlefield, &["Forest"; 3]);
    sc
}

fn pt(st: &GameState, id: ObjectId) -> (i32, i32) {
    let c = chars(st, id);
    (c.power.unwrap(), c.toughness.unwrap())
}

// CR 611.3a, 613.4c (2026-11-06). The value changes as a spell leaves the hand,
// before its effect resolves. Its controller's hand, not every player's.
#[test]
fn a_scaled_penalty_changes_immediately() {
    let scout = creature(
        "AddPower$ -X | AddToughness$ -X",
        "Count$ValidHand Card.YouOwn/Times.2",
    );
    let draw = card(
        "Read",
        "Instant",
        "A:SP$ Draw | NumCards$ 2 | SpellDescription$ Text.",
    );
    let mut sc = scenario(&[&scout, &draw]);
    let id = sc.card(P, Zone::Battlefield, "Test Scout");
    sc.card(P, Zone::Hand, "Test Read");
    sc.cards(Q, Zone::Hand, &["Forest"; 3]);
    let mut s = Script::new(sc.build());
    assert_eq!(pt(&s.st, id), (4, 4));
    s.cast("Test Read").pay();
    assert_eq!(pt(&s.st, id), (6, 6));
    s.pass_all();
    assert_eq!(pt(&s.st, id), (2, 2));
}

// CR 613.1d, 613.4c. A card may gain the counted type even outside the battlefield.
// A card with both types counts once. Losing the granting effect changes the count.
#[test]
fn graveyard_filter_uses_layered_types_and_counts_each_card_once() {
    let scout = creature(
        "AddPower$ X",
        "Count$ValidGraveyard Artifact.YouOwn,Enchantment.YouOwn",
    );
    let paint = card(
        "Metal",
        "Enchantment",
        "S:Mode$ Continuous | Affected$ Creature.YouOwn | AffectedZone$ Graveyard | AddType$ Artifact | Description$ Text.",
    );
    let both = card("Relic", "Artifact Enchantment", "");
    let bounce = card(
        "Unmake Metal",
        "Instant",
        "A:SP$ ChangeZone | ValidTgts$ Enchantment | Origin$ Battlefield | Destination$ Hand | SpellDescription$ Text.",
    );
    let mut sc = scenario(&[&scout, &paint, &both, &bounce]);
    let id = sc.card(P, Zone::Battlefield, "Test Scout");
    let metal = sc.card(P, Zone::Battlefield, "Test Metal");
    sc.cards(P, Zone::Graveyard, &["Test Scout", "Test Relic"]);
    sc.card(Q, Zone::Graveyard, "Test Relic");
    sc.card(P, Zone::Hand, "Test Unmake Metal");
    let mut s = Script::new(sc.build());
    assert_eq!(pt(&s.st, id), (8, 6));
    s.cast("Test Unmake Metal")
        .target_object(metal)
        .pay()
        .pass_all();
    assert_eq!(pt(&s.st, id), (7, 6));
    let text = card_model::describe::rules_text(s.st.catalog.get(s.st.object(id).card));
    assert_eq!(
        text,
        [
            "This creature gets +X/+0, where X is the number of artifact or enchantment cards in your graveyard."
        ]
    );
}

// CR 122.1, 303.4m. The Aura is the source. The creature it modifies can have a
// different controller and a different number of counters of the same kind.
#[test]
fn counters_belong_to_the_attachment() {
    let aura = card(
        "Compass",
        "Enchantment Aura",
        "K:Enchant:Creature\nS:Mode$ Continuous | AffectedDefined$ Enchanted | AddPower$ X | AddToughness$ -X | Description$ Text.\nSVar:X:Count$CardCounters.CHARGE",
    );
    let bear = card("Bear", "Creature Bear", "PT:4/4");
    let add = card(
        "Charge",
        "Instant",
        "A:SP$ PutCounter | ValidTgts$ Enchantment | CounterType$ CHARGE | CounterNum$ 1 | SpellDescription$ Text.",
    );
    let mut sc = scenario(&[&aura, &bear, &add]);
    let target = sc.card(Q, Zone::Battlefield, "Test Bear");
    let source = sc.card(P, Zone::Battlefield, "Test Compass");
    sc.attach(source, target);
    let charge = CounterKind::Named(CounterName::new("charge").unwrap());
    sc.counters(target, charge, 3);
    sc.counters(source, charge, 1);
    sc.card(P, Zone::Hand, "Test Charge");
    let mut s = Script::new(sc.build());
    assert_eq!(pt(&s.st, target), (5, 3));
    s.cast("Test Charge").target_object(source).pay().pass_all();
    assert_eq!(pt(&s.st, target), (6, 2));
}

// CR 107.1b, 613.4c. Inspect before state-based actions (704.5a, 704.5f).
#[test]
fn negative_life_contributes_zero_but_power_can_go_negative() {
    let scout = creature("AddPower$ -X | AddToughness$ -X", "Count$YourLifeTotal");
    for (life, value) in [(-3, 6), (4, 2), (9, -3)] {
        let mut sc = scenario(&[&scout]);
        let id = sc.card(P, Zone::Battlefield, "Test Scout");
        sc.life(P, life);
        assert_eq!(pt(&sc.build(), id), (value, value));
    }
}

// CR 305.6, 613.1d, 613.4c. The controller's distinct basic land types, including
// a newly played one, not the number of lands.
#[test]
fn domain_tracks_which_types_are_present() {
    let scout = creature("AddToughness$ X", "Count$Domain");
    let mut sc = scenario(&[&scout]);
    let id = sc.card(P, Zone::Battlefield, "Test Scout");
    sc.card(P, Zone::Hand, "Plains");
    sc.card(Q, Zone::Battlefield, "Island");
    let mut s = Script::new(sc.build());
    assert_eq!(pt(&s.st, id), (6, 7));
    s.pick("play Plains", |_, o| {
        matches!(o, OptionDesc::PlayLand { .. })
    });
    assert_eq!(pt(&s.st, id), (6, 8));
}

// CR 202.3, 613.4c. Mana values are known in layer 7c, power and toughness
// subject to other layer 7 effects are not.
#[test]
fn greatest_mana_value_among_matching_permanents() {
    let scout = creature(
        "AddPower$ X",
        "Count$Valid Artifact.YouCtrl$GreatestCardManaCost",
    );
    let stone = card("Stone", "Artifact", "").replace("ManaCost:1", "ManaCost:3");
    let mut sc = scenario(&[&scout, &stone]);
    let id = sc.card(P, Zone::Battlefield, "Test Scout");
    sc.card(Q, Zone::Battlefield, "Test Stone");
    sc.card(P, Zone::Hand, "Test Stone");
    let mut s = Script::new(sc.build());
    assert_eq!(pt(&s.st, id), (6, 6));
    s.cast("Test Stone").pay().pass_all();
    assert_eq!(pt(&s.st, id), (9, 6));
}

// CR 608.2i. The bonus still counts a creature that entered and then died.
#[test]
fn an_entry_this_turn_counts_even_after_leaving() {
    let scout = creature(
        "AddPower$ X",
        "Count$ThisTurnEntered_Battlefield_Creature.YouCtrl",
    );
    let spark = card("Fleeting Spark", "Creature Elemental", "PT:1/0");
    let mut sc = scenario(&[&scout, &spark]);
    let id = sc.card(P, Zone::Battlefield, "Test Scout");
    sc.card(P, Zone::Hand, "Test Fleeting Spark");
    let mut s = Script::new(sc.build());
    assert_eq!(pt(&s.st, id), (6, 6));
    s.cast("Test Fleeting Spark").pay().pass_all();
    assert!(s.find(P, Zone::Graveyard, "Test Fleeting Spark").is_some());
    assert_eq!(pt(&s.st, id), (7, 6));
}

#[test]
fn unresolved_or_recursive_counts_stay_blocked() {
    for expr in [
        "Count$Valid Creature.powerGE2",
        "Count$Valid Creature$GreatestCardPower",
        "Count$Valid Creature.powerLE1$GreatestCardManaCost",
        "Count$CardToughness",
        "Count$ThisTurnEntered_Battlefield_Creature.powerGE2",
        "Count$ResolvedThisTurn",
    ] {
        let script = creature("AddPower$ X", expr);
        assert!(
            forge_test_blockers(&script)
                .iter()
                .any(|b| b == "static:variable-pt"),
            "{expr}"
        );
    }
    let script = creature("AddPower$ X", "Count$CardCounters.CHARGE").replace('X', "AffectedCount");
    assert!(
        forge_test_blockers(&script)
            .iter()
            .any(|b| b.contains("per affected"))
    );
}

// CR 608.2i, 611.3a, 613.1f. "Another" excludes the source's own arrival. The
// condition also reaches a later layer and ends when the turn changes.
#[test]
fn a_static_condition_about_another_entry_excludes_itself() {
    let scout = card(
        "Lookout",
        "Creature Scout",
        "PT:2/2\nS:Mode$ Continuous | AffectedDefined$ Self | AddKeyword$ Flying | AddPower$ 1 | CheckSVar$ X | Description$ Text.\nSVar:X:Count$ThisTurnEntered_Battlefield_Creature.YouCtrl+StrictlyOther",
    );
    let mut sc = scenario(&[&scout]);
    sc.cards(P, Zone::Hand, &["Test Lookout"; 2]);
    let mut s = Script::new(sc.build());
    s.cast("Test Lookout").pay().pass_all();
    let id = s.find(P, Zone::Battlefield, "Test Lookout").unwrap();
    assert_eq!(pt(&s.st, id), (2, 2));
    s.cast("Test Lookout").pay().pass_all();
    assert!(chars(&s.st, id).has(card_model::Keyword::Flying));
    assert_eq!(pt(&s.st, id), (3, 2));
    for _ in 0..24 {
        if s.st.turn.active == Q {
            break;
        }
        s.pass_all();
    }
    assert_eq!(s.st.turn.active, Q);
    assert!(!chars(&s.st, id).has(card_model::Keyword::Flying));
    assert_eq!(pt(&s.st, id), (2, 2));
}

// CR 604.3, 613.4a. The same maximum can define a card's power off the
// battlefield. On entering the battlefield the creature counts itself too.
#[test]
fn a_maximum_can_define_power_in_every_zone() {
    let ape = card(
        "Cloud Ape",
        "Creature Ape",
        "PT:*/4\nS:Mode$ Continuous | CharacteristicDefining$ True | SetPower$ X | Description$ Text.\nSVar:X:Count$Valid Creature.YouCtrl$GreatestCardManaCost",
    );
    let mut sc = scenario(&[&ape]);
    let hand = sc.card(P, Zone::Hand, "Test Cloud Ape");
    let mut s = Script::new(sc.build());
    assert_eq!(pt(&s.st, hand), (0, 4));
    s.cast("Test Cloud Ape").pay().pass_all();
    let id = s.find(P, Zone::Battlefield, "Test Cloud Ape").unwrap();
    assert_eq!(pt(&s.st, id), (1, 4));
}

// CR 122.1. Player counters are not counters on the permanent.
#[test]
fn experience_stays_with_the_controller() {
    let scout = creature(
        "AddPower$ X | AddToughness$ X",
        "Count$YourCountersExperience",
    );
    let lesson = card(
        "Lesson",
        "Instant",
        "A:SP$ PutCounter | Defined$ You | CounterType$ EXPERIENCE | CounterNum$ 2 | SpellDescription$ Text.",
    );
    let mut sc = scenario(&[&scout, &lesson]);
    let mine = sc.card(P, Zone::Battlefield, "Test Scout");
    let theirs = sc.card(Q, Zone::Battlefield, "Test Scout");
    sc.card(P, Zone::Hand, "Test Lesson");
    let mut s = Script::new(sc.build());
    s.cast("Test Lesson").pay().pass_all();
    assert_eq!(pt(&s.st, mine), (8, 8));
    assert_eq!(pt(&s.st, theirs), (6, 6));
}

// CR 611.3a. Checking for life-change prohibitions reads the old view. The
// next instruction of the same effect must already see the new life total.
#[test]
fn life_changes_refresh_modifiers_before_any_further_actions() {
    let scout = creature("AddPower$ -X", "Count$YourLifeTotal");
    let mut sc = scenario(&[&scout]);
    let id = sc.card(P, Zone::Battlefield, "Test Scout");
    sc.life(P, 3);
    let mut st = sc.build();
    assert_eq!(pt(&st, id), (3, 6));
    engine_core::testing::perform_batch(
        &mut st,
        vec![engine_core::replacement::Proposed::GainLife {
            player: P,
            amount: 2,
        }],
    );
    assert_eq!(pt(&st, id), (1, 6));
}
