//! D-267. See docs/rules-notes/d267-damage-counters.md.
use card_model::CounterKind::{MinusOne, PlusOne};
use engine_core::testing::Scenario;
use engine_core::turn::Step;
use engine_core::zones::Zone::*;
use engine_core::{ChoiceKind, Event, GameConfig, OptionDesc, PlayerId};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const ROOT: &str = "Name:Test Ice Root\nManaCost:0\nTypes:Creature Plant\nPT:0/8\n\
    R:Event$ DamageDone | ActiveZones$ Battlefield | ValidTarget$ Card.Self | ReplaceWith$ Grow | Description$ Text.\n\
    SVar:Grow:DB$ PutCounter | Defined$ Self | CounterType$ P1P1 | CounterNum$ N\n\
    SVar:N:ReplaceCount$DamageAmount\nOracle:Text.";
const STONE: &str = "Name:Test Bright Stone\nManaCost:0\nTypes:Instant\n\
    A:SP$ DealDamage | ValidTgts$ Any | NumDmg$ 3 | SpellDescription$ Text.\nOracle:Text.";
const SENTRY: &str =
    "Name:Test Shard Sentry\nManaCost:0\nTypes:Creature Human\nPT:2/8\nK:Lifelink\nOracle:Text.";
const SCALES: &str = "Name:Test Extra Leaf\nManaCost:0\nTypes:Enchantment\n\
    R:Event$ AddCounter | ActiveZones$ Battlefield | ValidCard$ Creature.YouCtrl+inZoneBattlefield | EffectOnly$ True | ValidCounterType$ P1P1 | ReplaceWith$ Plus | Description$ Text.\n\
    SVar:Plus:DB$ ReplaceCounter | ChooseCounter$ True | Amount$ Total\n\
    SVar:Total:ReplaceCount$CounterNum/Plus.1\nOracle:Text.";

fn scene(extra: &[&str]) -> Scenario {
    let mut cards = vec![STONE, SENTRY, ROOT, SCALES];
    cards.extend_from_slice(extra);
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&cards, &[]),
        267,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 10);
    }
    sc
}

#[test]
fn simultaneous_combat_damage_becomes_one_placement_modified_by_another_effect() {
    let mut sc = scene(&[]);
    let root = sc.card(A, Battlefield, "Test Ice Root");
    sc.card(A, Battlefield, "Test Extra Leaf");
    sc.cards(B, Battlefield, &["Test Shard Sentry", "Test Shard Sentry"]);
    let mut s = Script::new(sc.build());
    for _ in 0..80 {
        if s.st.turn.step == Step::EndOfCombat {
            break;
        }
        match s.kind() {
            ChoiceKind::Priority => s.pass(),
            ChoiceKind::DeclareAttackers => s.pick("attack", |_, o| {
                matches!(o, OptionDesc::Attack { defender: B, .. })
            }),
            ChoiceKind::DeclareBlockers => s.pick(
                "block",
                |_, o| matches!(o,OptionDesc::Block{attacker,..} if *attacker==root),
            ),
            kind => panic!("{kind:?}"),
        };
    }
    assert_eq!(s.st.object(root).counters_of(PlusOne), 5);
    assert_eq!(s.st.object(root).damage_marked, 0);
    assert_eq!(s.st.player(B).life, 40);
    assert!(
        !s.events
            .iter()
            .any(|e| matches!(e, Event::DamagePrevented { .. } | Event::DamageDealt { .. }))
    );
}

#[test]
fn only_opponents_creatures_and_your_noncombat_damage() {
    let chill = "Name:Test Ice Fog\nManaCost:0\nTypes:Enchantment\n\
        R:Event$ DamageDone | ActiveZones$ Battlefield | ValidSource$ Card.YouCtrl,Emblem.YouCtrl | ValidTarget$ Creature.OppCtrl | IsCombat$ False | ExecuteMode$ PerTarget | ReplaceWith$ Chill | Description$ Text.\n\
        SVar:Chill:DB$ PutCounter | Defined$ ReplacedTarget | CounterType$ M1M1 | CounterNum$ N\n\
        SVar:N:ReplaceCount$DamageAmount\nOracle:Text.";
    for (controller, target, changed) in [(A, A, false), (B, A, false), (A, B, true), (B, B, false)]
    {
        let mut sc = scene(&[chill]);
        sc.card(controller, Battlefield, "Test Ice Fog");
        let id = sc.card(target, Battlefield, "Test Shard Sentry");
        sc.card(A, Hand, "Test Bright Stone");
        let mut s = Script::new(sc.build());
        s.cast("Test Bright Stone")
            .target_object(id)
            .pay()
            .pass_all();
        assert_eq!(
            s.st.object(id).counters_of(MinusOne),
            if changed { 3 } else { 0 }
        );
        assert_eq!(s.st.object(id).damage_marked, if changed { 0 } else { 3 });
        assert!(
            !s.events
                .iter()
                .any(|e| matches!(e, Event::DamagePrevented { .. }))
        );
    }
}

#[test]
fn choose_between_prevention_and_counter_conversion_then_replay() {
    let shell = "Name:Test Green Glow\nManaCost:0\nTypes:Enchantment\n\
        R:Event$ DamageDone | ActiveZones$ Battlefield | ValidTarget$ Creature.YouCtrl | PreventionEffect$ True | ReplaceWith$ Dim | Description$ Text.\n\
        SVar:Dim:DB$ ReplaceDamage | Amount$ 2\nOracle:Text.";
    let mut sc = scene(&[shell]);
    let id = sc.card(B, Battlefield, "Test Ice Root");
    let glow = sc.card(B, Battlefield, "Test Green Glow");
    sc.card(A, Hand, "Test Bright Stone");
    let mut s = Script::new(sc.build());
    s.cast("Test Bright Stone")
        .target_object(id)
        .pay()
        .pass_all();
    assert_eq!(s.kind(), ChoiceKind::ChooseReplacement);
    assert_eq!(s.who(), B);
    let saved = save_json(&s.st);
    for (chosen, amount) in [(glow, 1), (id, 3)] {
        let mut x = Script::new(load_json(&saved).unwrap());
        x.pick(
            "first",
            |_, o| matches!(o,OptionDesc::Replacement{source,..} if *source==chosen),
        );
        assert_eq!(x.st.object(id).counters_of(PlusOne), amount);
        assert_eq!(x.st.object(id).damage_marked, 0);
    }
}

#[test]
fn mismatched_target_amount_and_extra_instructions_stay_blocked() {
    for card in [
        ROOT.replace("Card.Self", "Creature"),
        ROOT.replace("Card.Self", "Player"),
        ROOT.replace("CounterNum$ N", "CounterNum$ 1"),
        ROOT.replace(
            "ReplaceCount$DamageAmount",
            "ReplaceCount$DamageAmount/Twice",
        ),
        ROOT.replace("CounterNum$ N", "CounterNum$ N | SubAbility$ More"),
        ROOT.replace(
            "ValidTarget$ Card.Self",
            "ValidTarget$ Card.Self | ExecuteMode$ PerSource",
        ),
        ROOT.replace(
            "ValidTarget$ Card.Self",
            "ValidTarget$ Card.Self | Optional$ True",
        ),
    ] {
        assert!(!forge_test_blockers(&card).is_empty(), "{card}");
    }
}
