//! D-119 part 1: "Activate only once each turn" (Forge `ActivationLimit$`), "… no more than
//! twice each turn", "Activate only once" (`GameActivationLimit$`). Invented cards in Forge's
//! script format, compiled the way real ones are, then played. Rules text:
//! docs/rules-notes/d119-activation-limit.md.

use engine_core::decision::{ChoiceKind, OptionDesc};
use engine_core::layers::chars;
use engine_core::testing::Scenario;
use engine_core::turn::Step;
use engine_core::zones::Zone;
use engine_core::{GameConfig, ObjectId, PlayerId, Primitive, Response};
use harness::script::Script;
use harness::{forge_test_blockers, forge_test_catalog};

const P0: PlayerId = PlayerId(0);
const P1: PlayerId = PlayerId(1);

fn card(name: &str, cost: &str, types: &str, body: &str) -> String {
    format!("Name:{name}\nManaCost:{cost}\nTypes:{types}\n{body}\nOracle:Text.")
}

/// "{1}: This creature gets +1/+1 until end of turn. Activate only [limit]."
fn pumper(name: &str, limit: &str) -> String {
    card(
        name,
        "1 G",
        "Creature Bear",
        &format!(
            "PT:2/2\nA:AB$ Pump | Cost$ 1 | Defined$ Self | NumAtt$ +1 | NumDef$ +1 | {limit} | SpellDescription$ Text."
        ),
    )
}

fn scenario(cards: &[&str]) -> Scenario {
    let mut sc = Scenario::new(GameConfig::commander(2), forge_test_catalog(cards, &[]), 7);
    for p in [P0, P1] {
        sc.library(p, "Forest", 20);
    }
    sc.turn(P0, Step::PrecombatMain);
    sc
}

fn settle(s: &mut Script) {
    for _ in 0..20 {
        s.pass_all();
        if s.st.stack.is_empty() {
            return;
        }
    }
    panic!("the stack did not empty: {:?}", s.decision());
}

fn can_activate(s: &Script, id: ObjectId) -> bool {
    s.has(|_, o| matches!(o, OptionDesc::ActivateAbility { source, .. } if *source == id))
}

fn activate(s: &mut Script, id: ObjectId) {
    s.pick(
        "activate",
        |_, o| matches!(o, OptionDesc::ActivateAbility { source, .. } if *source == id),
    )
    .pay();
    settle(s);
}

fn power(s: &Script, id: ObjectId) -> i32 {
    chars(&s.st, id).power.unwrap()
}

fn drive_until(s: &mut Script, done: impl Fn(&Script) -> bool) {
    for _ in 0..5_000 {
        if s.next.is_none() || done(s) {
            return;
        }
        let r = match &s.decision().prim {
            Primitive::PickN { min, .. } => Response::Pick((0..*min).collect()),
            Primitive::PickNumber { min, .. } => Response::Number(*min),
            Primitive::Allocate { per_min, .. } => Response::Allocate(per_min.clone()),
            Primitive::Order => Response::Order((0..s.options().len()).collect()),
        };
        s.respond(r);
    }
    panic!("drive_until did not converge");
}

fn next_main_of(s: &mut Script, p: PlayerId) {
    let turn = s.st.turn.turn_number;
    drive_until(s, |s| {
        s.st.turn.turn_number > turn
            && s.st.turn.active == p
            && s.st.turn.step == Step::PrecombatMain
    });
}

// CR 602.5, 602.1b (2026-11-06): "Activate only once each turn" — once it has been
// activated this turn it is not offered again (a player can't begin to activate it); next
// turn it may be activated again.
#[test]
fn once_each_turn_is_offered_once_a_turn() {
    let bear = pumper("Test Once Bear", "ActivationLimit$ 1");
    let mut sc = scenario(&[&bear]);
    sc.cards(P0, Zone::Battlefield, &["Forest"; 4]);
    let id = sc.card(P0, Zone::Battlefield, "Test Once Bear");
    let mut s = Script::new(sc.build());
    assert!(can_activate(&s, id));
    activate(&mut s, id);
    assert_eq!(power(&s, id), 3);
    assert!(!can_activate(&s, id), "used up this turn");
    // On the opponent's turn too (the count is for the turn, not for the player's turn).
    next_main_of(&mut s, P1);
    assert_eq!(power(&s, id), 2);
    next_main_of(&mut s, P0);
    assert!(can_activate(&s, id), "a new turn");
    activate(&mut s, id);
    assert_eq!(power(&s, id), 3);
    assert!(!can_activate(&s, id));
}

// "Activate no more than twice each turn": the count gives N > 1 (Forge `ActivationLimit$ 2`).
#[test]
fn twice_each_turn() {
    let bear = pumper("Test Twice Bear", "ActivationLimit$ 2");
    let mut sc = scenario(&[&bear]);
    sc.cards(P0, Zone::Battlefield, &["Forest"; 4]);
    let id = sc.card(P0, Zone::Battlefield, "Test Twice Bear");
    let mut s = Script::new(sc.build());
    activate(&mut s, id);
    assert!(can_activate(&s, id), "once more");
    activate(&mut s, id);
    assert_eq!(power(&s, id), 4);
    assert!(!can_activate(&s, id), "twice is all");
}

// "Activate only once" (Forge `GameActivationLimit$ 1`): once for the whole game — next
// turn it still isn't offered. CR 400.7: the permanent returned to its owner's hand and cast
// again is a new object, which may activate it again.
#[test]
fn once_per_game_and_a_new_object_starts_again() {
    let bear = pumper("Test Game Bear", "GameActivationLimit$ 1");
    let bounce = card(
        "Test Hasty Recall",
        "U",
        "Instant",
        "A:SP$ ChangeZone | ValidTgts$ Creature | Origin$ Battlefield | Destination$ Hand | SpellDescription$ Text.",
    );
    let mut sc = scenario(&[&bear, &bounce]);
    sc.cards(P0, Zone::Battlefield, &["Forest"; 6]);
    sc.cards(P0, Zone::Battlefield, &["Island"]);
    sc.cards(P0, Zone::Hand, &["Test Hasty Recall"]);
    let id = sc.card(P0, Zone::Battlefield, "Test Game Bear");
    let mut s = Script::new(sc.build());
    activate(&mut s, id);
    assert!(!can_activate(&s, id));
    next_main_of(&mut s, P0);
    assert!(!can_activate(&s, id), "only once in the game");
    s.cast("Test Hasty Recall").target_object(id).pay();
    settle(&mut s);
    s.cast("Test Game Bear").pay();
    settle(&mut s);
    let again = s
        .find(P0, Zone::Battlefield, "Test Game Bear")
        .expect("on the battlefield again");
    assert_ne!(again, id, "a new object");
    assert!(can_activate(&s, again), "the new object starts again");
}

// CR 602.5b: the restriction continues to apply to the object even if its controller
// changes — a player who gains control of it after it was activated this turn can't.
#[test]
fn the_count_follows_the_object_to_a_new_controller() {
    let bear = card(
        "Test Quick Bear",
        "1 G",
        "Creature Bear",
        "PT:2/2\nA:AB$ Pump | Cost$ 1 | Defined$ Self | NumAtt$ +1 | NumDef$ +1 | ActivationLimit$ 1 | SpellDescription$ Text.",
    );
    let snatch = card(
        "Test Snatch",
        "U",
        "Instant",
        "A:SP$ GainControl | ValidTgts$ Creature | SpellDescription$ Text.",
    );
    let mut sc = scenario(&[&bear, &snatch]);
    sc.cards(P0, Zone::Battlefield, &["Island"; 2]);
    sc.cards(P0, Zone::Hand, &["Test Snatch"]);
    sc.cards(P1, Zone::Battlefield, &["Forest"; 2]);
    let id = sc.card(P1, Zone::Battlefield, "Test Quick Bear");
    let mut s = Script::new(sc.build());
    // P0 passes; P1, with priority on P0's turn, activates the ability.
    s.pass();
    assert_eq!(s.who(), P1);
    activate(&mut s, id);
    assert_eq!(power(&s, id), 3);
    // P0 takes the creature: it has been activated this turn.
    assert_eq!(s.who(), P0);
    s.cast("Test Snatch").target_object(id).pay();
    settle(&mut s);
    assert_eq!(chars(&s.st, id).controller, P0);
    assert!(s.has(|_, o| matches!(o, OptionDesc::Pass)));
    assert!(!can_activate(&s, id), "already activated this turn");
    next_main_of(&mut s, P0);
    assert!(
        can_activate(&s, id),
        "the next turn, its new controller may"
    );
}

// CR 602.5c, 113.2c: an ability with a restriction acquired from another object applies
// only to that ability as acquired from that object; an object that has it twice (two
// objects of the same card give it) may activate each instance once.
#[test]
fn an_ability_given_twice_may_be_activated_once_for_each() {
    let banner = card(
        "Test Rally Banner",
        "2",
        "Enchantment",
        "S:Mode$ Continuous | Affected$ Creature.YouCtrl | AddAbility$ ABPump | Description$ Text.\n\
         SVar:ABPump:AB$ Pump | Cost$ 1 | Defined$ Self | NumAtt$ +1 | NumDef$ +1 | ActivationLimit$ 1 | SpellDescription$ Text.",
    );
    let bear = card("Test Plain Bear", "1 G", "Creature Bear", "PT:2/2");
    let mut sc = scenario(&[&banner, &bear]);
    sc.cards(P0, Zone::Battlefield, &["Forest"; 4]);
    sc.cards(P0, Zone::Battlefield, &["Test Rally Banner"; 2]);
    let id = sc.card(P0, Zone::Battlefield, "Test Plain Bear");
    let mut s = Script::new(sc.build());
    assert_eq!(chars(&s.st, id).abilities.len(), 2, "the ability twice");
    activate(&mut s, id);
    assert!(can_activate(&s, id), "the second instance");
    activate(&mut s, id);
    assert_eq!(power(&s, id), 4);
    assert!(!can_activate(&s, id), "each instance once");
}

// One banner: once.
#[test]
fn an_ability_given_once_may_be_activated_once() {
    let banner = card(
        "Test Rally Banner",
        "2",
        "Enchantment",
        "S:Mode$ Continuous | Affected$ Creature.YouCtrl | AddAbility$ ABPump | Description$ Text.\n\
         SVar:ABPump:AB$ Pump | Cost$ 1 | Defined$ Self | NumAtt$ +1 | NumDef$ +1 | ActivationLimit$ 1 | SpellDescription$ Text.",
    );
    let bear = card("Test Plain Bear", "1 G", "Creature Bear", "PT:2/2");
    let mut sc = scenario(&[&banner, &bear]);
    sc.cards(P0, Zone::Battlefield, &["Forest"; 4]);
    sc.cards(P0, Zone::Battlefield, &["Test Rally Banner"]);
    let id = sc.card(P0, Zone::Battlefield, "Test Plain Bear");
    let mut s = Script::new(sc.build());
    activate(&mut s, id);
    assert!(!can_activate(&s, id));
    // The two abilities of two different objects each have their own count.
    assert_eq!(s.st.activated_this_turn.len(), 1);
    assert_eq!(s.kind(), ChoiceKind::Priority);
}

// The text says it as printed (CR 602.1b: activation instructions come last).
#[test]
fn the_limit_is_written_as_printed() {
    let once = pumper("Test Once Bear", "ActivationLimit$ 1");
    let twice = pumper("Test Twice Bear", "ActivationLimit$ 2");
    let game = pumper("Test Game Bear", "GameActivationLimit$ 1");
    let sorcery = pumper("Test Slow Bear", "ActivationLimit$ 1 | SorcerySpeed$ True");
    let cat = forge_test_catalog(&[&once, &twice, &game, &sorcery], &[]);
    let text = |n: &str| card_model::describe::rules_text(cat.get(cat.find(n).unwrap()));
    assert_eq!(
        text("Test Once Bear"),
        ["{1}: This creature gets +1/+1 until end of turn. Activate only once each turn."]
    );
    assert_eq!(
        text("Test Twice Bear"),
        ["{1}: This creature gets +1/+1 until end of turn. Activate no more than twice each turn."]
    );
    assert_eq!(
        text("Test Game Bear"),
        ["{1}: This creature gets +1/+1 until end of turn. Activate only once."]
    );
    assert_eq!(
        text("Test Slow Bear"),
        [
            "{1}: This creature gets +1/+1 until end of turn. Activate only as a sorcery and only once each turn."
        ]
    );
}

// What stays blocked: an amount that isn't a number, both limits at once, a loyalty
// ability with a limit of its own, a limited mana ability with a tap, and the limit as a condition
// checked at resolution.
#[test]
fn other_limits_stay_blocked() {
    let blocked = |limit: &str| forge_test_blockers(&pumper("Test Bear", limit));
    assert!(
        blocked("ActivationLimit$ X")
            .iter()
            .any(|b| b == "activated:ActivationLimit not a number")
    );
    assert!(
        blocked("ActivationLimit$ 1 | GameActivationLimit$ 1")
            .iter()
            .any(|b| b == "activated:ActivationLimit and GameActivationLimit")
    );
    let mana = card(
        "Test Mana Bear",
        "1 G",
        "Creature Bear",
        "PT:2/2\nA:AB$ Mana | Cost$ T | Produced$ G | ActivationLimit$ 1 | SpellDescription$ Text.",
    );
    assert!(
        forge_test_blockers(&mana)
            .iter()
            .any(|b| b == "Mana:per-turn limit with other costs"),
        "{:?}",
        forge_test_blockers(&mana)
    );
    let conditional = card(
        "Test Cond Bear",
        "1 G",
        "Creature Bear",
        "PT:2/2\nA:AB$ Pump | Cost$ 1 | Defined$ Self | NumAtt$ +1 | ConditionActivationLimit$ LT2 | SpellDescription$ Text.",
    );
    assert!(
        forge_test_blockers(&conditional)
            .iter()
            .any(|b| b.contains("ConditionActivationLimit")),
        "{:?}",
        forge_test_blockers(&conditional)
    );
}
