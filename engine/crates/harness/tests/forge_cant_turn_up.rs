//! D-1412. A prohibition printed on an Aura follows the enchanted object.
use card_model::{CardType, TurnUpKind, describe::rules_text};
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, layers::chars,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const P: PlayerId = PlayerId(0);
const Q: PlayerId = PlayerId(1);
const SEAL: &str = "Name:Test Sealed Window\nManaCost:0\nTypes:Enchantment Aura\nK:Enchant:Creature\n\
S:Mode$ Continuous | AffectedDefined$ Enchanted | SetPower$ 1 | SetToughness$ 3 | RemoveAllAbilities$ True | AddType$ Artifact & Creature & Toy | Description$ Text.\n\
R:Event$ TurnFaceUp | ValidCard$ Card.EnchantedBy+faceDown | Layer$ CantHappen | ActiveZones$ Battlefield | Description$ Text.\nOracle:Text.";
const OWL: &str =
    "Name:Test Owl\nManaCost:1\nTypes:Creature Bird\nPT:4/3\nK:Megamorph:2\nOracle:Text.";
const MIST: &str = "Name:Test Haze\nManaCost:0\nTypes:Instant\nA:SP$ Manifest | Amount$ 2 | SpellDescription$ Text.\nOracle:Text.";
const OPEN: &str = "Name:Test Dawn\nManaCost:0\nTypes:Instant\nA:SP$ SetState | Mode$ TurnFaceUp | ValidTgts$ Creature.faceDown | SpellDescription$ Text.\nOracle:Text.";
const PEEK: &str = "Name:Test Peek\nManaCost:0\nTypes:Instant\nA:SP$ SetState | Mode$ TurnFaceUp | ValidTgts$ Card.faceDown | RevealFirst$ True | Optional$ True | ValidNewFace$ Creature | SpellDescription$ Text.\nOracle:Reveal target face-down card and you may turn it face up if it's a creature.";
const CHOOSE: &str = "Name:Test Sunbeam\nManaCost:0\nTypes:Instant\nA:SP$ SetState | Mode$ TurnFaceUp | Choices$ Permanent.faceDown+YouCtrl | Optional$ True | SpellDescription$ Text.\nOracle:Text.";
const BREAK: &str = "Name:Test Break\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Enchantment | SpellDescription$ Text.\nOracle:Text.";
fn options(s: &Script, id: ObjectId) -> Vec<TurnUpKind> {
    s.options()
        .iter()
        .filter_map(|o| match o {
            OptionDesc::TurnFaceUp { object, kind, .. } if *object == id => Some(*kind),
            _ => None,
        })
        .collect()
}
fn setup(seal: &str) -> (Script, ObjectId, ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[seal, OWL, MIST, OPEN, PEEK, CHOOSE, BREAK], &[]),
        1412,
    );
    sc.turn(P, Step::PrecombatMain);
    for p in [P, Q] {
        sc.library(p, "Forest", 8);
    }
    sc.cards(P, Library, &["Test Owl", "Test Owl"]);
    sc.cards(
        P,
        Hand,
        &[
            "Test Haze",
            "Test Dawn",
            "Test Peek",
            "Test Sunbeam",
            "Test Break",
            "Test Sealed Window",
        ],
    );
    sc.cards(P, Battlefield, &["Forest", "Forest"]);
    let mut s = Script::new(sc.build());
    s.cast("Test Haze").pass_all();
    let a = s.st.zones.battlefield[2];
    let b = s.st.zones.battlefield[3];
    assert_eq!(options(&s, a).len(), 2);
    s.cast("Test Sealed Window").target_object(a).pass_all();
    let aura = s.find(P, Battlefield, "Test Sealed Window").unwrap();
    assert_eq!(s.st.object(aura).attached_to, Some(a));
    let c = chars(&s.st, a);
    assert_eq!((c.power, c.toughness), (Some(1), Some(3)));
    assert!(c.is(CardType::Artifact) && c.has_subtype("Toy"));
    if seal == SEAL {
        let text = rules_text(s.st.card_def(aura)).join(" ");
        assert!(text.contains("can't be turned face up"), "{text}");
    }
    (s, a, b)
}
#[test]
fn stop_both_turn_costs_and_allow_them_again_after_the_aura_leaves() {
    let (mut s, a, b) = setup(SEAL);
    assert!(options(&s, a).is_empty());
    assert_eq!(options(&s, b).len(), 2);
    let mut restored = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut restored] {
        g.cast("Test Break").target("Test Sealed Window").pass_all();
        assert_eq!(options(g, a).len(), 2);
        g.pick("turn up",|_,o|matches!(o,OptionDesc::TurnFaceUp{object,kind:TurnUpKind::ManaCost,..}if *object==a)).pay();
        assert!(g.st.object(a).face_down.is_none());
        assert_eq!(chars(&g.st, a).power, Some(4));
    }
    assert_eq!(s.st.state_hash(), restored.st.state_hash());
}
#[test]
fn ordinary_ability_loss_allows_the_manifest_cost() {
    let seal = SEAL
        .lines()
        .filter(|line| !line.starts_with("R:"))
        .collect::<Vec<_>>()
        .join("\n");
    let (s, a, _) = setup(&seal);
    assert_eq!(options(&s, a), [TurnUpKind::ManaCost]);
}
#[test]
fn targeting_and_revealing_are_legal_but_the_turn_is_impossible() {
    let (mut s, a, b) = setup(SEAL);
    s.cast("Test Dawn").target_object(a).pass_all();
    assert!(s.st.object(a).face_down.is_some());
    assert_eq!(
        s.count(|e| matches!(e, Event::Fizzled { .. } | Event::TurnedFaceUp { .. })),
        0
    );
    s.cast("Test Peek").target_object(a).pass_all();
    assert_eq!(s.kind(), ChoiceKind::Priority);
    assert_eq!(
        s.count(|e| matches!(e,Event::Revealed{cards,..}if cards==&[a])),
        1
    );
    assert!(s.st.object(a).face_down.is_some());
    s.cast("Test Sunbeam").pass_all();
    assert_eq!(s.options(), [OptionDesc::Card { card: b }]);
    s.pick("other", |_, o| *o == OptionDesc::Card { card: b });
    assert_eq!(
        s.count(|e| matches!(e,Event::TurnedFaceUp{object}if *object==b)),
        1
    );
}
#[test]
fn reject_unrelated_subjects_and_replacements() {
    for bad in [
        SEAL.replace("Card.EnchantedBy+faceDown", "Card.Self"),
        SEAL.replace("CantHappen", "Other"),
        SEAL.replace("ActiveZones$ Battlefield", "ActiveZones$ Graveyard"),
        SEAL.replace("Layer$ CantHappen", "Layer$ CantHappen | Optional$ True"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
