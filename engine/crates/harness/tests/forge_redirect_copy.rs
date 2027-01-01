//! D-1402. See docs/rules-notes/d1402-redirect-copy.md.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, stack::Target, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const LENS: &str = "Name:Test Split Lens\nManaCost:0\nTypes:Instant\n\
A:SP$ ChangeTargets | TargetType$ Spell | Optional$ True | ValidTgts$ Instant,Sorcery | SubAbility$ Echo | SpellDescription$ Text.\n\
SVar:Echo:DB$ CopySpellAbility | Defined$ Targeted | Controller$ You | MayChooseTarget$ True\n\
Oracle:You may choose new targets for the spell. Copy it. You may choose new targets for the copy.";
const RAY: &str = "Name:Test Red Ray\nManaCost:0\nTypes:Sorcery\nA:SP$ DealDamage | ValidTgts$ Player | NumDmg$ 3 | SpellDescription$ Text.\nOracle:Text.";
const SEAL: &str = "Name:Test Glass Pact\nManaCost:0\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 2 | SpellDescription$ Text.\nOracle:Text.";
const DENY: &str = "Name:Test Glass Stop\nManaCost:0\nTypes:Instant\nA:SP$ Counter | TargetType$ Spell | ValidTgts$ Card | SpellDescription$ Text.\nOracle:Text.";
const BEAST: &str = "Name:Test Glass Fox\nManaCost:0\nTypes:Creature Fox\nPT:2/2\nOracle:";
fn scene(uncopyable: bool) -> Script {
    let ray = if uncopyable {
        RAY.replace("A:SP","S:Mode$ CantBeCopied | ValidCard$ Card.Self | EffectZone$ Stack | Description$ Text.\nA:SP")
    } else {
        RAY.into()
    };
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[LENS, &ray, SEAL, DENY, BEAST], &[]),
        1402,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B, C] {
        sc.library(p, "Forest", 5);
    }
    sc.cards(
        A,
        Hand,
        &["Test Red Ray", "Test Glass Pact", "Test Glass Fox"],
    );
    sc.cards(B, Hand, &["Test Split Lens", "Test Glass Stop"]);
    Script::new(sc.build())
}
#[test]
fn the_second_choice_starts_at_the_first_and_only_changes_the_copy() {
    for final_target in [A, C] {
        let mut s = scene(false);
        let lens = s.find(B, Hand, "Test Split Lens").unwrap();
        let text = rules_text(s.st.card_def(lens)).join(" ");
        assert!(
            text.contains("instant or sorcery spell")
                && text.to_lowercase().contains("copy that spell"),
            "{text}"
        );
        s.cast("Test Red Ray")
            .target_player(B)
            .pass()
            .cast("Test Split Lens")
            .target("Test Red Ray")
            .pass_all();
        assert_eq!(s.who(), B);
        assert_eq!(
            s.kind(),
            ChoiceKind::NewTarget {
                object: s.st.stack[0].id,
                slot: 0
            }
        );
        s.target_player(A);
        assert_eq!(s.who(), B);
        assert_eq!(
            s.options()[0],
            OptionDesc::Target {
                target: Target::Player(A)
            }
        );
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut saved] {
            g.target_player(final_target);
            assert_eq!(g.st.stack.len(), 2);
            assert_eq!(g.st.stack[0].controller, A);
            assert_eq!(g.st.stack[1].controller, B);
            g.pass_all().pass_all();
            assert_eq!(g.st.player(A).life, if final_target == A { 34 } else { 37 });
            assert_eq!(g.st.player(B).life, 40);
            assert_eq!(g.st.player(C).life, if final_target == C { 37 } else { 40 });
        }
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
    }
}
#[test]
fn a_nontargeted_instant_can_be_copied_but_a_creature_cannot() {
    let mut s = scene(false);
    s.cast("Test Glass Fox").pass();
    assert!(!s.has(|_,o| matches!(o,OptionDesc::CastSpell{card,..} if Some(*card)==s.find(B,Hand,"Test Split Lens"))));
    let mut s = scene(false);
    s.cast("Test Glass Pact")
        .pass()
        .cast("Test Split Lens")
        .target("Test Glass Pact")
        .pass_all();
    assert_eq!(s.st.stack.len(), 2);
    s.pass_all().pass_all();
    assert_eq!((s.st.player(A).life, s.st.player(B).life), (42, 42));
}
#[test]
fn losing_the_spell_stops_both_steps_but_a_copy_ban_only_stops_the_second() {
    for blocked in [true, false] {
        let mut s = scene(blocked);
        s.cast("Test Red Ray")
            .target_player(B)
            .pass()
            .cast("Test Split Lens")
            .target("Test Red Ray");
        if !blocked {
            s.cast("Test Glass Stop").target("Test Red Ray").pass_all();
        }
        s.pass_all();
        if blocked {
            s.target_player(A).pass_all();
        }
        assert!(s.st.stack.is_empty());
        assert_eq!(s.count(|e| matches!(e, Event::CopiedOnStack { .. })), 0);
        assert_eq!(s.st.player(A).life, if blocked { 37 } else { 40 });
        assert_eq!(s.st.player(B).life, 40);
    }
}
#[test]
fn reject_incompatible_filters() {
    for bad in [
        LENS.replace("Optional$ True", "Optional$ False"),
        LENS.replace("TargetType$ Spell", "TargetType$ Spell,Activated,Triggered"),
        LENS.replace("Defined$ Targeted", "Defined$ TriggeredSpellAbility"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
