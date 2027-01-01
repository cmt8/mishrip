//! D-944. See docs/rules-notes/d944-door-effects.md.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, Response,
    layers::chars,
    rooms::Door,
    testing::Scenario,
    turn::Step,
    zones::Zone::{Battlefield as Field, Graveyard, Hand},
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Hall // Test Cistern";
const ROOM: &str = "Name:Test Hall\nManaCost:2 R\nTypes:Enchantment Room\n\
 T:Mode$ UnlockDoor | ValidPlayer$ You | ValidCard$ Card.Self | ThisDoor$ True | Execute$ Gain | TriggerDescription$ Text.\n\
 SVar:Gain:DB$ GainLife | LifeAmount$ 3\n\
 AlternateMode:Split\nOracle:Text.\n\nALTERNATE\n\n\
 Name:Test Cistern\nManaCost:2 U\nTypes:Enchantment Room\n\
 S:Mode$ UntapOtherPlayer | ValidCard$ Creature.YouCtrl | Description$ Text.\nOracle:Text.";
const KEY: &str = "Name:Test Brass Key\nManaCost:3\nTypes:Artifact\n\
 A:AB$ UnlockDoor | ValidTgts$ Room.YouCtrl | SorcerySpeed$ True | Cost$ 0 | Mode$ LockOrUnlock | SpellDescription$ Text.\nOracle:Choose a target Room you control.";
const GUIDE: &str = "Name:Test House Guide\nManaCost:0\nTypes:Creature Scout\nPT:1/1\n\
 T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | TriggerZones$ Battlefield | Execute$ Travel | TriggerDescription$ Text.\n\
 SVar:Travel:DB$ GenericChoice | Choices$ Find,Visit\n\
 SVar:Visit:DB$ UnlockDoor | Mode$ Unlock | Choices$ Room.YouCtrl+!FullyUnlocked | IsPresent$ Room.YouCtrl+!FullyUnlocked | SpellDescription$ Text.\n\
 SVar:Find:DB$ ChangeZone | Origin$ Graveyard | Destination$ Hand | Mandatory$ True | Hidden$ True | PresentZone$ Graveyard | IsPresent$ Enchantment.YouOwn | ChangeType$ Enchantment.YouOwn | SpellDescription$ Text.\nOracle:Text.";
const LISTENER: &str = "Name:Test Listener\nManaCost:3\nTypes:Artifact\n\
 T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Enchantment.YouCtrl | TriggerZones$ Battlefield | Execute$ See | TriggerDescription$ Text.\n\
 T:Mode$ FullyUnlock | ValidCard$ Card.Room | ValidPlayer$ You | Secondary$ True | TriggerZones$ Battlefield | Execute$ See | TriggerDescription$ Text.\n\
 SVar:See:DB$ GainLife | LifeAmount$ 5\nOracle:Text.";

fn setup(key: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[ROOM, key, GUIDE, LISTENER], &[]),
        944,
    );
    for player in [A, B] {
        sc.library(player, "Forest", 10);
    }
    sc.turn(A, Step::PrecombatMain);
    sc
}

fn instruction(s: &mut Script, i: u8) {
    s.pick(
        "instruction",
        |_, o| matches!(o,OptionDesc::Instruction{index,..} if *index==i),
    );
}

#[test]
fn cr_709_5f_i_lock_and_unlock_on_resolution_rechecks_characteristics_and_triggers() {
    let mut sc = setup(KEY);
    let room = sc.card(A, Field, NAME);
    sc.card(B, Field, NAME);
    sc.card(A, Field, "Test Listener");
    let key = sc.card(A, Field, "Test Brass Key");
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(key)).join(" ");
    assert!(
        text.contains("Lock or unlock a door of target Room you control"),
        "{text}"
    );
    let life = s.st.player(A).life;
    for (i, action, expected, gain) in [
        (0, "Unlock the left", "Test Hall", 3),
        (1, "Unlock the right", NAME, 5),
        (1, "Lock the right", "Test Hall", 0),
        (1, "Unlock the right", NAME, 5),
        (0, "Lock the left", "Test Cistern", 0),
        (1, "Lock the right", "", 0),
        (0, "Unlock the left", "Test Hall", 3),
    ] {
        let before = s.st.player(A).life;
        s.activate("Test Brass Key");
        assert_eq!(s.options().len(), 1);
        s.target_object(room).pass_all();
        assert_eq!(s.kind(), ChoiceKind::ChooseOne { object: room });
        assert!(s.has(|_,o|matches!(o,OptionDesc::Instruction{index,text} if *index==i && text.starts_with(action))));
        instruction(&mut s, i);
        assert_eq!(chars(&s.st, room).name, expected);
        if gain > 0 {
            assert_eq!(s.st.stack.len(), 1);
            s.pass_all();
        }
        assert_eq!(s.st.player(A).life, before + gain);
        assert!(s.st.stack.is_empty());
    }
    assert_eq!(s.st.player(A).life, life + 16);
    assert_eq!(
        s.count(|e| matches!(e,Event::DoorLocked{object,..} if *object==room)),
        3
    );
    assert_eq!(s.count(|e| matches!(e, Event::ManaPaid { .. })), 0);
}

#[test]
fn cr_608_2d_choose_an_available_instruction_then_a_room_and_door_across_saves() {
    let mut sc = setup(KEY);
    let rooms = sc.cards(A, Field, &[NAME; 2]);
    sc.card(B, Field, NAME);
    sc.card(A, Graveyard, NAME);
    sc.card(A, Hand, "Test House Guide");
    let mut s = Script::new(sc.build());
    s.cast("Test House Guide").pay().pass_all().pass_all();
    assert_eq!(s.options().len(), 2);
    assert!(s.has(|_,o|matches!(o,OptionDesc::Instruction{text,..} if text.to_lowercase().contains("unlock a locked door"))));
    instruction(&mut s, 1);
    assert_eq!(s.kind(), ChoiceKind::ChooseCards);
    assert_eq!(s.options().len(), 2);
    s.pick(
        "second Room",
        |_, o| matches!(o,OptionDesc::Card{card} if *card==rooms[1]),
    );
    assert_eq!(s.kind(), ChoiceKind::ChooseOne { object: rooms[1] });
    let hash = s.st.state_hash();
    assert!(engine_core::step(&mut s.st, Response::Pick(vec![2])).is_err());
    assert_eq!(s.st.state_hash(), hash);
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        instruction(g, 1);
        assert!(chars(&g.st, rooms[0]).name.is_empty());
        assert_eq!(chars(&g.st, rooms[1]).name, "Test Cistern");
        assert!(g.find(A, Graveyard, NAME).is_some());
        assert_eq!(
            g.count(|e| matches!(
                e,
                Event::DoorUnlocked {
                    door: Door::Right,
                    ..
                }
            )),
            1
        );
        assert_eq!(g.count(|e| matches!(e, Event::ManaPaid { .. })), 0);
    }
}

#[test]
fn cr_608_2d_no_legal_choice_one_legal_choice_and_graveyard_ownership() {
    for (own_card, own_room) in [(false, false), (true, false), (false, true)] {
        let mut sc = setup(KEY);
        sc.card(B, Field, NAME);
        sc.card(B, Graveyard, NAME);
        sc.card(A, Graveyard, "Test Brass Key");
        if own_card {
            sc.cards(A, Graveyard, &[NAME; 2]);
        }
        if own_room {
            sc.card(A, Field, NAME);
        }
        sc.card(A, Hand, "Test House Guide");
        let mut s = Script::new(sc.build());
        s.cast("Test House Guide").pay().pass_all().pass_all();
        if own_card || own_room {
            assert_eq!(s.options().len(), 1);
            instruction(&mut s, u8::from(own_room));
        }
        if own_card {
            assert_eq!(s.options().len(), 2);
            s.pick("enchantment", |_, o| matches!(o, OptionDesc::Card { .. }));
            assert!(s.find(A, Hand, NAME).is_some());
        }
        if own_room {
            instruction(&mut s, 1);
        }
        assert_eq!(s.kind(), ChoiceKind::Priority);
        assert!(s.st.stack.is_empty());
        assert_eq!(
            s.count(|e| matches!(e, Event::DoorUnlocked { .. })),
            usize::from(own_room)
        );
    }
}

#[test]
fn cr_709_5f_up_to_one_target_can_be_fully_unlocked() {
    let key = KEY.replace("LockOrUnlock", "Unlock | TargetMin$ 0 | TargetMax$ 1");
    let mut sc = setup(&key);
    let room = sc.card(A, Field, NAME);
    sc.card(A, Field, "Test Brass Key");
    sc.card(A, Hand, "Test House Guide");
    let mut s = Script::new(sc.build());
    s.activate("Test Brass Key")
        .respond(Response::Pick(vec![]))
        .pass_all();
    assert!(chars(&s.st, room).name.is_empty());
    s.activate("Test Brass Key").target_object(room).pass_all();
    instruction(&mut s, 1);
    assert_eq!(chars(&s.st, room).name, "Test Cistern");
    s.activate("Test Brass Key").target_object(room).pass_all();
    assert_eq!(chars(&s.st, room).name, NAME);
    s.pass_all();
    s.activate("Test Brass Key").target_object(room).pass_all();
    assert!(s.st.stack.is_empty());
    // A choice on resolution needs a locked door.
    s.cast("Test House Guide").pay().pass_all().pass_all();
    assert_eq!(s.kind(), ChoiceKind::Priority);
    assert_eq!(s.count(|e| matches!(e, Event::DoorUnlocked { .. })), 2);
}

#[test]
fn unknown_constraints_and_mismatched_presence_checks_stay_blocked() {
    for card in [
        GUIDE.replace(
            "IsPresent$ Enchantment.YouOwn",
            "IsPresent$ Creature.YouOwn",
        ),
        GUIDE.replace("Mandatory$ True", "Mandatory$ False"),
        GUIDE.replace("PresentZone$ Graveyard", "PresentZone$ Exile"),
        GUIDE.replace("Mode$ Unlock", "Mode$ Unknown"),
        GUIDE.replace("!FullyUnlocked", "FullyUnlocked"),
        GUIDE.replace("Mode$ Unlock", "Mode$ Unlock | FutureConstraint$ True"),
    ] {
        assert!(!forge_test_blockers(&card).is_empty(), "{card}");
    }
}
