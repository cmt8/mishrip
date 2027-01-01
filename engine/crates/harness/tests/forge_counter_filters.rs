//! D-105 part 1: "with a +1/+1 counter on it" in a filter (Forge `counters_<cmp><n>_<KIND>`).
//! Invented cards in Forge's script format, compiled the way real ones are, then played.
//! Rules text: docs/rules-notes/d105-counter-filters.md.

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

fn wreck() -> String {
    card(
        "Test Wreck",
        "2",
        "Sorcery",
        "A:SP$ DestroyAll | ValidCards$ Creature | SpellDescription$ Text.",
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
        s.pass_all().keep_graveyard_order();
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

fn life(s: &Script, p: PlayerId) -> i32 {
    s.st.players[p.0 as usize].life
}

fn has_trample(s: &Script, id: ObjectId) -> bool {
    chars(&s.st, id).has(card_model::Keyword::Trample)
}

// CR 122.1, 613.1f (2026-11-06): a counter is not a characteristic, but a static ability's
// set can be "creatures you control with +1/+1 counters on them": it gains the keyword as
// the counter arrives and loses it as the counter goes.
#[test]
fn a_static_ability_follows_the_counters_as_they_come_and_go() {
    let banner = card(
        "Test Growth Banner",
        "2",
        "Enchantment",
        "S:Mode$ Continuous | Affected$ Creature.YouCtrl+counters_GE1_P1P1 | AddKeyword$ Trample | Description$ Text.",
    );
    let mut sc = scenario(&[banner, bear(), grow("P1P1"), grow("M1M1")]);
    sc.cards(
        P0,
        Zone::Battlefield,
        &["Test Growth Banner", "Test Grizzly", "Test Grizzly"],
    );
    sc.cards(P0, Zone::Hand, &["Test Grow P1P1", "Test Grow M1M1"]);
    let mut s = Script::new(sc.build());
    let bears = named(&s, "Test Grizzly");
    assert!(!has_trample(&s, bears[0]) && !has_trample(&s, bears[1]));
    s.cast("Test Grow P1P1").target_object(bears[0]).pay();
    settle(&mut s);
    assert!(has_trample(&s, bears[0]), "it has a counter now");
    assert!(!has_trample(&s, bears[1]), "the other has none");
    s.cast("Test Grow M1M1").target_object(bears[0]).pay();
    settle(&mut s);
    assert!(
        !has_trample(&s, bears[0]),
        "a -1/-1 counter annihilated it (CR 122.3)"
    );
}

// CR 122.1: a count of what has a counter, "for each creature you control with a +1/+1
// counter on it". A different kind of counter does not count.
#[test]
fn a_count_of_creatures_with_a_counter_of_one_kind() {
    let census = card(
        "Test Census",
        "1",
        "Sorcery",
        "A:SP$ GainLife | LifeAmount$ X | SpellDescription$ Text.\nSVar:X:Count$Valid Creature.YouCtrl+counters_GE1_P1P1",
    );
    let mut sc = scenario(&[census, bear(), grow("P1P1"), grow("CHARGE")]);
    sc.cards(
        P0,
        Zone::Battlefield,
        &["Test Grizzly", "Test Grizzly", "Test Grizzly"],
    );
    sc.cards(
        P0,
        Zone::Hand,
        &["Test Grow P1P1", "Test Grow CHARGE", "Test Census"],
    );
    let mut s = Script::new(sc.build());
    let bears = named(&s, "Test Grizzly");
    s.cast("Test Grow P1P1").target_object(bears[0]).pay();
    settle(&mut s);
    s.cast("Test Grow CHARGE").target_object(bears[1]).pay();
    settle(&mut s);
    let before = life(&s, P0);
    s.cast("Test Census").pay();
    settle(&mut s);
    assert_eq!(
        life(&s, P0),
        before + 1,
        "only the one with a +1/+1 counter"
    );
}

// CR 122.1, 603.10a, 608.2h: "whenever a creature you control with a +1/+1 counter on it
// dies" looks back: the creature is judged by the counters it had on the battlefield.
#[test]
fn a_death_trigger_judges_the_creature_by_the_counters_it_had() {
    let watcher = card(
        "Test Grave Watcher",
        "2",
        "Creature Spirit",
        "PT:1/1\nT:Mode$ ChangesZone | Origin$ Battlefield | Destination$ Graveyard | ValidCard$ Creature.YouCtrl+counters_GE1_P1P1 | TriggerZones$ Battlefield | Execute$ TrigGain | TriggerDescription$ Text.\nSVar:TrigGain:DB$ GainLife | LifeAmount$ 2",
    );
    let mut sc = scenario(&[watcher, bear(), grow("P1P1"), wreck()]);
    sc.cards(
        P0,
        Zone::Battlefield,
        &["Test Grave Watcher", "Test Grizzly", "Test Grizzly"],
    );
    sc.cards(P0, Zone::Hand, &["Test Grow P1P1", "Test Wreck"]);
    let mut s = Script::new(sc.build());
    let bears = named(&s, "Test Grizzly");
    s.cast("Test Grow P1P1").target_object(bears[0]).pay();
    settle(&mut s);
    let before = life(&s, P0);
    s.cast("Test Wreck").pay();
    settle(&mut s);
    // Two Grizzlies and the Watcher died: only the Grizzly with a counter triggers.
    assert_eq!(
        life(&s, P0),
        before + 2,
        "one trigger, for the one that had a counter"
    );
}

// "N or more": another kind, and the comparison. Three or more charge counters.
#[test]
fn a_filter_on_three_or_more_counters_of_another_kind() {
    let census = card(
        "Test Charge Census",
        "1",
        "Sorcery",
        "A:SP$ GainLife | LifeAmount$ X | SpellDescription$ Text.\nSVar:X:Count$Valid Creature.counters_GE3_CHARGE",
    );
    let mut sc = scenario(&[census, bear(), grow("CHARGE")]);
    sc.cards(P0, Zone::Battlefield, &["Test Grizzly", "Test Grizzly"]);
    sc.cards(
        P0,
        Zone::Hand,
        &[
            "Test Grow CHARGE",
            "Test Grow CHARGE",
            "Test Grow CHARGE",
            "Test Charge Census",
        ],
    );
    let mut s = Script::new(sc.build());
    let bears = named(&s, "Test Grizzly");
    for _ in 0..2 {
        s.cast("Test Grow CHARGE").target_object(bears[0]).pay();
        settle(&mut s);
    }
    let before = life(&s, P0);
    s.cast("Test Charge Census").pay();
    settle(&mut s);
    assert_eq!(life(&s, P0), before, "two charge counters are not three");
    s.cast("Test Grow CHARGE").target_object(bears[0]).pay();
    settle(&mut s);
    assert_eq!(
        chars(&s.st, bears[0])
            .counters
            .iter()
            .map(|(_, n)| *n)
            .sum::<u32>(),
        3
    );
}

// EQ0 / LT / GT / LE: "with no counters of a kind" and the bounds.
#[test]
fn the_bounds_and_no_counters() {
    let c = |name: &str, filter: &str| {
        card(
            name,
            "1",
            "Sorcery",
            &format!(
                "A:SP$ GainLife | LifeAmount$ X | SpellDescription$ Text.\nSVar:X:Count$Valid Creature.{filter}"
            ),
        )
    };
    let none = c("Test None", "counters_EQ0_P1P1");
    let few = c("Test Few", "counters_LE1_P1P1");
    let some = c("Test Some", "counters_GT0_P1P1");
    let lt = c("Test Lt", "counters_LT1_P1P1");
    let mut sc = scenario(&[none, few, some, lt, bear(), grow("P1P1")]);
    sc.cards(P0, Zone::Battlefield, &["Test Grizzly", "Test Grizzly"]);
    sc.cards(
        P0,
        Zone::Hand,
        &[
            "Test Grow P1P1",
            "Test None",
            "Test Few",
            "Test Some",
            "Test Lt",
        ],
    );
    let mut s = Script::new(sc.build());
    let bears = named(&s, "Test Grizzly");
    s.cast("Test Grow P1P1").target_object(bears[0]).pay();
    settle(&mut s);
    for (name, expect) in [
        ("Test None", 1),
        ("Test Few", 2),
        ("Test Some", 1),
        ("Test Lt", 1),
    ] {
        let before = life(&s, P0);
        s.cast(name).pay();
        settle(&mut s);
        assert_eq!(life(&s, P0), before + expect, "{name}");
    }
}

// The text of a compiled card reads like the printed one.
#[test]
fn the_text_of_a_counter_filter() {
    let c = card(
        "Test Words",
        "1",
        "Sorcery",
        "A:SP$ GainLife | LifeAmount$ X | SpellDescription$ Text.\nSVar:X:Count$Valid Creature.YouCtrl+counters_GE1_P1P1",
    );
    let cat = forge_test_catalog(&[&c], &[]);
    let id = cat.find("Test Words").unwrap();
    let text =
        card_model::describe::rules_text_in(cat.get(id), &|k| cat.find(k).map(|t| cat.get(t)))
            .join(" ");
    assert!(
        text.contains("creatures you control with +1/+1 counters on them"),
        "{text}"
    );
}

// Not built: a number that is a variable, and "not exactly".
#[test]
fn shapes_not_built_stay_blocked() {
    for (filter, blocker) in [
        ("counters_GEX_P1P1", "filter:.counters_GEX_PNPN"),
        ("counters_NE1_P1P1", "this comparison"),
    ] {
        let c = card(
            "Test Blocked",
            "2",
            "Sorcery",
            &format!("A:SP$ DestroyAll | ValidCards$ Creature.{filter} | SpellDescription$ Text."),
        );
        let b = forge_test_blockers(&c);
        assert!(b.iter().any(|b| b.contains(blocker)), "{filter}: {b:?}");
    }
    let _ = P1;
}
