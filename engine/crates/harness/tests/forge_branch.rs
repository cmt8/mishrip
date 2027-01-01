//! D-107 part 4: Forge's `Branch` — one condition counted once, one of two sub-abilities.
//! Invented cards in Forge's script format, compiled the way real ones are, then played.
//! Rules text: docs/rules-notes/d107-branch.md.

use engine_core::layers::chars;
use engine_core::testing::Scenario;
use engine_core::turn::Step;
use engine_core::zones::Zone;
use engine_core::{GameConfig, PlayerId};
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

/// "If you control three or more creatures, you gain 10 life. Otherwise, you gain 1 life."
fn fork() -> String {
    card(
        "Test Fork",
        "G",
        "Instant",
        "A:SP$ Branch | BranchConditionSVar$ X | BranchConditionSVarCompare$ GE3 | TrueSubAbility$ Big | FalseSubAbility$ Small | SpellDescription$ Text.\n\
         SVar:Big:DB$ GainLife | LifeAmount$ 10\n\
         SVar:Small:DB$ GainLife | LifeAmount$ 1\n\
         SVar:X:Count$Valid Creature.YouCtrl",
    )
}

/// "If you control a creature, destroy all creatures you control. Otherwise, you gain 5
/// life." The count is made once: the life is not gained after the destruction.
fn purge() -> String {
    card(
        "Test Purge",
        "G",
        "Instant",
        "A:SP$ Branch | BranchConditionSVar$ X | TrueSubAbility$ Wipe | FalseSubAbility$ Heal | SpellDescription$ Text.\n\
         SVar:Wipe:DB$ DestroyAll | ValidCards$ Creature.YouCtrl\n\
         SVar:Heal:DB$ GainLife | LifeAmount$ 5\n\
         SVar:X:Count$Valid Creature.YouCtrl",
    )
}

/// A chain in a half, and the Branch's own sub-ability after either half.
fn chained() -> String {
    card(
        "Test Chain",
        "G",
        "Instant",
        "A:SP$ Branch | BranchConditionSVar$ X | BranchConditionSVarCompare$ GE2 | TrueSubAbility$ A | FalseSubAbility$ B | SubAbility$ Always | SpellDescription$ Text.\n\
         SVar:A:DB$ GainLife | LifeAmount$ 2 | SubAbility$ A2\n\
         SVar:A2:DB$ GainLife | LifeAmount$ 3\n\
         SVar:B:DB$ GainLife | LifeAmount$ 7\n\
         SVar:Always:DB$ GainLife | LifeAmount$ 100\n\
         SVar:X:Count$Valid Creature.YouCtrl",
    )
}

/// Only a true half.
fn only_true() -> String {
    card(
        "Test Lonely",
        "G",
        "Instant",
        "A:SP$ Branch | BranchConditionSVar$ X | BranchConditionSVarCompare$ GE2 | TrueSubAbility$ A | SpellDescription$ Text.\n\
         SVar:A:DB$ GainLife | LifeAmount$ 4\n\
         SVar:X:Count$Valid Creature.YouCtrl",
    )
}

fn scenario(cards: &[String]) -> Scenario {
    let all: Vec<&str> = cards.iter().map(String::as_str).collect();
    let mut sc = Scenario::new(GameConfig::commander(2), forge_test_catalog(&all, &[]), 31);
    for p in [P0, P1] {
        sc.library(p, "Forest", 20);
    }
    sc.turn(P0, Step::PrecombatMain);
    sc.cards(P0, Zone::Battlefield, &["Forest"; 6]);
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

fn life(s: &Script) -> i32 {
    s.st.players[0].life
}

fn gain(creatures: usize, spell: &str, cards: &[String]) -> i32 {
    let mut sc = scenario(cards);
    for _ in 0..creatures {
        sc.card(P0, Zone::Battlefield, "Test Grizzly");
    }
    sc.card(P0, Zone::Hand, spell);
    let mut s = Script::new(sc.build());
    let before = life(&s);
    s.cast(spell).pay();
    settle(&mut s);
    life(&s) - before
}

// CR 608.2c (2026-11-06): "follow its instructions in the order written": "if X, A.
// Otherwise, B" does exactly one of them, by the one condition.
#[test]
fn one_half_happens() {
    let cards = [fork(), bear()];
    assert_eq!(
        gain(3, "Test Fork", &cards),
        10,
        "three creatures: only the big gain"
    );
    assert_eq!(gain(4, "Test Fork", &cards), 10);
    assert_eq!(gain(2, "Test Fork", &cards), 1, "two: only the small one");
    assert_eq!(gain(0, "Test Fork", &cards), 1);
}

// The condition is counted once, as the instruction is reached: what the first half does to
// the count doesn't bring the second half about (two opposite conditions would).
#[test]
fn the_condition_is_counted_once() {
    let mut sc = scenario(&[purge(), bear()]);
    sc.cards(P0, Zone::Battlefield, &["Test Grizzly", "Test Grizzly"]);
    sc.card(P0, Zone::Hand, "Test Purge");
    let mut s = Script::new(sc.build());
    let before = life(&s);
    s.cast("Test Purge").pay();
    settle(&mut s);
    assert!(
        !s.st
            .zones
            .battlefield
            .iter()
            .any(|&id| chars(&s.st, id).name == "Test Grizzly"),
        "destroyed"
    );
    assert_eq!(
        life(&s),
        before,
        "and no life: the other half did not happen"
    );
    // With none, the other half.
    assert_eq!(gain(0, "Test Purge", &[purge(), bear()]), 5);
}

// A half is a whole chain; the Branch's own sub-ability follows whichever half happened.
#[test]
fn a_half_is_a_chain_and_the_branch_has_its_own_sub_ability() {
    let cards = [chained(), bear()];
    assert_eq!(gain(2, "Test Chain", &cards), 2 + 3 + 100);
    assert_eq!(gain(1, "Test Chain", &cards), 7 + 100);
}

/// Only a false half: "if you control fewer than two creatures, you gain 6 life".
fn only_false() -> String {
    card(
        "Test Forlorn",
        "G",
        "Instant",
        "A:SP$ Branch | BranchConditionSVar$ X | BranchConditionSVarCompare$ GE2 | FalseSubAbility$ B | SpellDescription$ Text.\n\
         SVar:B:DB$ GainLife | LifeAmount$ 6\n\
         SVar:X:Count$Valid Creature.YouCtrl",
    )
}

// A missing half is nothing: the Branch is "if [condition], [the other half]" (with only a
// false half, the opposite condition), counted once as for any "if".
#[test]
fn a_missing_half_does_nothing() {
    let cards = [only_true(), bear()];
    assert_eq!(gain(2, "Test Lonely", &cards), 4);
    assert_eq!(gain(1, "Test Lonely", &cards), 0);
    let cards = [only_false(), bear()];
    assert_eq!(gain(2, "Test Forlorn", &cards), 0);
    assert_eq!(gain(1, "Test Forlorn", &cards), 6);
    assert_eq!(gain(0, "Test Forlorn", &cards), 6);
    // No dangling "Otherwise" in the text.
    for (c, name) in [(only_true(), "Test Lonely"), (only_false(), "Test Forlorn")] {
        let cat = forge_test_catalog(&[&c], &[]);
        let id = cat.find(name).unwrap();
        let text =
            card_model::describe::rules_text_in(cat.get(id), &|k| cat.find(k).map(|t| cat.get(t)))
                .join(" ");
        assert!(!text.contains("Otherwise"), "{text}");
        assert!(text.contains("you gain"), "{text}");
    }
}

// A Branch with no half at all, or whose only (false) half could never happen, is not
// compiled.
#[test]
fn a_branch_without_a_half_that_can_happen_stays_blocked() {
    let none = card(
        "Test Empty Fork",
        "G",
        "Instant",
        "A:SP$ Branch | BranchConditionSVar$ X | SpellDescription$ Text.\nSVar:X:Count$Valid Creature.YouCtrl",
    );
    assert!(
        forge_test_blockers(&none)
            .iter()
            .any(|b| b == "Branch:no half")
    );
    let never = card(
        "Test Never Fork",
        "G",
        "Instant",
        "A:SP$ Branch | BranchConditionSVar$ X | BranchConditionSVarCompare$ GE0 | FalseSubAbility$ B | SpellDescription$ Text.\n\
         SVar:B:DB$ GainLife | LifeAmount$ 6\nSVar:X:Count$Valid Creature.YouCtrl",
    );
    assert!(
        forge_test_blockers(&never)
            .iter()
            .any(|b| b == "Branch:a half that never happens")
    );
}

// The text.
#[test]
fn the_text_of_a_branch() {
    let c = fork();
    let cat = forge_test_catalog(&[&c], &[]);
    let id = cat.find("Test Fork").unwrap();
    let text =
        card_model::describe::rules_text_in(cat.get(id), &|k| cat.find(k).map(|t| cat.get(t)))
            .join(" ");
    assert!(text.contains("Otherwise, you gain 1 life"), "{text}");
    assert!(text.contains("you gain 10 life"), "{text}");
}

// Not built: a Branch with a target of its own, or halves that target.
#[test]
fn a_branch_with_a_target_stays_blocked() {
    let c = card(
        "Test Targeted Fork",
        "G",
        "Instant",
        "A:SP$ Branch | ValidTgts$ Creature | BranchConditionSVar$ X | TrueSubAbility$ A | FalseSubAbility$ B | SpellDescription$ Text.\n\
         SVar:A:DB$ GainLife | LifeAmount$ 1\nSVar:B:DB$ GainLife | LifeAmount$ 2\nSVar:X:Count$Valid Creature.YouCtrl",
    );
    let b = forge_test_blockers(&c);
    assert!(b.iter().any(|b| b.contains("Branch:ValidTgts")), "{b:?}");
}
