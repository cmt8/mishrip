//! D-231. Invented scripts. See docs/rules-notes/d231-target-reductions.md.
use engine_core::stack::Target;
use engine_core::testing::Scenario;
use engine_core::turn::Step;
use engine_core::zones::Zone::{Battlefield, Graveyard, Hand};
use engine_core::{ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, Primitive, Response};
use harness::script::Script;
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const BLUE: &str = "Name:Test Pool Scout\nManaCost:U\nTypes:Creature Fish\nPT:1/3\nOracle:";
const RED: &str = "Name:Test Pool Drake\nManaCost:3 R\nTypes:Creature Drake\nPT:2/3\nOracle:";
const VEIL: &str =
    "Name:Test Pool Veil\nManaCost:U\nTypes:Creature Illusion\nPT:1/1\nK:Shroud\nOracle:Shroud";
const MANA: &str = "Name:Test Pool Key\nManaCost:1\nTypes:Artifact\nA:AB$ Mana | Cost$ T | Produced$ U | SpellDescription$ Text.\nOracle:Text.";

fn spell(effect: &str, valid: &str) -> String {
    format!(
        "Name:Test Pool Call\nManaCost:2 U\nTypes:Instant\nS:Mode$ ReduceCost | ValidCard$ Card.Self | Type$ Spell | EffectZone$ All | Amount$ 2 | ValidTarget$ {valid}\nA:SP$ {effect} | SpellDescription$ Text.\nOracle:Text."
    )
}

fn game(text: &str, islands: usize) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[BLUE, RED, VEIL, MANA, text], &[]),
        231,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 12);
    }
    sc.cards(A, Battlefield, &vec!["Island"; islands]);
    sc.card(A, Hand, "Test Pool Call");
    sc.turn(A, Step::PrecombatMain);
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

fn tapped(s: &Script) -> usize {
    s.st.zones
        .battlefield
        .iter()
        .filter(|&&id| {
            s.name(id) == "Island" && s.st.object(id).owner == A && s.st.object(id).tapped
        })
        .count()
}

#[test]
fn cr_601_2c_feasibility_needs_a_legal_qualifying_target_and_colored_mana() {
    let card = spell("Tap | ValidTgts$ Creature", "Creature.Blue");
    for (mana, has_blue, ok) in [
        (0, true, false),
        (1, false, false),
        (1, true, true),
        (3, false, true),
    ] {
        let mut sc = game(&card, mana);
        sc.card(B, Battlefield, "Test Pool Drake");
        sc.card(B, Battlefield, "Test Pool Veil");
        if has_blue {
            sc.card(B, Battlefield, "Test Pool Scout");
        }
        let s = Script::new(sc.build());
        assert_eq!(s.can_cast("Test Pool Call"), ok);
    }
}

#[test]
fn cr_601_2f_only_the_chosen_target_determines_the_total_cost() {
    let card = spell("Tap | ValidTgts$ Creature", "Creature.Blue");
    for (mana, choose, price) in [(1, true, 1), (3, true, 1), (3, false, 3)] {
        let mut sc = game(&card, mana);
        let red = sc.card(B, Battlefield, "Test Pool Drake");
        let blue = sc.card(B, Battlefield, "Test Pool Scout");
        let mut s = Script::new(sc.build());
        s.cast("Test Pool Call");
        assert_eq!(
            targets(&s),
            if mana == 1 {
                vec![blue]
            } else {
                vec![red, blue]
            }
        );
        let mut s = Script::new(load_json(&save_json(&s.st)).unwrap());
        let target = if choose { blue } else { red };
        s.target_object(target).pay().pass_all();
        assert_eq!(tapped(&s), price);
        assert!(s.st.object(target).tapped);
    }
}

#[test]
fn cr_601_2c_later_targets_can_earn_the_discount() {
    let card = spell(
        "Tap | ValidTgts$ Creature | SubAbility$ Next\nSVar:Next:DB$ Tap | ValidTgts$ Creature",
        "Creature.Blue",
    );
    for first_blue in [false, true] {
        let mut sc = game(&card, 1);
        let red = sc.card(A, Battlefield, "Test Pool Drake");
        let blue = sc.card(B, Battlefield, "Test Pool Scout");
        let mut s = Script::new(sc.build());
        s.cast("Test Pool Call");
        assert_eq!(targets(&s), vec![red, blue]);
        s.target_object(if first_blue { blue } else { red });
        assert_eq!(
            targets(&s),
            if first_blue {
                vec![red, blue]
            } else {
                vec![blue]
            }
        );
        s.target_object(if first_blue { red } else { blue })
            .pay()
            .pass_all();
        assert!(s.st.object(red).tapped && s.st.object(blue).tapped);
    }
}

#[test]
fn cr_115_3_optional_group_can_close_only_after_an_affordable_set() {
    let card = spell(
        "Tap | ValidTgts$ Creature | TargetMin$ 0 | TargetMax$ 2",
        "Creature.Blue",
    );
    for (mana, chosen) in [(1, 0), (1, 1), (3, 2)] {
        let mut sc = game(&card, mana);
        let red = sc.card(A, Battlefield, "Test Pool Drake");
        let blue = sc.card(B, Battlefield, "Test Pool Scout");
        let mut s = Script::new(sc.build());
        s.cast("Test Pool Call");
        assert_eq!(
            s.decision().prim,
            Primitive::PickN {
                min: usize::from(mana == 1),
                max: 1
            }
        );
        match chosen {
            0 => {
                s.target_object(red);
                assert_eq!(targets(&s), vec![blue]);
                assert_eq!(s.decision().prim, Primitive::PickN { min: 1, max: 1 });
                s.target_object(blue);
            }
            1 => {
                s.target_object(blue).respond(Response::Pick(vec![]));
            }
            _ => {
                s.respond(Response::Pick(vec![]));
            }
        }
        s.pay().pass_all();
        assert_eq!(tapped(&s), mana);
    }
}

#[test]
fn cr_601_2f_activating_mana_cannot_change_the_locked_cost() {
    let mut sc = game(
        &spell("Destroy | ValidTgts$ Artifact", "Artifact.untapped"),
        0,
    );
    let key = sc.card(A, Battlefield, "Test Pool Key");
    let mut s = Script::new(sc.build());
    s.cast("Test Pool Call").target_object(key).pay().pass_all();
    assert!(s.find(A, Graveyard, "Test Pool Key").is_some());
}

#[test]
fn cr_601_2b_an_announced_x_can_require_a_particular_target() {
    let mut sc = game(
        &spell(
            "DealDamage | ValidTgts$ Creature | NumDmg$ X",
            "Creature.Blue",
        )
        .replace("ManaCost:2 U", "ManaCost:X U\nSVar:X:Count$xPaid"),
        1,
    );
    sc.card(A, Battlefield, "Test Pool Drake");
    let blue = sc.card(B, Battlefield, "Test Pool Scout");
    let mut s = Script::new(sc.build());
    s.cast("Test Pool Call");
    assert_eq!(s.kind(), ChoiceKind::ChooseX);
    s.x(2);
    assert_eq!(targets(&s), vec![blue]);
    s.target_object(blue).pay().pass_all();
    assert_eq!(s.st.object(blue).damage_marked, 2);
}

#[test]
fn cr_109_2_qualifying_creature_card_in_a_graveyard() {
    let mut sc = game(
        &spell(
            "ChangeZone | Origin$ Graveyard | Destination$ Battlefield | ValidTgts$ Creature.YouOwn",
            "Creature.cmcLE2",
        ),
        1,
    );
    sc.card(A, Graveyard, "Test Pool Drake");
    let blue = sc.card(A, Graveyard, "Test Pool Scout");
    sc.card(B, Graveyard, "Test Pool Scout");
    let mut s = Script::new(sc.build());
    s.cast("Test Pool Call");
    assert_eq!(targets(&s), vec![blue]);
    s.target_object(blue).pay().pass_all();
    assert!(s.find(A, Battlefield, "Test Pool Scout").is_some());
}

#[test]
fn cr_115_5_a_spell_on_the_stack_can_qualify_but_never_itself() {
    for filter in ["Spell.Blue", "Spell.Creature"] {
        let mut sc = game(
            &spell("Counter | TargetType$ Spell | ValidTgts$ Card", filter),
            1,
        );
        sc.card(B, Hand, "Test Pool Scout");
        sc.card(B, Battlefield, "Island");
        sc.turn(B, Step::PrecombatMain);
        let mut s = Script::new(sc.build());
        s.cast("Test Pool Scout").pay().pass();
        s.cast("Test Pool Call");
        assert_eq!(targets(&s).len(), 1);
        s.target("Test Pool Scout").pay().pass_all();
        assert!(s.find(B, Graveyard, "Test Pool Scout").is_some());
    }
}

#[test]
fn reject_same_spell_with_dependent_or_unknown_price_tests() {
    let card = spell("Tap | ValidTgts$ Creature", "Creature.Blue");
    for text in [
        card.replace("Creature.Blue","Creature.UnknownProperty"),
        card.replace("Creature.Blue","Creature.Blue | UnlessValidTarget$ True"),
        card.replace("Amount$ 2","Amount$ X"),
        card.replace("Amount$ 2","Amount$ 0"),
        card.replace("Card.Self","Instant.YouCtrl"),
        card.replace("Tap | ValidTgts$ Creature","GainLife | LifeAmount$ 1"),
        card.replace("A:SP$", "S:Mode$ ReduceCost | ValidCard$ Card.Self | Type$ Spell | EffectZone$ All | Amount$ 1 | ValidTarget$ Creature.Red\nA:SP$"),
    ]{assert!(!forge_test_blockers(&text).is_empty(),"{text}");}
}

#[test]
fn cr_303_4a_aura_enchant_supplies_its_target() {
    let text = "Name:Test Pool Call\nManaCost:2 U\nTypes:Enchantment Aura\nK:Enchant:Creature\nS:Mode$ ReduceCost | ValidCard$ Card.Self | Type$ Spell | EffectZone$ All | Amount$ 2 | ValidTarget$ Creature.tapped\nOracle:Enchant creature";
    let mut sc = game(text, 1);
    let id = sc.card(A, Battlefield, "Test Pool Scout");
    sc.tapped(id);
    sc.card(B, Battlefield, "Test Pool Drake");
    let mut s = Script::new(sc.build());
    s.cast("Test Pool Call");
    assert_eq!(targets(&s), vec![id]);
    s.target_object(id).pay().pass_all();
    let aura = s.find(A, Battlefield, "Test Pool Call").unwrap();
    assert_eq!(s.st.object(aura).attached_to, Some(id));
}
