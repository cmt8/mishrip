//! D-781. Copying a card leaves the original in its graveyard.
use card_model::{CardType, Keyword, describe::rules_text};
use engine_core::{
    GameConfig, ObjectId, OptionDesc, PlayerId,
    layers::chars,
    stack::Target,
    testing::Scenario,
    turn::Step,
    zones::Zone::{Battlefield, Graveyard, Hand},
};
use harness::{forge_test_blockers, forge_test_catalog, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Night Forge";
const SOURCE: &str = "Name:Test Night Forge\nManaCost:2\nTypes:Artifact\n\
A:AB$ CopyPermanent | Cost$ 1 R T | TgtZone$ Graveyard | ValidTgts$ Creature.YouOwn | AddTypes$ Artifact | PumpKeywords$ Haste | AtEOT$ Sacrifice | SpellDescription$ Text.\nOracle:Text.";
const FOX: &str = "Name:Test Stone Fox\nManaCost:1\nTypes:Creature Fox\nPT:3/2\nOracle:";
const COPY: &str = "Name:Test Ripples\nManaCost:0\nTypes:Instant\n\
A:SP$ CopyPermanent | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const REMOVE: &str = "Name:Test Clear Away\nManaCost:0\nTypes:Instant\n\
A:SP$ ChangeZone | Origin$ Graveyard | Destination$ Exile | ValidTgts$ Card | SpellDescription$ Text.\nOracle:Text.";
fn setup() -> (Script, ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[SOURCE, FOX, COPY, REMOVE], &[]),
        781,
    );
    sc.turn(A, Step::PostcombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 4);
        sc.card(p, Graveyard, "Test Stone Fox");
    }
    sc.cards(
        A,
        Battlefield,
        &[NAME, "Mountain", "Mountain", "Test Stone Fox"],
    );
    sc.card(A, Graveyard, "Forest");
    sc.cards(A, Hand, &["Test Ripples", "Test Clear Away"]);
    let mut s = Script::new(sc.build());
    let card = s.find(A, Graveyard, "Test Stone Fox").unwrap();
    let text = rules_text(s.st.card_def(s.find(A, Battlefield, NAME).unwrap())).join(" ");
    assert!(
        text.contains("target creature card from your graveyard")
            && text.contains("haste")
            && text.contains("next end step"),
        "{text}"
    );
    s.activate(NAME);
    assert_eq!(
        s.options(),
        &[OptionDesc::Target {
            target: Target::Object(card)
        }]
    );
    s.target_object(card).pay();
    (s, card)
}
fn tokens(s: &Script) -> Vec<ObjectId> {
    s.st.zones
        .battlefield
        .iter()
        .copied()
        .filter(|&id| s.st.object(id).is_token)
        .collect()
}
#[test]
fn type_is_copiable_but_haste_and_sacrifice_are_specific_to_the_created_token() {
    let (mut s, card) = setup();
    s.st = harness::load_json(&harness::save_json(&s.st)).unwrap();
    s.pass_all();
    let ids = tokens(&s);
    assert_eq!(ids.len(), 1);
    let first = ids[0];
    let c = chars(&s.st, first);
    assert!(c.has(Keyword::Haste) && c.is(CardType::Artifact) && c.is(CardType::Creature));
    assert_eq!(s.st.delayed[0].objects.len(), 1);
    s.cast("Test Ripples").target_object(first).pass_all();
    assert_eq!(tokens(&s).len(), 2);
    s.pass_all().pass_all();
    let left = tokens(&s);
    assert_eq!(left.len(), 1);
    assert_ne!(left[0], first);
    let c = chars(&s.st, left[0]);
    assert!(!c.has(Keyword::Haste) && c.is(CardType::Artifact));
    assert_eq!(s.find(A, Graveyard, "Test Stone Fox"), Some(card));
}
#[test]
fn departed_card_is_neither_copied_nor_tracked() {
    let (mut s, card) = setup();
    s.cast("Test Clear Away")
        .target_object(card)
        .pass_all()
        .pass_all();
    assert!(tokens(&s).is_empty() && s.st.delayed.is_empty());
}
#[test]
fn nonpermanent_mixed_zone_and_multiple_targets_remain_blocked() {
    assert!(forge_test_blockers(SOURCE).is_empty());
    for bad in [
        SOURCE.replace("Creature.YouOwn", "Instant.YouOwn"),
        SOURCE.replace("TgtZone$ Graveyard", "TgtZone$ Battlefield,Graveyard"),
        SOURCE.replace("Creature.YouOwn", "Creature.YouOwn | TargetMax$ 2"),
        SOURCE.replace("Creature.YouOwn", "Creature.YouOwn,Instant.YouOwn"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
