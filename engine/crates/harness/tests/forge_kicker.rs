//! CR 400.7d, 601.2, 702.33, 707.10. See docs/rules-notes/d178-kicker.md.
use card_model::{CounterKind, OptionalCostKind::Kicker};
use engine_core::testing::Scenario;
use engine_core::turn::Step;
use engine_core::zones::Zone::*;
use engine_core::{ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, player_view};
use harness::{forge_test_blockers, forge_test_catalog, script::Script};

const P: PlayerId = PlayerId(0);
const Q: PlayerId = PlayerId(1);
const FOX: &str = "Name:Test Long Fox\nManaCost:U\nTypes:Creature Fox\nPT:1/1\nK:Kicker:1 U\n\
    K:etbCounter:P1P1:2:CheckSVar$ Paid:Text.\nSVar:Paid:Count$Kicked.1.0\n\
    T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self+kicked | Execute$ Gain | TriggerDescription$ Text.\n\
    SVar:Gain:DB$ GainLife | LifeAmount$ 3\nOracle:Text.";
const SPELL: &str = "Name:Test Jumping\nManaCost:U\nTypes:Instant\nK:Kicker:1 U\n\
    A:SP$ GainLife | LifeAmount$ More | SubAbility$ Bonus | SpellDescription$ Text.\n\
    SVar:Bonus:DB$ Draw | NumCards$ 1 | Condition$ Kicked | ConditionDescription$ Text.\n\
    SVar:More:Count$Kicked.5.2\nOracle:Text.";
const MIRROR: &str = "Name:Test Extra Jump\nManaCost:0\nTypes:Instant\n\
    A:SP$ CopySpellAbility | ValidTgts$ Instant,Sorcery | TargetType$ Spell | SpellDescription$ Text.\nOracle:Text.";
const RECALL: &str = "Name:Test Recall Fox\nManaCost:0\nTypes:Instant\n\
    A:SP$ ChangeZone | ValidTgts$ Creature | Origin$ Battlefield | Destination$ Hand | SpellDescription$ Text.\nOracle:Text.";

fn scenario(extra: &[&str], n: usize) -> Scenario {
    let mut all = vec![MIRROR, RECALL];
    all.extend_from_slice(extra);
    let mut sc = Scenario::new(GameConfig::commander(2), forge_test_catalog(&all, &[]), 178);
    for p in [P, Q] {
        sc.library(p, "Forest", 15);
    }
    sc.turn(P, Step::PrecombatMain);
    for _ in 0..n {
        sc.card(P, Battlefield, "Island");
    }
    sc
}

fn kick(s: &mut Script, paid: bool) {
    assert_eq!(s.kind(), ChoiceKind::PayOptionalCost(Kicker));
    s.pick("kicker", |_, o| {
        if paid {
            matches!(o, OptionDesc::PayCost { .. })
        } else {
            *o == OptionDesc::Decline
        }
    });
}

#[test]
fn choose_once_and_inherit_both_amount_and_conditional_draw_on_a_spell_copy() {
    for (mana, paid) in [(1, false), (3, false), (3, true)] {
        let mut sc = scenario(&[SPELL], mana);
        sc.cards(P, Hand, &["Test Jumping", "Test Extra Jump"]);
        let mut s = Script::new(sc.build());
        s.cast("Test Jumping");
        if mana > 1 {
            kick(&mut s, paid);
        }
        s.pay();
        let view = player_view(&s.st, Q);
        assert_eq!(harness::text::board(&view).contains(" kicked"), paid);
        let spell = &view.stack[0];
        assert_eq!(spell.optional, paid.then_some(Kicker));
        assert_eq!(
            s.count(|e| matches!(e, Event::Tapped { .. })),
            if paid { 3 } else { 1 }
        );
        s.cast("Test Extra Jump")
            .target("Test Jumping")
            .pay()
            .pass_all();
        assert_eq!(s.st.stack.len(), 2);
        assert!(
            s.st.stack
                .iter()
                .all(|so| so.optional == paid.then_some(Kicker))
        );
        s.pass_all().pass_all();
        assert_eq!(s.st.player(P).life, if paid { 50 } else { 44 });
        assert_eq!(s.st.zones.hands[0].len(), if paid { 2 } else { 0 });
    }
}

#[test]
fn enters_kicked_then_leaves_before_its_trigger_resolves_and_is_recast() {
    let mut sc = scenario(&[FOX], 4);
    let card = sc.card(P, Hand, "Test Long Fox");
    sc.card(P, Hand, "Test Recall Fox");
    let mut s = Script::new(sc.build());
    let text = card_model::describe::rules_text(s.st.card_def(card)).join(" ");
    assert!(
        text.contains("Kicker {1}{U}") && text.contains("if it was kicked"),
        "{text}"
    );
    s.cast("Test Long Fox");
    kick(&mut s, true);
    s.pay().pass_all();
    let fox = s.find(P, Battlefield, "Test Long Fox").unwrap();
    assert_eq!(s.st.object(fox).counters_of(CounterKind::PlusOne), 2);
    assert_eq!(s.st.stack.len(), 1);
    let saved = harness::load_json(&harness::save_json(&s.st)).unwrap();
    assert_eq!(s.st.state_hash(), saved.state_hash());
    let mut s = Script::new(saved);
    s.cast("Test Recall Fox")
        .target_object(fox)
        .pay()
        .pass_all()
        .pass_all();
    assert_eq!(s.st.player(P).life, 43);
    s.cast("Test Long Fox").pay().pass_all();
    let again = s.find(P, Battlefield, "Test Long Fox").unwrap();
    assert_ne!(fox, again);
    assert!(s.st.object(again).kicked_with.is_none());
    assert_eq!(s.st.object(again).counters_of(CounterKind::PlusOne), 0);
    assert!(s.st.stack.is_empty());
}

#[test]
fn a_copy_of_the_permanent_spell_was_kicked_too() {
    let spell_copy = MIRROR.replace("Instant,Sorcery", "Creature.YouCtrl");
    let lens = spell_copy
        .replace("Test Extra Jump", "Test Lens Jump")
        .replace(
            "Oracle:Text.",
            "Oracle:Copy target creature spell you control.",
        );
    let mut sc = scenario(&[FOX, &lens], 3);
    sc.cards(P, Hand, &["Test Long Fox", "Test Lens Jump"]);
    let mut s = Script::new(sc.build());
    s.cast("Test Long Fox");
    kick(&mut s, true);
    s.pay()
        .cast("Test Lens Jump")
        .target("Test Long Fox")
        .pay()
        .pass_all();
    assert_eq!(s.st.stack.len(), 2);
    s.pass_all().pass_all().pass_all().pass_all();
    let foxes: Vec<_> =
        s.st.zones
            .battlefield
            .iter()
            .copied()
            .filter(|&id| s.name(id) == "Test Long Fox")
            .collect();
    assert_eq!(foxes.len(), 2);
    assert_eq!(
        foxes.iter().filter(|&&id| s.st.object(id).is_token).count(),
        1
    );
    for fox in foxes {
        assert_eq!(s.st.object(fox).counters_of(CounterKind::PlusOne), 2);
    }
    assert_eq!(s.st.player(P).life, 46);
}

#[test]
fn a_permanent_put_directly_onto_the_battlefield_was_not_kicked() {
    let put = "Name:Test Sneak Fox\nManaCost:0\nTypes:Instant\n\
        A:SP$ ChangeZone | ValidTgts$ Creature.YouOwn | Origin$ Graveyard | Destination$ Battlefield | SpellDescription$ Text.\nOracle:Text.";
    let mut sc = scenario(&[FOX, put], 0);
    sc.card(P, Graveyard, "Test Long Fox");
    sc.card(P, Hand, "Test Sneak Fox");
    let mut s = Script::new(sc.build());
    s.cast("Test Sneak Fox")
        .target("Test Long Fox")
        .pay()
        .pass_all();
    let fox = s.find(P, Battlefield, "Test Long Fox").unwrap();
    assert_eq!(s.st.object(fox).counters_of(CounterKind::PlusOne), 0);
    assert!(s.st.stack.is_empty());
}

#[test]
fn guard_unsupported_counts_unlinked_costs_and_kicked_only_targets() {
    for bad in [
        FOX.replace("Kicker:1 U", "Kicker:1 U:R"),
        FOX.replace("Kicker:1 U", "Kicker:1 U\nK:Kicker:R"),
        FOX.replace("Kicker:1 U", "Multikicker:1 U:R"),
        FOX.replace("Kicker:1 U", "Kicker:X"),
        FOX.replace("+kicked", "+kicked 2"),
        FOX.replace("K:Kicker:1 U\n", ""),
        SPELL.replace("Count$Kicked.5.2", "Count$Kicked.5.Y"),
        SPELL.replace(
            "DB$ Draw | NumCards$ 1",
            "DB$ Destroy | ValidTgts$ Creature",
        ),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

// CR 707.2. The permanent carries its own history, not in its copiable values.
#[test]
fn a_copy_made_on_the_battlefield_does_not_inherit_kicker() {
    let clone = "Name:Test Long Fox Clone\nManaCost:0\nTypes:Instant\n\
        A:SP$ CopyPermanent | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
    let mut sc = scenario(&[FOX, clone], 3);
    sc.cards(P, Hand, &["Test Long Fox", "Test Long Fox Clone"]);
    let mut s = Script::new(sc.build());
    s.cast("Test Long Fox");
    kick(&mut s, true);
    s.pay().pass_all().pass_all();
    s.cast("Test Long Fox Clone")
        .target("Test Long Fox")
        .pay()
        .pass_all();
    assert!(s.st.stack.is_empty());
    let copy =
        s.st.zones
            .battlefield
            .iter()
            .copied()
            .find(|&id| s.st.object(id).is_token)
            .unwrap();
    assert!(s.st.object(copy).kicked_with.is_none());
    assert_eq!(s.st.object(copy).counters_of(CounterKind::PlusOne), 0);
    assert_eq!(s.st.player(P).life, 43);
}

#[test]
fn sacrifice_for_kicker_and_a_distinct_unkicked_entry_test() {
    let fox = FOX
        .replace("Kicker:1 U", "Kicker:Sac<1/Land>")
        .replace("Count$Kicked.1.0", "Count$Kicked.0.1")
        .replace("Card.Self+kicked", "Card.Self+!kicked");
    for paid in [true, false] {
        let mut sc = scenario(&[&fox], 1);
        sc.card(P, Hand, "Test Long Fox");
        let mut s = Script::new(sc.build());
        s.cast("Test Long Fox");
        kick(&mut s, paid);
        s.pay();
        if paid {
            assert_eq!(s.kind(), ChoiceKind::Sacrifice);
            s.respond(engine_core::Response::Pick(vec![0]));
        }
        s.pass_all();
        let id = s.find(P, Battlefield, "Test Long Fox").unwrap();
        assert_eq!(
            s.st.object(id).counters_of(CounterKind::PlusOne),
            if paid { 0 } else { 2 }
        );
        assert_eq!(s.st.stack.len(), usize::from(!paid));
        assert_eq!(s.find(P, Graveyard, "Island").is_some(), paid);
    }
}
