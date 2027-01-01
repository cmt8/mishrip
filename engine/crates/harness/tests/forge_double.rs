//! D-105 part 2: "double its power (and toughness)" (Forge `NumAtt$ Double`, `NumDef$ Double`).
//! Invented cards in Forge's script format, compiled the way real ones are, then played.
//! Rules text: docs/rules-notes/d105-double.md.

use engine_core::layers::chars;
use engine_core::testing::Scenario;
use engine_core::turn::Step;
use engine_core::zones::Zone;
use engine_core::{GameConfig, ObjectId, PlayerId};
use harness::script::Script;
use harness::{forge_test_blockers, forge_test_catalog};

const P0: PlayerId = PlayerId(0);
const P1: PlayerId = PlayerId(1);

fn card(name: &str, cost: &str, types: &str, body: &str) -> String {
    format!("Name:{name}\nManaCost:{cost}\nTypes:{types}\n{body}\nOracle:Text.")
}

fn bear() -> String {
    card("Test Grizzly", "1 G", "Creature Bear", "PT:2/2")
}

fn ogre() -> String {
    card("Test Ogre", "3 G", "Creature Ogre", "PT:3/3")
}

fn double_power() -> String {
    card(
        "Test Double Power",
        "G",
        "Instant",
        "A:SP$ Pump | ValidTgts$ Creature | NumAtt$ Double | SpellDescription$ Text.",
    )
}

fn double_both() -> String {
    card(
        "Test Double Both",
        "G",
        "Instant",
        "A:SP$ Pump | ValidTgts$ Creature | NumAtt$ Double | NumDef$ Double | SpellDescription$ Text.",
    )
}

fn double_each() -> String {
    card(
        "Test Double Each",
        "G",
        "Instant",
        "A:SP$ Pump | Defined$ Valid Creature.YouCtrl | NumAtt$ Double | SpellDescription$ Text.",
    )
}

fn grow() -> String {
    card(
        "Test Grow",
        "G",
        "Instant",
        "A:SP$ PutCounter | ValidTgts$ Creature | CounterType$ P1P1 | CounterNum$ 1 | SpellDescription$ Text.",
    )
}

fn wither() -> String {
    card(
        "Test Shrivel",
        "G",
        "Instant",
        "A:SP$ Pump | ValidTgts$ Creature | NumAtt$ -4 | SpellDescription$ Text.",
    )
}

fn scenario(cards: &[String]) -> Scenario {
    let all: Vec<&str> = cards.iter().map(String::as_str).collect();
    let mut sc = Scenario::new(GameConfig::commander(2), forge_test_catalog(&all, &[]), 31);
    for p in [P0, P1] {
        sc.library(p, "Forest", 20);
    }
    sc.turn(P0, Step::PrecombatMain);
    sc.cards(P0, Zone::Battlefield, &["Forest"; 8]);
    sc
}

fn settle(s: &mut Script) {
    for _ in 0..20 {
        s.pass_all();
        if s.st.stack.is_empty() {
            return;
        }
    }
    panic!("the stack did not empty");
}

fn named(s: &Script, name: &str) -> ObjectId {
    s.st.zones
        .battlefield
        .iter()
        .copied()
        .find(|&id| chars(&s.st, id).name == name)
        .unwrap()
}

fn pt(s: &Script, id: ObjectId) -> (i32, i32) {
    let c = chars(&s.st, id);
    (c.power.unwrap(), c.toughness.unwrap())
}

fn cast_on(s: &mut Script, spell: &str, id: ObjectId) {
    s.cast(spell).target_object(id).pay();
    settle(s);
}

// CR 701.10b (2026-11-06): the creature gets +X/+0, X being its power as the spell resolves.
// Doubling again doubles what it is now: twice in a row quadruples.
#[test]
fn doubled_twice_in_a_row_quadruples() {
    let mut sc = scenario(&[bear(), double_power(), double_power()]);
    sc.cards(P0, Zone::Battlefield, &["Test Grizzly"]);
    sc.cards(P0, Zone::Hand, &["Test Double Power", "Test Double Power"]);
    let mut s = Script::new(sc.build());
    let id = named(&s, "Test Grizzly");
    cast_on(&mut s, "Test Double Power", id);
    assert_eq!(pt(&s, id), (4, 2), "power only");
    cast_on(&mut s, "Test Double Power", id);
    assert_eq!(pt(&s, id), (8, 2));
}

// CR 701.10b: the bonus is fixed when it resolves: a +1/+1 counter that comes later is not
// doubled after the fact.
#[test]
fn a_counter_that_comes_later_is_not_doubled() {
    let mut sc = scenario(&[bear(), double_power(), grow()]);
    sc.cards(P0, Zone::Battlefield, &["Test Grizzly"]);
    sc.cards(P0, Zone::Hand, &["Test Double Power", "Test Grow"]);
    let mut s = Script::new(sc.build());
    let id = named(&s, "Test Grizzly");
    cast_on(&mut s, "Test Double Power", id);
    cast_on(&mut s, "Test Grow", id);
    assert_eq!(pt(&s, id), (5, 3), "4 + 1, not 6");
}

// CR 701.10b: doubling takes the net power: a counter that was already there is doubled.
#[test]
fn what_was_there_is_doubled() {
    let mut sc = scenario(&[bear(), double_both(), grow()]);
    sc.cards(P0, Zone::Battlefield, &["Test Grizzly"]);
    sc.cards(P0, Zone::Hand, &["Test Grow", "Test Double Both"]);
    let mut s = Script::new(sc.build());
    let id = named(&s, "Test Grizzly");
    cast_on(&mut s, "Test Grow", id);
    assert_eq!(pt(&s, id), (3, 3));
    cast_on(&mut s, "Test Double Both", id);
    assert_eq!(pt(&s, id), (6, 6), "power and toughness: +X/+Y");
}

// CR 701.10c: a negative power doubled gives a negative bonus (-2 becomes -4).
#[test]
fn a_negative_power_is_doubled_downwards() {
    let mut sc = scenario(&[bear(), double_power(), wither()]);
    sc.cards(P0, Zone::Battlefield, &["Test Grizzly"]);
    sc.cards(P0, Zone::Hand, &["Test Shrivel", "Test Double Power"]);
    let mut s = Script::new(sc.build());
    let id = named(&s, "Test Grizzly");
    cast_on(&mut s, "Test Shrivel", id);
    assert_eq!(pt(&s, id), (-2, 2));
    cast_on(&mut s, "Test Double Power", id);
    assert_eq!(pt(&s, id), (-4, 2));
}

// CR 701.10b, 611.2c: "double the power of each creature you control": each has its own X,
// all read before any is changed; the opponent's are not affected.
#[test]
fn each_creature_doubles_its_own_power() {
    let mut sc = scenario(&[bear(), ogre(), double_each()]);
    sc.cards(P0, Zone::Battlefield, &["Test Grizzly", "Test Ogre"]);
    sc.card(P1, Zone::Battlefield, "Test Ogre");
    sc.cards(P0, Zone::Hand, &["Test Double Each"]);
    let mut s = Script::new(sc.build());
    s.cast("Test Double Each").pay();
    settle(&mut s);
    let bear = named(&s, "Test Grizzly");
    assert_eq!(pt(&s, bear), (4, 2));
    let mine: Vec<_> =
        s.st.zones
            .battlefield
            .iter()
            .copied()
            .filter(|&id| chars(&s.st, id).name == "Test Ogre")
            .map(|id| (chars(&s.st, id).controller, pt(&s, id)))
            .collect();
    assert!(mine.contains(&(P0, (6, 3))), "{mine:?}");
    assert!(mine.contains(&(P1, (3, 3))), "{mine:?}");
}

// Doubling lasts until end of turn, like any pump.
#[test]
fn doubling_ends_with_the_turn() {
    let mut sc = scenario(&[bear(), double_power()]);
    sc.cards(P0, Zone::Battlefield, &["Test Grizzly"]);
    sc.cards(P0, Zone::Hand, &["Test Double Power"]);
    let mut s = Script::new(sc.build());
    let id = named(&s, "Test Grizzly");
    cast_on(&mut s, "Test Double Power", id);
    assert_eq!(pt(&s, id), (4, 2));
    let turn = s.st.turn.turn_number;
    for _ in 0..5_000 {
        if s.st.turn.turn_number > turn {
            break;
        }
        let r = match &s.decision().prim {
            engine_core::Primitive::PickN { min, .. } => {
                engine_core::Response::Pick((0..*min).collect())
            }
            engine_core::Primitive::PickNumber { min, .. } => engine_core::Response::Number(*min),
            engine_core::Primitive::Allocate { per_min, .. } => {
                engine_core::Response::Allocate(per_min.clone())
            }
            engine_core::Primitive::Order => {
                engine_core::Response::Order((0..s.options().len()).collect())
            }
        };
        s.respond(r);
    }
    assert_eq!(pt(&s, id), (2, 2));
}

// The text of a compiled card.
#[test]
fn the_text_of_doubling() {
    let c = double_power();
    let cat = forge_test_catalog(&[&c], &[]);
    let id = cat.find("Test Double Power").unwrap();
    let text =
        card_model::describe::rules_text_in(cat.get(id), &|k| cat.find(k).map(|t| cat.get(t)))
            .join(" ");
    assert!(text.contains("+X/+0, where X is its power"), "{text}");
}

// Unsupported factors and a mix of fixed and scaled amounts.
#[test]
fn shapes_not_built_stay_blocked() {
    for (body, blocker) in [
        ("NumAtt$ Quadruple", "Quadruple"),
        ("NumAtt$ Triple | NumDef$ +1", "Pump:Triple"),
        (
            "NumAtt$ Double | NumDef$ +1",
            "Pump:Double with another amount",
        ),
    ] {
        let c = card(
            "Test Blocked",
            "G",
            "Instant",
            &format!("A:SP$ Pump | ValidTgts$ Creature | {body} | SpellDescription$ Text."),
        );
        let b = forge_test_blockers(&c);
        assert!(b.iter().any(|b| b.contains(blocker)), "{body}: {b:?}");
    }
}

// D-2507. Each X in the cost is paid, each repetition sees the last result.
fn repeated() -> String {
    card(
        "Test Widen",
        "X X G G",
        "Sorcery",
        "A:SP$ Repeat | ValidTgts$ Creature | RepeatSubAbility$ Grow | MaxRepeat$ X | SpellDescription$ Text.\n\
         SVar:Grow:DB$ Pump | Defined$ Targeted | NumAtt$ Double\nSVar:X:Count$xPaid",
    )
}
#[test]
fn repeated_power_is_sequential_and_uses_one_shared_x() {
    for (x, power) in [(0, 2), (1, 4), (2, 8), (3, 16)] {
        let mut sc = scenario(&[repeated(), bear()]);
        let id = sc.card(P1, Zone::Battlefield, "Test Grizzly");
        sc.card(P0, Zone::Hand, "Test Widen");
        let mut s = Script::new(sc.build());
        s.cast("Test Widen").x(x).target_object(id).pay();
        settle(&mut s);
        assert_eq!(pt(&s, id), (power, 2));
        assert_eq!(
            s.st.zones
                .battlefield
                .iter()
                .filter(|&&id| s.st.object(id).tapped)
                .count(),
            (2 * x + 2) as usize
        );
    }
}
#[test]
fn repeated_power_rechecks_negative_values() {
    let mut sc = scenario(&[repeated(), bear(), wither()]);
    let id = sc.card(P0, Zone::Battlefield, "Test Grizzly");
    sc.cards(P0, Zone::Hand, &["Test Widen", "Test Shrivel"]);
    let mut s = Script::new(sc.build());
    cast_on(&mut s, "Test Shrivel", id);
    s.cast("Test Widen").x(2).target_object(id).pay();
    settle(&mut s);
    assert_eq!(pt(&s, id), (-8, 2));
}
#[test]
fn repeated_power_requires_exact_repeat_count_cost_and_subject() {
    for bad in [
        repeated().replace("X X G G", "G G"),
        repeated().replace("xPaid", "Domain"),
        repeated().replace("MaxRepeat$ X", "MaxRepeat$ 4"),
        repeated().replace("Defined$ Targeted", "Defined$ Self"),
        repeated().replace("NumAtt$ Double", "NumAtt$ Double | NumDef$ Double"),
        repeated().replace("Creature", "Creature.YouCtrl"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

#[test]
fn each_repetition_reads_the_switched_power_and_zero_stays_zero() {
    let switch = card(
        "Test Winter Inversion",
        "0",
        "Instant",
        "A:SP$ Pump | ValidTgts$ Creature | KW$ HIDDEN CARDNAME's power and toughness are switched | SpellDescription$ Text.",
    );
    for (twist, expected) in [(false, (0, 3)), (true, (3, 11))] {
        let mut sc = scenario(&[
            repeated(),
            card(
                "Test Winter Carapace",
                "G",
                "Creature Crab",
                if twist { "PT:2/3" } else { "PT:0/3" },
            ),
            switch.clone(),
        ]);
        let id = sc.card(P0, Zone::Battlefield, "Test Winter Carapace");
        sc.cards(P0, Zone::Hand, &["Test Widen", "Test Winter Inversion"]);
        let mut s = Script::new(sc.build());
        if twist {
            cast_on(&mut s, "Test Winter Inversion", id);
        }
        s.cast("Test Widen").x(3).target_object(id).pay();
        settle(&mut s);
        assert_eq!(pt(&s, id), expected);
    }
}
