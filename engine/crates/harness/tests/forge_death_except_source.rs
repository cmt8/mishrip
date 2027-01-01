//! D-848. A delayed trigger excludes only its original source.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, PlayerId, Response, layers::chars, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Storm Rider";
const RIDER: &str = "Name:Test Storm Rider\nManaCost:0\nTypes:Creature Knight\nPT:5/5\n\
T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ Wind | TriggerDescription$ Text.\n\
SVar:Wind:DB$ PumpAll | NumAtt$ -1 | NumDef$ -1 | ValidCards$ Creature.StrictlyOther | SubAbility$ Install\n\
SVar:Install:DB$ Effect | Triggers$ Death | RememberObjects$ Self\n\
SVar:Death:Mode$ ChangesZone | Origin$ Battlefield | Destination$ Graveyard | ValidCard$ Creature | Execute$ Gust | TriggerDescription$ Text.\n\
SVar:Gust:DB$ PumpAll | NumAtt$ -1 | NumDef$ -1 | ValidCards$ Creature.!IsRemembered | IsCurse$ True\nOracle:Text.";
const ERASE: &str = "Name:Test Storm End\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const MAKE: &str = "Name:Test Storm Grow\nManaCost:0\nTypes:Instant\nA:SP$ Token | TokenScript$ test_rat | SpellDescription$ Text.\nOracle:Text.";
const RAT: &str =
    "Name:Test Rat Token\nManaCost:no cost\nTypes:Creature Rat\nPT:2/2\nColors:black\nOracle:";
const RAISE: &str = "Name:Test Storm Arise\nManaCost:0\nTypes:Sorcery\nA:SP$ ChangeZone | Origin$ Graveyard | Destination$ Battlefield | ValidTgts$ Creature.YouOwn | SpellDescription$ Text.\nOracle:Text.";
const NAMES: [&str; 3] = [
    "Test Storm Page",
    "Test Storm Student",
    "Test Storm Captain",
];
fn scene(rider: &str) -> Scenario {
    let troops: Vec<_> = NAMES
        .iter()
        .zip(1..)
        .map(|(name, n)| {
            format!("Name:{name}\nManaCost:0\nTypes:Creature Soldier\nPT:{n}/{n}\nOracle:")
        })
        .collect();
    let mut cards = vec![rider, ERASE, MAKE, RAISE];
    cards.extend(troops.iter().map(String::as_str));
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(&cards, &[("test_rat", RAT)]),
        848,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 10);
    }
    sc.cards(
        A,
        Hand,
        &[
            NAME,
            "Test Storm End",
            "Test Storm Grow",
            "Test Storm Arise",
        ],
    );
    sc
}
fn enter(sc: Scenario) -> (Script, ObjectId) {
    let mut s = Script::new(sc.build());
    s.cast(NAME).pass_all();
    let source = s.find(A, Battlefield, NAME).unwrap();
    (s, source)
}
fn pt(s: &Script, id: ObjectId, n: i32) {
    let c = chars(&s.st, id);
    assert_eq!((c.power, c.toughness), (Some(n), Some(n)));
}
#[test]
fn state_based_actions_start_a_chain_and_only_the_original_rider_is_excluded() {
    let mut sc = scene(RIDER);
    let same = sc.card(B, Battlefield, NAME);
    sc.cards(B, Battlefield, &NAMES);
    let (mut s, source) = enter(sc);
    let text = rules_text(s.st.card_def(source)).join(" ");
    assert!(
        text.contains("creature dies") && text.contains("this turn"),
        "{text}"
    );
    s.pass_all();
    assert_eq!(s.st.delayed.len(), 1);
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    let mark = s.events.len();
    for game in [&mut s, &mut saved] {
        for (i, name) in NAMES.iter().enumerate() {
            assert_eq!(game.st.stack.len(), 1);
            assert!(game.find(B, Graveyard, name).is_some());
            pt(game, source, 5);
            pt(game, same, 4 - i as i32);
            game.pass_all();
        }
        assert!(game.st.stack.is_empty());
        pt(game, same, 1);
    }
    assert_eq!(&s.events[mark..], saved.events.as_slice());
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
#[test]
fn two_deaths_together_generate_two_triggers_and_a_later_entrant_only_gets_the_second_modifier() {
    let mut sc = scene(RIDER);
    for p in [A, B] {
        sc.card(p, Battlefield, NAMES[0]);
    }
    let (mut s, source) = enter(sc);
    s.pass_all();
    assert_eq!(s.kind(), ChoiceKind::OrderTriggers);
    s.respond(Response::Order(vec![1, 0]));
    assert_eq!(s.st.stack.len(), 2);
    s.pass_all().cast("Test Storm Grow").pass_all();
    let rat = s.find(A, Battlefield, "Test Rat Token").unwrap();
    pt(&s, rat, 2);
    s.pass_all();
    pt(&s, rat, 1);
    pt(&s, source, 5);
    s.cast("Test Storm End").target_object(rat).pass_all();
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all();
    pt(&s, source, 5);
}
#[test]
fn source_gone_before_creation_and_a_new_object_on_return() {
    let mut sc = scene(RIDER);
    sc.card(A, Hand, "Test Storm End");
    sc.card(B, Battlefield, NAMES[0]);
    let (mut s, source) = enter(sc);
    s.cast("Test Storm End").target_object(source).pass_all();
    assert!(s.st.delayed.is_empty());
    s.pass_all();
    assert_eq!(s.st.delayed.len(), 1);
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all()
        .cast("Test Storm Arise")
        .target(NAME)
        .pass_all()
        .pass_all();
    let new = s.find(A, Battlefield, NAME).unwrap();
    assert_ne!(source, new);
    assert_eq!(s.st.delayed.len(), 2);
    s.cast("Test Storm Grow").pass_all();
    s.cast("Test Storm End").target("Test Rat Token").pass_all();
    s.respond(Response::Order(vec![0, 1])).pass_all().pass_all();
    pt(&s, new, 4);
}
#[test]
fn its_own_death_triggers_it_and_both_the_modifier_and_the_listener_expire() {
    let mut sc = scene(RIDER);
    let troop = sc.card(B, Battlefield, NAMES[2]);
    let (mut s, source) = enter(sc);
    s.pass_all()
        .cast("Test Storm End")
        .target_object(source)
        .pass_all();
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all();
    pt(&s, troop, 1);
    for _ in 0..32 {
        if s.st.turn.active == B {
            break;
        }
        match s.kind() {
            ChoiceKind::DeclareAttackers => {
                s.respond(Response::Pick(vec![]));
            }
            ChoiceKind::Priority => {
                s.pass_all();
            }
            other => panic!("{other:?}"),
        }
    }
    assert_eq!(s.st.turn.active, B);
    assert!(s.st.delayed.is_empty());
    pt(&s, troop, 3);
}
#[test]
fn variations_keep_their_values_but_unbound_or_unhandled_records_stay_closed() {
    let alt = RIDER.replace(
        "Gust:DB$ PumpAll | NumAtt$ -1 | NumDef$ -1",
        "Gust:DB$ PumpAll | NumAtt$ +2 | NumDef$ +3",
    );
    let mut sc = scene(&alt);
    let unit = sc.card(B, Battlefield, NAMES[2]);
    sc.card(B, Battlefield, NAMES[0]);
    let (mut s, source) = enter(sc);
    s.pass_all().pass_all();
    pt(&s, source, 5);
    let c = chars(&s.st, unit);
    assert_eq!((c.power, c.toughness), (Some(4), Some(5)));
    for bad in [
        RIDER.replace("RememberObjects$ Self", "RememberObjects$ Targeted"),
        RIDER.replace(" | RememberObjects$ Self", ""),
        RIDER.replace("Origin$ Battlefield", "Origin$ Any"),
        RIDER.replace("ValidCard$ Creature", "ValidCard$ Creature.YouCtrl"),
        RIDER.replace("Execute$ Gust", "Execute$ Gust | OptionalDecider$ You"),
        RIDER.replace("IsCurse$ True", "Duration$ Permanent"),
        RIDER.replace("Triggers$ Death", "Duration$ Permanent | Triggers$ Death"),
        RIDER.replace("!IsRemembered", "!IsRemembered+YouCtrl"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
