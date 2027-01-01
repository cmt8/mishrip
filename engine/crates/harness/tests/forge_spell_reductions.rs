//! D-507. See docs/rules-notes/d507-spell-reductions.md.
use card_model::CounterKind::PlusOne;
use engine_core::mana::ManaType::Green;
use engine_core::testing::Scenario;
use engine_core::turn::Step;
use engine_core::zones::Zone::{Battlefield, Command, Graveyard, Hand};
use engine_core::{GameConfig, PlayerId, player_view};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const GUIDE: &str = "Name:Test Pack Guide\nManaCost:1 G\nTypes:Legendary Creature Wolf\nPT:1/2\n\
S:Mode$ ReduceCost | EffectZone$ Battlefield,Command | ValidCard$ Wolf.Other | Type$ Spell | Activator$ You | Amount$ 1 | Description$ Text.\nOracle:Text.";
const MENTOR: &str = "Name:Test Pack Mentor\nManaCost:2\nTypes:Creature Wolf\nPT:2/2\n\
T:Mode$ SpellCast | ValidCard$ Creature | ValidActivatingPlayer$ You | Execute$ Grow | TriggerZones$ Battlefield | TriggerDescription$ Text.\n\
SVar:Grow:DB$ PutCounter | Defined$ Self | CounterType$ P1P1 | CounterNum$ 1\n\
S:Mode$ ReduceCost | ValidCard$ Creature | Type$ Spell | Activator$ You | Amount$ X | Description$ Text.\n\
SVar:X:Count$CardCounters.P1P1\nOracle:Text.";
const BANNER: &str = "Name:Test Wolf Banner\nManaCost:3\nTypes:Artifact\n\
S:Mode$ ReduceCost | Type$ Spell | Activator$ You | Amount$ 1 | Description$ Text.\nOracle:Text.";
const WOLF: &str = "Name:Test Ice Pup\nManaCost:1 G\nTypes:Creature Wolf\nPT:2/1\nOracle:";
const ELF: &str = "Name:Test Ice Scout\nManaCost:2 G\nTypes:Creature Elf\nPT:2/1\nOracle:";
const NOTE: &str = "Name:Test Ice Note\nManaCost:1 G\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";
const TALLY: &str = "Name:Test Count Keeper\nManaCost:3\nTypes:Creature Ogre\nPT:4/3\n\
S:Mode$ ReduceCost | Condition$ PlayerTurn | Type$ Spell | Activator$ You | Amount$ X | EffectZone$ Battlefield | Description$ Text.\n\
SVar:X:Count$Valid Creature.YouCtrl+powerGE4\nOracle:Text.";
fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[GUIDE, MENTOR, BANNER, WOLF, ELF, NOTE, TALLY], &[]),
        507,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 10);
    }
    sc.turn(A, Step::PrecombatMain);
    sc.card(A, Battlefield, "Forest");
    sc.cards(
        A,
        Hand,
        &["Test Ice Pup", "Test Ice Scout", "Test Ice Note"],
    );
    sc
}
#[test]
fn cr_113_6b_command_or_battlefield_only_for_other_matching_spells() {
    for (zone, owner, legal) in [
        (Command, A, true),
        (Battlefield, A, true),
        (Command, B, false),
        (Graveyard, A, false),
    ] {
        let mut sc = scene();
        sc.commander(owner, zone, "Test Pack Guide");
        let mut s = Script::new(sc.build());
        assert_eq!(s.can_cast("Test Ice Pup"), legal);
        assert!(!s.can_cast("Test Ice Note") && !s.can_cast("Test Pack Guide"));
        if legal {
            s.cast("Test Ice Pup").tap("Forest", Green);
            assert_eq!(s.st.object(s.st.stack[0].id).spent_to_cast.total(), 1);
        }
    }
}
#[test]
fn cr_601_2f_apply_only_the_existing_counters() {
    let mut sc = scene();
    let mentor = sc.card(A, Battlefield, "Test Pack Mentor");
    sc.counters(mentor, PlusOne, 1);
    let mut s = Script::new(sc.build());
    assert!(s.can_cast("Test Ice Pup"));
    assert!(!s.can_cast("Test Ice Scout"));
    assert!(!s.can_cast("Test Ice Note"));
    s.cast("Test Ice Pup");
    assert!(player_view(&s.st, B).decision.is_none());
    let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut replay] {
        g.tap("Forest", Green);
        assert_eq!(g.st.object(mentor).counters_of(PlusOne), 1);
        g.pass_all();
        assert_eq!(g.st.object(mentor).counters_of(PlusOne), 2);
    }
    assert_eq!(save_json(&s.st), save_json(&replay.st));
}
#[test]
fn cr_118_7a_all_spell_types_but_no_colored_mana() {
    let mut sc = scene();
    sc.cards(
        A,
        Battlefield,
        &["Test Wolf Banner", "Test Wolf Banner", "Test Wolf Banner"],
    );
    let mut s = Script::new(sc.build());
    assert!(s.can_cast("Test Ice Note"));
    s.cast("Test Ice Scout").tap("Forest", Green);
    assert_eq!(s.st.object(s.st.stack[0].id).spent_to_cast.total(), 1);
    assert!(!s.can_cast("Test Ice Note"));
}
#[test]
fn cr_601_2f_count_current_power_on_your_turn_only() {
    for active in [A, B] {
        let mut sc = scene();
        sc.turn(active, Step::PrecombatMain);
        sc.card(A, Battlefield, "Test Count Keeper");
        sc.card(B, Battlefield, "Test Count Keeper");
        let mut s = Script::new(sc.build());
        if active == B {
            s.pass();
        }
        assert_eq!(s.can_cast("Test Ice Note"), active == A);
        assert!(!s.can_cast("Test Ice Scout"));
    }
    let mut sc = scene();
    sc.card(A, Battlefield, "Test Count Keeper");
    let low = sc.card(A, Battlefield, "Test Ice Pup");
    sc.counters(low, PlusOne, 2);
    let mut s = Script::new(sc.build());
    s.cast("Test Ice Scout").tap("Forest", Green).pass_all();
}
#[test]
fn reject_unsupported_zones_and_amounts() {
    for bad in [
        GUIDE.replace("Battlefield,Command", "Battlefield,Exile"),
        GUIDE.replace("Wolf.Other", "Wolf"),
        MENTOR.replace("Count$CardCounters.P1P1", "Count$Unknown"),
        MENTOR.replace("Type$ Spell", "Type$ Spell | ValidSpell$ Spell.Kicked"),
        TALLY.replace("PlayerTurn", "OpponentTurn"),
        BANNER.replace("Type$ Spell", "Type$ Spell | ValidSpell$ Spell.Kicked"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

#[test]
fn describe_another_spell_of_a_single_type() {
    let cat = forge_test_catalog(&[GUIDE], &[]);
    let def = cat.get(cat.find("Test Pack Guide").unwrap());
    let lines = card_model::describe::rules_text(def);
    assert!(
        lines
            .iter()
            .any(|t| t.contains("other Wolf spells you cast cost {1} less to cast"))
    );
}
