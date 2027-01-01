//! D-1331. Take the next player's nonlands in one chosen direction.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, layers::controller_of, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const NAME: &str = "Test Compass";
const TURN: &str = "Name:Test Compass\nManaCost:3\nTypes:Legendary Planeswalker Ajani\nLoyalty:4\n\
 A:AB$ ChooseDirection | Cost$ SubCounter<2/LOYALTY> | Planeswalker$ True | Ultimate$ True | SubAbility$ Rotate | SpellDescription$ Text.\n\
 SVar:Rotate:DB$ GainControlVariant | AllValid$ Permanent.nonLand+Other | ChangeController$ NextPlayerInChosenDirection\nOracle:Text.";
const SHIP: &str = "Name:Test Dinghy\nManaCost:2\nTypes:Artifact\nOracle:";
const FOX: &str = "Name:Test Harbor Fox\nManaCost:2\nTypes:Creature Fox\nPT:1/2\nOracle:";
const BIRD: &str = "Name:Test Harbor Gull\nManaCost:1\nTypes:Creature Bird\nPT:2/1\n\
 T:Mode$ ChangesZone | ValidCard$ Card.Self | Origin$ Battlefield | Destination$ Any | Execute$ Bonus | TriggerDescription$ Text.\n\
 T:Mode$ ChangesController | ValidCard$ Card.Self | TriggerController$ TriggeredOriginalController | Execute$ Bonus | Secondary$ True | TriggerZones$ Battlefield | TriggerDescription$ Text.\n\
 SVar:Bonus:DB$ Draw | NumCards$ 2\nOracle:When you lose control of Test Harbor Gull, draw two cards.";
const THEFT: &str = "Name:Test Harbor Thief\nManaCost:0\nTypes:Instant\nA:SP$ GainControl | ValidTgts$ Permanent | SpellDescription$ Text.\nOracle:Text.";
fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[TURN, SHIP, FOX, BIRD, THEFT], &[]),
        1331,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B, C] {
        sc.library(p, "Island", 7);
    }
    sc
}
#[test]
fn all_players_take_from_the_same_side_without_changing_lands_or_the_source() {
    for right in [false, true] {
        let mut sc = scene();
        let source = sc.card(A, Battlefield, NAME);
        sc.counters(source, CounterKind::LOYALTY, 4);
        let land = sc.card(A, Battlefield, "Forest");
        let a = sc.card(A, Battlefield, "Test Dinghy");
        let b = sc.card(B, Battlefield, "Test Harbor Fox");
        let c = sc.card(C, Battlefield, "Test Harbor Gull");
        sc.tapped(b);
        let mut s = Script::new(sc.build());
        let text = rules_text(s.st.card_def(source)).join(" ");
        assert!(
            text.contains("left or right") && text.contains("nonland permanents"),
            "{text}"
        );
        s.activate(NAME);
        assert_eq!(s.kind(), ChoiceKind::Priority);
        s.pass_all();
        assert_eq!(s.kind(), ChoiceKind::TakeFromNeighbor);
        assert_eq!(s.who(), A);
        s.st = load_json(&save_json(&s.st)).unwrap();
        s.pick("direction", |_, o| {
            *o == OptionDesc::Direction {
                right,
                from: if right { C } else { B },
            }
        });
        let expected = if right { [B, C, A] } else { [C, A, B] };
        assert_eq!([a, b, c].map(|id| controller_of(&s.st, id)), expected);
        assert_eq!(controller_of(&s.st, land), A);
        assert_eq!(controller_of(&s.st, source), A);
        assert!(s.st.object(b).tapped);
        assert_eq!(
            s.count(|e| matches!(e,Event::Triggered{controller:C,source,..} if *source==c)),
            1
        );
        s.pass_all();
        assert_eq!(s.st.zones.list(Hand, C).len(), 2);
        s.st.check_invariants().unwrap();
    }
}
#[test]
fn resolve_with_zero_loyalty_and_read_the_current_controller_instead_of_owner() {
    let mut sc = scene();
    let source = sc.card(A, Battlefield, NAME);
    sc.counters(source, CounterKind::LOYALTY, 2);
    let ship = sc.card(C, Battlefield, "Test Dinghy");
    sc.card(B, Hand, "Test Harbor Thief");
    let mut s = Script::new(sc.build());
    s.activate(NAME)
        .pass()
        .cast("Test Harbor Thief")
        .target_object(ship)
        .pass_all();
    assert_eq!(controller_of(&s.st, ship), B);
    assert!(s.find(A, Graveyard, NAME).is_some());
    s.pass_all().pick("left", |_, o| {
        *o == OptionDesc::Direction {
            right: false,
            from: B,
        }
    });
    assert_eq!(controller_of(&s.st, ship), A);
    for _ in 0..12 {
        if s.st.turn.active == B {
            break;
        }
        s.pass_all();
    }
    assert_eq!(s.st.turn.active, B);
    assert_eq!(controller_of(&s.st, ship), A);
    s.st.check_invariants().unwrap();
}
#[test]
fn skip_eliminated_seats_and_offer_both_directions_in_a_duel() {
    let mut sc = scene();
    let source = sc.card(A, Battlefield, NAME);
    sc.counters(source, CounterKind::LOYALTY, 4);
    let ship = sc.card(C, Battlefield, "Test Dinghy");
    let mut st = sc.build();
    st.players[B.index()].has_lost = true;
    let mut s = Script::new(st);
    s.activate(NAME).pass_all();
    assert_eq!(
        s.options(),
        [false, true].map(|right| OptionDesc::Direction { right, from: C })
    );
    s.pick("right", |_, o| {
        matches!(o, OptionDesc::Direction { right: true, .. })
    });
    assert_eq!(controller_of(&s.st, ship), A);
}
#[test]
fn reject_different_recipients_durations_and_permanent_sets() {
    for (x, y) in [
        ("NextPlayerInChosenDirection", "CardOwner"),
        ("Permanent.nonLand+Other", "Permanent.Other"),
        ("Permanent.nonLand+Other", "Creature"),
        ("Ultimate$ True", "Ultimate$ False"),
        (
            "NextPlayerInChosenDirection",
            "NextPlayerInChosenDirection | LoseControl$ EOT",
        ),
    ] {
        assert!(!forge_test_blockers(&TURN.replace(x, y)).is_empty(), "{x}");
    }
}
