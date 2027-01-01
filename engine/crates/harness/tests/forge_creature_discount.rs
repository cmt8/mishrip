//! D-539. See docs/rules-notes/d539-creature-target-discount.md.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, Primitive, Response, player_view,
    stack::Target,
    testing::Scenario,
    turn::Step,
    zones::Zone::{Battlefield, Graveyard, Hand},
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Sky Chill";
const LAW: &str = "Name:Test Sky Law\nManaCost:2\nTypes:Enchantment\nS:Mode$ CantBeCast | ValidCard$ Card.cmcEven | Caster$ Opponent | Description$ Text.\nOracle:Text.";
const FAN: &str = "Name:Test Sky Fan\nManaCost:2\nTypes:Artifact\nS:Mode$ ReduceCost | ValidTarget$ Card.Creature | Activator$ You | Type$ Spell | Amount$ 2 | Description$ Text.\nOracle:Text.";
const WOLF: &str = "Name:Test Ridge Wolf\nManaCost:2 R\nTypes:Creature Wolf\nPT:2/2\nOracle:";
const FOX: &str = "Name:Test Ridge Fox\nManaCost:1 U\nTypes:Creature Fox\nPT:2/2\n\
 S:Mode$ RaiseCost | ValidTarget$ Card.Self | Activator$ Player.Opponent | Type$ Spell | Cost$ PayLife<3> | Description$ Text.\nOracle:Text.";
const SPELL: &str = "Name:Test Sky Chill\nManaCost:2 U\nTypes:Instant\nA:SP$ Tap | ValidTgts$ Permanent | SpellDescription$ Text.\nOracle:Text.";
fn setup(spell: &str, lands: usize) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[spell, FAN, WOLF, FOX, LAW], &[]),
        539,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 10);
    }
    sc.turn(A, Step::PrecombatMain);
    sc.card(A, Hand, NAME);
    sc.card(A, Battlefield, "Test Sky Fan");
    for _ in 0..lands {
        sc.card(A, Battlefield, "Island");
    }
    sc
}
fn targets(s: &Script) -> Vec<ObjectId> {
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
fn cr_601_2f_trade_the_life_charge_against_a_single_discount_and_save() {
    for (mana, life) in [(1, 2), (1, 4), (3, 2)] {
        let mut sc = setup(SPELL, mana);
        sc.life(A, life);
        let wolf = sc.card(B, Battlefield, "Test Ridge Wolf");
        let fox = sc.card(B, Battlefield, "Test Ridge Fox");
        let mut s = Script::new(sc.build());
        let fan = s.find(A, Battlefield, "Test Sky Fan").unwrap();
        assert!(
            rules_text(s.st.card_def(fan))
                .join(" ")
                .contains("target a creature")
        );
        s.cast(NAME);
        assert!(targets(&s).contains(&wolf));
        assert_eq!(targets(&s).contains(&fox), life >= 3);
        assert_eq!(targets(&s).contains(&fan), mana == 3);
        let mut s = Script::new(load_json(&save_json(&s.st)).unwrap());
        let id = if mana == 3 {
            fan
        } else if life >= 3 {
            fox
        } else {
            wolf
        };
        s.target_object(id).pay();
        assert_eq!(
            player_view(&s.st, B).stack[0].spent_to_cast.total(),
            mana as u32
        );
        assert_eq!(s.st.player(A).life, life - if id == fox { 3 } else { 0 });
        s.pass_all();
        assert!(s.st.object(id).tapped);
    }
}

#[test]
fn cr_109_2_aura_targets_count_and_creature_cards_do_not() {
    let aura = "Name:Test Sky Chill\nManaCost:2 U\nTypes:Enchantment Aura\nK:Enchant:Creature\nOracle:Enchant creature";
    let other = "Name:Test Sky Chill\nManaCost:2 U\nTypes:Instant\nA:SP$ ChangeZone | ValidTgts$ Creature | Origin$ Graveyard | Destination$ Exile | SpellDescription$ Text.\nOracle:Text.";
    for script in [aura, other] {
        let mut sc = setup(script, 1);
        let wolf = sc.card(B, Battlefield, "Test Ridge Wolf");
        sc.card(B, Graveyard, "Test Ridge Wolf");
        let mut s = Script::new(sc.build());
        assert_eq!(s.can_cast(NAME), script == aura);
        if script == aura {
            s.cast(NAME).target_object(wolf).pay().pass_all();
            assert!(s.find(A, Battlefield, NAME).is_some());
        }
    }
}

#[test]
fn cr_115_3_two_distinct_discounts_need_enough_target_slots() {
    let spell=SPELL.replace("ManaCost:2 U","ManaCost:4 U").replace("A:SP$","S:Mode$ ReduceCost | ValidCard$ Card.Self | Type$ Spell | EffectZone$ All | Amount$ 2 | ValidTarget$ Artifact\nA:SP$");
    for group in [false, true] {
        let script = if group {
            spell.replace("Permanent", "Permanent | TargetMin$ 2 | TargetMax$ 2")
        } else {
            spell.clone()
        };
        let mut sc = setup(&script, 1);
        let wolf = sc.card(B, Battlefield, "Test Ridge Wolf");
        let mut s = Script::new(sc.build());
        assert_eq!(s.can_cast(NAME), group);
        if group {
            let fan = s.find(A, Battlefield, "Test Sky Fan").unwrap();
            s.cast(NAME);
            assert_eq!(targets(&s), vec![fan, wolf]);
            s.target_object(wolf);
            assert_eq!(targets(&s), vec![fan]);
            s.target_object(fan).pay().pass_all();
            assert!(s.st.object(wolf).tapped && s.st.object(fan).tapped);
        }
    }
}

#[test]
fn cr_601_2b_target_count_x_can_need_a_positive_minimum() {
    for min in ["0", "X"] {
        let text = format!(
            "Name:Test Sky Chill\nManaCost:X 1 U\nTypes:Instant\nA:SP$ Tap | ValidTgts$ Creature | TargetMin$ {min} | TargetMax$ X | SpellDescription$ Text.\nSVar:X:Count$xPaid\nOracle:Text."
        );
        let mut sc = setup(&text, 1);
        assert!(!Script::new(sc.build()).can_cast(NAME));
        sc = setup(&text, 1);
        let wolf = sc.card(B, Battlefield, "Test Ridge Wolf");
        let mut s = Script::new(sc.build());
        s.cast(NAME);
        assert_eq!(s.decision().prim, Primitive::PickNumber { min: 1, max: 1 });
        s.respond(Response::Number(1));
        assert_eq!(s.decision().prim, Primitive::PickN { min: 1, max: 1 });
        s.target_object(wolf).pay().pass_all();
        assert!(s.st.object(wolf).tapped);
    }
}

#[test]
fn cr_601_2b_an_extra_mode_can_supply_the_discount() {
    let text = "Name:Test Sky Chill\nManaCost:2 U\nTypes:Instant\n\
     A:SP$ Charm | Choices$ Heal,Cool | MinCharmNum$ 1 | CharmNum$ 2\n\
     SVar:Heal:DB$ GainLife | LifeAmount$ 1 | SpellDescription$ Text.\n\
     SVar:Cool:DB$ Tap | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
    let mut sc = setup(text, 1);
    let wolf = sc.card(B, Battlefield, "Test Ridge Wolf");
    let mut s = Script::new(sc.build());
    s.cast(NAME)
        .pick("heal", |_, o| matches!(o, OptionDesc::Mode { index: 0 }));
    assert_eq!(s.kind(), ChoiceKind::ChooseModes);
    assert_eq!(s.decision().prim, Primitive::PickN { min: 1, max: 1 });
    s.respond(Response::Pick(vec![0]))
        .target_object(wolf)
        .pay()
        .pass_all();
    assert!(s.st.object(wolf).tapped);
    assert_eq!(s.st.player(A).life, 41);
}

#[test]
fn cr_601_2f_independent_sources_stack_once_each_with_strive() {
    let text = "Name:Test Sky Chill\nManaCost:4 U\nTypes:Instant\nK:Strive:1 U\n\
     A:SP$ Tap | ValidTgts$ Creature | TargetMin$ 0 | TargetMax$ N | SpellDescription$ Text.\n\
     SVar:N:Count$Valid Creature\nOracle:Text.";
    for n in [1, 2, 3] {
        let mut sc = setup(text, n);
        sc.card(A, Battlefield, "Test Sky Fan");
        let wolf = sc.card(B, Battlefield, "Test Ridge Wolf");
        let wolf2 = sc.card(B, Battlefield, "Test Ridge Wolf");
        let mut s = Script::new(sc.build());
        s.cast(NAME);
        assert_eq!(s.decision().prim, Primitive::PickN { min: 1, max: 1 });
        s.target_object(wolf);
        if n < 3 {
            assert_eq!(s.kind(), ChoiceKind::PayMana);
        } else {
            s.target_object(wolf2);
        }
        s.pay();
        assert_eq!(
            player_view(&s.st, B).stack[0].spent_to_cast.total(),
            if n == 3 { 3 } else { 1 }
        );
    }
}

#[test]
fn reject_unpriced_variants() {
    for script in [
        FAN.replace("Card.Creature", "Card.Artifact"),
        FAN.replace("Amount$ 2", "Amount$ X"),
        FAN.replace("Activator$ You", "Activator$ Opponent"),
        FAN.replace("Amount$ 2", "Amount$ 2 | ValidCard$ Sorcery"),
    ] {
        assert!(!forge_test_blockers(&script).is_empty(), "{script}");
    }
}

#[test]
fn cr_601_2e_mana_value_checks_must_still_see_the_announced_x() {
    for x in [1, 2] {
        let spell = format!(
            "Name:Test Sky Chill\nManaCost:X {x} U\nTypes:Instant\nA:SP$ Tap | ValidTgts$ Creature | TargetMin$ X | TargetMax$ X | SpellDescription$ Text.\nSVar:X:Count$xPaid\nOracle:Text."
        );
        let mut sc = setup(&spell, 1);
        sc.card(B, Battlefield, "Test Sky Law");
        let first = sc.card(B, Battlefield, "Test Ridge Wolf");
        let second = sc.card(B, Battlefield, "Test Ridge Wolf");
        if x == 2 {
            sc.card(A, Battlefield, "Test Sky Fan");
        }
        let mut s = Script::new(sc.build());
        s.cast(NAME);
        assert_eq!(s.options(), [OptionDesc::AnnounceX { value: x }]);
        s.respond(Response::Pick(vec![0])).target_object(first);
        if x == 2 {
            s.target_object(second);
        }
        s.pay().pass_all();
        assert!(s.st.object(first).tapped);
        assert_eq!(s.st.object(second).tapped, x == 2);
    }
}
