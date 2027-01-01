//! D-1064. A Saga can grant a combat damage trigger without requiring a block.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, Response, testing::Scenario, turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const SONG: &str = "Name:Test Song of Grey\nManaCost:4\nTypes:Enchantment Creature Saga Bard\nPT:3/4\n\
K:Chapter:3:Gift,Grant,Gift\n\
SVar:Gift:DB$ GainLife | LifeAmount$ 2 | SpellDescription$ Text.\n\
SVar:Grant:DB$ Animate | Defined$ Self | Triggers$ Fatal | sVars$ Hint | Duration$ Permanent | SpellDescription$ Text.\n\
SVar:Fatal:Mode$ DamageDone | ValidSource$ Card.Self | ValidTarget$ Player | CombatDamage$ True | Execute$ Defeat | TriggerDescription$ Text.\n\
SVar:Defeat:DB$ LosesGame | Defined$ TriggeredTarget\n\
SVar:Hint:SVar:MustBeBlocked:True\nOracle:Text.";
const GUARD: &str =
    "Name:Test Grey Guard\nManaCost:1\nTypes:Creature Soldier\nPT:1/4\nOracle:Text.";
#[test]
fn the_hint_does_not_force_a_block_and_only_the_player_dealt_damage_loses() {
    for (chapter, block) in [(1, false), (2, false), (2, true)] {
        let mut sc = Scenario::new(
            GameConfig::commander(3),
            forge_test_catalog(&[SONG, GUARD], &[]),
            1064,
        );
        for p in [A, B, C] {
            sc.library(p, "Island", 8);
        }
        sc.turn(A, Step::Draw);
        let attacker = sc.card(A, Battlefield, "Test Song of Grey");
        sc.counters(attacker, CounterKind::LORE, chapter - 1);
        let blocker = sc.card(B, Battlefield, "Test Grey Guard");
        let mut s = Script::new(sc.build());
        let words = rules_text(s.st.card_def(attacker)).join(" ");
        assert!(
            words.contains("loses the game") && !words.contains("must be blocked"),
            "{words}"
        );
        s.pass_all().pass_all();
        assert_eq!(
            s.st.object(attacker).counters_of(CounterKind::LORE),
            chapter
        );
        let mut s = Script::new(load_json(&save_json(&s.st)).unwrap());
        s.pass_all().pass_all().pick("attack", |_, o| {
            *o == OptionDesc::Attack {
                attacker,
                defender: B,
            }
        });
        let mut saw_blocker = false;
        for _ in 0..30 {
            if s.st.turn.step == Step::CombatDamage && s.kind() == ChoiceKind::Priority {
                break;
            }
            match s.kind() {
                ChoiceKind::Priority => s.pass(),
                ChoiceKind::DeclareAttackers => s.respond(Response::Pick(vec![])),
                ChoiceKind::DeclareBlockers => {
                    let choice = OptionDesc::Block { attacker, blocker };
                    if s.options().contains(&choice) {
                        saw_blocker = true;
                        if block {
                            s.pick("block", |_, o| *o == choice);
                            continue;
                        }
                    }
                    s.respond(Response::Pick(vec![]))
                }
                other => panic!("{other:?}"),
            };
        }
        assert!(saw_blocker);
        assert_eq!(s.st.turn.step, Step::CombatDamage);
        assert_eq!(s.st.player(B).life, if block { 40 } else { 37 });
        assert!(s.st.in_game(B));
        let lose = chapter == 2 && !block;
        assert_eq!(s.st.stack.len(), usize::from(lose));
        if lose {
            s.pass_all();
        }
        assert_eq!(s.st.in_game(B), !lose);
        assert!(s.st.in_game(C) && s.st.in_game(A));
    }
}
#[test]
fn granted_variables_that_could_affect_rules_are_still_rejected() {
    for bad in [
        SONG.replace("SVar:MustBeBlocked:True", "SVar:Pay:True"),
        SONG.replace("sVars$ Hint", "sVars$ Missing"),
        SONG.replace("sVars$ Hint", "sVars$ Hint,Grant"),
        SONG.replace("SVar:MustBeBlocked:True", "Count$CardPower"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
