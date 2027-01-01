//! D-107 part 2: "double the number of +1/+1 counters on it" / "of each kind of counter"
//! (Forge `MultiplyCounter`, CR 701.10e). Invented cards in Forge's script format, compiled
//! the way real ones are, then played. Rules text: docs/rules-notes/d105-double.md.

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

fn grow(kind: &str) -> String {
    card(
        &format!("Test Grow {kind}"),
        "G",
        "Instant",
        &format!(
            "A:SP$ PutCounter | ValidTgts$ Creature | CounterType$ {kind} | CounterNum$ 1 | SpellDescription$ Text."
        ),
    )
}

fn double_plus() -> String {
    card(
        "Test Double Plus",
        "G",
        "Instant",
        "A:SP$ MultiplyCounter | ValidTgts$ Creature | CounterType$ P1P1 | SpellDescription$ Text.",
    )
}

fn double_each_kind() -> String {
    card(
        "Test Double Each Kind",
        "G",
        "Instant",
        "A:SP$ MultiplyCounter | ValidTgts$ Creature | Multiplier$ 2 | SpellDescription$ Text.",
    )
}

fn double_yours() -> String {
    card(
        "Test Double Mine",
        "G",
        "Instant",
        "A:SP$ MultiplyCounter | Defined$ Valid Creature.YouCtrl | CounterType$ P1P1 | SpellDescription$ Text.",
    )
}

fn double_mine_player() -> String {
    card(
        "Test Double Own",
        "G",
        "Instant",
        "A:SP$ MultiplyCounter | Defined$ You | Multiplier$ 2 | SpellDescription$ Text.",
    )
}

fn venom() -> String {
    card(
        "Test Venom",
        "G",
        "Sorcery",
        "A:SP$ Poison | Defined$ You | Num$ 2 | SpellDescription$ Text.",
    )
}

/// "If one or more counters would be put on a permanent you control, twice that many are put
/// on it instead."
fn season() -> String {
    card(
        "Test Counter Season",
        "2 G",
        "Enchantment",
        "R:Event$ AddCounter | ActiveZones$ Battlefield | ValidCard$ Permanent.YouCtrl+inZoneBattlefield | EffectOnly$ True | ReplaceWith$ Repl | Description$ Text.\n\
         SVar:Repl:DB$ ReplaceCounter | ChooseCounter$ True | Amount$ X\n\
         SVar:X:ReplaceCount$CounterNum/Twice",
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
        // A choice among several replacement effects: any order.
        while s.kind() == engine_core::ChoiceKind::ChooseReplacement {
            s.respond(engine_core::Response::Pick(vec![0]));
        }
        if s.st.stack.is_empty() {
            return;
        }
    }
    panic!("the stack did not empty");
}

fn named(s: &Script, name: &str) -> Vec<ObjectId> {
    s.st.zones
        .battlefield
        .iter()
        .copied()
        .filter(|&id| chars(&s.st, id).name == name)
        .collect()
}

fn n(s: &Script, id: ObjectId, kind: card_model::CounterKind) -> u32 {
    s.st.object(id).counters_of(kind)
}

fn charge() -> card_model::CounterKind {
    card_model::CounterKind::Named(card_model::CounterName::new("charge").unwrap())
}

fn cast_on(s: &mut Script, spell: &str, id: ObjectId) {
    s.cast(spell).target_object(id).pay();
    settle(s);
}

// CR 701.10e (2026-11-06): to double the number of a kind of counters, give it as many more
// as it already has: 3 become 6.
#[test]
fn doubling_gives_as_many_more() {
    let mut sc = scenario(&[bear(), grow("P1P1"), double_plus()]);
    sc.cards(P0, Zone::Battlefield, &["Test Grizzly"]);
    sc.cards(
        P0,
        Zone::Hand,
        &[
            "Test Grow P1P1",
            "Test Grow P1P1",
            "Test Grow P1P1",
            "Test Double Plus",
        ],
    );
    let mut s = Script::new(sc.build());
    let id = named(&s, "Test Grizzly")[0];
    for _ in 0..3 {
        cast_on(&mut s, "Test Grow P1P1", id);
    }
    assert_eq!(n(&s, id, card_model::CounterKind::PlusOne), 3);
    cast_on(&mut s, "Test Double Plus", id);
    assert_eq!(n(&s, id, card_model::CounterKind::PlusOne), 6);
    assert_eq!(chars(&s.st, id).power, Some(8));
}

// CR 701.10e, 614.1a: doubling is putting counters, so a counter doubler applies to the
// counters put: 3 + (3 doubled to 6) = 9.
#[test]
fn a_counter_doubler_doubles_the_counters_doubling_puts() {
    let mut sc = scenario(&[bear(), grow("P1P1"), double_plus(), season()]);
    sc.cards(P0, Zone::Battlefield, &["Test Grizzly"]);
    sc.cards(P0, Zone::Hand, &["Test Grow P1P1", "Test Double Plus"]);
    let mut s = Script::new(sc.build());
    let id = named(&s, "Test Grizzly")[0];
    cast_on(&mut s, "Test Grow P1P1", id);
    assert_eq!(n(&s, id, card_model::CounterKind::PlusOne), 1);
    // Now the doubler: the next put is twice as many.
    let mut sc = scenario(&[bear(), grow("P1P1"), double_plus(), season()]);
    sc.cards(
        P0,
        Zone::Battlefield,
        &["Test Grizzly", "Test Counter Season"],
    );
    sc.cards(P0, Zone::Hand, &["Test Grow P1P1", "Test Double Plus"]);
    let mut s = Script::new(sc.build());
    let id = named(&s, "Test Grizzly")[0];
    cast_on(&mut s, "Test Grow P1P1", id);
    assert_eq!(n(&s, id, card_model::CounterKind::PlusOne), 2, "twice one");
    cast_on(&mut s, "Test Double Plus", id);
    assert_eq!(
        n(&s, id, card_model::CounterKind::PlusOne),
        6,
        "2 + (2 doubled by the doubler: 4)"
    );
}

// "Double the number of each kind of counter": every kind, each by its own number.
#[test]
fn each_kind_of_counter_is_doubled() {
    let mut sc = scenario(&[bear(), grow("P1P1"), grow("CHARGE"), double_each_kind()]);
    sc.cards(P0, Zone::Battlefield, &["Test Grizzly"]);
    sc.cards(
        P0,
        Zone::Hand,
        &[
            "Test Grow P1P1",
            "Test Grow CHARGE",
            "Test Grow CHARGE",
            "Test Double Each Kind",
        ],
    );
    let mut s = Script::new(sc.build());
    let id = named(&s, "Test Grizzly")[0];
    cast_on(&mut s, "Test Grow P1P1", id);
    cast_on(&mut s, "Test Grow CHARGE", id);
    cast_on(&mut s, "Test Grow CHARGE", id);
    cast_on(&mut s, "Test Double Each Kind", id);
    assert_eq!(n(&s, id, card_model::CounterKind::PlusOne), 2);
    assert_eq!(n(&s, id, charge()), 4);
}

// A named kind doubles only that kind.
#[test]
fn a_named_kind_leaves_the_others() {
    let mut sc = scenario(&[bear(), grow("P1P1"), grow("CHARGE"), double_plus()]);
    sc.cards(P0, Zone::Battlefield, &["Test Grizzly"]);
    sc.cards(
        P0,
        Zone::Hand,
        &["Test Grow P1P1", "Test Grow CHARGE", "Test Double Plus"],
    );
    let mut s = Script::new(sc.build());
    let id = named(&s, "Test Grizzly")[0];
    cast_on(&mut s, "Test Grow P1P1", id);
    cast_on(&mut s, "Test Grow CHARGE", id);
    cast_on(&mut s, "Test Double Plus", id);
    assert_eq!(n(&s, id, card_model::CounterKind::PlusOne), 2);
    assert_eq!(n(&s, id, charge()), 1);
}

// "Double the number of +1/+1 counters on each creature you control": the opponent's are not.
#[test]
fn each_creature_you_control() {
    let mut sc = scenario(&[bear(), grow("P1P1"), double_yours()]);
    sc.cards(P0, Zone::Battlefield, &["Test Grizzly", "Test Grizzly"]);
    let theirs = sc.card(P1, Zone::Battlefield, "Test Grizzly");
    sc.cards(
        P0,
        Zone::Hand,
        &[
            "Test Grow P1P1",
            "Test Grow P1P1",
            "Test Grow P1P1",
            "Test Grow P1P1",
            "Test Double Mine",
        ],
    );
    let mut s = Script::new(sc.build());
    let mine: Vec<ObjectId> = named(&s, "Test Grizzly")
        .into_iter()
        .filter(|&id| chars(&s.st, id).controller == P0)
        .collect();
    cast_on(&mut s, "Test Grow P1P1", mine[0]);
    cast_on(&mut s, "Test Grow P1P1", mine[0]);
    cast_on(&mut s, "Test Grow P1P1", theirs);
    cast_on(&mut s, "Test Grow P1P1", mine[1]);
    s.cast("Test Double Mine").pay();
    settle(&mut s);
    assert_eq!(n(&s, mine[0], card_model::CounterKind::PlusOne), 4);
    assert_eq!(n(&s, mine[1], card_model::CounterKind::PlusOne), 2);
    assert_eq!(n(&s, theirs, card_model::CounterKind::PlusOne), 1);
}

// CR 701.10e, 122.1: on a player — poison, energy, experience (D-096).
#[test]
fn the_counters_you_have() {
    let mut sc = scenario(&[venom(), double_mine_player()]);
    sc.cards(P0, Zone::Hand, &["Test Venom", "Test Double Own"]);
    let mut s = Script::new(sc.build());
    s.cast("Test Venom").pay();
    settle(&mut s);
    assert_eq!(
        s.st.player(P0).counters_of(card_model::CounterKind::POISON),
        2
    );
    s.cast("Test Double Own").pay();
    settle(&mut s);
    assert_eq!(
        s.st.player(P0).counters_of(card_model::CounterKind::POISON),
        4
    );
}

// The text.
#[test]
fn the_text_of_doubling_counters() {
    for (c, expect) in [
        (double_plus(), "double the number of +1/+1 counters on"),
        (
            double_each_kind(),
            "double the number of each kind of counter on",
        ),
        (
            double_mine_player(),
            "double the number of each kind of counter you have",
        ),
    ] {
        let cat = forge_test_catalog(&[&c], &[]);
        let name = c
            .lines()
            .next()
            .unwrap()
            .trim_start_matches("Name:")
            .to_string();
        let id = cat.find(&name).unwrap();
        let text =
            card_model::describe::rules_text_in(cat.get(id), &|k| cat.find(k).map(|t| cat.get(t)))
                .join(" ")
                .to_lowercase();
        assert!(text.contains(expect), "{text}");
    }
}

// Not built: a multiplier other than 2.
#[test]
fn another_multiplier_stays_blocked() {
    let c = card(
        "Test Triple",
        "G",
        "Instant",
        "A:SP$ MultiplyCounter | ValidTgts$ Creature | Multiplier$ 3 | SpellDescription$ Text.",
    );
    let b = forge_test_blockers(&c);
    assert!(
        b.iter().any(|b| b.contains("MultiplyCounter:Multiplier")),
        "{b:?}"
    );
}

// D-257. Each fixed slot gets its own copy of the instruction.
#[test]
fn double_each_of_two_chosen_creatures() {
    use card_model::CounterKind::PlusOne;
    let spell = double_plus().replace(
        "ValidTgts$ Creature",
        "ValidTgts$ Creature | TargetMin$ 0 | TargetMax$ 2",
    );
    let mut sc = scenario(&[bear(), spell]);
    let a = sc.card(P0, Zone::Battlefield, "Test Grizzly");
    let b = sc.card(P1, Zone::Battlefield, "Test Grizzly");
    sc.counters(a, PlusOne, 1);
    sc.counters(b, PlusOne, 3);
    sc.card(P0, Zone::Hand, "Test Double Plus");
    let mut s = Script::new(sc.build());
    s.cast("Test Double Plus")
        .target_object(a)
        .target_object(b)
        .pay();
    settle(&mut s);
    assert_eq!((n(&s, a, PlusOne), n(&s, b, PlusOne)), (2, 6));
}

#[test]
fn unknown_target_count_stays_blocked() {
    let spell = double_plus().replace(
        "ValidTgts$ Creature",
        "ValidTgts$ Creature | TargetMin$ 0 | TargetMax$ MaxTargets",
    );
    let b = forge_test_blockers(&spell);
    assert!(b.iter().any(|b| b == "param:target.TargetMin"), "{b:?}");
}
