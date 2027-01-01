//! D-268. See docs/rules-notes/d268-prevention-counters.md.
use card_model::CounterKind::{MinusOne, PlusOne};
use engine_core::testing::Scenario;
use engine_core::turn::Step;
use engine_core::zones::Zone::*;
use engine_core::{ChoiceKind, Event, GameConfig, OptionDesc, PlayerId};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const ROOT: &str = "Name:Test Frost Root\nManaCost:0\nTypes:Creature Plant\nPT:0/8\n\
    R:Event$ DamageDone | ActiveZones$ Battlefield | PreventionEffect$ True | AlwaysReplace$ True | ValidTarget$ Card.Self | ReplaceWith$ Shed | Description$ Text.\n\
    SVar:Shed:DB$ RemoveCounter | Defined$ Self | CounterType$ P1P1 | CounterNum$ 1\nOracle:Text.";
const STONE: &str = "Name:Test Green Stone\nManaCost:0\nTypes:Instant\n\
    A:SP$ DealDamage | ValidTgts$ Any | NumDmg$ 3 | SpellDescription$ Text.\nOracle:Text.";
const SENTRY: &str =
    "Name:Test Glacier Sentry\nManaCost:0\nTypes:Creature Human\nPT:2/8\nK:Lifelink\nOracle:Text.";
const VEIL: &str = "Name:Test Quiet Veil\nManaCost:0\nTypes:Enchantment\n\
    R:Event$ DamageDone | ActiveZones$ Battlefield | PreventionEffect$ True | ValidTarget$ Creature.YouCtrl | ReplaceWith$ Veil | Description$ Text.\n\
    SVar:Veil:DB$ ReplaceDamage | Amount$ 1\nOracle:Text.";
fn scene(root: &str, extra: &[&str]) -> Scenario {
    let mut cards = vec![STONE, SENTRY, root];
    cards.extend_from_slice(extra);
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&cards, &[]),
        268,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 10);
    }
    sc
}
fn hit(s: &mut Script) {
    s.cast("Test Green Stone")
        .target("Test Frost Root")
        .pay()
        .pass_all();
}
fn prevented(s: &Script) -> u32 {
    s.events
        .iter()
        .map(|e| match e {
            Event::DamagePrevented { amount, .. } => *amount,
            _ => 0,
        })
        .sum()
}
fn multiple(sc: Scenario) -> Script {
    let mut s = Script::new(sc.build());
    for _ in 0..80 {
        match s.kind() {
            ChoiceKind::Priority if s.st.turn.step == Step::EndOfCombat => break,
            ChoiceKind::Priority => s.pass(),
            ChoiceKind::DeclareAttackers => s.pick("attack", |_, o| {
                matches!(o, OptionDesc::Attack { defender: B, .. })
            }),
            ChoiceKind::DeclareBlockers => {
                s.pick("block", |_, o| matches!(o, OptionDesc::Block { .. }))
            }
            ChoiceKind::ChooseReplacement => break,
            kind => panic!("{kind:?}"),
        };
    }
    s
}

#[test]
fn all_simultaneous_sources_pay_one_counter_unless_each_source_is_named() {
    // The base power stays at zero despite having counters.
    let root = ROOT.replace("PT:0/8", "PT:-2/8");
    for (formula, expected) in [
        (root.clone(), 1),
        (
            root.replace(
                "ValidTarget$",
                "ExecuteMode$ PerSource | ValidSource$ Creature | IsCombat$ True | ValidTarget$",
            ),
            0,
        ),
    ] {
        let mut sc = scene(&formula, &[]);
        let id = sc.card(A, Battlefield, "Test Frost Root");
        sc.counters(id, PlusOne, 2);
        sc.cards(
            B,
            Battlefield,
            &["Test Glacier Sentry", "Test Glacier Sentry"],
        );
        let s = multiple(sc);
        assert_eq!(s.st.object(id).counters_of(PlusOne), expected);
        assert_eq!(s.st.object(id).damage_marked, 0);
        assert_eq!(s.st.player(B).life, 40);
        assert_eq!(prevented(&s), 4);
    }
}

#[test]
fn preventing_damage_may_or_may_not_require_a_counter() {
    for conditional in [false, true] {
        let root = if conditional {
            ROOT.replace("Card.Self", "Card.Self+counters_GE1_P1P1")
        } else {
            ROOT.into()
        };
        let mut sc = scene(&root, &[]);
        let id = sc.card(B, Battlefield, "Test Frost Root");
        sc.counters(id, PlusOne, 1);
        sc.cards(A, Hand, &["Test Green Stone", "Test Green Stone"]);
        let mut s = Script::new(sc.build());
        hit(&mut s);
        assert_eq!(s.st.object(id).counters_of(PlusOne), 0);
        assert_eq!(s.st.object(id).damage_marked, 0);
        hit(&mut s);
        assert_eq!(
            s.st.object(id).damage_marked,
            if conditional { 3 } else { 0 }
        );
        assert_eq!(prevented(&s), if conditional { 3 } else { 6 });
    }
}

#[test]
fn prevention_removes_up_to_the_remaining_count() {
    let root = ROOT
        .replace("Card.Self", "Card.Self+counters_GE1_P1P1")
        .replace(
            "CounterNum$ 1",
            "CounterNum$ N\nSVar:N:ReplaceCount$DamageAmount",
        );
    for (before, after) in [(2, 0), (4, 1)] {
        let mut sc = scene(&root, &[]);
        let id = sc.card(B, Battlefield, "Test Frost Root");
        sc.counters(id, PlusOne, before);
        sc.card(A, Hand, "Test Green Stone");
        let mut s = Script::new(sc.build());
        hit(&mut s);
        assert_eq!(s.st.object(id).counters_of(PlusOne), after);
        assert_eq!(s.st.object(id).damage_marked, 0);
        assert_eq!(prevented(&s), 3);
    }
}

#[test]
fn pending_prevention_survives_an_intervening_choice_and_replay() {
    let root = ROOT
        .replace("RemoveCounter", "PutCounter")
        .replace("P1P1", "M1M1")
        .replace(
            "CounterNum$ 1",
            "CounterNum$ N\nSVar:N:ReplaceCount$DamageAmount",
        );
    let mut sc = scene(&root, &[VEIL]);
    let id = sc.card(A, Battlefield, "Test Frost Root");
    let veil = sc.card(A, Battlefield, "Test Quiet Veil");
    sc.cards(
        B,
        Battlefield,
        &["Test Glacier Sentry", "Test Glacier Sentry"],
    );
    let mut s = multiple(sc);
    assert_eq!(s.kind(), ChoiceKind::ChooseReplacement);
    s.pick(
        "first",
        |_, o| matches!(o,OptionDesc::Replacement{source,..} if *source==id),
    );
    assert_eq!(s.kind(), ChoiceKind::ChooseReplacement);
    assert_eq!(s.st.object(id).counters_of(MinusOne), 0);
    let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
    for play in [&mut s, &mut replay] {
        play.pick(
            "other",
            |_, o| matches!(o,OptionDesc::Replacement{source,..} if *source==veil),
        );
        assert_eq!(play.st.object(id).counters_of(MinusOne), 3);
        assert_eq!(play.st.object(id).damage_marked, 0);
    }
    assert_eq!(s.st.state_hash(), replay.st.state_hash());
}

#[test]
fn a_lasting_effect_uses_the_remembered_creature_and_counter_replacements() {
    let shield = "Name:Test Growing Sky\nManaCost:0\nTypes:Instant\n\
        A:SP$ Effect | ValidTgts$ Creature | ReplacementEffects$ Sky | RememberObjects$ Targeted | SpellDescription$ Text.\n\
        SVar:Sky:Event$ DamageDone | ValidTarget$ Card.IsRemembered | PreventionEffect$ True | ReplaceWith$ Add | Description$ Text.\n\
        SVar:Add:DB$ PutCounter | Defined$ ReplacedTarget | CounterType$ P1P1 | CounterNum$ N\n\
        SVar:N:ReplaceCount$DamageAmount\nOracle:Text.";
    let doubler = "Name:Test Tall Clouds\nManaCost:0\nTypes:Enchantment\n\
        R:Event$ AddCounter | ActiveZones$ Battlefield | ValidCard$ Permanent.YouCtrl+inZoneBattlefield | EffectOnly$ True | ReplaceWith$ Clouds | Description$ Text.\n\
        SVar:Clouds:DB$ ReplaceCounter | ChooseCounter$ True | Amount$ Total\nSVar:Total:ReplaceCount$CounterNum/Twice\nOracle:Text.";
    let mut sc = scene(shield, &[doubler]);
    let id = sc.card(B, Battlefield, "Test Glacier Sentry");
    sc.card(B, Battlefield, "Test Tall Clouds");
    sc.cards(A, Hand, &["Test Green Stone", "Test Growing Sky"]);
    let mut s = Script::new(sc.build());
    s.cast("Test Growing Sky")
        .target_object(id)
        .pay()
        .pass_all();
    s.cast("Test Green Stone")
        .target_object(id)
        .pay()
        .pass_all();
    assert_eq!(s.st.object(id).counters_of(PlusOne), 6);
    assert_eq!(s.st.object(id).damage_marked, 0);
    assert_eq!(prevented(&s), 3);
}

#[test]
fn reject_other_amounts_objects_and_extra_actions() {
    for card in [
        ROOT.replace("CounterNum$ 1", "CounterNum$ 2"),
        ROOT.replace("Card.Self", "Player"),
        ROOT.replace("Card.Self", "Creature"),
        ROOT.replace("Card.Self", "Card.Self+tapped"),
        ROOT.replace("Defined$ Self", "Defined$ Equipped"),
        ROOT.replace("AlwaysReplace$ True", "ExecuteMode$ Strange"),
        ROOT.replace("CounterNum$ 1", "CounterNum$ 1 | SubAbility$ More"),
    ] {
        assert!(!forge_test_blockers(&card).is_empty(), "{card}");
    }
}

#[test]
fn printed_and_granted_absorb_each_apply_again_on_later_damage() {
    let crab =
        "Name:Test Shale Crab\nManaCost:0\nTypes:Creature Crab\nPT:0/7\nK:Absorb:1\nOracle:Text.";
    let nest = "Name:Test Shale Cave\nManaCost:0\nTypes:Enchantment\n\
        S:Mode$ Continuous | Affected$ Creature.Crab | AddKeyword$ Absorb:1 | Description$ Text.\nOracle:Text.";
    let mut sc = scene(crab, &[nest]);
    let id = sc.card(B, Battlefield, "Test Shale Crab");
    sc.card(A, Battlefield, "Test Shale Cave");
    sc.cards(A, Hand, &["Test Green Stone", "Test Green Stone"]);
    let mut s = Script::new(sc.build());
    for damage in 1..=2 {
        s.cast("Test Green Stone")
            .target_object(id)
            .pay()
            .pass_all();
        assert_eq!(s.kind(), ChoiceKind::ChooseReplacement);
        assert_eq!(s.who(), B);
        s.respond(engine_core::Response::Pick(vec![0]));
        assert_eq!(s.st.object(id).damage_marked, damage);
        assert_eq!(prevented(&s), 2 * damage);
    }
    for unsupported in ["Absorb:X", "Absorb:1:2", "Absorb:-1"] {
        assert!(!forge_test_blockers(&nest.replace("Absorb:1", unsupported)).is_empty());
    }
}
