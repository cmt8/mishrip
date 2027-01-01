//! D-2130. CR 601.2f,i and 603.2 snapshot the two counts separately.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{GameConfig, PlayerId, testing::Scenario, turn::Step, zones::Zone::*};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const SAGE: &str = "Name:Test Tide Sage\nManaCost:4\nTypes:Creature Wizard\nPT:2/3\n\
T:Mode$ SpellCast | ValidCard$ Instant.cmcGTMarks,Sorcery.cmcGTMarks | ValidActivatingPlayer$ You | Execute$ Rise | TriggerZones$ Battlefield | TriggerDescription$ Text.\n\
SVar:Rise:DB$ PutCounter | Defined$ You | CounterType$ Experience | CounterNum$ 1\n\
S:Mode$ ReduceCost | ValidCard$ Instant,Sorcery | Type$ Spell | Activator$ You | Amount$ Marks | Description$ Text.\n\
SVar:Marks:Count$YourCountersExperience\nOracle:Text.";
const EXTRA: &str = "Name:Test Tide Chart\nManaCost:2\nTypes:Enchantment\nS:Mode$ ReduceCost | ValidCard$ Sorcery | Type$ Spell | Activator$ You | Amount$ 1 | Description$ Text.\nOracle:Text.";
const PULSE: &str = "Name:Test Tide Pulse\nManaCost:X X G\nTypes:Sorcery\nA:SP$ GainLife | LifeAmount$ X | SpellDescription$ Text.\nSVar:X:Count$xPaid\nOracle:Text.";
const NOTE: &str = "Name:Test Tide Note\nManaCost:1 G\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 3 | SpellDescription$ Text.\nOracle:Text.";
const LARGE: &str = "Name:Test Tide Storm\nManaCost:3 G\nTypes:Sorcery\nA:SP$ GainLife | LifeAmount$ 4 | SpellDescription$ Text.\nOracle:Text.";
const OTTER: &str = "Name:Test Tide Otter\nManaCost:1 G\nTypes:Creature Otter\nPT:2/1\nOracle:";
const CLEAR: &str = "Name:Test Tide Mist\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const COPY: &str = "Name:Test Tide Echo\nManaCost:0\nTypes:Instant\nA:SP$ CopySpellAbility | TargetType$ Spell | ValidTgts$ Instant,Sorcery | SpellDescription$ Text.\nOracle:Copy target instant or sorcery spell.";
fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(&[SAGE, EXTRA, PULSE, NOTE, LARGE, OTTER, CLEAR, COPY], &[]),
        2130,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Swamp", 8);
    }
    sc.card(A, Battlefield, "Test Tide Sage");
    sc.cards(
        A,
        Hand,
        &[
            "Test Tide Note",
            "Test Tide Note",
            "Test Tide Pulse",
            "Test Tide Storm",
            "Test Tide Otter",
        ],
    );
    sc
}
fn start(sc: Scenario, n: u32) -> Script {
    let mut st = sc.build();
    if n > 0 {
        st.players[A.index()]
            .counters
            .insert(CounterKind::EXPERIENCE, n);
    }
    Script::new(st)
}
fn count(s: &Script) -> u32 {
    s.st.player(A).counters_of(CounterKind::EXPERIENCE)
}
#[test]
fn cr_601_2f_reduce_generic_including_x_without_changing_mana_value() {
    let mut sc = scene();
    sc.cards(A, Battlefield, &["Forest", "Forest"]);
    let mut s = start(sc, 3);
    let id = s.find(A, Battlefield, "Test Tide Sage").unwrap();
    let text = rules_text(s.st.card_def(id)).join(" ");
    assert!(
        text.contains("mana value greater than the number of experience counters you have")
            && text.contains("for each experience counter you have"),
        "{text}"
    );
    s.cast("Test Tide Pulse").x(2).pay();
    assert_eq!(s.st.stack.len(), 2);
    assert_eq!(s.st.object(s.st.stack[0].id).spent_to_cast.total(), 2);
    assert_eq!(s.st.stack[1].facts.spell_mana_value, 5);
    assert_eq!(count(&s), 3);
    s.pass_all();
    assert_eq!(count(&s), 4);
    assert_eq!(s.st.player(A).life, 20);
    s.pass_all();
    assert_eq!(s.st.player(A).life, 22);
}
#[test]
fn strict_comparison_and_other_reductions_use_the_preexisting_count() {
    for (n, eligible, triggers) in [
        (1, false, false),
        (2, true, true),
        (3, true, true),
        (4, true, false),
        (5, true, false),
    ] {
        let mut sc = scene();
        sc.cards(A, Battlefield, &["Forest", "Test Tide Chart"]);
        let mut s = start(sc, n);
        assert_eq!(s.can_cast("Test Tide Storm"), eligible);
        assert!(!s.can_cast("Test Tide Otter"));
        if eligible {
            s.cast("Test Tide Storm").pay();
            assert_eq!(s.st.stack.len(), 1 + usize::from(triggers));
            assert_eq!(s.st.object(s.st.stack[0].id).spent_to_cast.total(), 1);
            if triggers {
                s.pass_all();
            }
            assert_eq!(count(&s), n + u32::from(triggers));
        }
    }
    let mut sc = scene();
    sc.card(A, Battlefield, "Swamp");
    let s = start(sc, 6);
    assert!(!s.can_cast("Test Tide Note"));
}
#[test]
fn a_pending_trigger_cannot_discount_its_spell_or_another_spell_yet() {
    let mut sc = scene();
    sc.cards(A, Battlefield, &["Forest"; 3]);
    let mut s = start(sc, 0);
    s.cast("Test Tide Note").pay();
    assert_eq!(s.st.object(s.st.stack[0].id).spent_to_cast.total(), 2);
    assert!(!s.can_cast("Test Tide Note"));
    s.pass_all();
    assert_eq!(count(&s), 1);
    s.cast("Test Tide Note").pay();
    assert_eq!(s.st.stack.len(), 3);
    assert_eq!(s.st.object(s.st.stack[1].id).spent_to_cast.total(), 1);
}
#[test]
fn cr_603_2_both_triggers_survive_source_loss_and_reaching_the_threshold() {
    let mut sc = scene();
    sc.cards(A, Battlefield, &["Forest"; 2]);
    sc.card(B, Hand, "Test Tide Mist");
    let mut s = start(sc, 1);
    s.cast("Test Tide Note").pay().cast("Test Tide Note").pay();
    assert_eq!(s.st.stack.len(), 4);
    s.pass()
        .cast("Test Tide Mist")
        .target("Test Tide Sage")
        .pass_all();
    assert!(s.find(A, Graveyard, "Test Tide Sage").is_some());
    let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut replay] {
        g.pass_all().pass_all();
        assert_eq!(count(g), 2);
        g.pass_all().pass_all();
        assert_eq!(count(g), 3);
        assert_eq!(g.st.player(A).life, 26);
    }
    assert_eq!(s.st.state_hash(), replay.st.state_hash());
}
#[test]
fn cr_707_10_a_copy_cannot_give_an_extra_counter() {
    let mut sc = scene();
    sc.cards(A, Battlefield, &["Forest"; 2]);
    sc.card(A, Hand, "Test Tide Echo");
    let mut s = start(sc, 0);
    s.cast("Test Tide Note").pay();
    let original = s.st.stack[0].id;
    s.cast("Test Tide Echo").target_object(original).pass_all();
    assert_eq!(s.st.stack.len(), 3);
    s.pass_all().pass_all().pass_all();
    assert_eq!(count(&s), 1);
    assert_eq!(s.st.player(A).life, 26);
}
#[test]
fn cr_601_2i_an_opponents_cast_neither_gets_the_reduction_nor_triggers() {
    for mana in [1, 2] {
        let mut sc = scene();
        sc.card(B, Hand, "Test Tide Note");
        sc.cards(B, Battlefield, &vec!["Forest"; mana]);
        let mut s = start(sc, 1);
        s.pass();
        assert_eq!(s.can_cast("Test Tide Note"), mana == 2);
        if mana == 2 {
            s.cast("Test Tide Note").pay();
            assert_eq!(s.st.stack.len(), 1);
            s.pass_all();
            assert_eq!(count(&s), 1);
        }
    }
}
#[test]
fn reject_different_comparisons_unresolved_variables_and_copy_events() {
    for bad in [
       SAGE.replace("Sorcery.cmcGTMarks","Sorcery.cmcGTOther"),
       SAGE.replace("Sorcery.cmcGTMarks","Sorcery"),
       SAGE.replace("YourCountersExperience","YourCountersUnknown"),
       SAGE.replace("SpellCast","SpellCastOrCopy"),
       SAGE.replace("TriggerZones$ Battlefield","ActivatorThisTurnCast$ EQ1"),
       SAGE.replace("Oracle:Text.","Oracle:Whenever you cast a spell, if its mana value is greater than your life total, draw a card."),
   ]{assert!(!forge_test_blockers(&bad).is_empty(),"{bad}");}
}
