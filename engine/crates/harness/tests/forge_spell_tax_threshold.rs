//! D-2132. A noncreature tax measured on the stack and "you or another".
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, Primitive, testing::Scenario, turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const TAX: &str = "Name:Test Ridge Guard\nManaCost:0\nTypes:Creature Giant\nPT:1/4\n\
S:Mode$ RaiseCost | ValidCard$ Card.nonCreature+cmcGE4 | Type$ Spell | Activator$ Opponent | Amount$ 2 | Description$ Text.\nOracle:Text.";
const REDUCE: &str = "Name:Test Ridge Voucher\nManaCost:0\nTypes:Artifact\n\
S:Mode$ ReduceCost | ValidCard$ Card.cmcGE5 | Type$ Spell | Activator$ You | Amount$ 4 | Description$ Text.\nOracle:Text.";
const SHIELD: &str = "Name:Test Ridge Wall\nManaCost:0\nTypes:Artifact Creature Wall\nPT:2/5\n\
R:Event$ DamageDone | ActiveZones$ Battlefield | ValidSource$ Card.OppCtrl,Emblem.OppCtrl | ValidTarget$ You,Permanent.YouCtrl | ReplaceWith$ Protect | PreventionEffect$ True | Description$ Text.\n\
SVar:Protect:DB$ ReplaceDamage | Amount$ 1\n\
T:Mode$ BecomesTarget | ValidSource$ SpellAbility.OppCtrl | ValidTarget$ You,Permanent.YouCtrl+Other+inZoneBattlefield | TriggerZones$ Battlefield | Execute$ Tax | TriggerDescription$ Text.\n\
SVar:Tax:DB$ Counter | Defined$ TriggeredSourceSA | UnlessCost$ 1 | UnlessPayer$ TriggeredSourceSAController\nOracle:Text.";
const HIT: &str = "Name:Test Ridge Hail\nManaCost:0\nTypes:Instant\nA:SP$ DealDamage | ValidTgts$ Any | NumDmg$ 2 | SpellDescription$ Text.\nOracle:Text.";
const ROD: &str = "Name:Test Ridge Rod\nManaCost:0\nTypes:Artifact\nA:AB$ DealDamage | Cost$ T | ValidTgts$ Any | NumDmg$ 2 | SpellDescription$ Text.\nOracle:Text.";
const CUB: &str = "Name:Test Ridge Bear\nManaCost:4\nTypes:Creature Bear\nPT:2/3\nOracle:";
const ALT: &str = "Name:Test Ridge Rest\nManaCost:4\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 1 | SpellDescription$ Text.\n\
S:Mode$ AlternativeCost | ValidSA$ Spell.Self | EffectZone$ All | Cost$ 0 | Description$ Text.\nOracle:Text.";
const TWIN: &str = "Name:Test Ridge Cat\nManaCost:3\nTypes:Creature Cat\nPT:1/1\nAlternateMode:Modal\nOracle:\n\nALTERNATE\n\nName:Test Ridge Song\nManaCost:4\nTypes:Sorcery\nA:SP$ GainLife | LifeAmount$ 2 | SpellDescription$ Text.\nOracle:Text.";
const PULSE: &str = "Name:Test Ridge Pulse\nManaCost:X G\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ X | SpellDescription$ Text.\nSVar:X:Count$xPaid\nOracle:Text.";
fn scene(pulse: &str, lands: usize) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(&[TAX, REDUCE, SHIELD, HIT, ROD, CUB, ALT, TWIN, pulse], &[]),
        2132,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Island", 8);
    }
    sc.cards(A, Battlefield, &vec!["Forest"; lands]);
    sc.cards(
        A,
        Hand,
        &[
            "Test Ridge Pulse",
            "Test Ridge Rest",
            "Test Ridge Bear",
            "Test Ridge Cat",
            "Test Ridge Hail",
        ],
    );
    sc.card(B, Battlefield, "Test Ridge Guard");
    sc
}
fn spent(s: &Script) -> u32 {
    s.st.object(s.st.stack[0].id).spent_to_cast.total()
}
#[test]
fn the_actual_face_and_mana_cost_determine_the_tax_even_for_a_free_alternative() {
    for n in [1, 2, 4, 5, 6] {
        let sc = scene(PULSE, n);
        let mut s = Script::new(sc.build());
        let tax = s.find(B, Battlefield, "Test Ridge Guard").unwrap();
        let text = rules_text(s.st.card_def(tax)).join(" ");
        assert!(
            text.contains("Noncreature spells your opponents cast with mana value 4 or greater"),
            "{text}"
        );
        assert_eq!(s.can_cast("Test Ridge Rest"), n >= 6);
        assert_eq!(s.can_cast_with("Test Ridge Rest"), n >= 2);
        assert_eq!(s.can_cast("Test Ridge Bear"), n >= 4);
        assert_eq!(s.can_cast("Test Ridge Cat"), n >= 3);
        assert_eq!(
            s.has(|_, o| matches!(o, OptionDesc::CastFace { face: 1, .. })),
            n >= 6
        );
        if n == 6 {
            s.cast_face("Test Ridge Song").pay();
            assert_eq!(spent(&s), 6);
        } else if n >= 2 {
            s.cast_with("Test Ridge Rest").pay();
            assert_eq!(spent(&s), 2);
        }
    }
}
#[test]
fn cr_202_3e_each_x_raises_the_value_but_the_tax_applies_once() {
    for (price, lands, max, spent_mana) in [
        ("X G", 4, 2, 3),
        ("X G", 5, 2, 3),
        ("X G", 6, 3, 6),
        ("X X G", 6, 1, 3),
        ("X X G", 7, 2, 7),
        ("X 3 G", 7, 1, 7),
    ] {
        let sc = scene(&PULSE.replace("X G", price), lands);
        let mut s = Script::new(sc.build());
        s.cast("Test Ridge Pulse");
        assert_eq!(
            s.decision().prim,
            Primitive::PickNumber { min: 0, max },
            "{price}, {lands}"
        );
        let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut replay] {
            g.x(max).pay();
            assert_eq!(spent(g), spent_mana);
            assert_eq!(
                g.count(|e| matches!(
                    e,
                    Event::SpellCast {
                        tax: 0,
                        player: A,
                        ..
                    }
                )),
                1
            );
            g.pass_all();
            assert_eq!(g.st.player(A).life, 20 + max as i32);
        }
        assert_eq!(s.st.state_hash(), replay.st.state_hash());
    }
}
#[test]
fn cr_601_2f_independent_tax_and_reduction_can_create_a_gap() {
    let mut sc = scene(PULSE, 3);
    sc.card(A, Battlefield, "Test Ridge Voucher");
    let mut s = Script::new(sc.build());
    s.cast("Test Ridge Pulse");
    let options = [0, 1, 2, 4].map(|value| OptionDesc::AnnounceX { value });
    assert_eq!(s.options(), options);
    s.x(4).pay();
    assert_eq!(spent(&s), 3);
    s.pass_all();
    assert_eq!(s.st.player(A).life, 24);
}
#[test]
fn multiple_opposing_increases_apply_once_each_and_ignore_your_own() {
    let mut sc = scene(PULSE, 8);
    sc.card(B, Battlefield, "Test Ridge Guard");
    sc.card(A, Battlefield, "Test Ridge Guard");
    let mut s = Script::new(sc.build());
    s.cast("Test Ridge Pulse").x(3).pay();
    assert_eq!(spent(&s), 8);
}
#[test]
fn targeting_the_source_itself_skips_the_trigger_but_still_prevents_damage() {
    let mut sc = scene(PULSE, 1);
    let wall = sc.card(B, Battlefield, "Test Ridge Wall");
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(wall)).join(" ");
    assert!(
        text.contains("you or another permanent you control"),
        "{text}"
    );
    s.cast("Test Ridge Hail").target_object(wall);
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all();
    assert_eq!(s.st.object(wall).damage_marked, 1);
}
#[test]
fn the_player_and_other_permanents_trigger_for_spells_and_abilities() {
    for player in [false, true] {
        let mut sc = scene(PULSE, 1);
        sc.card(A, Battlefield, "Test Ridge Rod");
        sc.card(B, Battlefield, "Test Ridge Wall");
        let mut s = Script::new(sc.build());
        let guard = s.find(B, Battlefield, "Test Ridge Guard").unwrap();
        if player {
            s.cast("Test Ridge Hail").target_player(B);
        } else {
            s.activate("Test Ridge Rod").target_object(guard);
        }
        assert_eq!(s.st.stack.len(), 2);
        let id = s.st.stack[0].id;
        s.pass_all();
        assert_eq!(s.kind(), ChoiceKind::PayToSave { at_stake: id });
        if player {
            s.pick("pay", |_, o| matches!(o, OptionDesc::PayCost { .. }))
                .pay()
                .pass_all();
            assert_eq!(s.st.player(B).life, 19);
        } else {
            s.pick("decline", |_, o| *o == OptionDesc::Decline);
            assert_eq!(s.st.object(guard).damage_marked, 0);
        }
        assert!(s.st.stack.is_empty());
    }
}
#[test]
fn malformed_thresholds_or_different_targets_do_not_get_these_rules() {
    for bad in [
        TAX.replace("cmcGE4", "cmcGEX"),
        TAX.replace("cmcGE4", "cmcGE4+Red"),
        SHIELD.replace("Other+inZoneBattlefield", "Other+inZoneHand"),
        SHIELD.replace("Other+inZoneBattlefield", "Other+Red+inZoneBattlefield"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

#[test]
fn an_exact_x_target_must_be_payable_after_the_increase() {
    let reply = "Name:Test Ridge Pulse\nManaCost:X G\nTypes:Instant\nA:SP$ Counter | ValidTgts$ Card.cmcEQX | TargetType$ Spell | SpellDescription$ Text.\nSVar:X:Count$xPaid\nOracle:Text.";
    for lands in [5, 6, 7] {
        let mut sc = scene(reply, lands);
        sc.turn(B, Step::PrecombatMain);
        sc.cards(B, Battlefield, &["Forest"; 4]);
        sc.card(B, Hand, "Test Ridge Bear");
        let mut s = Script::new(sc.build());
        s.cast("Test Ridge Bear").pay().pass();
        assert_eq!(s.can_cast("Test Ridge Pulse"), lands == 7);
        if lands == 7 {
            let target = s.st.stack[0].id;
            s.cast("Test Ridge Pulse").x(4).target_object(target).pay();
            assert_eq!(s.st.object(s.st.stack[1].id).spent_to_cast.total(), 7);
            s.pass_all();
            assert!(s.st.stack.is_empty());
        }
    }
}
