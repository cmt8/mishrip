//! D-791. CR 205.1a, 208.3, 302.6, 707.9. Artifact-only copies.
use card_model::{CardType, CounterKind, Supertype, describe::rules_text};
use engine_core::{
    GameConfig, ObjectId, OptionDesc, PlayerId, layers::chars, mana::ManaType, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Metal Mould";
const MOULD:&str="Name:Test Metal Mould
ManaCost:0
Types:Artifact
K:ETBReplacement:Copy:Cast:Optional
SVar:Cast:DB$ Clone | Choices$ Creature | RemoveCardTypes$ True | AddTypes$ Artifact | AddAbilities$ Feed | SpellDescription$ Text.
SVar:Feed:AB$ Mana | Cost$ T | Produced$ U | SpellDescription$ Text.
A:AB$ Mana | Cost$ T | Produced$ U | SpellDescription$ Text.
Oracle:Text.";
const COPIER: &str = "Name:Test Sand Mould\nManaCost:0\nTypes:Artifact\nK:ETBReplacement:Copy:Cast:Optional\nSVar:Cast:DB$ Clone | Choices$ Artifact.Other | SpellDescription$ Text.\nOracle:Text.";
const SHIP: &str = "Name:Test Steel Ship\nManaCost:2 G\nTypes:Snow Artifact Creature Vehicle Construct\nPT:2/3\nA:AB$ Mana | Cost$ T | Produced$ G | SpellDescription$ Text.\nOracle:Text.";
const WALKER: &str = "Name:Test Iron Walker\nManaCost:3\nTypes:Legendary Creature Planeswalker Ajani Cat\nPT:3/3\nLoyalty:4\nOracle:";
fn setup(model: &str, name: &str) -> (Script, ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[MOULD, COPIER, model], &[]),
        791,
    );
    sc.turn(A, Step::PrecombatMain);
    for player in [A, B] {
        sc.library(player, "Forest", 6);
    }
    let model = sc.card(B, Battlefield, name);
    if name == "Test Iron Walker" {
        sc.counters(model, CounterKind::LOYALTY, 4);
    }
    sc.cards(A, Hand, &[NAME, "Test Sand Mould"]);
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(s.find(A, Hand, NAME).unwrap())).join(" ");
    assert!(
        text.contains("it's an artifact")
            && !text.contains("in addition")
            && text.matches("{U}").count() == 2,
        "{text}"
    );
    s.cast(NAME).pass_all();
    (s, model)
}
fn mana(s: &Script, id: ObjectId) -> Vec<ManaType> {
    s.options()
        .iter()
        .filter_map(|o| match o {
            OptionDesc::TapForMana { source, mana, .. } if *source == id => Some(*mana),
            _ => None,
        })
        .collect()
}
#[test]
fn a_second_copy_keeps_the_subtype_and_both_mana_abilities() {
    let (mut s, model) = setup(SHIP, "Test Steel Ship");
    s.pick("copy", |_, o| *o == OptionDesc::Card { card: model });
    let first = s.find(A, Battlefield, NAME).unwrap();
    s.cast("Test Sand Mould").pass_all();
    let mut save = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut save] {
        g.pick("copy again", |_, o| *o == OptionDesc::Card { card: first });
        let second = g.find(A, Battlefield, "Test Sand Mould").unwrap();
        for id in [first, second] {
            let c = chars(&g.st, id);
            assert_eq!(c.name, "Test Steel Ship");
            assert_eq!(c.mana_value(), 3);
            assert_eq!(c.card_types, [CardType::Artifact]);
            assert!(c.supertypes.contains(&Supertype::Snow));
            assert!(c.has_subtype("Vehicle") && !c.has_subtype("Construct"));
            assert_eq!((c.power, c.toughness), (None, None));
            let allowed = mana(g, id);
            assert_eq!(allowed.len(), 2);
            assert!(allowed.contains(&ManaType::Green) && allowed.contains(&ManaType::Blue));
            g.pick("tap",|_,o|matches!(o,OptionDesc::TapForMana{source,mana:ManaType::Blue,..}if *source==id));
            assert!(g.st.object(id).tapped);
        }
    }
    assert_eq!(s.st.state_hash(), save.st.state_hash());
}
#[test]
fn intrinsic_loyalty_does_not_follow_an_artifact_only_copy() {
    let (mut s, model) = setup(WALKER, "Test Iron Walker");
    s.pick("copy", |_, o| *o == OptionDesc::Card { card: model });
    let id = s.find(A, Battlefield, NAME).unwrap();
    let c = chars(&s.st, id);
    assert!(c.supertypes.contains(&Supertype::Legendary));
    assert!(c.subtypes.is_empty());
    assert_eq!(s.st.object(id).counters_of(CounterKind::LOYALTY), 0);
}
#[test]
fn declining_keeps_the_printed_activation_once() {
    let (mut s, _) = setup(SHIP, "Test Steel Ship");
    s.pick("decline", |_, o| *o == OptionDesc::Decline);
    let id = s.find(A, Battlefield, NAME).unwrap();
    assert_eq!(mana(&s, id), [ManaType::Blue]);
}
#[test]
fn reject_other_removal_instructions() {
    assert!(forge_test_blockers(MOULD).is_empty());
    for bad in [
        MOULD.replace("RemoveCardTypes$ True", "RemoveCardTypes$ False"),
        MOULD.replace("AddTypes$ Artifact", "AddTypes$ Enchantment"),
        MOULD.replace("AddTypes$ Artifact | ", ""),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
