//! D-119 part 4: base power and toughness counted as the effect resolves ("becomes an X/X
//! …, where X is …"), and only one of the two ("has base power 0"). Invented cards in Forge's
//! script format, compiled the way real ones are, then played. Rules text:
//! docs/rules-notes/d119-base-pt.md.

use engine_core::decision::OptionDesc;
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

fn elf() -> String {
    card("Test Wood Elf", "G", "Creature Elf", "PT:1/1")
}

fn scenario(cards: &[&str]) -> Scenario {
    let mut sc = Scenario::new(GameConfig::commander(2), forge_test_catalog(cards, &[]), 9);
    for p in [P0, P1] {
        sc.library(p, "Forest", 20);
    }
    sc.turn(P0, Step::PrecombatMain);
    sc.cards(P0, Zone::Battlefield, &["Forest"; 6]);
    sc
}

fn settle(s: &mut Script) {
    for _ in 0..20 {
        s.pass_all();
        while matches!(s.decision().prim, Primitive::Order) {
            let n = s.options().len();
            s.respond(Response::Order((0..n).collect()));
        }
        if s.st.stack.is_empty() {
            return;
        }
    }
    panic!("the stack did not empty: {:?}", s.decision());
}

fn pt(s: &Script, id: ObjectId) -> (i32, i32) {
    let c = chars(&s.st, id);
    (c.power.unwrap(), c.toughness.unwrap())
}

/// "Until end of turn, target creature has base power and toughness X/X, where X is the
/// number of Elves you control."
fn elf_shape() -> String {
    card(
        "Test Elf Shape",
        "G",
        "Instant",
        "A:SP$ Animate | ValidTgts$ Creature | Power$ X | Toughness$ X | SpellDescription$ Text.\n\
         SVar:X:Count$Valid Elf.YouCtrl",
    )
}

// CR 608.2h, 613.4b (2026-11-06): X is counted once, as the effect begins, and stays fixed
// although more Elves arrive later.
#[test]
fn x_is_counted_as_the_effect_begins_and_stays() {
    let shape = elf_shape();
    let e = elf();
    let ogre = card("Test Big Ogre", "1", "Creature Ogre", "PT:5/5");
    let mut sc = scenario(&[&shape, &e, &ogre]);
    sc.cards(P0, Zone::Hand, &["Test Elf Shape", "Test Wood Elf"]);
    sc.cards(P0, Zone::Battlefield, &["Test Wood Elf"; 2]);
    let id = sc.card(P1, Zone::Battlefield, "Test Big Ogre");
    let mut s = Script::new(sc.build());
    s.cast("Test Elf Shape").target_object(id).pay();
    settle(&mut s);
    assert_eq!(pt(&s, id), (2, 2), "two Elves as it resolved");
    s.cast("Test Wood Elf").pay();
    settle(&mut s);
    assert_eq!(s.st.zones.battlefield.len(), 6 + 4);
    assert_eq!(pt(&s, id), (2, 2), "fixed: a third Elf changes nothing");
    let cat = forge_test_catalog(&[&shape], &[]);
    let text = card_model::describe::rules_text(cat.get(cat.find("Test Elf Shape").unwrap()));
    assert_eq!(
        text,
        [
            "X is the number of Elves you control. Then target creature has base power and toughness X/X until end of turn."
        ]
    );
}

// CR 613.4b, 613.4c: "has base power 0" sets power only; toughness stays, and a +1/+1
// counter (layer 7c) still applies on top.
#[test]
fn only_base_power_is_set() {
    let tree = card(
        "Test Singing Bough",
        "G",
        "Instant",
        "A:SP$ Animate | ValidTgts$ Creature | Power$ 0 | SpellDescription$ Text.",
    );
    let ogre = card("Test Big Ogre", "1", "Creature Ogre", "PT:5/5");
    let mut sc = scenario(&[&tree, &ogre]);
    sc.cards(P0, Zone::Hand, &["Test Singing Bough"]);
    let id = sc.card(P1, Zone::Battlefield, "Test Big Ogre");
    let mut st = sc.build();
    st.objects
        .get_mut(&id)
        .unwrap()
        .counters
        .insert(card_model::CounterKind::PlusOne, 1);
    let mut s = Script::new(st);
    assert_eq!(pt(&s, id), (6, 6));
    s.cast("Test Singing Bough").target_object(id).pay();
    settle(&mut s);
    assert_eq!(pt(&s, id), (1, 6), "base power 0, then +1/+1");
    let cat = forge_test_catalog(&[&tree], &[]);
    let text = card_model::describe::rules_text(cat.get(cat.find("Test Singing Bough").unwrap()));
    assert_eq!(
        text,
        ["Target creature has base power 0 until end of turn."]
    );
}

// CR 613.7b: two effects that set base toughness — the later one wins; a counted one for
// good ("this effect lasts indefinitely").
#[test]
fn the_later_setting_wins() {
    let wall = card(
        "Test Grave Wall",
        "1 B",
        "Creature Wall",
        "PT:0/1\nA:AB$ Animate | Cost$ 1 | Defined$ Self | Toughness$ X | Duration$ Permanent | SpellDescription$ Text.\n\
         SVar:X:Count$Valid Elf.YouCtrl/Plus.1",
    );
    let e = elf();
    let mut sc = scenario(&[&wall, &e]);
    sc.cards(P0, Zone::Hand, &["Test Wood Elf"]);
    sc.cards(P0, Zone::Battlefield, &["Test Wood Elf"]);
    let id = sc.card(P0, Zone::Battlefield, "Test Grave Wall");
    let mut s = Script::new(sc.build());
    let activate = |s: &mut Script| {
        s.pick(
            "activate",
            |_, o| matches!(o, OptionDesc::ActivateAbility { source, .. } if *source == id),
        )
        .pay();
        settle(s);
    };
    activate(&mut s);
    assert_eq!(pt(&s, id), (0, 2));
    s.cast("Test Wood Elf").pay();
    settle(&mut s);
    assert_eq!(pt(&s, id), (0, 2), "fixed");
    activate(&mut s);
    assert_eq!(pt(&s, id), (0, 3), "the later effect");
}

// CR 107.3a: "Target creature has base power and toughness X/X until end of turn." with X in
// the spell's mana cost.
#[test]
fn base_power_and_toughness_x_paid() {
    let bloom = card(
        "Test Fractal Bloom",
        "X G",
        "Instant",
        "A:SP$ Animate | ValidTgts$ Creature | Power$ X | Toughness$ X | SpellDescription$ Text.\n\
         SVar:X:Count$xPaid",
    );
    let ogre = card("Test Big Ogre", "1", "Creature Ogre", "PT:5/5");
    let mut sc = scenario(&[&bloom, &ogre]);
    sc.cards(P0, Zone::Hand, &["Test Fractal Bloom"]);
    let id = sc.card(P1, Zone::Battlefield, "Test Big Ogre");
    let mut s = Script::new(sc.build());
    s.cast("Test Fractal Bloom").x(3).target_object(id).pay();
    settle(&mut s);
    assert_eq!(pt(&s, id), (3, 3));
    let cat = forge_test_catalog(&[&bloom], &[]);
    let text = card_model::describe::rules_text(cat.get(cat.find("Test Fractal Bloom").unwrap()));
    assert_eq!(
        text,
        ["Target creature has base power and toughness X/X until end of turn."]
    );
}

// A negative amount counted as it resolves is not compiled.
#[test]
fn a_negative_counted_amount_stays_blocked() {
    let odd = card(
        "Test Odd Shape",
        "G",
        "Instant",
        "A:SP$ Animate | ValidTgts$ Creature | Power$ -X | Toughness$ 1 | SpellDescription$ Text.\n\
         SVar:X:Count$Valid Elf.YouCtrl",
    );
    assert!(
        forge_test_blockers(&odd)
            .iter()
            .any(|b| b == "Animate:negative base power or toughness counted as it resolves")
    );
}
