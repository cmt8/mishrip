//! D-1580. See docs/rules-notes/d1580-departed-power-choice.md.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, Response, player_view,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const WATCH: &str = "Name:Test Grove Remembrance\nManaCost:3\nTypes:Enchantment\n\
T:Mode$ ChangesZone | Origin$ Battlefield | Destination$ Graveyard | ValidCard$ Fox.YouCtrl | TriggerZones$ Battlefield | Execute$ Rebuild | OptionalDecider$ You | TriggerDescription$ Text.\n\
SVar:Rebuild:DB$ ChangeZone | Origin$ Hand | Destination$ Battlefield | ChangeType$ Permanent.cmcLEX+YouOwn | ChangeNum$ 1\n\
SVar:X:TriggeredCard$CardPower\nOracle:Text.";
const FOX: &str = "Name:Test Grove Fox\nManaCost:1\nTypes:Creature Fox\nPT:1/3\nOracle:";
const SPARK: &str = "Name:Test Grove Spark\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const RUNE: &str = "Name:Test Grove Rune\nManaCost:X U U\nTypes:Artifact\nOracle:";
const BUG: &str = "Name:Test Grove Bug\nManaCost:3\nTypes:Creature Insect\nPT:2/2\nOracle:";
fn scene() -> (Scenario, ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(&[WATCH, FOX, SPARK, RUNE, BUG], &[]),
        1580,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 10);
    }
    sc.card(A, Battlefield, "Test Grove Remembrance");
    let fox = sc.card(A, Battlefield, "Test Grove Fox");
    sc.cards(
        A,
        Hand,
        &[
            "Test Grove Spark",
            "Test Grove Spark",
            "Forest",
            "Test Grove Rune",
            "Test Grove Bug",
        ],
    );
    (sc, fox)
}
fn resolve(s: &mut Script, fox: ObjectId) {
    s.cast("Test Grove Spark")
        .target_object(fox)
        .pass_all()
        .pass_all();
    if s.kind() == ChoiceKind::MayAbility {
        s.pick("accept", |_, o| *o == OptionDesc::Accept);
    }
}
#[test]
fn a_departing_creatures_power_includes_counters_and_caps_a_private_choice() {
    let (mut sc, fox) = scene();
    sc.counters(fox, CounterKind::PlusOne, 1);
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(s.find(A, Battlefield, "Test Grove Remembrance").unwrap()))
        .join(" ");
    assert!(
        text.contains("less than or equal to that creature's power"),
        "{text}"
    );
    let zero = s.find(A, Hand, "Forest").unwrap();
    let two = s.find(A, Hand, "Test Grove Rune").unwrap();
    resolve(&mut s, fox);
    assert_eq!(
        s.options(),
        [zero, two].map(|card| OptionDesc::Card { card })
    );
    assert!(player_view(&s.st, B).decision.is_none());
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.pick("put", |_, o| *o == OptionDesc::Card { card: two });
        assert!(g.find(A, Battlefield, "Test Grove Rune").is_some());
        assert!(g.find(A, Hand, "Test Grove Bug").is_some());
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
#[test]
fn zero_power_includes_lands_but_negative_power_excludes_them() {
    for n in [1, 2] {
        let (mut sc, fox) = scene();
        sc.counters(fox, CounterKind::MinusOne, n);
        let mut s = Script::new(sc.build());
        resolve(&mut s, fox);
        if n == 1 {
            let land = s.find(A, Hand, "Forest").unwrap();
            assert_eq!(s.options(), [OptionDesc::Card { card: land }]);
            s.pick("put", |_, o| *o == OptionDesc::Card { card: land });
        } else {
            // A private hand choice still asks for the empty selection.
            assert_eq!(s.kind(), ChoiceKind::ChooseCards);
            assert!(s.options().is_empty());
            s.respond(Response::Pick(Vec::new()));
        }
        assert_eq!(s.kind(), ChoiceKind::Priority);
        assert_eq!(s.find(A, Battlefield, "Forest").is_some(), n == 1);
    }
}
#[test]
fn putting_a_card_from_hand_is_optional() {
    let (sc, fox) = scene();
    let mut s = Script::new(sc.build());
    s.cast("Test Grove Spark")
        .target_object(fox)
        .pass_all()
        .pass_all();
    if s.kind() == ChoiceKind::MayAbility {
        s.pick("decline", |_, o| *o == OptionDesc::Decline);
    } else {
        s.respond(Response::Pick(Vec::new()));
    }
    assert_eq!(s.kind(), ChoiceKind::Priority);
    assert!(s.find(A, Hand, "Forest").is_some());
}
#[test]
fn crossed_references_and_unsupported_filters_are_rejected() {
    for bad in [
        WATCH.replace("TriggeredCard$CardPower", "TriggeredCard$CardToughness"),
        WATCH.replace("ChangeNum$ 1", "ChangeNum$ 2"),
        WATCH.replace("Origin$ Hand", "Origin$ Graveyard"),
        WATCH.replace("cmcLEX", "cmcEQX"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
