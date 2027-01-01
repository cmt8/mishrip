//! D-864. See docs/rules-notes/d864-commander-flash.md.
use card_model::{Keyword, describe::rules_text};
use engine_core::{
    GameConfig, OptionDesc, PlayerId,
    layers::chars,
    stack::Target,
    testing::Scenario,
    turn::Step,
    zones::Zone::{Battlefield, Command, Hand},
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Evening Silk";
const AURA: &str = "Name:Test Evening Silk\nManaCost:W\nTypes:Enchantment Aura\nK:Enchant:Creature\n\
 S:Mode$ CastWithFlash | ValidCard$ Card.Self | ValidSA$ Spell.IsTargeting Valid Card.IsCommander | EffectZone$ All | Caster$ You | Description$ Text.\n\
 S:Mode$ Continuous | AffectedDefined$ Enchanted | Affected$ Creature | AddKeyword$ Indestructible | Description$ Text.\nOracle:Text.";
const BEAR: &str = "Name:Test Ordinary Bear\nManaCost:G\nTypes:Creature Bear\nPT:2/2\nOracle:";
const FOX: &str = "Name:Test Grey Fox\nManaCost:2 U\nTypes:Legendary Creature Fox\nPT:2/2\nOracle:";
const TAX: &str = "Name:Test Thorn Elf\nManaCost:G\nTypes:Legendary Creature Elf\nPT:1/2\n\
 S:Mode$ RaiseCost | ValidTarget$ Card.Self | Activator$ Player.Opponent | Type$ Spell | Cost$ PayLife<3> | Description$ Text.\nOracle:Text.";
const SHROUD: &str = "Name:Test Hidden Wolf\nManaCost:R\nTypes:Legendary Creature Wolf\nPT:2/1\nK:Shroud\nOracle:Shroud";
const PERMIT: &str = "Name:Test Bell\nManaCost:2\nTypes:Artifact\nS:Mode$ CastWithFlash | ValidCard$ Card | ValidSA$ Spell | Caster$ You | Description$ Text.\nOracle:Text.";
const BLOCK: &str = "Name:Test Embargo\nManaCost:3\nTypes:Artifact\nS:Mode$ CantBeCast | ValidCard$ Card | Caster$ Opponent | OnlySorcerySpeed$ True | Description$ Text.\nOracle:Text.";

fn scene(active: PlayerId) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(
            &[AURA, BEAR, FOX, TAX, SHROUD, PERMIT, BLOCK, SHIFT, QUICK],
            &[],
        ),
        864,
    );
    sc.turn(active, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Island", 8);
    }
    sc.card(A, Hand, NAME);
    sc.cards(A, Battlefield, &["Plains", "Test Ordinary Bear"]);
    sc
}

// CR 303.4a, 601.3b,e, 903.3 (2026-11-06).
#[test]
fn an_opponents_commander_or_your_own_can_be_the_only_target() {
    for p in [A, B] {
        let mut sc = scene(B);
        let leader = sc.commander(p, Battlefield, "Test Grey Fox");
        let mut s = Script::new(sc.build());
        let text = rules_text(s.st.card_def(s.find(A, Hand, NAME).unwrap())).join(" ");
        assert!(text.contains("flash if it targets a commander"), "{text}");
        s.pass().cast(NAME);
        assert_eq!(
            s.options(),
            [OptionDesc::Target {
                target: Target::Object(leader)
            }]
        );
        let mut s = Script::new(load_json(&save_json(&s.st)).unwrap());
        s.target_object(leader).pay().pass_all();
        assert!(chars(&s.st, leader).has(Keyword::Indestructible));
    }
}

// CR 601.3, 702.18. The enchant restriction still applies.
#[test]
fn no_legal_commander_means_no_offer() {
    for (commander, zone, card) in [
        (false, Battlefield, "Test Grey Fox"),
        (true, Command, "Test Grey Fox"),
        (true, Battlefield, "Test Hidden Wolf"),
        (true, Battlefield, "Test Bell"),
    ] {
        let mut sc = scene(B);
        if commander {
            sc.commander(B, zone, card);
        } else {
            sc.card(B, zone, card);
        }
        let mut s = Script::new(sc.build());
        s.pass();
        assert!(!s.can_cast(NAME), "{card} {zone:?}");
    }
}

// CR 117.1a, 609.4. With independent timing the Aura may target any creature.
#[test]
fn sorcery_timing_or_another_permission_keeps_a_noncommander_available() {
    for active in [A, B] {
        let mut sc = scene(active);
        if active == B {
            sc.card(A, Battlefield, "Test Bell");
        }
        let mut s = Script::new(sc.build());
        if active == B {
            s.pass();
        }
        let bear = s.find(A, Battlefield, "Test Ordinary Bear").unwrap();
        s.cast(NAME).target_object(bear).pay().pass_all();
        assert!(chars(&s.st, bear).has(Keyword::Indestructible));
    }
}

// CR 601.2c,f. The timing and life costs need the same target.
#[test]
fn an_affordable_noncommander_cannot_substitute_for_an_expensive_commander() {
    for life in [2, 4] {
        let mut sc = scene(B);
        sc.life(A, life);
        let leader = sc.commander(B, Battlefield, "Test Thorn Elf");
        let mut s = Script::new(sc.build());
        s.pass();
        assert_eq!(s.can_cast(NAME), life >= 3);
        if life >= 3 {
            s.cast(NAME).target_object(leader).pay().pass_all();
            assert_eq!(s.st.player(A).life, 1);
        }
    }
}

// CR 101.2.
#[test]
fn the_permission_cannot_override_a_prohibition() {
    let mut sc = scene(B);
    sc.commander(B, Battlefield, "Test Grey Fox");
    sc.card(B, Battlefield, "Test Embargo");
    let mut s = Script::new(sc.build());
    s.pass();
    assert!(!s.can_cast(NAME));
}

#[test]
fn reject_unsupported_timing_conditions() {
    for bad in [
        AURA.replace("IsCommander", "IsLegendary"),
        AURA.replace("Card.Self", "Enchantment"),
        AURA.replace("Caster$ You", "Caster$ Opponent"),
        AURA.replace("EffectZone$ All", "EffectZone$ Hand"),
        AURA.replace("K:Enchant:Creature", "K:Enchant:Player"),
        AURA.replace("Caster$ You", "Caster$ You | Condition$ PlayerTurn"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

const SHIFT: &str = "Name:Test New Thread\nManaCost:0\nTypes:Instant\n\
 A:SP$ ChangeTargets | TargetType$ Spell | Optional$ True | ValidTgts$ Card | SpellDescription$ Text.\nOracle:You may choose new targets for target spell.";
const QUICK: &str = "Name:Test Snap Workshop\nManaCost:0\nTypes:Instant\n\
 A:SP$ Draw | NumCards$ 1 | SubAbility$ Cast | SpellDescription$ Text.\n\
 SVar:Cast:DB$ Play | Valid$ Card.nonLand+YouOwn | ValidSA$ Spell.cmcLE2 | ValidZone$ Hand | WithoutManaCost$ True | Amount$ 1 | Controller$ You | Optional$ True\nOracle:Text.";

// CR 608.2g. A spell cast by a resolving effect has no timing requirement.
#[test]
fn cast_during_resolution_can_choose_a_noncommander() {
    let mut sc = scene(B);
    sc.card(A, Hand, "Test Snap Workshop");
    let mut s = Script::new(sc.build());
    let bear = s.find(A, Battlefield, "Test Ordinary Bear").unwrap();
    let card = s.find(A, Hand, NAME).unwrap();
    s.pass().cast("Test Snap Workshop").pass_all();
    s.pick("free spell", |_, o| *o == OptionDesc::Card { card });
    s.target_object(bear).pass_all();
    assert!(chars(&s.st, bear).has(Keyword::Indestructible));
}

// CR 115.7, 608.2b. The target change tests the enchant ability alone.
#[test]
fn retargeting_after_cast_does_not_recheck_timing() {
    let mut sc = scene(B);
    sc.card(A, Hand, "Test New Thread");
    let leader = sc.commander(B, Battlefield, "Test Grey Fox");
    let mut s = Script::new(sc.build());
    let bear = s.find(A, Battlefield, "Test Ordinary Bear").unwrap();
    s.pass().cast(NAME).target_object(leader).pay();
    s.cast("Test New Thread").target(NAME).pass_all();
    s.target_object(bear).pass_all();
    assert!(chars(&s.st, bear).has(Keyword::Indestructible));
    assert!(!chars(&s.st, leader).has(Keyword::Indestructible));
}
