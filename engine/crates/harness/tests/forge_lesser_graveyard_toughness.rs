//! D-2275. See docs/rules-notes/d2275-lesser-graveyard-toughness.md.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, Response, stack::Target,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const ELDER: &str = "Name:Test Grove Elder\nManaCost:2 G\nTypes:Creature Druid\nPT:2/3\n\
T:Mode$ ChangesZone | Origin$ Battlefield | Destination$ Graveyard | ValidCard$ Card.Self,Creature.Other+YouCtrl | TriggerZones$ Battlefield | Execute$ Recover | TriggerDescription$ Text.\n\
SVar:Recover:DB$ ChangeZone | TargetMin$ 0 | TargetMax$ 1 | Origin$ Graveyard | Destination$ Hand | ValidTgts$ Creature.Other+!TriggeredNewCard+toughnessLTLimit+YouOwn\n\
SVar:Limit:TriggeredCard$CardToughness\nOracle:Text.";
const FOX: &str = "Name:Test Lost Fox\nManaCost:1\nTypes:Creature Fox\nPT:1/2\nOracle:";
const MOUSE: &str =
    "Name:Test Lost Mouse\nManaCost:2\nTypes:Creature Mouse\nPT:1/1\nK:Mutate:1\nOracle:Text.";
const BEAR: &str = "Name:Test Tall Bear\nManaCost:3\nTypes:Creature Bear\nPT:2/4\nOracle:";
const KILL: &str = "Name:Test Collapse\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const PULL: &str = "Name:Test Departure\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Graveyard | Destination$ Exile | ValidTgts$ Card | SpellDescription$ Text.\nOracle:Text.";
const WIPE: &str = "Name:Test Gale\nManaCost:0\nTypes:Sorcery\nA:SP$ DestroyAll | ValidCards$ Creature | SpellDescription$ Text.\nOracle:Text.";

fn setup() -> (Scenario, ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(&[ELDER, FOX, MOUSE, BEAR, KILL, PULL, WIPE], &[]),
        2275,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    let elder = sc.card(A, Battlefield, "Test Grove Elder");
    sc.cards(A, Hand, &["Test Collapse", "Test Departure", "Test Gale"]);
    (sc, elder)
}

fn target(id: ObjectId) -> OptionDesc {
    OptionDesc::Target {
        target: Target::Object(id),
    }
}

#[test]
fn the_limit_includes_counters_and_only_the_same_death_is_excluded() {
    let (mut sc, elder) = setup();
    sc.counters(elder, CounterKind::PlusOne, 1);
    let other = sc.card(A, Graveyard, "Test Grove Elder");
    sc.cards(A, Graveyard, &["Test Tall Bear", "Forest"]);
    sc.card(B, Graveyard, "Test Lost Fox");
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(elder)).join(" ");
    assert!(
        text.contains("up to one other target creature card with lesser toughness"),
        "{text}"
    );
    s.cast("Test Collapse").target_object(elder).pass_all();
    assert_eq!(s.options(), [target(other)]);
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.target_object(other).pass_all();
        assert!(g.find(A, Hand, "Test Grove Elder").is_some());
        assert!(g.find(A, Graveyard, "Test Grove Elder").is_some());
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}

#[test]
fn the_return_can_be_skipped_or_lose_its_target() {
    for skip in [true, false] {
        let (mut sc, _) = setup();
        let fox = sc.card(A, Battlefield, "Test Lost Fox");
        let mouse = sc.card(A, Graveyard, "Test Lost Mouse");
        let mut s = Script::new(sc.build());
        s.cast("Test Collapse").target_object(fox).pass_all();
        assert_eq!(s.options(), [target(mouse)]);
        if skip {
            s.respond(Response::Pick(vec![]));
        } else {
            s.target_object(mouse)
                .cast("Test Departure")
                .target_object(mouse)
                .pass_all();
        }
        s.pass_all();
        assert!(s.st.stack.is_empty());
        assert!(
            s.find(A, if skip { Graveyard } else { Exile }, "Test Lost Mouse")
                .is_some()
        );
    }
}

#[test]
fn simultaneous_deaths_can_target_one_another() {
    let (mut sc, elder) = setup();
    let fox = sc.card(A, Battlefield, "Test Lost Fox");
    sc.counters(fox, CounterKind::PlusOne, 2);
    sc.card(B, Battlefield, "Test Tall Bear");
    let mut s = Script::new(sc.build());
    s.cast("Test Gale")
        .pass_all()
        .keep_graveyard_order()
        .respond(Response::Order(vec![0, 1]));
    let fox_card = s.find(A, Graveyard, "Test Lost Fox").unwrap();
    let elder_card = s.find(A, Graveyard, "Test Grove Elder").unwrap();
    for _ in 0..2 {
        let subject = s.st.stack.last().unwrap().subject.unwrap();
        let expected = if subject == fox {
            elder_card
        } else {
            assert_eq!(subject, elder);
            fox_card
        };
        assert_eq!(s.options(), [target(expected)]);
        s.target_object(expected);
    }
    s.pass_all().pass_all();
    assert!(s.find(A, Hand, "Test Grove Elder").is_some());
    assert!(s.find(A, Hand, "Test Lost Fox").is_some());
}

#[test]
fn exclude_each_card_of_a_merged_creature() {
    let (mut sc, _) = setup();
    let fox = sc.card(A, Battlefield, "Test Lost Fox");
    sc.counters(fox, CounterKind::PlusOne, 2);
    sc.card(A, Battlefield, "Forest");
    sc.card(A, Hand, "Test Lost Mouse");
    let other = sc.card(A, Graveyard, "Test Grove Elder");
    let mut s = Script::new(sc.build());
    s.cast_with("Test Lost Mouse")
        .target_object(fox)
        .pay()
        .pass_all()
        .pick("below", |_, o| *o == OptionDesc::Mutate { above: false })
        .cast("Test Collapse")
        .target_object(fox)
        .pass_all();
    assert!(matches!(
        s.kind(),
        ChoiceKind::OrderMeld {
            zone: Graveyard,
            ..
        }
    ));
    s.respond(Response::Order(vec![0, 1]));
    assert_eq!(s.options(), [target(other)]);
    s.target_object(other).pass_all();
    assert!(s.find(A, Hand, "Test Grove Elder").is_some());
}

#[test]
fn unsupported_comparisons_and_origins_remain_blocked() {
    for script in [
        ELDER.replace("CardToughness", "CardPower"),
        ELDER.replace("TargetMin$ 0", "TargetMin$ 1"),
        ELDER.replace("YouOwn", "OppCtrl"),
        ELDER.replace("!TriggeredNewCard+", ""),
        ELDER.replace("Destination$ Graveyard", "Destination$ Exile"),
        ELDER.replace("Destination$ Hand", "Destination$ Battlefield"),
    ] {
        assert!(!forge_test_blockers(&script).is_empty(), "{script}");
    }
}
