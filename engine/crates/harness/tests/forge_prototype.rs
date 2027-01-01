//! D-1457. Prototyped spells use different characteristics, even on copies.
use card_model::{Color, CounterKind, Keyword, Layout, color_identity, describe::rules_text};
use engine_core::{
    GameConfig, ObjectId, OptionDesc, PlayerId, layers::chars, testing::Scenario, turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Inset Bird";
const BIRD: &str = "Name:Test Inset Bird\nManaCost:6\nTypes:Artifact Creature Bird\nPT:5/6\nK:Prototype:1 U:2:3\nK:Flying\nOracle:Prototype {1}{U} — 2/3\\nFlying";
const DOUBLE: &str = "Name:Test Inset Replica\nManaCost:0\nTypes:Instant\nA:SP$ CopyPermanent | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const TWIN: &str = "Name:Test Inset Echo\nManaCost:0\nTypes:Instant\nA:SP$ CopySpellAbility | ValidTgts$ Creature.YouCtrl | TargetType$ Spell | SpellDescription$ Text.\nOracle:Copy target creature spell you control.";
const KILL: &str = "Name:Test Inset Break\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const RETURN: &str = "Name:Test Inset Repair\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | ValidTgts$ Creature.YouOwn | Origin$ Graveyard | Destination$ Battlefield | SpellDescription$ Text.\nOracle:Text.";
const FREE: &str = "Name:Test Inset Cage\nManaCost:2\nTypes:Artifact\n\
 A:AB$ Play | Cost$ T | Valid$ Artifact.YouOwn | ValidSA$ Spell.cmcLECap | ValidZone$ Hand | WithoutManaCost$ True | Amount$ 1 | Optional$ True | SpellDescription$ Text.\n\
 SVar:Cap:Count$CardCounters.CHARGE\nOracle:Text.";
fn scene(lands: usize) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(&[BIRD, KILL, RETURN, TWIN, DOUBLE, FREE], &[]),
        1457,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 6);
    }
    for _ in 0..lands {
        sc.card(A, Battlefield, "Island");
    }
    sc.card(A, Hand, NAME);
    sc
}
fn check(s: &Script, id: ObjectId, small: bool) {
    let c = chars(&s.st, id);
    assert_eq!(c.name, NAME);
    assert!(c.has(Keyword::Flying));
    assert_eq!(
        (c.power, c.toughness, c.mana_value()),
        if small {
            (Some(2), Some(3), 2)
        } else {
            (Some(5), Some(6), 6)
        }
    );
    assert_eq!(c.colors, if small { vec![Color::Blue] } else { vec![] });
}
#[test]
fn choose_characteristics_before_payment_and_reset_on_death() {
    for small in [true, false] {
        let mut sc = scene(if small { 2 } else { 6 });
        sc.cards(A, Hand, &["Test Inset Break", "Test Inset Repair"]);
        let mut s = Script::new(sc.build());
        let id = s.find(A, Hand, NAME).unwrap();
        check(&s, id, false);
        let def = s.st.card_def(id);
        assert_eq!(def.layout, Layout::Prototype);
        assert!(!def.layout.double_faced());
        assert_eq!(color_identity(def), [Color::Blue]);
        assert!(rules_text(def).contains(&"Prototype {1}{U} — 2/3".to_owned()));
        assert_eq!(s.can_cast(NAME), !small);
        assert!(s.has(|_, o| *o == OptionDesc::CastFace { card: id, face: 1 }));
        if small {
            s.cast_face(NAME);
        } else {
            s.cast(NAME);
        }
        check(&s, s.find(A, Stack, NAME).unwrap(), small);
        let mut g = Script::new(load_json(&save_json(&s.st)).unwrap());
        for t in [&mut s, &mut g] {
            t.pay().pass_all();
            let body = t.find(A, Battlefield, NAME).unwrap();
            check(t, body, small);
            t.cast("Test Inset Break")
                .target_object(body)
                .pay()
                .pass_all();
            let dead = t.find(A, Graveyard, NAME).unwrap();
            check(t, dead, false);
            t.cast("Test Inset Repair")
                .target_object(dead)
                .pay()
                .pass_all();
            check(t, t.find(A, Battlefield, NAME).unwrap(), false);
        }
        assert_eq!(s.st.state_hash(), g.st.state_hash());
    }
}
#[test]
fn copying_the_spell_or_permanent_preserves_its_inset() {
    for spell in [true, false] {
        let mut sc = scene(2);
        let name = if spell {
            "Test Inset Echo"
        } else {
            "Test Inset Replica"
        };
        sc.card(A, Hand, name);
        let mut s = Script::new(sc.build());
        s.cast_face(NAME).pay();
        if !spell {
            s.pass_all();
        }
        let body = s
            .find(A, if spell { Stack } else { Battlefield }, NAME)
            .unwrap();
        s.cast(name).target_object(body).pay().pass_all();
        if spell {
            assert_eq!(s.st.stack.len(), 2);
            for so in &s.st.stack {
                check(&s, so.id, true);
            }
            s.pass_all().pass_all();
        }
        let copies: Vec<_> =
            s.st.zones
                .battlefield
                .iter()
                .copied()
                .filter(|&id| chars(&s.st, id).name == NAME)
                .collect();
        assert_eq!(copies.len(), 2);
        for id in copies {
            check(&s, id, true);
        }
    }
}
#[test]
fn an_effect_that_casts_for_free_checks_the_chosen_cost() {
    let mut sc = scene(0);
    let cage = sc.card(A, Battlefield, "Test Inset Cage");
    sc.counters(cage, CounterKind::CHARGE, 2);
    let mut s = Script::new(sc.build());
    s.activate("Test Inset Cage").pay().pass_all();
    assert!(matches!(
        s.options(),
        [OptionDesc::CastFace { face: 1, .. }]
    ));
    s.cast_face(NAME).pay().pass_all();
    check(&s, s.find(A, Battlefield, NAME).unwrap(), true);
}
#[test]
fn unsupported_insets_are_blocked() {
    for bad in [
        BIRD.replace("1 U:2", "X U:2"),
        BIRD.replace("1 U:2", "no cost:2"),
        BIRD.replace(":2:3", ":*:3"),
        BIRD.replace(":2:3", ":2:3:4"),
        BIRD.replace("K:Flying", "K:Prototype:U:1:1"),
        BIRD.replace("Artifact Creature", "Creature"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
