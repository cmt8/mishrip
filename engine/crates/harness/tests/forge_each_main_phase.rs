//! D-1074. An entry word can grant a trigger in every main phase.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, mana::ManaType::Green, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const PATH: &str = "Name:Test Sunlit Route\nManaCost:0\nTypes:Enchantment\n\
K:ETBReplacement:Other:Route\n\
SVar:Route:DB$ GenericChoice | Choices$ Dawn,Night | Defined$ You | SetChosenMode$ True | AILogic$ Dawn | ShowChoice$ ExceptSelf | SpellDescription$ Text.\n\
SVar:Dawn:DB$ Pump | SpellDescription$ Dawn\n\
SVar:Night:DB$ Pump | SpellDescription$ Night\n\
S:Mode$ Continuous | AffectedDefined$ Self | Affected$ Card.ChosenModeDawn | AddTrigger$ Light | Description$ Text.\n\
S:Mode$ Continuous | AffectedDefined$ Self | Affected$ Card.ChosenModeNight | AddTrigger$ Dark | Description$ Text.\n\
SVar:Light:Mode$ Phase | Phase$ Main1,Main2 | TriggerZones$ Battlefield | ValidPlayer$ You | Execute$ Gift | Secondary$ True | TriggerDescription$ Text.\n\
SVar:Gift:DB$ Mana | Produced$ G G\n\
SVar:Dark:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Creature.YouCtrl+withFlying | TriggerZones$ Battlefield | OptionalDecider$ You | Execute$ Duel | Secondary$ True | TriggerDescription$ Text.\n\
SVar:Duel:DB$ Fight | Defined$ TriggeredCardLKICopy | ValidTgts$ Creature.YouDontCtrl\n\
Oracle:As this enchantment enters, choose Dawn or Night.\\n• Dawn — At the beginning of each of your main phases, add {G}{G}.\\n• Night — Whenever a creature with flying enters under your control, you may have it fight target creature you don't control.";
const EXTRA: &str = "Name:Test Further Route\nManaCost:0\nTypes:Instant\nA:SP$ AddPhase | ExtraPhase$ Combat | FollowedBy$ Main2 | ConditionPhases$ Main1,Main2 | SpellDescription$ Text.\nOracle:Text.";
const HAWK: &str =
    "Name:Test Route Hawk\nManaCost:0\nTypes:Creature Bird\nPT:3/3\nK:Flying\nOracle:Flying";
const ANT: &str = "Name:Test Route Ant\nManaCost:0\nTypes:Creature Insect\nPT:1/1\nOracle:Text.";
fn board() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[PATH, EXTRA, HAWK, ANT], &[]),
        1074,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Island", 10);
    }
    sc.cards(
        A,
        Hand,
        &["Test Sunlit Route", "Test Further Route", "Test Route Hawk"],
    );
    sc
}
fn choose(s: &mut Script, word: &str) {
    let text = rules_text(s.st.card_def(s.find(A, Hand, "Test Sunlit Route").unwrap())).join(" ");
    assert!(
        text.contains("each of your main phases") && text.contains("{G}{G}"),
        "{text}"
    );
    s.cast("Test Sunlit Route").pass_all().pick(
        word,
        |_, o| matches!(o,OptionDesc::Word(choice)if choice.word().text()==word),
    );
    assert!(s.st.stack.is_empty());
}
fn next(s: &mut Script, p: PlayerId, step: Step) {
    for _ in 0..50 {
        assert_eq!(s.kind(), ChoiceKind::Priority);
        s.pass_all();
        if s.st.turn.active == p && s.st.turn.step == step {
            return;
        }
    }
    panic!("missed {step:?}");
}
#[test]
fn both_postcombat_phases_then_next_precombat_phase_but_not_an_opponents() {
    let mut s = Script::new(board().build());
    choose(&mut s, "Dawn");
    s.cast("Test Further Route").pass_all();
    for (p, step) in [
        (A, Step::PostcombatMain),
        (A, Step::PostcombatMain),
        (B, Step::PrecombatMain),
        (B, Step::PostcombatMain),
        (A, Step::PrecombatMain),
    ] {
        next(&mut s, p, step);
        assert_eq!(s.st.player(A).mana_pool.total(), 0);
        if p == B {
            assert!(s.st.stack.is_empty());
        } else {
            assert_eq!(s.st.stack.len(), 1);
            s = Script::new(load_json(&save_json(&s.st)).unwrap());
            s.pass_all();
            assert_eq!(s.st.player(A).mana_pool.amounts[Green.index()], 2);
        }
    }
}
#[test]
fn the_other_word_only_grants_the_entry_trigger() {
    let mut sc = board();
    let ant = sc.card(B, Battlefield, "Test Route Ant");
    let mut s = Script::new(sc.build());
    choose(&mut s, "Night");
    s.cast("Test Route Hawk")
        .pass_all()
        .target_object(ant)
        .pass_all();
    s.pick("fight", |_, o| *o == OptionDesc::Accept);
    assert!(s.find(B, Graveyard, "Test Route Ant").is_some());
    assert!(s.find(A, Battlefield, "Test Route Hawk").is_some());
    next(&mut s, A, Step::PostcombatMain);
    assert!(s.st.stack.is_empty());
}
#[test]
fn reject_unsupported_phase_combinations_or_counts() {
    for bad in [
        PATH.replace("Main1,Main2", "Main1,Upkeep"),
        PATH.replace("Main1,Main2", "Main1,Main2 | PhaseCount$ 2"),
        PATH.replace("ValidPlayer$ You", "ValidPlayer$ Player.IsRemembered"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
