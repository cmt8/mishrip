//! D-274. CR 208.3, 613.4, 608.2b. See docs/rules-notes/d274-integer-filters.md.
use card_model::{CounterKind, describe::rules_text};
use engine_core::layers::chars;
use engine_core::stack::Target;
use engine_core::testing::Scenario;
use engine_core::turn::Step;
use engine_core::zones::Zone;
use engine_core::{GameConfig, ObjectId, OptionDesc, PlayerId};
use harness::{forge_test_blockers, forge_test_catalog, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const SMALL: &str = "Name:Test Pup\nManaCost:0\nTypes:Creature Dog\nPT:1/1\nOracle:";
const LARGE: &str = "Name:Test Sky Dog\nManaCost:2\nTypes:Creature Dog\nPT:2/2\nOracle:";
const LONG: &str = "Name:Test Dog\nManaCost:2\nTypes:Creature Dog\nPT:1/2\nOracle:";
const BOOST: &str = "Name:Test Rattle\nManaCost:0\nTypes:Instant\nA:SP$ Pump | ValidTgts$ Creature | NumAtt$ +1 | NumDef$ +1 | SpellDescription$ Text.\nOracle:Target creature gets +1/+1 until end of turn.";
fn setup(scripts: &[&str]) -> Scenario {
    let mut cat = vec![SMALL, LARGE, LONG, BOOST];
    cat.extend_from_slice(scripts);
    let mut sc = Scenario::new(GameConfig::commander(2), forge_test_catalog(&cat, &[]), 274);
    for p in [A, B] {
        sc.library(p, "Plains", 12);
    }
    sc.turn(A, Step::PrecombatMain);
    sc
}
fn blast(test: &str) -> String {
    format!(
        "Name:Test Sky Blast\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature.{test} | SpellDescription$ Text.\nOracle:Text."
    )
}
fn offered(s: &Script) -> Vec<ObjectId> {
    s.options()
        .iter()
        .filter_map(|o| match o {
            OptionDesc::Target {
                target: Target::Object(id),
            } => Some(*id),
            _ => None,
        })
        .collect()
}

#[test]
fn equalities_constrain_both_ends_and_hold_through_repeated_comparisons() {
    for filter in [
        "powerEQ2+powerGT0+powerLE5+toughnessEQ2+toughnessGE1+toughnessLT5+cmcEQ2+cmcGE1+cmcLT6",
        "cmcGT0+cmcLE7+cmcEQ2+powerLT3+powerGT1+toughnessGT1+toughnessLE2",
        "powerGE2+powerGE1+powerLE2+powerLT9+toughnessEQ2+cmcGE2+cmcGT0+cmcLE2+cmcLE6",
    ] {
        let mut sc = setup(&[
            &blast(filter),
            &LARGE
                .replace("Sky Dog", "Sun Dog")
                .replace("PT:2/2", "PT:3/2"),
            &LARGE
                .replace("Sky Dog", "Moon Dog")
                .replace("ManaCost:2", "ManaCost:3"),
        ]);
        let p = sc.card(A, Zone::Battlefield, "Test Pup");
        sc.counters(p, CounterKind::PlusOne, 1);
        sc.cards(
            A,
            Zone::Battlefield,
            &["Test Dog", "Test Moon Dog", "Test Sun Dog"],
        );
        let selected = sc.card(B, Zone::Battlefield, "Test Sky Dog");
        let card = sc.card(A, Zone::Hand, "Test Sky Blast");
        let mut s = Script::new(sc.build());
        let text = rules_text(s.st.card_def(card)).join(" ");
        assert!(
            text.contains("power 2 and toughness 2") && text.contains("mana value 2"),
            "{text}"
        );
        s.cast("Test Sky Blast");
        assert_eq!(offered(&s), [selected], "{filter}");
    }
}

#[test]
fn a_target_that_no_longer_has_the_exact_power_is_illegal() {
    let mut sc = setup(&[&blast("powerEQ2+toughnessEQ2")]);
    let chosen = sc.card(B, Zone::Battlefield, "Test Pup");
    sc.counters(chosen, CounterKind::PlusOne, 1);
    sc.card(B, Zone::Battlefield, "Test Dog");
    sc.cards(A, Zone::Hand, &["Test Sky Blast", "Test Rattle"]);
    let mut s = Script::new(sc.build());
    s.cast("Test Sky Blast");
    assert_eq!(offered(&s), [chosen]);
    s.target_object(chosen).pay();
    s.cast("Test Rattle")
        .target_object(chosen)
        .pay()
        .pass_all()
        .pass_all();
    assert_eq!(chars(&s.st, chosen).power, Some(3));
    assert!(s.find(B, Zone::Battlefield, "Test Pup").is_some());
}

#[test]
fn a_declared_attacker_uses_current_power_and_toughness() {
    let restriction = "Name:Test Shy Elephant\nManaCost:3 G\nTypes:Creature Elephant\nPT:3/5\nS:Mode$ CantAttack | ValidCard$ Card.Self | IsPresent$ Creature.YouCtrl+powerEQ2+toughnessEQ2 | PresentCompare$ EQ0\nOracle:This creature can't attack unless you control a 2/2 creature.";
    for (owner, boost) in [(B, true), (A, true), (A, false)] {
        let mut sc = setup(&[restriction]);
        sc.turn(A, Step::BeginningOfCombat);
        let id = sc.card(A, Zone::Battlefield, "Test Shy Elephant");
        let p = sc.card(owner, Zone::Battlefield, "Test Pup");
        sc.card(A, Zone::Battlefield, "Test Dog");
        sc.card(A, Zone::Hand, "Test Rattle");
        let mut s = Script::new(sc.build());
        if boost {
            s.cast("Test Rattle").target_object(p).pay().pass_all();
        }
        s.pass_all();
        assert_eq!(
            s.has(|_, o| matches!(o,OptionDesc::Attack{attacker,..} if *attacker==id)),
            owner == A && boost
        );
    }
}

#[test]
fn the_entry_filter_and_the_check_on_resolution_each_matter() {
    let source = "Name:Test Parade\nManaCost:2 G\nTypes:Enchantment\nT:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Creature.powerEQ1+toughnessEQ1+YouCtrl | TriggerZones$ Battlefield | Execute$ Rise | TriggerDescription$ Text.\nSVar:Rise:DB$ PutCounter | Defined$ TriggeredCardLKICopy | CounterType$ P1P1 | CounterNum$ 3 | ConditionDefined$ TriggeredCard | ConditionPresent$ Card.powerEQ1+toughnessEQ1\nOracle:Whenever a creature you control enters, if it's 1/1, put three +1/+1 counters on it.";
    for (eligible, respond) in [(true, true), (true, false), (false, false)] {
        let mut sc = setup(&[source]);
        sc.card(A, Zone::Battlefield, "Test Parade");
        let creature = if eligible { "Test Pup" } else { "Test Dog" };
        sc.cards(A, Zone::Battlefield, &["Plains"; 2]);
        sc.cards(A, Zone::Hand, &[creature, "Test Rattle"]);
        let mut s = Script::new(sc.build());
        s.cast(creature).pay().pass_all();
        let id = s.find(A, Zone::Battlefield, creature).unwrap();
        assert_eq!(s.st.stack.len(), usize::from(eligible));
        if respond {
            s.cast("Test Rattle").target_object(id).pay().pass_all();
        }
        if eligible {
            s.pass_all();
        }
        assert_eq!(
            s.st.object(id).counters_of(CounterKind::PlusOne),
            if eligible && !respond { 3 } else { 0 }
        );
    }
}

#[test]
fn empty_overflowing_ambiguous_and_recursive_tests_stay_blocked() {
    for filter in [
        "powerEQ1+powerGE2",
        "powerLT3+powerEQ3",
        "toughnessEQ2+toughnessEQ1",
        "toughnessGT0+toughnessLT1",
        "powerLT-2147483648",
        "toughnessGT2147483647",
        "cmcGT4294967295",
        "cmcEQ1+cmcGT3",
        "cmcLT0",
        "powerEQX",
        "toughnessEQ",
    ] {
        assert!(!forge_test_blockers(&blast(filter)).is_empty(), "{filter}");
    }
    for cmp in ["cmcEQX+cmcLE3", "cmcGE2+cmcLEX"] {
        let spell = format!(
            "Name:Test Wild Rain\nManaCost:X G\nTypes:Sorcery\nA:SP$ DestroyAll | ValidCards$ Creature.{cmp} | SpellDescription$ Text.\nSVar:X:Count$xPaid\nOracle:Text."
        );
        assert!(
            forge_test_blockers(&spell)
                .iter()
                .any(|b| b.contains("constant and variable")),
            "{cmp}"
        );
    }
    let circular = "Name:Test Swell\nManaCost:2 G\nTypes:Enchantment\nS:Mode$ Continuous | Affected$ Creature.powerEQ2 | AddPower$ 1 | Description$ Text.\nOracle:Creatures with power 2 get +1/+0.";
    assert!(!forge_test_blockers(circular).is_empty());
}

#[test]
fn a_conditional_bonus_checks_power_before_a_separate_fight() {
    let spell = "Name:Test Dog Trial\nManaCost:0\nTypes:Sorcery\nA:SP$ Pump | ValidTgts$ Creature.YouCtrl | ConditionDefined$ ThisTargetedCard | ConditionPresent$ Creature.powerEQ1 | NumAtt$ +3 | NumDef$ +3 | SubAbility$ Duel | SpellDescription$ Text.\nSVar:Duel:DB$ Fight | Defined$ ParentTarget | ValidTgts$ Creature.YouDontCtrl\nOracle:Target creature you control gets +3/+3 until end of turn if its power is 1. Then it fights target creature you don't control.";
    for matches in [true, false] {
        let mut sc = setup(&[spell]);
        let name = if matches { "Test Pup" } else { "Test Sky Dog" };
        let mine = sc.card(A, Zone::Battlefield, name);
        let theirs = sc.card(B, Zone::Battlefield, "Test Sky Dog");
        sc.card(A, Zone::Hand, "Test Dog Trial");
        let mut s = Script::new(sc.build());
        s.cast("Test Dog Trial")
            .target_object(mine)
            .target_object(theirs)
            .pay()
            .pass_all();
        assert!(s.find(B, Zone::Graveyard, "Test Sky Dog").is_some());
        assert_eq!(s.find(A, Zone::Battlefield, name).is_some(), matches);
    }
}
