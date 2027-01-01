//! D-1190. See docs/rules-notes/d1190-stack-thresholds.md.
use card_model::describe::rules_text;
use engine_core::{
    Event, GameConfig, PlayerId, replacement::cant_be_countered, testing::Scenario, turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const BOLT:&str="Name:Test Thunderline
ManaCost:X R
Types:Sorcery
A:SP$ DealDamage | ValidTgts$ Any | NumDmg$ X | SpellDescription$ Text.
S:Mode$ CantPreventDamage | ValidSource$ Spell.Self | EffectZone$ Stack | CheckSVar$ X | SVarCompare$ GE4 | Description$ Text.
R:Event$ Counter | ValidCard$ Card.Self | ValidSA$ Spell | Layer$ CantHappen | CheckSVar$ X | SVarCompare$ GE3 | Secondary$ True | Description$ Text.
SVar:X:Count$xPaid
Oracle:If X is 3 or more, this spell can't be countered.";
const STOP: &str = "Name:Test Hold\nManaCost:0\nTypes:Instant\nA:SP$ Counter | ValidTgts$ Card | TargetType$ Spell | SpellDescription$ Text.\nOracle:Text.";
const COVER: &str = "Name:Test Cover\nManaCost:0\nTypes:Instant\nA:SP$ PreventDamage | ValidTgts$ Any | Amount$ 2 | SpellDescription$ Text.\nOracle:Text.";
const PING: &str = "Name:Test Crackle\nManaCost:0\nTypes:Instant\nA:SP$ DealDamage | ValidTgts$ Any | NumDmg$ 3 | SpellDescription$ Text.\nOracle:Text.";
const MIRROR: &str = "Name:Test Reverberation\nManaCost:0\nTypes:Instant\nA:SP$ CopySpellAbility | ValidTgts$ Instant,Sorcery | TargetType$ Spell | SpellDescription$ Text.\nOracle:Copy target instant or sorcery spell.";
fn cast(x: u32) -> Script {
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(&[BOLT, STOP, COVER, PING, MIRROR], &[]),
        1190,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 5);
    }
    sc.cards(A, Battlefield, &["Mountain"; 6]);
    sc.cards(
        A,
        Hand,
        &["Test Thunderline", "Test Reverberation", "Test Crackle"],
    );
    sc.cards(B, Hand, &["Test Cover", "Test Hold"]);
    let mut s = Script::new(sc.build());
    s.cast("Test Thunderline").x(x).target_player(B).pay();
    let spell = s.st.stack[0].id;
    let text = rules_text(s.st.card_def(spell)).join(" ");
    assert!(
        text.contains("X is 3 or more, this spell can't be countered")
            && text.contains("X is 4 or more, damage dealt by this spell can't be prevented"),
        "{text}"
    );
    assert_eq!(cant_be_countered(&s.st, spell), x >= 3);
    s
}
#[test]
fn counterspell_targets_the_spell_but_only_counters_below_the_threshold() {
    for x in [2, 3, 5] {
        let mut s = cast(x);
        s.pass().cast("Test Hold").target("Test Thunderline").pay();
        let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut replay] {
            g.pass_all();
            assert_eq!(g.st.stack.is_empty(), x < 3);
            assert_eq!(
                g.count(|e| matches!(e, Event::Countered { .. })),
                usize::from(x < 3)
            );
            if x >= 3 {
                g.pass_all();
            }
            assert_eq!(g.st.player(B).life, if x < 3 { 20 } else { 20 - x as i32 });
        }
        assert_eq!(s.st.state_hash(), replay.st.state_hash());
    }
}
#[test]
fn unpreventable_hits_leave_the_shield_available_for_another_source() {
    for x in [3, 4] {
        let mut s = cast(x);
        s.pass()
            .cast("Test Cover")
            .target_player(B)
            .pay()
            .pass_all()
            .pass_all();
        assert_eq!(s.st.player(B).life, if x == 3 { 19 } else { 16 });
        assert_eq!(
            s.count(|e| matches!(e, Event::DamagePrevented { .. })),
            usize::from(x == 3)
        );
        s.cast("Test Crackle").target_player(B).pay().pass_all();
        assert_eq!(s.st.player(B).life, if x == 3 { 16 } else { 15 });
    }
}
#[test]
fn copy_has_the_same_x_without_spending_any_mana_for_it() {
    let mut s = cast(4);
    s.pass()
        .cast("Test Cover")
        .target_player(B)
        .pay()
        .pass_all();
    s.cast("Test Reverberation")
        .target("Test Thunderline")
        .pay()
        .pass_all();
    assert_eq!(s.st.stack.len(), 2);
    assert!(
        s.st.stack
            .iter()
            .all(|item| item.x == 4 && cant_be_countered(&s.st, item.id))
    );
    s.pass_all().pass_all();
    assert_eq!(s.st.player(B).life, 12);
}
#[test]
fn only_the_named_spell_with_an_announced_x_may_use_the_lower_bound() {
    for bad in [
        BOLT.replace("X R", "R"),
        BOLT.replace("GE3", "LE3"),
        BOLT.replace("GE4", "EQ4"),
        BOLT.replace("Stack", "Battlefield"),
        BOLT.replace("Spell.Self", "Spell.YouCtrl"),
        BOLT.replace("Card.Self", "Creature"),
        BOLT.replace("CheckSVar$ X", "CheckSVar$ Y"),
        BOLT.replace("Count$xPaid", "Number$5"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
