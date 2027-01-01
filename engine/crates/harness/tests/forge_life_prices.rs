//! D-152. CR 118.3, 119.4, 122.1, 601.2f–h, 602.2b, 903.3 and 903.4a.
//! See docs/rules-notes/d152-life-prices.md.
use card_model::{CounterKind, CounterName};
use engine_core::mana::ManaType;
use engine_core::testing::Scenario;
use engine_core::turn::Step;
use engine_core::zones::Zone::{Battlefield, Command, Graveyard, Hand};
use engine_core::{ChoiceKind, GameConfig, OptionDesc, PlayerId};
use harness::script::Script;
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json};

const P: PlayerId = PlayerId(0);
const Q: PlayerId = PlayerId(1);
const ROOM: &str = "Name:Test Chamber\nManaCost:no cost\nTypes:Land\n\
    A:AB$ Mana | Cost$ T | Produced$ C | SpellDescription$ Text.\n\
    A:AB$ Draw | Cost$ 3 T PayLife<X> | ActivationGameTypes$ Commander,Brawl,TinyLeaders,Oathbreaker | NumCards$ 1 | SpellDescription$ Text.\n\
    SVar:X:Count$ColorsColorIdentity\nOracle:Text.";
const CLEAR: &str =
    "Name:Test Silver Chief\nManaCost:4\nTypes:Legendary Creature Construct\nPT:4/4\nOracle:Text.";
const FIRST: &str =
    "Name:Test First Chief\nManaCost:W U\nTypes:Legendary Creature Bird\nPT:2/2\nOracle:Text.";
const SECOND: &str =
    "Name:Test Second Chief\nManaCost:U R\nTypes:Legendary Creature Drake\nPT:3/1\nOracle:Text.";

fn setup(cards: &[&str], life: i32) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(cards, &[]),
        152,
    );
    sc.life(P, life);
    sc.library(P, "Island", 10);
    sc.library(Q, "Swamp", 10);
    sc.turn(P, Step::PrecombatMain);
    sc
}

fn chamber(life: i32) -> Scenario {
    let mut sc = setup(&[ROOM, CLEAR, FIRST, SECOND], life);
    sc.cards(
        P,
        Battlefield,
        &["Test Chamber", "Forest", "Forest", "Forest"],
    );
    sc.commander(Q, Command, "Test First Chief");
    sc
}

fn available(s: &Script, name: &str) -> bool {
    s.has(|s, o| matches!(o,OptionDesc::ActivateAbility{source,..} if s.name(*source)==name))
}

#[test]
fn no_commander_is_different_from_colorless() {
    let mut s = Script::new(chamber(4).build());
    assert!(!available(&s, "Test Chamber"));
    s.tap("Test Chamber", ManaType::Colorless);
    let mut sc = chamber(4);
    sc.commander(P, Command, "Test Silver Chief");
    let mut s = Script::new(sc.build());
    s.activate("Test Chamber").pay();
    assert_eq!(s.st.player(P).life, 4);
    s.pass_all();
    assert!(s.find(P, Hand, "Island").is_some());
}

// CR 903.4a: identity is fixed before the game. A commander's zone and
// controller don't matter. Shared colors count once across commanders.
#[test]
fn identity_in_other_zones_and_shared_colors() {
    let make = |life| {
        let mut sc = chamber(life);
        sc.commander(P, Hand, "Test First Chief");
        sc.commander(P, Graveyard, "Test Second Chief");
        Script::new(sc.build())
    };
    assert!(!available(&make(2), "Test Chamber"));
    let mut s = make(4);
    s.activate("Test Chamber");
    assert_eq!(s.kind(), ChoiceKind::PayMana);
    s.st = load_json(&save_json(&s.st)).unwrap();
    s.pay();
    assert_eq!(s.st.player(P).life, 1);
    assert!(
        s.st.object(s.find(P, Battlefield, "Test Chamber").unwrap())
            .tapped
    );
    assert!(s.find(P, Hand, "Island").is_none());
    s.pass_all();
    assert!(s.find(P, Hand, "Island").is_some());
    assert_eq!(s.st.player(Q).life, 40);
}

#[test]
fn a_tap_cost_cannot_be_used_as_the_third_mana() {
    let mut sc = setup(&[ROOM, FIRST], 10);
    sc.cards(P, Battlefield, &["Test Chamber", "Forest", "Forest"]);
    sc.commander(P, Command, "Test First Chief");
    assert!(!available(&Script::new(sc.build()), "Test Chamber"));
}

const HALF: &str = "Name:Test Ledger\nManaCost:2\nTypes:Artifact\n\
    A:AB$ Draw | Cost$ R PayLife<X> | NumCards$ 1 | SpellDescription$ Text.\n\
    SVar:X:Count$YourLifeTotal/HalfUp\nOracle:Text.";
const RED: &str = "Name:Test Spring\nManaCost:no cost\nTypes:Land\n\
    A:AB$ Mana | Cost$ T PayLife<1> | Produced$ R | SpellDescription$ Text.\nOracle:Text.";

// CR 601.2f–g. The mana ability also spends a life point. The other
// price was calculated before it, with the old odd life total.
#[test]
fn lock_half_life_before_activating_mana_abilities() {
    let make = |life| {
        let mut sc = setup(&[HALF, RED], life);
        sc.cards(P, Battlefield, &["Test Ledger", "Test Spring"]);
        Script::new(sc.build())
    };
    assert!(!available(&make(1), "Test Ledger"));
    for (life, after) in [(5, 1), (6, 2)] {
        let mut s = make(life);
        s.activate("Test Ledger");
        assert_eq!(s.st.player(P).life, life);
        s.st = load_json(&save_json(&s.st)).unwrap();
        s.tap("Test Spring", ManaType::Red).pay();
        assert_eq!(s.st.player(P).life, after);
        s.pass_all();
        assert!(s.find(P, Hand, "Island").is_some());
    }
}

#[test]
fn pay_per_counter_of_one_kind() {
    let card = HALF.replace(
        "Count$YourLifeTotal/HalfUp",
        "Count$CardCounters.CHARGE/Times.3",
    );
    let make = |n| {
        let mut sc = setup(&[&card], 7);
        let id = sc.card(P, Battlefield, "Test Ledger");
        sc.card(P, Battlefield, "Mountain");
        sc.counters(
            id,
            CounterKind::Named(CounterName::new("charge").unwrap()),
            n,
        );
        sc.counters(id, CounterKind::Named(CounterName::new("page").unwrap()), 4);
        Script::new(sc.build())
    };
    assert!(!available(&make(3), "Test Ledger"));
    for n in [0, 1, 2] {
        let mut s = make(n);
        s.activate("Test Ledger").pay();
        assert_eq!(s.st.player(P).life, 7 - 3 * n as i32);
    }
}

#[test]
fn unrelated_activation_guards_and_unmodelled_prices_fail_closed() {
    for bad in [
        ROOM.replace("Commander,Brawl,TinyLeaders,Oathbreaker", "Brawl"),
        ROOM.replace("PayLife<X>", "PayLife<1>"),
        ROOM.replace("Count$ColorsColorIdentity", "Count$YourLifeTotal/HalfUp"),
        HALF.replace("HalfUp", "HalfDown"),
        HALF.replace("R PayLife<X>", "X R PayLife<X>"),
        HALF.replace("PayLife<X>", "PayLife<1> PayLife<X>"),
        HALF.replace("NumCards$ 1", "ActivationZone$ Graveyard | NumCards$ 1"),
        HALF.replace(
            "Count$YourLifeTotal/HalfUp",
            "Count$CardCounters.CHARGE/Times.0",
        ),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
