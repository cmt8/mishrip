//! D-289. Invented games. See docs/rules-notes/d289-sunburst.md.
use card_model::{CardType, CounterKind, CounterKind::PlusOne};
use engine_core::layers::chars;
use engine_core::testing::Scenario;
use engine_core::zones::Zone::{Battlefield, Graveyard, Hand};
use engine_core::{ChoiceKind, GameConfig, OptionDesc, PlayerId};
use harness::script::Script;
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const DEVICE: &str =
    "Name:Test Amber Device\nManaCost:3\nTypes:Artifact\nK:Sunburst\nOracle:Sunburst";
const BEAST: &str = "Name:Test Amber Beast\nManaCost:3\nTypes:Artifact Creature Beast\nPT:1/1\nK:Sunburst\nOracle:Sunburst";
const GLASS: &str = "Name:Test Amber Glass\nManaCost:3\nTypes:Creature Shapeshifter\nPT:0/0\n\
    K:ETBReplacement:Copy:DBCopy:Optional\n\
    SVar:DBCopy:DB$ Clone | Choices$ Artifact.Other | SpellDescription$ Text.\nOracle:Text.";
const AMPLIFY: &str = "Name:Test Amber Coil\nManaCost:0\nTypes:Enchantment\n\
    R:Event$ AddCounter | ActiveZones$ Battlefield | ValidCard$ Permanent.YouCtrl+inZoneBattlefield | EffectOnly$ True | ReplaceWith$ Double | Description$ Text.\n\
    SVar:Double:DB$ ReplaceCounter | ChooseCounter$ True | Amount$ X\n\
    SVar:X:ReplaceCount$CounterNum/Twice\nOracle:Text.";
const RECALL: &str = "Name:Test Amber Recall\nManaCost:0\nTypes:Instant\n\
    A:SP$ ChangeZone | Origin$ Graveyard | Destination$ Battlefield | ValidTgts$ Creature.YouOwn | SpellDescription$ Text.\nOracle:Text.";
const MIRROR: &str = "Name:Test Amber Echo\nManaCost:0\nTypes:Instant\n\
    A:SP$ CopySpellAbility | ValidTgts$ Creature.YouCtrl | TargetType$ Spell | SpellDescription$ Text.\nOracle:Copy target creature spell you control.";

fn setup(extra: &[&str]) -> Scenario {
    let mut cards = vec![DEVICE, BEAST, AMPLIFY, RECALL, MIRROR];
    cards.extend_from_slice(extra);
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&cards, &[]),
        289,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 20);
    }
    sc.cards(A, Battlefield, &["Forest", "Forest", "Mountain"]);
    sc
}

fn field(change: &str) -> String {
    format!(
        "Name:Test Amber Field\nManaCost:0\nTypes:Enchantment\n\
        S:Mode$ Continuous | Affected$ Artifact.YouCtrl | {change} | Description$ Text.\nOracle:Text."
    )
}

#[test]
fn cr_702_44a_counter_type_ignores_layer_four_but_ability_checks_layer_six() {
    let turn = field("AddType$ Creature | SetPower$ 2 | SetToughness$ 2");
    let blank = field("RemoveAllAbilities$ True");
    for (effect, name, pt, charge) in [
        (&turn, "Test Amber Device", 0, 2),
        (&turn, "Test Amber Beast", 2, 0),
        (&blank, "Test Amber Beast", 0, 0),
    ] {
        let mut sc = setup(&[effect]);
        sc.card(A, Battlefield, "Test Amber Field");
        sc.card(A, Hand, name);
        let mut s = Script::new(sc.build());
        s.cast(name).pay().pass_all();
        let id = s.find(A, Battlefield, name).unwrap();
        assert!(chars(&s.st, id).is(CardType::Creature));
        assert_eq!(s.st.object(id).counters_of(PlusOne), pt);
        assert_eq!(s.st.object(id).counters_of(CounterKind::CHARGE), charge);
    }
}

#[test]
fn cr_702_44d_printed_and_granted_instances_each_work() {
    let grant = field("AddKeyword$ Sunburst");
    let mut sc = setup(&[&grant]);
    sc.card(A, Battlefield, "Test Amber Field");
    sc.card(A, Hand, "Test Amber Device");
    let mut s = Script::new(sc.build());
    s.cast("Test Amber Device").pay().pass_all();
    assert_eq!(s.kind(), ChoiceKind::ChooseReplacement);
    s.st = load_json(&save_json(&s.st)).unwrap();
    s.pick(
        "granted",
        |_, o| matches!(o,OptionDesc::Replacement{ability,..} if ability.granted),
    );
    let id = s.find(A, Battlefield, "Test Amber Device").unwrap();
    assert_eq!(s.st.object(id).counters_of(CounterKind::CHARGE), 4);
}

#[test]
fn cr_616_1_counter_doubler_applies_to_sunburst() {
    let mut sc = setup(&[]);
    sc.card(A, Battlefield, "Test Amber Coil");
    sc.card(A, Hand, "Test Amber Beast");
    let mut s = Script::new(sc.build());
    s.cast("Test Amber Beast").pay().pass_all();
    let id = s.find(A, Battlefield, "Test Amber Beast").unwrap();
    assert_eq!(s.st.object(id).counters_of(PlusOne), 4);
}

#[test]
fn cr_707_5_cast_clone_uses_its_own_payment_and_copied_type() {
    let mut sc = setup(&[GLASS]);
    let device = sc.card(A, Battlefield, "Test Amber Device");
    sc.card(A, Hand, "Test Amber Glass");
    let mut s = Script::new(sc.build());
    s.cast("Test Amber Glass").pay().pass_all();
    s.pick("copy", |_, o| *o == OptionDesc::Card { card: device });
    let id = s.find(A, Battlefield, "Test Amber Glass").unwrap();
    assert_eq!(s.st.object(id).counters_of(CounterKind::CHARGE), 2);
    assert_eq!(s.st.object(id).counters_of(PlusOne), 0);
}

#[test]
fn cr_702_44b_unpaid_copy_and_reanimation_get_nothing() {
    let mut sc = setup(&[]);
    let dead = sc.card(A, Graveyard, "Test Amber Beast");
    sc.cards(
        A,
        Hand,
        &["Test Amber Recall", "Test Amber Beast", "Test Amber Echo"],
    );
    let mut s = Script::new(sc.build());
    s.cast("Test Amber Recall")
        .target_object(dead)
        .pay()
        .pass_all();
    let returned = s.find(A, Battlefield, "Test Amber Beast").unwrap();
    assert_eq!(s.st.object(returned).counters_of(PlusOne), 0);
    s.cast("Test Amber Beast").pay();
    let original = s.st.stack[0].id;
    s.cast("Test Amber Echo")
        .target_object(original)
        .pay()
        .pass_all()
        .pass_all();
    let token =
        s.st.zones
            .battlefield
            .iter()
            .find(|&&id| s.st.object(id).is_token)
            .copied()
            .unwrap();
    assert_eq!(s.st.object(token).counters_of(PlusOne), 0);
    s.pass_all();
    assert!(
        s.st.zones
            .battlefield
            .iter()
            .any(|&id| s.st.object(id).counters_of(PlusOne) == 2)
    );
}

#[test]
fn refuse_unknown_sunburst_variants_and_unsupported_spell_grants() {
    assert!(!forge_test_blockers(&DEVICE.replace("K:Sunburst", "K:Sunburst:2")).is_empty());
    let grant = "Name:Test Amber Gift\nManaCost:0\nTypes:Enchantment\n\
        T:Mode$ SpellCast | ValidCard$ Artifact.Creature | ValidActivatingPlayer$ You | TriggerZones$ Battlefield | Execute$ Add | TriggerDescription$ Text.\n\
        SVar:Add:DB$ Animate | Keywords$ Sunburst | Defined$ TriggeredCardLKICopy | Duration$ Permanent\nOracle:Text.";
    assert!(forge_test_blockers(grant).is_empty());
    for bad in [
        grant.replace("TriggerZones$ Battlefield | ", ""),
        grant.replace("Duration$ Permanent", "Duration$ AsLongAsInPlay"),
        grant.replace("Keywords$ Sunburst", "Keywords$ Sunburst:2"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

#[test]
fn cr_608_2h_a_sacrificed_device_uses_charge_counters_not_announced_x() {
    use engine_core::Response;
    let source = "Name:Test Amber Shard\nManaCost:X\nTypes:Artifact\nK:Sunburst\n\
        A:AB$ DestroyAll | Cost$ Sac<1/CARDNAME> | ValidCards$ Permanent.nonLand+cmcEQY | SpellDescription$ Text.\n\
        SVar:X:Count$xPaid\nSVar:Y:Count$CardCounters.CHARGE\nOracle:Text.";
    let two = "Name:Test Amber Leaf\nManaCost:2\nTypes:Artifact\nOracle:";
    let mut sc = setup(&[source, two]);
    sc.card(A, Hand, "Test Amber Shard");
    let high = sc.card(B, Battlefield, "Test Amber Beast");
    sc.card(B, Battlefield, "Test Amber Leaf");
    let mut s = Script::new(sc.build());
    s.cast("Test Amber Shard")
        .respond(Response::Number(3))
        .pay()
        .pass_all();
    let id = s.find(A, Battlefield, "Test Amber Shard").unwrap();
    assert_eq!(s.st.object(id).counters_of(CounterKind::CHARGE), 2);
    s.activate("Test Amber Shard").pay().pass_all();
    assert!(s.find(B, Graveyard, "Test Amber Leaf").is_some());
    assert_eq!(s.st.object(high).zone, Battlefield);
}
