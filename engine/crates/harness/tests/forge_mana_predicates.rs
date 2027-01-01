//! D-291. Invented games. See docs/rules-notes/d291-mana-conditions.md.
use engine_core::testing::Scenario;
use engine_core::zones::Zone::{Battlefield, Hand};
use engine_core::{GameConfig, PlayerId};
use harness::script::Script;
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const SPELL: &str = "Name:Test Signal Song\nManaCost:2\nTypes:Instant\n\
    A:SP$ GainLife | LifeAmount$ 1 | ConditionManaSpent$ R | SubAbility$ Also | SpellDescription$ Text.\n\
    SVar:Also:DB$ GainLife | LifeAmount$ 2 | ConditionManaSpent$ G\nOracle:Text.";
const ECHO: &str = "Name:Test Signal Echo\nManaCost:0\nTypes:Instant\n\
    A:SP$ CopySpellAbility | ValidTgts$ Instant,Sorcery | TargetType$ Spell | SpellDescription$ Text.\nOracle:Text.";
const KILL: &str = "Name:Test Signal End\nManaCost:0\nTypes:Instant\n\
    A:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const ADEPT: &str = "Name:Test Signal Adept\nManaCost:1\nTypes:Creature Human\nPT:1/1\n\
    T:Mode$ ChangesZone | ValidCard$ Card.Self | Destination$ Battlefield | Execute$ Ping | TriggerDescription$ Text.\n\
    SVar:Ping:DB$ DealDamage | ValidTgts$ Any | NumDmg$ 3 | ConditionManaSpent$ G\n\
    Oracle:When Test Signal Adept enters, if {G} was spent to cast it, it deals 3 damage to any target.";
const SHADE: &str = "Name:Test Signal Shade\nManaCost:1\nTypes:Creature Shade\nPT:2/2\n\
    T:Mode$ ChangesZone | ValidCard$ Card.Self | Destination$ Battlefield | Execute$ Gone | ManaNotSpent$ G | TriggerDescription$ Text.\n\
    SVar:Gone:DB$ Sacrifice\n\
    Oracle:When Test Signal Shade enters, sacrifice it unless {G} was spent to cast it.";

fn setup(card: &str, lands: &[&str]) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[card, ECHO, KILL], &[]),
        291,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 20);
    }
    sc.cards(A, Battlefield, lands);
    sc
}

#[test]
fn cr_608_2c_check_each_instruction_separately_including_the_first() {
    for (first, second, life) in [
        ("Forest", "Mountain", 43),
        ("Forest", "Forest", 42),
        ("Island", "Island", 40),
        ("Mountain", "Island", 41),
    ] {
        let mut sc = setup(SPELL, &[first, second]);
        sc.card(A, Hand, "Test Signal Song");
        let mut s = Script::new(sc.build());
        s.cast("Test Signal Song").pay().pass_all();
        assert_eq!(s.st.player(A).life, life);
    }
}

#[test]
fn cr_707_10_copy_has_no_payment_and_negative_check_is_unless_both() {
    let spell = SPELL
        .replace("Spent$ R", "Spent$ R G")
        .replace("ManaSpent$ G", "ManaNotSpent$ R G");
    for (land, life) in [("Forest", 43), ("Mountain", 44)] {
        let mut sc = setup(&spell, &[land, "Mountain"]);
        sc.cards(A, Hand, &["Test Signal Song", "Test Signal Echo"]);
        let mut s = Script::new(sc.build());
        s.cast("Test Signal Song")
            .pay()
            .cast("Test Signal Echo")
            .target("Test Signal Song")
            .pay()
            .pass_all()
            .pass_all();
        assert_eq!(s.st.player(A).life, 42);
        s.pass_all();
        assert_eq!(s.st.player(A).life, life);
    }
}

#[test]
fn cr_603_4_etb_needs_payment_before_any_target_is_chosen_and_rechecks_lki() {
    let at_event = ADEPT
        .replace(" | ConditionManaSpent$ G", "")
        .replace(" | Execute$ Ping", " | ManaSpent$ G | Execute$ Ping");
    for card in [ADEPT, &at_event] {
        for paid in [false, true] {
            let mut sc = setup(card, &[if paid { "Forest" } else { "Island" }]);
            sc.card(A, Hand, "Test Signal Adept");
            sc.card(B, Hand, "Test Signal End");
            let mut s = Script::new(sc.build());
            s.cast("Test Signal Adept").pay().pass_all();
            if paid {
                s.target_player(B)
                    .pass()
                    .cast("Test Signal End")
                    .target("Test Signal Adept")
                    .pay()
                    .pass_all();
                assert!(s.find(A, Battlefield, "Test Signal Adept").is_none());
                s.st = load_json(&save_json(&s.st)).unwrap();
                s.pass_all();
                assert_eq!(s.st.player(B).life, 37);
            } else {
                assert_eq!(s.kind(), engine_core::ChoiceKind::Priority);
                assert!(s.st.stack.is_empty());
            }
        }
    }
}

#[test]
fn cr_603_4_sacrifice_unless_always_uses_the_stack() {
    let at_link = SHADE
        .replace(" | ManaNotSpent$ G", "")
        .replace("DB$ Sacrifice", "DB$ Sacrifice | ConditionManaNotSpent$ G");
    for card in [SHADE, &at_link] {
        for paid in [false, true] {
            let mut sc = setup(card, &[if paid { "Forest" } else { "Island" }]);
            sc.card(A, Hand, "Test Signal Shade");
            let mut s = Script::new(sc.build());
            s.cast("Test Signal Shade").pay().pass_all();
            assert_eq!(s.st.stack.len(), 1);
            assert!(s.find(A, Battlefield, "Test Signal Shade").is_some());
            s.pass_all();
            assert_eq!(s.find(A, Battlefield, "Test Signal Shade").is_some(), paid);
        }
    }
}

#[test]
fn payment_guard_refuses_other_shapes_and_ambiguous_timing() {
    for bad in [
        SPELL.replace("ManaSpent$ R", "ManaSpent$ C"),
        SPELL.replace("ManaSpent$ R", "ManaSpent$ R R"),
        SPELL.replace("ManaSpent$ R", "ManaSpent$ 1"),
        SPELL.replace("ManaSpent$ R", "ManaSpent$ R | ConditionManaNotSpent$ B"),
        SPELL
            .replace("SP$ GainLife", "AB$ GainLife | Cost$ R")
            .replace("Instant", "Artifact"),
        KILL.replace("ValidTgts$", "ConditionManaSpent$ W | ValidTgts$"),
        ADEPT.replace("if {G}", "if {R}"),
        ADEPT.replace("Card.Self", "Creature"),
        SHADE.replace("DB$ Sacrifice", "DB$ GainLife | LifeAmount$ 1"),
        SHADE.replace(" it unless", " it if"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

#[test]
fn cr_120_3_one_damage_instruction_batches_disjoint_groups_only() {
    use card_model::{AbilityDef, Body, Effect};
    use engine_core::Event;
    let spell = "Name:Test Signal Rush\nManaCost:2\nTypes:Sorcery\n\
        A:SP$ DamageAll | ValidCards$ Creature.withFlying | NumDmg$ 1 | ConditionManaSpent$ G | SubAbility$ More | SpellDescription$ Text.\n\
        SVar:More:DB$ DamageAll | ValidCards$ Creature.withoutFlying | NumDmg$ 1 | ConditionManaSpent$ R\n\
        Oracle:Test Signal Rush deals 1 damage to each creature with flying if {G} was spent to cast this spell and 1 damage to each creature without flying if {R} was spent to cast this spell.";
    let ground = "Name:Test Signal Root\nManaCost:G\nTypes:Creature Plant\nPT:1/2\nOracle:Text.";
    let air = "Name:Test Signal Flower\nManaCost:U\nTypes:Creature Plant\nPT:1/2\nK:Flying\nOracle:Flying";
    for (land, hits) in [("Forest", 1), ("Mountain", 2)] {
        let mut sc = Scenario::new(
            GameConfig::commander(2),
            forge_test_catalog(&[spell, ground, air], &[]),
            291,
        );
        for p in [A, B] {
            sc.library(p, "Forest", 20);
        }
        sc.cards(
            A,
            Battlefield,
            &[land, "Forest", "Test Signal Root", "Test Signal Flower"],
        );
        let id = sc.card(A, Hand, "Test Signal Rush");
        let mut s = Script::new(sc.build());
        assert!(s.st.card_def(id).abilities.iter().any(|a|matches!(a,AbilityDef::Spell(Body::Effect(m)) if matches!(m.effect,Effect::Together(_)))));
        s.cast("Test Signal Rush").pay().pass_all();
        assert_eq!(s.count(|e| matches!(e, Event::DamageDealt { .. })), hits);
    }
    assert!(!forge_test_blockers(&spell.replace("Creature.withoutFlying", "Creature")).is_empty());
}
