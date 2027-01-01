//! D-1885. CR 400.7, 603.7, 702.122b.
use card_model::{CounterKind::PlusOne, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, Response, player_view,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Mist Cutter";
const BOAT: &str = "Name:Test Mist Cutter\nManaCost:1\nTypes:Artifact Vehicle\nPT:2/4\nK:Crew:1\n\
T:Mode$ Attacks | ValidCard$ Card.Self | TriggerZones$ Battlefield | Execute$ Away | TriggerDescription$ Text.\n\
SVar:Away:DB$ ChangeZoneAll | ChangeType$ Creature.CrewedThisTurn | Origin$ Battlefield | Destination$ Exile | RememberLKI$ True | SubAbility$ Later\n\
SVar:Later:DB$ DelayedTrigger | Mode$ Phase | Phase$ End of Turn | Execute$ Back | RememberObjects$ RememberedLKI | SubAbility$ Clear | TriggerDescription$ Text.\n\
SVar:Back:DB$ ChangeZone | Origin$ Exile | Destination$ Battlefield | Defined$ DelayTriggerRemembered | Tapped$ True\n\
SVar:Clear:DB$ Cleanup | ClearRemembered$ True\nOracle:Text.";
const SECOND: &str = "Name:Test Mist Ferry\nManaCost:1\nTypes:Artifact Vehicle\nPT:2/4\nK:Crew:1\n\
T:Mode$ Attacks | ValidCard$ Card.Self | TriggerZones$ Battlefield | Execute$ Grow | TriggerDescription$ Text.\n\
SVar:Grow:DB$ PutCounter | ValidTgts$ Creature.CrewedThisTurn | CounterType$ P1P1 | CounterNum$ 1\nOracle:Text.";
const CAT: &str = "Name:Test Mist Cat\nManaCost:1\nTypes:Creature Cat\nPT:2/2\nOracle:";
const DOG: &str = "Name:Test Mist Dog\nManaCost:1\nTypes:Creature Dog\nPT:2/2\nOracle:";
const BIRD: &str = "Name:Test Mist Bird\nManaCost:1\nTypes:Creature Bird\nPT:2/2\nOracle:";
const DENY: &str = "Name:Test Mist Denial\nManaCost:0\nTypes:Instant\nA:SP$ Counter | TargetType$ Activated | ValidTgts$ Card | SpellDescription$ Text.\nOracle:Text.";
const BREAK: &str = "Name:Test Mist Squall\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Artifact | SpellDescription$ Text.\nOracle:Text.";
fn scene() -> (Script, [ObjectId; 5]) {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[BOAT, SECOND, CAT, DOG, BIRD, DENY, BREAK], &[]),
        1885,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    sc.turn(A, Step::BeginningOfCombat);
    sc.cards(A, Hand, &["Test Mist Denial", "Test Mist Squall"]);
    let ids = [
        NAME,
        "Test Mist Ferry",
        "Test Mist Cat",
        "Test Mist Dog",
        "Test Mist Bird",
    ]
    .map(|name| sc.card(A, Battlefield, name));
    (Script::new(sc.build()), ids)
}
fn crew(s: &mut Script, name: &str, id: ObjectId) {
    s.activate(name)
        .pick("tap", |_, o| *o == OptionDesc::Card { card: id });
    if s.kind() == ChoiceKind::TapForCost {
        s.pick("done", |_, o| *o == OptionDesc::Decline);
    }
}
fn attack(s: &mut Script, id: ObjectId) {
    s.pass_all();
    while s.kind() == ChoiceKind::DeclareAttackers
        && !s.has(|_, o| matches!(o,OptionDesc::Attack{attacker,..} if *attacker==id))
    {
        s.respond(Response::Pick(vec![]));
    }
    s.pick("attack", |_, o| {
        *o == OptionDesc::Attack {
            attacker: id,
            defender: B,
        }
    });
    while s.kind() == ChoiceKind::DeclareAttackers {
        s.respond(Response::Pick(vec![]));
    }
}
#[test]
fn a_countered_crew_payment_counts_and_the_crew_returns_tapped_even_if_the_vehicle_left() {
    let (mut s, [boat, ferry, cat, dog, bird]) = scene();
    let text = rules_text(s.st.card_def(boat)).join(" ");
    assert!(
        text.contains("crewed this Vehicle this turn") && text.contains("tapped"),
        "{text}"
    );
    crew(&mut s, NAME, cat);
    let id = s.st.stack[0].id;
    s.cast("Test Mist Denial").target_object(id).pass_all();
    assert_eq!(s.st.object(cat).vehicles_crewed, [boat]);
    crew(&mut s, NAME, dog);
    s.pass_all();
    crew(&mut s, "Test Mist Ferry", bird);
    s.pass_all();
    let view = player_view(&s.st, B);
    assert_eq!(
        view.battlefield
            .iter()
            .find(|o| o.id == bird)
            .unwrap()
            .vehicles_crewed,
        [ferry]
    );
    attack(&mut s, boat);
    s.cast("Test Mist Squall")
        .target_object(boat)
        .pass_all()
        .pass_all();
    assert!(
        s.find(A, Exile, "Test Mist Cat").is_some() && s.find(A, Exile, "Test Mist Dog").is_some()
    );
    assert_eq!(s.find(A, Battlefield, "Test Mist Bird"), Some(bird));
    let mut g = Script::new(load_json(&save_json(&s.st)).unwrap());
    for _ in 0..25 {
        if g.st.turn.step == Step::End && g.st.stack.is_empty() {
            break;
        }
        g.pass_all();
    }
    for (name, old) in [("Test Mist Cat", cat), ("Test Mist Dog", dog)] {
        let id = g.find(A, Battlefield, name).unwrap();
        assert_ne!(id, old);
        assert!(g.st.object(id).tapped);
        assert!(g.st.object(id).vehicles_crewed.is_empty());
    }
}
#[test]
fn one_vehicle_does_not_share_the_other_vehicles_pilots_and_the_history_expires() {
    let (mut s, [_boat, ferry, cat, dog, _]) = scene();
    crew(&mut s, NAME, cat);
    s.pass_all();
    crew(&mut s, "Test Mist Ferry", dog);
    s.pass_all();
    attack(&mut s, ferry);
    assert_eq!(s.options().len(), 1);
    s.target_object(dog).pass_all();
    assert_eq!(s.st.object(dog).counters_of(PlusOne), 1);
    for _ in 0..25 {
        if s.st.turn.active == B {
            break;
        }
        s.pass_all();
    }
    assert_eq!(s.st.turn.active, B);
    assert!(
        s.st.object(cat).vehicles_crewed.is_empty() && s.st.object(dog).vehicles_crewed.is_empty()
    );
}
#[test]
fn unsupported_payment_and_return_shapes_stay_blocked() {
    for bad in [
        BOAT.replace("CrewedThisTurn", "CrewedLastTurn"),
        BOAT.replace("Origin$ Exile", "Origin$ Hand"),
        BOAT.replace("RememberedLKI", "RememberedPlayer"),
        SECOND.replace("CrewedThisTurn", "CrewedThisTurn+Other"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
