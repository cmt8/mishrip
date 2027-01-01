//! D-246. See docs/rules-notes/d246-offspring.md.
use card_model::{Keyword, OptionalCostKind::Offspring};
use engine_core::layers::chars;
use engine_core::testing::Scenario;
use engine_core::turn::Step;
use engine_core::zones::Zone::*;
use engine_core::{ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, player_view};
use harness::{forge_test_blockers, forge_test_catalog, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const BIRD: &str = "Name:Test Reef Bird\nManaCost:U\nTypes:Creature Bird\nPT:3/4\nK:Flying\nK:Offspring:1 U\nOracle:Text.";
const RECALL: &str = "Name:Test Call Home\nManaCost:0\nTypes:Instant\n\
    A:SP$ ChangeZone | ValidTgts$ Creature | Origin$ Battlefield | Destination$ Hand | SpellDescription$ Text.\nOracle:Text.";
const MIRROR: &str = "Name:Test Reflect Nest\nManaCost:0\nTypes:Instant\n\
    A:SP$ CopySpellAbility | ValidTgts$ Creature.YouCtrl | TargetType$ Spell | SpellDescription$ Text.\nOracle:Copy target creature spell you control.";

fn scene(mana: usize) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[BIRD, RECALL, MIRROR], &[]),
        246,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 12);
    }
    for _ in 0..mana {
        sc.card(A, Battlefield, "Island");
    }
    sc.cards(
        A,
        Hand,
        &["Test Reef Bird", "Test Call Home", "Test Reflect Nest"],
    );
    sc
}

fn cast(s: &mut Script, pay: Option<bool>) {
    s.cast("Test Reef Bird");
    if let Some(pay) = pay {
        assert_eq!(s.kind(), ChoiceKind::PayOptionalCost(Offspring));
        s.pick("offspring", |_, o| {
            if pay {
                matches!(o, OptionDesc::PayCost { .. })
            } else {
                *o == OptionDesc::Decline
            }
        });
    }
    s.pay();
    let view = player_view(&s.st, B);
    assert_eq!(
        view.stack[0].optional,
        pay.filter(|&v| v).map(|_| Offspring)
    );
    assert_eq!(
        harness::text::board(&view).contains("with offspring"),
        pay == Some(true)
    );
}

fn birds(s: &Script) -> Vec<ObjectId> {
    s.st.zones
        .battlefield
        .iter()
        .copied()
        .filter(|&id| s.name(id) == "Test Reef Bird")
        .collect()
}

#[test]
fn optional_price_must_be_affordable_and_declining_leaves_only_the_parent() {
    for (mana, pay) in [(1, None), (3, Some(false)), (3, Some(true))] {
        let mut s = Script::new(scene(mana).build());
        cast(&mut s, pay);
        let paid = pay == Some(true);
        assert_eq!(
            s.count(|e| matches!(e, Event::Tapped { .. })),
            if paid { 3 } else { 1 }
        );
        s.pass_all();
        let parent = birds(&s)[0];
        let text = card_model::describe::rules_text(s.st.card_def(parent)).join(" ");
        assert!(
            text.contains("Offspring {1}{U}")
                && text.contains("if its offspring cost was paid")
                && text.contains("1/1"),
            "{text}"
        );
        assert_eq!(s.st.object(parent).offspring_with.is_some(), paid);
        assert_eq!(s.st.stack.len(), usize::from(paid));
        if paid {
            s.pass_all();
        }
        assert_eq!(birds(&s).len(), 1 + usize::from(paid));
        assert!(s.st.stack.is_empty());
    }
}

#[test]
fn departing_parent_still_produces_the_flying_one_one_and_recasting_resets_the_payment() {
    let mut s = Script::new(scene(4).build());
    cast(&mut s, Some(true));
    s.pass_all();
    let parent = birds(&s)[0];
    s.cast("Test Call Home")
        .target_object(parent)
        .pay()
        .pass_all();
    let saved = harness::load_json(&harness::save_json(&s.st)).unwrap();
    assert_eq!(saved.state_hash(), s.st.state_hash());
    let mut s = Script::new(saved);
    s.pass_all();
    let young = birds(&s)[0];
    assert!(s.st.object(young).is_token);
    assert!(s.st.object(young).offspring_with.is_none());
    let c = chars(&s.st, young);
    assert_eq!((c.power, c.toughness), (Some(1), Some(1)));
    assert!(c.has(Keyword::Flying));
    cast(&mut s, None);
    s.pass_all();
    assert_eq!(birds(&s).len(), 2);
    assert!(s.st.stack.is_empty());
}

#[test]
fn the_spell_copy_inherits_the_payment_but_neither_young_token_does() {
    let mut s = Script::new(scene(3).build());
    cast(&mut s, Some(true));
    s.cast("Test Reflect Nest")
        .target("Test Reef Bird")
        .pay()
        .pass_all();
    assert_eq!(s.st.stack.len(), 2);
    assert!(s.st.stack.iter().all(|so| so.optional == Some(Offspring)));
    s.pass_all().pass_all().pass_all().pass_all();
    let ids = birds(&s);
    assert_eq!(ids.len(), 4);
    assert_eq!(
        ids.iter().filter(|&&id| s.st.object(id).is_token).count(),
        3
    );
    for (i, &id) in ids.iter().enumerate() {
        let c = chars(&s.st, id);
        let parent = i % 2 == 0;
        assert_eq!(
            (c.power, c.toughness),
            if parent {
                (Some(3), Some(4))
            } else {
                (Some(1), Some(1))
            }
        );
        assert_eq!(s.st.object(id).offspring_with.is_some(), parent);
    }
    assert!(s.st.stack.is_empty());
}

#[test]
fn reject_unlinked_multiple_or_unpriced_instances() {
    for bad in [
        BIRD.replace("Offspring:1 U", "Offspring:X"),
        BIRD.replace("Offspring:1 U", "Offspring:1 U:2"),
        BIRD.replace("Offspring:1 U", "Offspring:1 U\nK:Offspring:2"),
        BIRD.replace("Offspring:1 U", "Offspring:1 U\nK:Kicker:2"),
        BIRD.replace("Creature Bird\nPT:3/4\nK:Flying", "Instant"),
        BIRD.replace("Creature Bird\nPT:3/4\nK:Flying", "Land"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
