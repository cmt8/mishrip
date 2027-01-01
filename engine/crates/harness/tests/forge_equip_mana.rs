//! D-1342. Equip is a property of the activation.
use card_model::{AbilityDef, describe::rules_text};
use engine_core::{
    GameConfig, ObjectId, OptionDesc, PlayerId, mana::ManaType, testing::Scenario, turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const MAKER: &str = "Name:Test Outfitter\nManaCost:R\nTypes:Creature Human\nPT:1/1\n\
 A:AB$ Mana | Cost$ T | Produced$ R | RestrictValid$ Spell.Equipment,Activated.Equip | SpellDescription$ Text.\nOracle:Text.";
const TOOL: &str = "Name:Test Clasp\nManaCost:1\nTypes:Artifact Equipment\nK:Equip:1\n\
 A:AB$ Attach | Cost$ 1 | ValidTgts$ Creature.YouCtrl | SpellDescription$ Text.\n\
 A:AB$ GainLife | Cost$ 1 | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Equip {1}\\n{1}: Attach this Equipment to target creature you control.\\n{1}: You gain 1 life.";
const POT: &str = "Name:Test Pot\nManaCost:1\nTypes:Artifact\nOracle:";
const AWAY: &str = "Name:Test Away\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const RAT: &str = "Name:Test Rat\nManaCost:1\nTypes:Creature Rat\nPT:1/1\nOracle:";
fn setup() -> (Script, ObjectId, ObjectId, ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[MAKER, TOOL, POT, AWAY, RAT], &[]),
        1342,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    let source = sc.card(A, Battlefield, "Test Outfitter");
    let tool = sc.card(A, Battlefield, "Test Clasp");
    let rat = sc.card(A, Battlefield, "Test Rat");
    sc.cards(
        A,
        Hand,
        &["Test Clasp", "Test Pot", "Test Away", "Test Rat"],
    );
    (Script::new(sc.build()), source, tool, rat)
}
fn only_equip(s: &Script, tool: ObjectId) {
    let activations: Vec<_> = s
        .options()
        .iter()
        .filter_map(|o| match o {
            OptionDesc::ActivateAbility { source, ability } if *source == tool => {
                Some(s.st.catalog.ability(*ability))
            }
            _ => None,
        })
        .collect();
    assert!(
        matches!(
            activations.as_slice(),
            [AbilityDef::Activated { equip: true, .. }]
        ),
        "{activations:?}"
    );
    assert!(s.can_cast("Test Clasp"));
    assert!(!s.can_cast("Test Rat") && !s.can_cast("Test Pot"));
}
#[test]
fn equip_and_another_attach_on_the_same_equipment_have_different_payment_options() {
    for pooled in [true, false] {
        let (mut s, source, tool, rat) = setup();
        let text = rules_text(s.st.card_def(source)).join(" ");
        assert!(
            text.contains("Equipment spells") && text.contains("activate an equip ability"),
            "{text}"
        );
        only_equip(&s, tool);
        if pooled {
            s.tap("Test Outfitter", ManaType::Red);
            only_equip(&s, tool);
        }
        s.activate("Test Clasp").target_object(rat);
        s.st = load_json(&save_json(&s.st)).unwrap();
        s.pay().pass_all();
        assert_eq!(s.st.object(tool).attached_to, Some(rat));
        assert!(s.st.object(source).tapped);
        assert!(!s.can_cast("Test Clasp"));
    }
}
#[test]
fn floating_mana_keeps_the_restriction_after_the_producer_leaves() {
    let (mut s, source, tool, _) = setup();
    s.tap("Test Outfitter", ManaType::Red);
    s.cast("Test Away").target_object(source).pass_all();
    assert!(s.find(A, Graveyard, "Test Outfitter").is_some());
    s.st = load_json(&save_json(&s.st)).unwrap();
    only_equip(&s, tool);
    s.cast("Test Clasp").pay().pass_all();
    assert!(s.find(A, Hand, "Test Clasp").is_none());
}
#[test]
fn unrecognized_ability_conditions_remain_blocked() {
    for changed in [
        "Activated.Equip+Creature",
        "Activated.EquipCost",
        "Activated.Equip+YouCtrl",
    ] {
        assert!(
            !forge_test_blockers(&MAKER.replace("Activated.Equip", changed)).is_empty(),
            "{changed}"
        );
    }
}
