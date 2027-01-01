//! D-1004. See docs/rules-notes/d1004-stack-alternatives.md.
use card_model::describe::rules_text;
use engine_core::{
    Event, GameConfig, OptionDesc, PlayerId, stack::Target, testing::Scenario, turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const LEGEND: &str =
    "Name:Test Ruby Queen\nManaCost:G\nTypes:Legendary Creature Elf\nPT:1/2\nOracle:";
const FOX: &str = "Name:Test Ruby Fox\nManaCost:0\nTypes:Creature Fox\nPT:1/2\nOracle:";
const ALTAR: &str = "Name:Test Ruby Altar\nManaCost:0\nTypes:Artifact\n\
 A:AB$ GainLife | Cost$ T | LifeAmount$ 3 | SpellDescription$ Text.\n\
 T:Mode$ ChangesZone | ValidCard$ Card.Self | Origin$ Any | Destination$ Battlefield | Execute$ Heal | TriggerDescription$ Text.\n\
 SVar:Heal:DB$ GainLife | LifeAmount$ 3\nOracle:Text.";
const CHARM: &str = "Name:Test Ruby Charm\nManaCost:0\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 2 | SpellDescription$ Text.\nOracle:Text.";
const LEGENDARY: &str = "Activated,Triggered,Spell.Legendary";
const QUICK: &str = "Instant,Sorcery,Triggered";
const BOTH: &str = "Spell.Instant,Spell.Sorcery,Activated,Triggered";
const THEIR: &str = "Activated.YouDontCtrl,Triggered.YouDontCtrl";
const GRAY: &str = "Spell.Colorless,Triggered";
const OTHER: &str = "Activated,Triggered,Spell.nonCreature";
fn denial(kinds: &str) -> String {
    let oracle = if kinds == THEIR {
        "Counter target ability you don't control."
    } else {
        "Text."
    };
    format!(
        "Name:Test Ruby Denial\nManaCost:0\nTypes:Instant\nA:SP$ Counter | TargetType$ {kinds} | ValidTgts$ Card,Emblem | SpellDescription$ Text.\nOracle:{oracle}"
    )
}
fn setup(kinds: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::free_for_all(2),
        forge_test_catalog(&[LEGEND, FOX, ALTAR, CHARM, &denial(kinds)], &[]),
        1004,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 6);
        sc.card(p, Hand, "Test Ruby Denial");
    }
    sc.card(A, Battlefield, "Forest");
    sc
}
#[test]
fn spell_characteristics_apply_only_to_the_spell_branch() {
    for (kinds, allowed) in [
        (LEGENDARY, [true, false, false, false]),
        (QUICK, [false, false, false, true]),
        (BOTH, [false, false, false, true]),
        (THEIR, [false, false, false, false]),
        (GRAY, [false, true, true, true]),
        (OTHER, [false, false, true, true]),
    ] {
        for (name, ok) in [
            "Test Ruby Queen",
            "Test Ruby Fox",
            "Test Ruby Altar",
            "Test Ruby Charm",
        ]
        .into_iter()
        .zip(allowed)
        {
            let mut sc = setup(kinds);
            sc.card(A, Hand, name);
            let mut s = Script::new(sc.build());
            s.cast(name).pay().pass();
            assert_eq!(s.can_cast("Test Ruby Denial"), ok, "{kinds} vs {name}");
            if !ok {
                continue;
            }
            let spell = s.st.stack[0].id;
            let counter = s.find(B, Hand, "Test Ruby Denial").unwrap();
            let text = rules_text(s.st.card_def(counter)).join(" ");
            if kinds == LEGENDARY {
                assert!(
                    text.contains("legendary spell") && text.contains("triggered ability"),
                    "{text}"
                );
            }
            s.cast("Test Ruby Denial");
            assert_eq!(
                s.options(),
                [OptionDesc::Target {
                    target: Target::Object(spell)
                }]
            );
            s.target_object(spell).pass_all();
            assert!(s.find(A, Graveyard, name).is_some());
        }
    }
}
#[test]
fn activation_and_trigger_branches_check_kind_and_not_the_source_supertype() {
    for kinds in [LEGENDARY, QUICK, BOTH, THEIR, GRAY, OTHER] {
        let mut sc = setup(kinds);
        sc.card(A, Hand, "Test Ruby Altar");
        let mut s = Script::new(sc.build());
        s.cast("Test Ruby Altar").pass_all();
        assert_eq!(s.can_cast("Test Ruby Denial"), kinds != THEIR);
        s.pass();
        let trigger = s.st.stack[0].id;
        s.cast("Test Ruby Denial").target_object(trigger);
        let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut replay] {
            g.pass_all();
            assert!(g.st.stack.is_empty());
            assert_eq!(g.st.player(A).life, 20);
            assert_eq!(
                g.count(|e| matches!(e,Event::Countered{object} if *object==trigger)),
                1
            );
        }
        assert_eq!(s.st.state_hash(), replay.st.state_hash());
    }
}
#[test]
fn opposing_ability_filter_uses_the_ability_controller_and_costs_stay_paid() {
    for kinds in [LEGENDARY, QUICK, BOTH, THEIR, GRAY, OTHER] {
        let mut sc = setup(kinds);
        let altar = sc.card(A, Battlefield, "Test Ruby Altar");
        let mut s = Script::new(sc.build());
        s.activate("Test Ruby Altar");
        let ability = s.st.stack[0].id;
        let activated = !matches!(kinds, QUICK | GRAY);
        assert_eq!(s.can_cast("Test Ruby Denial"), activated && kinds != THEIR);
        s.pass();
        assert_eq!(s.can_cast("Test Ruby Denial"), activated);
        if !activated {
            continue;
        }
        s.cast("Test Ruby Denial").target_object(ability).pass_all();
        assert!(s.st.object(altar).tapped);
        assert_eq!(s.st.player(A).life, 20);
    }
}
#[test]
fn incompatible_qualifiers_or_sources_fail_closed() {
    for bad in [
        denial("Activated.YouDontCtrl,Triggered"),
        denial("Activated,Spell.Green"),
        denial("Activated,Triggered,Spell.Legendary,Spell.nonCreature"),
        denial(BOTH).replace("Card,Emblem", "Artifact"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
