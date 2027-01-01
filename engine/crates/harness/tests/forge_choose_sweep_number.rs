//! D-1070. The public number is announced during resolution.
use card_model::{NumberedSweep, describe::rules_text};
use engine_core::{
    ChoiceKind, Event, GameConfig, PlayerId, Primitive, Response,
    client::{EventView, Seat},
    testing::Scenario,
    turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const SWEEP: &str = "Name:Test Sundown\nManaCost:0\nTypes:Sorcery\n\
A:SP$ ChooseNumber | Defined$ You | Min$ 0 | Max$ 6 | SubAbility$ Destroy | AILogic$ SweepCreatures | SpellDescription$ Text.\n\
SVar:Destroy:DB$ DestroyAll | ValidCards$ Creature.powerGEX\nSVar:X:Count$ChosenNumber\n\
Oracle:Choose a number between 0 and 6. Destroy all creatures with power greater than or equal to the chosen number.";
const COST: &str = "Name:Test Tribute\nManaCost:0\nTypes:Sorcery\n\
A:SP$ ChooseNumber | Defined$ You | Min$ 1 | Max$ 3 | SubAbility$ Cost | StackDescription$ SpellDescription | SpellDescription$ Text.\n\
SVar:Cost:DB$ Sacrifice | Defined$ Player | SacValid$ Creature | Amount$ X | StackDescription$ None\nSVar:X:Count$ChosenNumber\n\
Oracle:Choose a number between 1 and 3. Each player sacrifices that many creatures.";
const FOX: &str = "Name:Test Sand Fox\nManaCost:1\nTypes:Creature Fox\nPT:2/2\nOracle:Text.";
const WALL: &str = "Name:Test Sand Rampart\nManaCost:1\nTypes:Creature Wall\nPT:0/2\nOracle:Text.";
const KNIGHT: &str = "Name:Test Sand Knight\nManaCost:1\nTypes:Creature Knight\nPT:5/5\nK:Indestructible\nOracle:Text.";
const PUMP: &str = "Name:Test Sand Shift\nManaCost:0\nTypes:Instant\nA:SP$ Pump | ValidTgts$ Creature | NumAtt$ -3 | SpellDescription$ Text.\nOracle:Text.";
fn board() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[SWEEP, COST, FOX, WALL, KNIGHT, PUMP], &[]),
        1070,
    );
    sc.turn(A, Step::PostcombatMain);
    for p in [A, B] {
        sc.library(p, "Island", 6);
        sc.cards(p, Battlefield, &["Test Sand Fox", "Test Sand Knight"]);
    }
    sc.cards(A, Hand, &["Test Sundown", "Test Tribute"]);
    sc.card(B, Hand, "Test Sand Shift");
    sc
}
#[test]
fn choose_after_responses_then_compare_current_signed_power() {
    let mut sc = board();
    let zero = sc.card(A, Battlefield, "Test Sand Rampart");
    let mut s = Script::new(sc.build());
    let fox = s.find(A, Battlefield, "Test Sand Fox").unwrap();
    let other = s.find(B, Battlefield, "Test Sand Fox").unwrap();
    let text = rules_text(s.st.card_def(s.find(A, Hand, "Test Sundown").unwrap())).join(" ");
    assert_eq!(text, SWEEP.split_once("Oracle:").unwrap().1);
    s.cast("Test Sundown");
    assert_eq!(s.kind(), ChoiceKind::Priority);
    s.pass()
        .cast("Test Sand Shift")
        .target_object(fox)
        .pass_all()
        .pass_all();
    assert_eq!(
        (s.who(), s.kind()),
        (
            A,
            ChoiceKind::ChooseSweepNumber(NumberedSweep::DestroyByPower)
        )
    );
    assert!(matches!(
        s.decision().prim,
        Primitive::PickNumber { min: 0, max: 6 }
    ));
    assert!(s.decision().validate(&Response::Number(7)).is_err());
    let saved = save_json(&s.st);
    for n in [0, 2, 3, 6] {
        let mut g = Script::new(load_json(&saved).unwrap());
        let mut view = EventView::new(&g.st, Seat::Spectator);
        g.respond(Response::Number(n));
        assert!(
            view.redact(&g.events)
                .iter()
                .any(|e| matches!(e,Event::NumbersRevealed{choices,..} if choices==&[(A,n)]))
        );
        assert_eq!(g.kind(), ChoiceKind::Priority);
        assert!(g.st.still_there(fox));
        assert_eq!(g.st.still_there(zero), n > 0);
        assert_eq!(g.st.still_there(other), n > 2);
        for p in [A, B] {
            assert!(g.find(p, Battlefield, "Test Sand Knight").is_some());
        }
    }
}
#[test]
fn collect_sacrifices_in_turn_order_then_apply_together() {
    let mut s = Script::new(board().build());
    s.cast("Test Tribute").pass_all();
    assert_eq!(
        s.kind(),
        ChoiceKind::ChooseSweepNumber(NumberedSweep::Sacrifice)
    );
    assert!(s.decision().validate(&Response::Number(0)).is_err());
    let saved = save_json(&s.st);
    s.respond(Response::Number(1));
    for p in [A, B] {
        assert_eq!((s.kind(), s.who()), (ChoiceKind::Sacrifice, p));
        assert_eq!(s.st.zones.battlefield.len(), 4);
        s.respond(Response::Pick(vec![1]));
    }
    for p in [A, B] {
        assert!(s.find(p, Graveyard, "Test Sand Knight").is_some());
    }
    let mut g = Script::new(load_json(&saved).unwrap());
    g.respond(Response::Number(3));
    while g.kind() == ChoiceKind::Sacrifice {
        g.respond(Response::Pick(vec![0, 1]));
    }
    assert!(g.st.zones.battlefield.is_empty());
}
#[test]
fn reject_random_numbers_wrong_bounds_and_other_instructions() {
    for bad in [
        SWEEP.replace("Min$ 0", "Min$ 7"),
        SWEEP.replace("Min$ 0", "Min$ 0 | Random$ True"),
        SWEEP.replace("ChosenNumber", "xPaid"),
        SWEEP.replace("powerGEX", "powerLEX"),
        SWEEP.replace("powerGEX", "powerGEX | SubAbility$ More"),
        COST.replace("Defined$ Player", "Defined$ Opponent"),
        COST.replace("SacValid$ Creature", "SacValid$ Land"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
