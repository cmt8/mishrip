//! D-555. See docs/rules-notes/d555-targeted-destruction.md.
use card_model::describe::rules_text;
use engine_core::{Event, GameConfig, PlayerId, testing::Scenario, turn::Step, zones::Zone::*};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Shattering Chord";
const CHORD:&str="Name:Test Shattering Chord
ManaCost:0
Types:Sorcery
A:SP$ Pump | ValidTgts$ Artifact | SubAbility$ Second | AILogic$ Destroy | IsCurse$ True | SpellDescription$ Text.
SVar:Second:DB$ Pump | ValidTgts$ Enchantment | SubAbility$ Third | StackDescription$ None
SVar:Third:DB$ Pump | ValidTgts$ Creature | SubAbility$ Fourth
SVar:Fourth:DB$ Pump | ValidTgts$ Land | SubAbility$ End
SVar:End:DB$ Destroy | Defined$ Targeted
Oracle:Destroy target artifact, target enchantment, target creature, and target land.";
const SONG: &str = "Test Song";
const CHIME: &str = "Test Chime";
const REGEN: &str = "Test Repair";
const BOUNCE: &str = "Test Retrieve";
fn setup(with_song: bool) -> Script {
    let song = "Name:Test Song\nManaCost:1\nTypes:Enchantment\nOracle:";
    let chime = "Name:Test Chime\nManaCost:2\nTypes:Artifact Creature Construct\nPT:2/2\n\
      T:Mode$ ChangesZone | Origin$ Battlefield | Destination$ Graveyard | ValidCard$ Land | TriggerZones$ Battlefield | Execute$ Gain | TriggerDescription$ Text.\n\
      SVar:Gain:DB$ GainLife | LifeAmount$ 1\nOracle:Text.";
    let regen = "Name:Test Repair\nManaCost:0\nTypes:Instant\nA:SP$ Regenerate | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
    let bounce = "Name:Test Retrieve\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Battlefield | Destination$ Hand | ValidTgts$ Enchantment | SpellDescription$ Text.\nOracle:Text.";
    let db = forge_test_catalog(&[CHORD, song, chime, regen, bounce], &[]);
    let mut sc = Scenario::new(GameConfig::commander(2), db, 555);
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    sc.turn(A, Step::PrecombatMain);
    sc.cards(A, Hand, &[NAME, REGEN, BOUNCE]);
    sc.cards(B, Battlefield, &[CHIME, "Island"]);
    if with_song {
        sc.card(B, Battlefield, SONG);
    }
    Script::new(sc.build())
}
#[test]
fn all_slots_are_mandatory_and_one_move_batch_sees_the_full_departure() {
    assert!(!setup(false).can_cast(NAME));
    let mut s = setup(true);
    let text = rules_text(s.st.card_def(s.find(A, Hand, NAME).unwrap())).join(" ");
    assert_eq!(
        text,
        "Destroy target artifact, target enchantment, target creature, and target land."
    );
    s.cast(NAME).target(CHIME).target(SONG);
    let mut s = Script::new(load_json(&save_json(&s.st)).unwrap());
    s.target(CHIME).target("Island").pay().pass_all();
    for card in [CHIME, SONG, "Island"] {
        assert!(s.find(B, Graveyard, card).is_some());
    }
    assert_eq!(
        s.count(|e| matches!(
            e,
            Event::ZoneChange {
                from: Battlefield,
                ..
            }
        )),
        3
    );
    assert_eq!(s.count(|e| matches!(e, Event::Triggered { .. })), 1);
}
#[test]
fn one_shield_saves_a_repeated_target_and_an_illegal_slot_skips_only_that_object() {
    let mut s = setup(true);
    let oid = s.find(B, Battlefield, CHIME).unwrap();
    s.cast(NAME)
        .target(CHIME)
        .target(SONG)
        .target(CHIME)
        .target("Island")
        .pay();
    s.cast(REGEN).target(CHIME).pay().pass_all();
    s.cast(BOUNCE).target(SONG).pay().pass_all().pass_all();
    assert_eq!(
        s.count(|e| matches!(e,Event::Regenerated{object} if *object==oid)),
        1
    );
    assert_eq!(s.find(B, Battlefield, CHIME), Some(oid));
    assert!(s.st.object(oid).tapped);
    assert!(s.find(B, Hand, SONG).is_some());
    assert!(s.find(B, Graveyard, "Island").is_some());
}
#[test]
fn reject_unmodeled_effects_groups_nonpermanents_and_cycles() {
    for bad in [
        CHORD.replace("SubAbility$ Third", "SubAbility$ Third | NumAtt$ 1"),
        CHORD.replace("ValidTgts$ Creature", "ValidTgts$ Creature | TargetMax$ 2"),
        CHORD.replace("ValidTgts$ Land", "ValidTgts$ Player"),
        CHORD.replace("SubAbility$ End", "SubAbility$ Third"),
        CHORD.replace("Defined$ Targeted", "Defined$ Self"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
