//! D-886. Only the selected stack object's present targets can earn the discount.
use card_model::describe::rules_text;
use engine_core::{
    Event, GameConfig, OptionDesc, PlayerId,
    stack::Target,
    testing::Scenario,
    turn::Step,
    zones::Zone::{Battlefield, Hand},
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Heroic Parry";
const GUARD: &str = "Name:Test Heroic Parry\nManaCost:3\nTypes:Instant\n\
S:Mode$ ReduceCost | ValidCard$ Card.Self | Type$ Spell | Amount$ Rebate | Relative$ True | EffectZone$ All | Description$ Text.\n\
SVar:Rebate:Count$Compare Marks GE1.3.0\nSVar:Marks:TargetedByTarget$Valid Card.powerGE4+YouCtrl\n\
A:SP$ Counter | TargetType$ Spell,Activated,Triggered | ValidTgts$ Card,Emblem | TargetValidTargeting$ Permanent.YouCtrl+inRealZoneBattlefield | SpellDescription$ Text.\nOracle:Defend a target you control.";
const HERO: &str = "Name:Test Ancient Guard\nManaCost:2\nTypes:Creature Fox\nPT:4/4\nOracle:";
const HERO2: &str = "Name:Test Young Guard\nManaCost:1\nTypes:Creature Fox\nPT:3/1\nOracle:";
const TOUCH: &str = "Name:Test Tap\nManaCost:0\nTypes:Instant\nA:SP$ Tap | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const WAND: &str = "Name:Test Magic Wand\nManaCost:1\nTypes:Artifact\nA:AB$ Tap | Cost$ T | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const GLASS: &str = "Name:Test Silent Glass\nManaCost:0\nTypes:Artifact\n\
T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ Chill | TriggerDescription$ Text.\n\
SVar:Chill:DB$ Tap | ValidTgts$ Creature\nOracle:Text.";
const WEAKEN: &str = "Name:Test Weaken\nManaCost:0\nTypes:Instant\nA:SP$ Pump | ValidTgts$ Creature | NumAtt$ -1 | SpellDescription$ Text.\nOracle:Text.";

fn scene(lands: usize, action: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(&[GUARD, HERO, HERO2, action, WAND, GLASS, WEAKEN], &[]),
        886,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Island", 10);
    }
    sc.card(B, Hand, NAME);
    sc.cards(B, Battlefield, &vec!["Forest"; lands]);
    sc
}
#[test]
fn the_stack_object_chosen_must_earn_the_projected_discount() {
    for lands in [0, 2, 3] {
        let mut sc = scene(lands, TOUCH);
        let hero = sc.card(B, Battlefield, "Test Ancient Guard");
        let cub = sc.card(B, Battlefield, "Test Young Guard");
        sc.cards(A, Hand, &["Test Tap"; 2]);
        let mut s = Script::new(sc.build());
        let guard = s.find(B, Hand, NAME).unwrap();
        let text = rules_text(s.st.card_def(guard)).join(" ");
        assert!(text.contains("less to cast if it targets a spell or ability that targets a creature you control with power 4 or greater"),"{text}");
        s.cast("Test Tap")
            .target_object(hero)
            .cast("Test Tap")
            .target_object(cub)
            .pass();
        let first = s.st.stack[0].id;
        let second = s.st.stack[1].id;
        s.cast(NAME);
        for (id, expected) in [(first, true), (second, lands == 3)] {
            assert_eq!(
                s.has(|_, o| matches!(o,OptionDesc::Target{target:Target::Object(t)} if *t==id)),
                expected
            );
        }
        let mut s = Script::new(load_json(&save_json(&s.st)).unwrap());
        let chosen = if lands == 3 { second } else { first };
        s.target_object(chosen).pay().pass_all().pass_all();
        assert_eq!(
            s.count(|e| matches!(e,Event::Countered{object} if *object==chosen)),
            1
        );
        assert_eq!(s.st.object(hero).tapped, lands == 3);
        assert_eq!(s.st.object(cub).tapped, lands != 3);
    }
}
#[test]
fn an_opponents_large_creature_cannot_supply_the_reduction() {
    let both = TOUCH.replace("Creature |", "Creature | TargetMin$ 2 | TargetMax$ 2 |");
    for (player, lands, allowed) in [(A, 0, false), (A, 3, true), (B, 0, true)] {
        let mut sc = scene(lands, &both);
        let hero = sc.card(player, Battlefield, "Test Ancient Guard");
        let cub = sc.card(B, Battlefield, "Test Young Guard");
        sc.card(A, Hand, "Test Tap");
        let mut s = Script::new(sc.build());
        s.cast("Test Tap")
            .target_object(hero)
            .target_object(cub)
            .pass();
        assert_eq!(s.can_cast(NAME), allowed);
        if allowed {
            s.cast(NAME).target("Test Tap").pay().pass_all();
            assert!(s.st.stack.is_empty());
        }
    }
}
#[test]
fn activated_and_triggered_abilities_can_qualify() {
    for trigger in [false, true] {
        let mut sc = scene(0, TOUCH);
        let hero = sc.card(B, Battlefield, "Test Ancient Guard");
        sc.card(A, Battlefield, "Test Magic Wand");
        sc.card(A, Hand, "Test Silent Glass");
        let mut s = Script::new(sc.build());
        if trigger {
            s.cast("Test Silent Glass").pass_all();
        } else {
            s.activate("Test Magic Wand");
        }
        s.target_object(hero).pay().pass();
        let id = s.st.stack[0].id;
        s.cast(NAME).target_object(id).pass_all();
        assert!(s.st.stack.is_empty() && !s.st.object(hero).tapped);
    }
}
#[test]
fn current_power_matters_only_when_determining_cost() {
    for early in [true, false] {
        let mut sc = scene(0, TOUCH);
        let hero = sc.card(B, Battlefield, "Test Ancient Guard");
        sc.cards(A, Hand, &["Test Tap", "Test Weaken"]);
        let mut s = Script::new(sc.build());
        s.cast("Test Tap").target_object(hero);
        if early {
            s.cast("Test Weaken").target_object(hero).pass_all().pass();
            assert!(!s.can_cast(NAME));
        } else {
            s.pass()
                .cast(NAME)
                .target("Test Tap")
                .pass()
                .cast("Test Weaken")
                .target_object(hero)
                .pass_all()
                .pass_all();
            assert!(s.st.stack.is_empty() && !s.st.object(hero).tapped);
        }
    }
}
#[test]
fn reject_other_comparisons_properties_and_unconsumed_fields() {
    for (old, new) in [
        ("GE1.3.0", "GE2.3.0"),
        ("GE1.3.0", "GE1.3.1"),
        ("powerGE4", "powerLT4"),
        ("Card.powerGE4+YouCtrl", "Card.powerGE4"),
        ("Relative$ True", "Relative$ False"),
        ("Relative$ True", "Relative$ True | ValidSpell$ Spell"),
        ("ValidTgts$ Card,Emblem", "ValidTgts$ Creature"),
    ] {
        assert!(
            !forge_test_blockers(&GUARD.replace(old, new)).is_empty(),
            "{new}"
        );
    }
}
