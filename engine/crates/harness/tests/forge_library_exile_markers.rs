//! D-2434. CR 122.2, 305.2, 400.7, 406.2 and 603.6.
use card_model::{CounterKind, CounterName, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, Response, testing::Scenario, turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Coast Ledger";
const LEDGER: &str = "Name:Test Coast Ledger\nManaCost:0\nTypes:Artifact\n\
T:Mode$ ChangesZone | ValidCard$ Permanent.YouOwn | Origin$ Library | Destination$ Graveyard | TriggerZones$ Battlefield | Execute$ File | TriggerDescription$ A permanent card arrived.\n\
SVar:File:DB$ ChangeZone | Defined$ TriggeredCard | Origin$ Graveyard | Destination$ Exile | WithCountersType$ RECEIPT | WithCountersAmount$ 1\n\
S:Mode$ Continuous | Affected$ Card.YouOwn+counters_GE1_RECEIPT | AffectedZone$ Exile | MayPlay$ True | Description$ Text.\nOracle:Text.";
const CAT: &str = "Name:Test Coast Cat\nManaCost:G\nTypes:Creature Cat\nPT:2/3\nOracle:";
const MILL: &str = "Name:Test Coast Mill\nManaCost:0\nTypes:Instant\nA:SP$ Mill | Defined$ You | NumCards$ 1 | SpellDescription$ Text.\nOracle:Text.";
const RETURN: &str = "Name:Test Coast Call\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Graveyard | Destination$ Hand | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const BREAK: &str = "Name:Test Coast Crack\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Artifact | SpellDescription$ Text.\nOracle:Text.";
fn marker() -> CounterKind {
    CounterKind::Named(CounterName::new("receipt").unwrap())
}
fn scene() -> Scenario {
    assert_eq!(forge_test_blockers(LEDGER), Vec::<String>::new());
    let mill_three = MILL
        .replace("Test Coast Mill", "Test Coast Flood")
        .replace("NumCards$ 1", "NumCards$ 3");
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[LEDGER, CAT, MILL, &mill_three, RETURN, BREAK], &[]),
        2434,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    sc.card(A, Battlefield, NAME);
    sc.card(A, Hand, "Test Coast Mill");
    sc
}
#[test]
fn a_graveyard_arrival_from_an_unrelated_mill_can_be_cast_for_its_normal_cost() {
    let mut sc = scene();
    sc.card(A, Library, "Test Coast Cat");
    sc.card(A, Battlefield, "Forest");
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(s.find(A, Battlefield, NAME).unwrap())).join(" ");
    assert!(
        text.contains("exile that card with a receipt counter on it")
            && text.contains("play cards you own in exile with a receipt counter on them"),
        "{text}"
    );
    s.cast("Test Coast Mill").pass_all();
    let grave = s.find(A, Graveyard, "Test Coast Cat").unwrap();
    assert_eq!(s.st.stack.len(), 1);
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.pass_all();
        let marked = g.find(A, Exile, "Test Coast Cat").unwrap();
        assert_ne!(marked, grave);
        assert_eq!(g.st.object(marked).counters_of(marker()), 1);
        g.cast("Test Coast Cat").pay().pass_all();
        let cat = g.find(A, Battlefield, "Test Coast Cat").unwrap();
        assert_eq!(g.st.object(cat).counters_of(marker()), 0);
        assert!(
            g.st.object(g.find(A, Battlefield, "Forest").unwrap())
                .tapped
        );
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
#[test]
fn departure_invalidates_the_card_but_removing_the_grantor_only_ends_permission() {
    for move_card in [true, false] {
        let mut sc = scene();
        sc.card(A, Library, "Test Coast Cat");
        sc.card(A, Battlefield, "Forest");
        sc.cards(A, Hand, &["Test Coast Call", "Test Coast Crack", NAME]);
        let mut s = Script::new(sc.build());
        s.cast("Test Coast Mill").pass_all();
        if move_card {
            s.cast("Test Coast Call")
                .target("Test Coast Cat")
                .pass_all()
                .pass_all();
            assert!(s.find(A, Hand, "Test Coast Cat").is_some());
            assert!(s.find(A, Exile, "Test Coast Cat").is_none());
        } else {
            s.cast("Test Coast Crack")
                .target(NAME)
                .pass_all()
                .pass_all();
            let id = s.find(A, Exile, "Test Coast Cat").unwrap();
            assert_eq!(s.st.object(id).counters_of(marker()), 1);
            assert!(!s.can_cast("Test Coast Cat"));
            s.cast(NAME).pass_all();
            assert!(s.can_cast("Test Coast Cat"));
        }
    }
}
#[test]
fn the_current_marker_and_ownership_matter_and_lands_use_a_normal_play() {
    let mut sc = scene();
    let owned = sc.card(A, Exile, "Forest");
    let other = sc.card(B, Exile, "Forest");
    let wrong = sc.card(A, Exile, "Forest");
    let missing = sc.card(A, Exile, "Forest");
    let second = sc.card(A, Exile, "Island");
    for id in [owned, other, second] {
        sc.counters(id, marker(), 2);
    }
    sc.counters(wrong, CounterKind::VOID, 1);
    let mut s = Script::new(sc.build());
    for id in [other, wrong, missing] {
        assert!(!s.options().contains(&OptionDesc::PlayLand { card: id }));
    }
    assert!(s.options().contains(&OptionDesc::PlayLand { card: second }));
    s.pick("land", |_, o| *o == OptionDesc::PlayLand { card: owned });
    assert!(!s.options().contains(&OptionDesc::PlayLand { card: second }));
    let forest = s.find(A, Battlefield, "Forest").unwrap();
    assert_eq!(s.st.object(forest).counters_of(marker()), 0);
}
#[test]
fn a_nonpermanent_stays_in_the_graveyard() {
    let mut sc = scene();
    sc.card(A, Library, "Test Coast Crack");
    let mut s = Script::new(sc.build());
    s.cast("Test Coast Mill").pass_all();
    assert!(s.st.stack.is_empty());
    assert!(s.find(A, Graveyard, "Test Coast Crack").is_some());
}
#[test]
fn other_zones_and_unbound_counts_do_not_qualify() {
    for (old, new) in [
        ("Origin$ Library", "Origin$ Hand"),
        ("WithCountersAmount$ 1", "WithCountersAmount$ X"),
        ("Defined$ TriggeredCard", "Defined$ Self"),
    ] {
        assert!(
            !forge_test_blockers(&LEDGER.replace(old, new)).is_empty(),
            "{new}"
        );
    }
}

#[test]
fn each_permanent_card_in_a_joint_mill_gets_a_distinct_trigger() {
    let mut sc = scene();
    sc.card(A, Hand, "Test Coast Flood");
    sc.cards(
        A,
        Library,
        &["Test Coast Cat", "Test Coast Crack", "Island"],
    );
    let mut s = Script::new(sc.build());
    s.cast("Test Coast Flood").pass_all().keep_graveyard_order();
    assert_eq!(s.kind(), ChoiceKind::OrderTriggers);
    assert_eq!(s.options().len(), 2);
    s.respond(Response::Order(vec![1, 0]));
    assert_eq!(s.st.stack.len(), 2);
    s.pass_all().pass_all();
    for name in ["Test Coast Cat", "Island"] {
        let id = s.find(A, Exile, name).unwrap();
        assert_eq!(s.st.object(id).counters_of(marker()), 1);
    }
    assert!(s.find(A, Graveyard, "Test Coast Crack").is_some());
}
