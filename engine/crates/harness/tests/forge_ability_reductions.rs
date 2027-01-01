//! D-232. See docs/rules-notes/d232-ability-costs.md.
use engine_core::stack::Target;
use engine_core::testing::Scenario;
use engine_core::turn::Step;
use engine_core::zones::Zone::{Battlefield, Graveyard, Hand};
use harness::script::Script;
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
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
use engine_core::{ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId};
const EQUIP: &str =
    "Name:Test Buckle\nManaCost:1\nTypes:Artifact Equipment\nK:Equip:3\nOracle:Text.";
const KNIGHT: &str = "Name:Test Knight\nManaCost:W\nTypes:Creature Knight\nPT:2/2\nS:Mode$ ReduceCost | ValidTarget$ Card.Self | ValidSpell$ Activated.Equip | Activator$ You | Amount$ 2 | Description$ Text.\nOracle:Text.";
const STEWARD: &str = "Name:Test Steward\nManaCost:U\nTypes:Creature Human\nPT:2/2\nS:Mode$ ReduceCost | Type$ Ability | ValidCard$ Artifact.YouCtrl | AffectedZone$ Battlefield | Amount$ 2 | MinMana$ 1 | Description$ Text.\nOracle:Text.";
const SQUIRE: &str = "Name:Test Squire\nManaCost:1\nTypes:Creature Scout\nPT:2/2\nOracle:";

fn setup(extra: &[&str], islands: usize) -> Scenario {
    let mut all = vec![EQUIP, KNIGHT, STEWARD, SQUIRE];
    all.extend_from_slice(extra);
    let mut sc = Scenario::new(GameConfig::commander(2), forge_test_catalog(&all, &[]), 232);
    for p in [A, B] {
        sc.library(p, "Forest", 12);
    }
    sc.cards(A, Battlefield, &vec!["Island"; islands]);
    sc.turn(A, Step::PrecombatMain);
    sc
}
fn offered(s: &Script, id: ObjectId) -> bool {
    s.has(|_, o| matches!(o,OptionDesc::ActivateAbility{source,..} if *source==id))
}
fn tool(cost: &str) -> String {
    format!(
        "Name:Test Bottle\nManaCost:1\nTypes:Artifact\nA:AB$ GainLife | Cost$ {cost} | LifeAmount$ 2 | SpellDescription$ Text.\nOracle:Text."
    )
}

#[test]
fn cr_702_6_discounts_cannot_combine_for_two_targets() {
    for n in 0..=1 {
        let mut sc = setup(&[], n);
        let tool = sc.card(A, Battlefield, "Test Buckle");
        let k1 = sc.card(A, Battlefield, "Test Knight");
        let k2 = sc.card(A, Battlefield, "Test Knight");
        sc.card(A, Battlefield, "Test Squire");
        let mut s = Script::new(sc.build());
        assert_eq!(offered(&s, tool), n == 1);
        if n != 0 {
            s.activate("Test Buckle");
            assert_eq!(targets(&s), [k1, k2]);
            let mut s = Script::new(load_json(&save_json(&s.st)).unwrap());
            s.target_object(k2).pay().pass_all();
            assert_eq!(s.st.object(tool).attached_to, Some(k2));
            assert_eq!(tapped(&s), 1);
        }
    }
}
#[test]
fn cr_601_2f_equipment_can_have_a_discount_for_colorless_targets() {
    let own=EQUIP.replace("Buckle","Clasp").replace("Oracle:","S:Mode$ ReduceCost | ValidTarget$ Creature.Colorless | ValidSpell$ Activated.Equip | Amount$ 2 | ValidCard$ Card.Self | Description$ Text.\nOracle:");
    for colored in [true, false] {
        let mut sc = setup(&[&own], 3);
        let tool = sc.card(A, Battlefield, "Test Clasp");
        let a = sc.card(A, Battlefield, "Test Steward");
        let b = sc.card(A, Battlefield, "Test Squire");
        let mut s = Script::new(sc.build());
        s.activate("Test Clasp");
        let t = if colored { a } else { b };
        s.target_object(t).pay().pass_all();
        assert_eq!(s.st.object(tool).attached_to, Some(t));
        assert_eq!(tapped(&s), usize::from(colored));
    }
}
#[test]
fn cr_602_activation_cost_cannot_reduce_below_one_or_raise_zero() {
    for (cost, n, ok, paid) in [
        ("2", 0, false, 0),
        ("2", 1, true, 1),
        ("0", 0, true, 0),
        ("2 U", 1, true, 1),
        ("2 G", 2, false, 0),
    ] {
        let mut sc = setup(&[&tool(cost)], n);
        sc.card(A, Battlefield, "Test Steward");
        let id = sc.card(A, Battlefield, "Test Bottle");
        let mut s = Script::new(sc.build());
        assert_eq!(offered(&s, id), ok);
        if ok {
            s.activate("Test Bottle").pay().pass_all();
            assert_eq!(tapped(&s), paid);
            assert_eq!(s.st.player(A).life, 42);
        }
    }
}
#[test]
fn cr_601_2f_generic_minimum_applies_after_phyrexian_payment_choice() {
    for (cost, n, ok) in [("1 UP", 0, false), ("1 UP", 1, true), ("UP", 0, true)] {
        let mut sc = setup(&[&tool(cost)], n);
        sc.card(A, Battlefield, "Test Steward");
        let id = sc.card(A, Battlefield, "Test Bottle");
        let mut s = Script::new(sc.build());
        assert_eq!(offered(&s, id), ok);
        if ok {
            s.activate("Test Bottle");
            if n > 0 {
                s.pick(
                    "pay life",
                    |_, o| matches!(o,OptionDesc::PhyrexianMana{choice} if choice.life==2),
                );
            }
            s.pay().pass_all();
            assert_eq!(s.st.player(A).life, 40);
            assert_eq!(tapped(&s), n);
        }
    }
}
#[test]
fn cr_601_2b_chosen_x_still_has_a_minimum() {
    for (n, x) in [(0, 0), (1, 3)] {
        let tool = tool("X T")
            .replace("LifeAmount$ 2", "LifeAmount$ X")
            .replace("Oracle:", "SVar:X:Count$xPaid\nOracle:");
        let mut sc = setup(&[&tool], n);
        sc.card(A, Battlefield, "Test Steward");
        sc.card(A, Battlefield, "Test Bottle");
        let mut s = Script::new(sc.build());
        s.activate("Test Bottle");
        assert_eq!(s.kind(), ChoiceKind::ChooseX);
        s.x(x).pay().pass_all();
        assert_eq!(s.st.player(A).life, 40 + x as i32);
        assert_eq!(tapped(&s), n);
    }
}
#[test]
fn cr_605_3_discounted_mana_activation_must_work_in_planning_and_payment() {
    let lens = "Name:Test Lens\nManaCost:2\nTypes:Artifact\nA:AB$ Mana | Cost$ 3 T | Produced$ U R | SpellDescription$ Text.\nOracle:Text.";
    let spell = "Name:Test Ring\nManaCost:U R\nTypes:Artifact\nOracle:";
    for n in 0..=1 {
        let mut sc = setup(&[lens, spell], n);
        sc.card(A, Battlefield, "Test Steward");
        let source = sc.card(A, Battlefield, "Test Lens");
        sc.card(A, Hand, "Test Ring");
        let mut s = Script::new(sc.build());
        assert_eq!(s.can_cast("Test Ring"), n == 1);
        if n != 0 {
            s.cast("Test Ring").pay().pass_all();
            assert_eq!(tapped(&s), 1);
            assert!(s.st.object(source).tapped);
            assert!(s.find(A, Battlefield, "Test Ring").is_some());
        }
    }
}
#[test]
fn cr_702_29_cycling_uses_its_own_keyword() {
    let cycle = "Name:Test Wheel\nManaCost:1\nTypes:Artifact\nK:Cycling:2\nOracle:Text.";
    let reducer = "Name:Test Rack\nManaCost:1\nTypes:Artifact\nS:Mode$ ReduceCost | ValidCard$ Card | ValidSpell$ Activated.Cycling | Activator$ You | Amount$ 2 | Description$ Text.\nOracle:Text.";
    for who in [A, B] {
        let mut sc = setup(&[cycle, reducer, &tool("1 T")], 0);
        sc.card(who, Battlefield, "Test Rack");
        let card = sc.card(A, Hand, "Test Wheel");
        let bottle = sc.card(A, Battlefield, "Test Bottle");
        let mut s = Script::new(sc.build());
        assert_eq!(offered(&s, card), who == A);
        assert!(!offered(&s, bottle));
        if who == A {
            s.activate("Test Wheel").pay().pass_all();
            assert!(s.find(A, Hand, "Forest").is_some());
        }
    }
}

#[test]
fn cr_109_4_graveyard_needs_our_own_commander_on_the_field() {
    let def = "Name:Test Bridge\nManaCost:2\nTypes:Artifact\nS:Mode$ ReduceCost | ValidCard$ Card.YouOwn | Type$ Ability | Amount$ 2 | MinMana$ 1 | AffectedZone$ Graveyard | IsPresent$ Card.IsCommander+YouOwn+YouCtrl | Description$ Text.\nOracle:Text.";
    let bottle = tool("3 ExileFromGrave<1/CARDNAME>")
        .replace("LifeAmount$", "ActivationZone$ Graveyard | LifeAmount$");
    for commander in [A, B] {
        let mut sc = setup(&[def, &bottle], 1);
        sc.card(A, Battlefield, "Test Bridge");
        sc.commander(commander, Battlefield, "Test Squire");
        let id = sc.card(A, Graveyard, "Test Bottle");
        let mut s = Script::new(sc.build());
        assert_eq!(offered(&s, id), commander == A);
        if commander == A {
            s.activate("Test Bottle").pay().pass_all();
            assert_eq!(tapped(&s), 1);
        }
    }
}
#[test]
fn cr_708_face_down_spell_uses_creature_characteristics() {
    let def = "Name:Test Lamp\nManaCost:1\nTypes:Artifact\nS:Mode$ ReduceCost | ValidCard$ Creature | ValidSpell$ Spell.isCastFaceDown | Activator$ You | Amount$ 1 | Description$ Text.\nOracle:Text.";
    let land = "Name:Test Hollow\nManaCost:no cost\nTypes:Land\nK:Morph:1\nOracle:Text.";
    let mut sc = setup(&[def, land], 2);
    sc.card(A, Battlefield, "Test Lamp");
    let id = sc.card(A, Hand, "Test Hollow");
    let mut s = Script::new(sc.build());
    s.pick(
        "cast face down",
        |_, o| matches!(o,OptionDesc::CastFaceDown{card,..} if *card==id),
    )
    .pay()
    .pass_all();
    assert_eq!(tapped(&s), 2);
}
#[test]
fn unsupported_ability_discounts_stay_blocked() {
    for text in [
        KNIGHT.replace("Activated.Equip", "Activated"),
        KNIGHT.replace("Card.Self", "Creature.YouCtrl"),
        KNIGHT.replace("Activator$ You", "Activator$ Opponent"),
        STEWARD.replace("MinMana$ 1", "MinMana$ 2"),
        STEWARD.replace("Amount$ 2", "Amount$ 0"),
        STEWARD.replace("Amount$ 2", "Amount$ X"),
        STEWARD.replace("Amount$ 2", "Amount$ 2 | ValidTarget$ Card.Self"),
        STEWARD.replace("Battlefield", "Battlefield,Hand"),
    ] {
        assert!(!forge_test_blockers(&text).is_empty(), "{text}");
    }
}

#[test]
fn cr_702_6_nonkeyword_attach_ability_is_ineligible() {
    let attach=EQUIP.replace("Buckle","Loop").replace("K:Equip:3","A:AB$ Attach | Cost$ 3 | ValidTgts$ Creature.YouCtrl | SorcerySpeed$ True | SpellDescription$ Text.");
    let mut sc = setup(&[&attach], 1);
    sc.card(A, Battlefield, "Test Knight");
    let equip = sc.card(A, Battlefield, "Test Buckle");
    let other = sc.card(A, Battlefield, "Test Loop");
    let s = Script::new(sc.build());
    assert!(offered(&s, equip));
    assert!(!offered(&s, other));
}

#[test]
fn cr_601_2g_removing_the_reducer_for_mana_cannot_reprice_the_activation() {
    let reducer=STEWARD.replace("Steward","Mechanic").replace("Amount$ 2","Amount$ X").replace("Oracle:","SVar:X:Count$CardPower\nA:AB$ Mana | Cost$ Sac<1/CARDNAME> | Produced$ G | SpellDescription$ Text.\nOracle:");
    let mut sc = setup(&[&reducer, &tool("3")], 0);
    sc.card(A, Battlefield, "Test Mechanic");
    sc.card(A, Battlefield, "Test Bottle");
    let mut s = Script::new(sc.build());
    s.activate("Test Bottle").pay().pass_all();
    assert!(s.find(A, Graveyard, "Test Mechanic").is_some());
    assert_eq!(s.st.player(A).life, 42);
}

#[test]
fn cr_605_unrestricted_reduction_can_fully_pay_a_mana_activation() {
    let lens = "Name:Test Lens\nManaCost:2\nTypes:Artifact\nA:AB$ Mana | Cost$ 2 T | Produced$ U | SpellDescription$ Text.\nOracle:Text.";
    let cheap = STEWARD
        .replace("Steward", "Keeper")
        .replace(" | MinMana$ 1", "");
    let mut sc = setup(&[lens, &cheap], 0);
    sc.card(A, Battlefield, "Test Keeper");
    let source = sc.card(A, Battlefield, "Test Lens");
    let mut s = Script::new(sc.build());
    let blue = engine_core::mana::ManaType::Blue;
    s.tap("Test Lens", blue);
    assert!(s.st.object(source).tapped);
    assert_eq!(s.st.player(A).mana_pool.amounts[blue.index()], 1);
}

// D-688. A Class can grant an equip reduction as it levels up.
#[test]
fn level_granted_equip_reduction_works_only_while_the_class_provides_it() {
    let school = "Name:Test Harness School\nManaCost:2\nTypes:Enchantment Class\n\
     K:Class:2:0:AddStaticAbility$ Price\n\
     SVar:Price:Mode$ ReduceCost | ValidCard$ Card | ValidSpell$ Activated.Equip | Activator$ You | Amount$ 2 | Secondary$ True | Description$ Text.\n\
     K:Class:3:0:AddTrigger$ Lesson\n\
     SVar:Lesson:Mode$ Attacks | ValidCard$ Creature.YouCtrl | TriggerZones$ Battlefield | Execute$ Pull | Secondary$ True | TriggerDescription$ Text.\n\
     SVar:Pull:DB$ MustBlock | ValidTgts$ Creature | TargetMin$ 0 | TargetMax$ 1 | DefinedAttacker$ TriggeredAttackerLKICopy | BlockAllDefined$ True | Duration$ UntilEndOfCombat\nOracle:Text.";
    let scrap = "Name:Test Scrap\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Permanent | SpellDescription$ Text.\nOracle:Destroy target permanent.";
    let mut sc = setup(&[school, scrap], 1);
    let class = sc.card(A, Battlefield, "Test Harness School");
    let buckle = sc.card(A, Battlefield, "Test Buckle");
    sc.card(A, Battlefield, "Test Squire");
    sc.card(A, engine_core::zones::Zone::Hand, "Test Scrap");
    let mut s = Script::new(sc.build());
    assert!(!offered(&s, buckle));
    s.activate("Test Harness School").pass_all();
    assert!(offered(&s, buckle));
    s.activate("Test Harness School").pass_all();
    assert!(offered(&s, buckle));
    s.cast("Test Scrap").target_object(class).pay().pass_all();
    assert!(!offered(&s, buckle));
}
