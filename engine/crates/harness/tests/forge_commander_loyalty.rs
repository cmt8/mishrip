//! D-1322. Sacrifice choices on resolution, commander designation and control.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, Response, layers::controller_of,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const WALKER: &str = "Test Dawn Caller";
const CALLER:&str="Name:Test Dawn Caller
ManaCost:1
Types:Planeswalker Dawn
Loyalty:5
A:AB$ Sacrifice | Cost$ AddCounter<1/LOYALTY> | Planeswalker$ True | SacValid$ Creature.Other,Planeswalker.Other | SacMessage$ Choose | Optional$ True | RememberSacrificed$ True | SubAbility$ Read | SpellDescription$ Text.
SVar:Read:DB$ Draw | Defined$ You | NumCards$ 2 | ConditionDefined$ Remembered | ConditionPresent$ Card | ConditionCompare$ GE1 | SubAbility$ Extra
SVar:Extra:DB$ Draw | Defined$ You | NumCards$ 1 | ConditionDefined$ Remembered | ConditionPresent$ Card.IsCommander | ConditionCompare$ GE1
A:AB$ GainControl | Cost$ SubCounter<3/LOYALTY> | Planeswalker$ True | Ultimate$ True | AllValid$ Card.IsCommander | NewController$ You | SubAbility$ Lead | SpellDescription$ Text.
SVar:Lead:DB$ ChangeZoneAll | Origin$ Command | Destination$ Battlefield | ChangeType$ Card.IsCommander | GainControl$ True
Oracle:Put them onto the battlefield under your control.";
const FOX: &str = "Name:Test Dawn Fox\nManaCost:1\nTypes:Creature Fox\nPT:2/2\nOracle:";
const BIRD: &str = "Name:Test Dawn Bird\nManaCost:1\nTypes:Creature Bird\nPT:2/1\nOracle:";
const BREAK: &str = "Name:Test Dawnfall\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
fn scene() -> (Scenario, ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[CALLER, FOX, BIRD, BREAK], &[]),
        1322,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B, C] {
        sc.library(p, "Forest", 8);
    }
    let id = sc.card(A, Battlefield, WALKER);
    sc.counters(id, CounterKind::LOYALTY, 5);
    (sc, id)
}
fn use_ability(sc: Scenario, id: ObjectId, index: u16) -> Script {
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(id)).join(" ").to_lowercase();
    for word in [
        "another creature or planeswalker",
        "was a commander",
        "gain control of all commanders",
        "from the command zone",
        "under your control",
    ] {
        assert!(text.contains(word), "{text}");
    }
    s.pick("loyalty",|_,o|matches!(o,OptionDesc::ActivateAbility{source,ability}if *source==id && ability.index==index+1));
    assert_eq!(s.kind(), ChoiceKind::Priority);
    assert_eq!(
        s.st.object(id).counters_of(CounterKind::LOYALTY),
        if index == 0 { 6 } else { 2 }
    );
    s
}
#[test]
fn choose_only_other_permanents_at_resolution_and_draw_for_a_real_sacrifice() {
    for pick in [None, Some(0), Some(1)] {
        let (mut sc, id) = scene();
        let fox = sc.commander(A, Battlefield, "Test Dawn Fox");
        let other = sc.card(A, Battlefield, WALKER);
        sc.counters(other, CounterKind::LOYALTY, 2);
        sc.card(A, Battlefield, "Forest");
        sc.commander(B, Battlefield, "Test Dawn Bird");
        let mut s = use_ability(sc, id, 0);
        s.pass_all();
        assert_eq!(s.kind(), ChoiceKind::Sacrifice);
        assert_eq!(
            s.options(),
            [fox, other].map(|card| OptionDesc::Card { card })
        );
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut saved] {
            g.respond(Response::Pick(pick.into_iter().collect()));
            let n = match pick {
                None => 0,
                Some(0) => 3,
                _ => 2,
            };
            assert_eq!(g.count(|e| matches!(e, Event::Drew { player: A, .. })), n);
            assert!(g.st.still_there(id));
            assert_eq!(g.st.still_there(fox), pick != Some(0));
            assert_eq!(g.st.still_there(other), pick != Some(1));
            if pick == Some(0) {
                assert_eq!(g.kind(), ChoiceKind::CommanderToCommandZone);
            }
        }
        assert_eq!(save_json(&s.st), save_json(&saved.st));
    }
}
#[test]
fn no_draw_if_the_only_other_creature_was_removed_in_response() {
    let (mut sc, id) = scene();
    let fox = sc.card(A, Battlefield, "Test Dawn Fox");
    sc.card(B, Hand, "Test Dawnfall");
    let mut s = use_ability(sc, id, 0);
    s.pass()
        .cast("Test Dawnfall")
        .target_object(fox)
        .pay()
        .pass_all()
        .pass_all();
    assert!(s.st.stack.is_empty());
    assert_eq!(s.count(|e| matches!(e, Event::Drew { .. })), 0);
    assert!(s.st.still_there(id));
}
#[test]
fn gain_existing_commanders_and_move_only_commanders_from_the_shared_zone() {
    let (mut sc, id) = scene();
    let fox = sc.commander(B, Battlefield, "Test Dawn Fox");
    let other = sc.card(B, Battlefield, "Test Dawn Bird");
    let a = sc.commander(A, Command, "Test Dawn Bird");
    let c = sc.commander(C, Command, "Test Dawn Fox");
    let leave = sc.card(B, Command, "Test Dawn Fox");
    let hand = sc.commander(C, Hand, "Test Dawn Bird");
    let mut s = use_ability(sc, id, 1);
    s.pass_all();
    assert_eq!(controller_of(&s.st, fox), A);
    assert_eq!(controller_of(&s.st, other), B);
    for (cmd, p, name) in [(a, A, "Test Dawn Bird"), (c, C, "Test Dawn Fox")] {
        assert!(!s.st.still_there(cmd));
        let live = s.find(p, Battlefield, name).unwrap();
        assert_eq!(controller_of(&s.st, live), A);
    }
    assert!(s.st.still_there(leave) && s.st.still_there(hand));
}
#[test]
fn unsupported_alternate_scopes_and_remembered_conditions_do_not_translate() {
    for (before, after) in [
        ("Creature.Other", "Creature"),
        (
            "Card.IsCommander | ConditionCompare",
            "Card | ConditionCompare",
        ),
        ("GainControl$ True", "GainControl$ False"),
        ("Origin$ Command", "Origin$ Graveyard"),
        ("NewController$ You", "NewController$ Opponent"),
        ("NumCards$ 2", "NumCards$ 4"),
    ] {
        assert!(
            !forge_test_blockers(&CALLER.replace(before, after)).is_empty(),
            "{before}"
        );
    }
}
