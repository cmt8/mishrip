//! D-2039. See docs/rules-notes/d2039-target-face-up-exiled.md.
use card_model::{FaceDown, describe::rules_text};
use engine_core::{
    Event, GameConfig, ObjectId, OptionDesc, PlayerId, stack::Target, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const SINK: &str = "Name:Test Harbor Silt\nManaCost:0\nTypes:Instant\n\
 A:SP$ ChangeZone | ValidTgts$ Card.faceUp | Origin$ Exile | ChangeNum$ 1 | Destination$ Graveyard | SpellDescription$ Text.\nOracle:Text.";
const WIND: &str = "Name:Test Harbor Wind\nManaCost:0\nTypes:Enchantment\n\
 T:Mode$ ChangesZone | ValidCard$ Card.Self | Origin$ Any | Destination$ Battlefield | Execute$ Storm | TriggerDescription$ Text.\n\
 SVar:Storm:DB$ ChangeZone | ValidTgts$ Card.faceUp | Origin$ Exile | ChangeNum$ 1 | Destination$ Library | Shuffle$ True\nOracle:Text.";
const RISE: &str = "Name:Test Harbor Foam\nManaCost:0\nTypes:Instant\n\
 A:SP$ ChangeZone | ValidTgts$ Card | Origin$ Graveyard | Destination$ Exile | SpellDescription$ Text.\nOracle:Text.";
const LENS: &str = "Name:Test Harbor Lens\nManaCost:2\nTypes:Artifact\n\
 A:AB$ ChangeZone | Cost$ 0 | Origin$ Graveyard | Destination$ Exile | Imprint$ True | ValidTgts$ Creature | SpellDescription$ Text.\n\
 A:AB$ CopyPermanent | Cost$ 0 | ValidTgts$ Creature.IsImprinted+ExiledWithSource | TgtZone$ Exile | Defined$ Targeted | SpellDescription$ Text.\nOracle:Text.";
const FOX: &str = "Name:Test Harbor Fox\nManaCost:G\nTypes:Creature Fox\nPT:1/1\nOracle:";

fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[SINK, WIND, RISE, LENS, FOX], &[]),
        2039,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 6);
    }
    sc.turn(A, Step::PrecombatMain);
    sc
}
fn offered(s: &Script, id: ObjectId) -> bool {
    s.has(|_, o| matches!(o,OptionDesc::Target {target:Target::Object(t)} if *t==id))
}

#[test]
fn face_up_targets_span_both_owners_and_leave_for_the_owners_graveyard() {
    let mut sc = scene();
    let spells = sc.cards(A, Hand, &["Test Harbor Silt"; 2]);
    let land = sc.card(A, Exile, "Forest");
    let creature = sc.card(B, Exile, "Test Harbor Fox");
    let hidden = sc.card(A, Exile, "Test Harbor Fox");
    let other = sc.card(B, Exile, "Forest");
    let wrong_zone = sc.card(A, Battlefield, "Test Harbor Fox");
    let mut st = sc.build();
    st.objects.get_mut(&hidden).unwrap().face_down = Some(FaceDown::Hideaway);
    st.objects.get_mut(&other).unwrap().face_down = Some(FaceDown::Exiled);
    let mut s = Script::new(st);
    let text = rules_text(s.st.card_def(spells[0])).join(" ");
    assert!(
        text.contains("target face-up exiled card into its owner's graveyard"),
        "{text}"
    );
    s.cast("Test Harbor Silt");
    assert!(offered(&s, land) && offered(&s, creature));
    for id in [hidden, other, wrong_zone] {
        assert!(!offered(&s, id));
    }
    s.target_object(creature).pay().pass_all();
    assert!(s.find(B, Graveyard, "Test Harbor Fox").is_some());
    s.cast("Test Harbor Silt")
        .target_object(land)
        .pay()
        .pass_all();
    assert!(s.find(A, Graveyard, "Forest").is_some());
    assert_eq!(s.st.zones.exile, [hidden, other]);
}

#[test]
fn face_down_cards_do_not_enable_casting_or_an_entry_trigger() {
    let mut sc = scene();
    sc.cards(A, Hand, &["Test Harbor Silt", "Test Harbor Wind"]);
    let hidden = sc.card(A, Exile, "Test Harbor Fox");
    let mut st = sc.build();
    st.objects.get_mut(&hidden).unwrap().face_down = Some(FaceDown::Hideaway);
    let mut s = Script::new(st);
    assert!(!s.can_cast("Test Harbor Silt"));
    s.cast("Test Harbor Wind").pay().pass_all();
    assert!(s.st.stack.is_empty());
    assert_eq!(s.st.zones.exile, [hidden]);
}

#[test]
fn ability_shuffles_only_the_targets_owner_after_reload() {
    let mut sc = scene();
    sc.card(A, Hand, "Test Harbor Wind");
    let fox = sc.card(B, Exile, "Test Harbor Fox");
    let mut s = Script::new(sc.build());
    s.cast("Test Harbor Wind")
        .pay()
        .pass_all()
        .target_object(fox);
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.pass_all();
        assert!(g.find(B, Library, "Test Harbor Fox").is_some());
        assert_eq!(
            g.count(|e| matches!(e,Event::Shuffled {player} if *player==B)),
            1
        );
        assert_eq!(
            g.count(|e| matches!(e,Event::Shuffled {player} if *player==A)),
            0
        );
    }
}

#[test]
fn a_new_card_in_exile_cannot_replace_a_missing_target_and_no_library_is_shuffled() {
    let mut sc = scene();
    sc.cards(
        A,
        Hand,
        &["Test Harbor Wind", "Test Harbor Silt", "Test Harbor Foam"],
    );
    let fox = sc.card(B, Exile, "Test Harbor Fox");
    let mut s = Script::new(sc.build());
    s.cast("Test Harbor Wind")
        .pay()
        .pass_all()
        .target_object(fox);
    s.cast("Test Harbor Silt")
        .target_object(fox)
        .pay()
        .pass_all();
    let grave = s.find(B, Graveyard, "Test Harbor Fox").unwrap();
    s.cast("Test Harbor Foam")
        .target_object(grave)
        .pay()
        .pass_all()
        .pass_all();
    assert_ne!(s.find(B, Exile, "Test Harbor Fox").unwrap(), fox);
    assert_eq!(s.count(|e| matches!(e, Event::Shuffled { .. })), 0);
}

#[test]
fn removing_a_linked_target_in_response_prevents_the_pending_copy() {
    let mut sc = scene();
    sc.card(A, Hand, "Test Harbor Silt");
    let lens = sc.card(A, Battlefield, "Test Harbor Lens");
    let fox = sc.card(B, Graveyard, "Test Harbor Fox");
    let mut s = Script::new(sc.build());
    let copy = |_: &Script, o: &OptionDesc| matches!(o,OptionDesc::ActivateAbility{source,ability} if *source==lens && ability.index==1);
    s.activate("Test Harbor Lens")
        .target_object(fox)
        .pay()
        .pass_all();
    let id = s.find(B, Exile, "Test Harbor Fox").unwrap();
    s.pick("linked copy", copy).target_object(id).pay();
    s.cast("Test Harbor Silt")
        .target_object(id)
        .pay()
        .pass_all()
        .pass_all();
    assert!(s.find(B, Graveyard, "Test Harbor Fox").is_some());
    assert_eq!(s.st.zones.battlefield, [lens]);
    assert!(!s.has(copy));
}

#[test]
fn target_and_destination_restrictions_are_not_ignored() {
    for bad in [
        SINK.replace("Card.faceUp", "Card.faceDown"),
        SINK.replace("Card.faceUp", "Card.faceUp+YouOwn"),
        SINK.replace("Card.faceUp", "Card"),
        SINK.replace("ChangeNum$ 1", "ChangeNum$ 2"),
        SINK.replace("ChangeNum$ 1", "TargetMax$ 3"),
        SINK.replace("ChangeNum$ 1", "TgtZone$ Graveyard"),
        WIND.replace("Shuffle$ True", "Shuffle$ False"),
        WIND.replace("Shuffle$ True", "Shuffle$ True | LibraryPosition$ -1"),
        WIND.replace("Shuffle$ True", "Shuffle$ True | FutureConstraint$ True"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
