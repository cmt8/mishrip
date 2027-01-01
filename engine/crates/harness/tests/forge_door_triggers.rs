//! D-897. Invented scripts. See docs/rules-notes/d897-door-triggers.md.

use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, Response, layers::chars, rooms::Door,
    testing::Scenario, turn::Step, zones::Zone,
};
use harness::{forge_test_blockers, forge_test_catalog, script::Script};

const P0: PlayerId = PlayerId(0);
const P1: PlayerId = PlayerId(1);
const NAME: &str = "Test Anteroom // Test Gallery";
const ROOM: &str = "Name:Test Anteroom\nManaCost:0\nTypes:Enchantment Room\n\
    T:Mode$ UnlockDoor | ValidPlayer$ You | ValidCard$ Card.Self | ThisDoor$ True | Execute$ Gain | TriggerDescription$ Text.\n\
    SVar:Gain:DB$ GainLife | Defined$ You | LifeAmount$ 3\n\
    AlternateMode:Split\nOracle:Text.\n\nALTERNATE\n\n\
    Name:Test Gallery\nManaCost:0\nTypes:Enchantment Room\n\
    T:Mode$ UnlockDoor | ValidPlayer$ You | ValidCard$ Card.Self | ThisDoor$ True | Execute$ Gain | TriggerDescription$ Text.\n\
    SVar:Gain:DB$ GainLife | Defined$ You | LifeAmount$ 7\nOracle:Text.";
const WATCH: &str = "Name:Test Listener\nManaCost:1 U\nTypes:Creature Bird\nPT:1/3\n\
    T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Enchantment.YouCtrl | TriggerZones$ Battlefield | Execute$ See | TriggerDescription$ Text.\n\
    T:Mode$ FullyUnlock | ValidCard$ Card.Room | ValidPlayer$ You | Secondary$ True | TriggerZones$ Battlefield | Execute$ See | TriggerDescription$ Text.\n\
    SVar:See:DB$ Draw\nOracle:Text.";
const COPY: &str = "Name:Test Print\nManaCost:0\nTypes:Instant\nA:SP$ CopyPermanent | ValidTgts$ Permanent | SpellDescription$ Text.\nOracle:Text.";

fn scenario(extra: &[&str]) -> Scenario {
    let mut all = vec![ROOM, WATCH, COPY];
    all.extend_from_slice(extra);
    let mut sc = Scenario::new(GameConfig::commander(2), forge_test_catalog(&all, &[]), 897);
    for p in [P0, P1] {
        sc.library(p, "Forest", 14);
    }
    sc.turn(P0, Step::PrecombatMain);
    sc
}

fn unlock(s: &mut Script, id: ObjectId, d: Door) {
    s.pick(
        "unlock",
        |_, o| matches!(o,OptionDesc::UnlockDoor{door,object,..} if *object==id && *door==d),
    )
    .pay();
}

fn order(s: &mut Script) {
    assert_eq!(s.kind(), ChoiceKind::OrderTriggers);
    assert_eq!(s.options().len(), 2);
    s.respond(Response::Order(vec![1, 0]));
    assert_eq!(s.st.stack.len(), 2);
    s.pass_all().pass_all();
}

#[test]
fn cr_709_5h_door_identity_survives_copies_and_a_second_unlock() {
    let mut sc = scenario(&[]);
    sc.cards(P0, Zone::Hand, &[NAME, "Test Print"]);
    let mut s = Script::new(sc.build());
    s.cast_face("Test Gallery").pay().pass_all();
    assert_eq!(s.st.stack.len(), 1);
    assert_eq!(s.st.player(P0).life, 40);
    s.pass_all();
    assert_eq!(s.st.player(P0).life, 47);
    let id = s.st.zones.battlefield[0];
    unlock(&mut s, id, Door::Left);
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all();
    assert_eq!(s.st.player(P0).life, 50);
    s.cast("Test Print").target_object(id).pay().pass_all();
    assert!(s.st.stack.is_empty());
    let copy = s.st.zones.battlefield[1];
    assert!(chars(&s.st, copy).name.is_empty());
    unlock(&mut s, copy, Door::Left);
    s.pass_all();
    assert_eq!(s.st.player(P0).life, 53);
    unlock(&mut s, copy, Door::Right);
    s.pass_all();
    assert_eq!(s.st.player(P0).life, 60);
}

#[test]
fn cr_709_5i_enchantment_entry_then_full_unlock_each_trigger_once_for_the_controller() {
    let mut sc = scenario(&[]);
    let listener = sc.card(P0, Zone::Battlefield, "Test Listener");
    sc.card(P1, Zone::Battlefield, "Test Listener");
    sc.card(P0, Zone::Hand, NAME);
    let mut s = Script::new(sc.build());
    let text = card_model::describe::rules_text(s.st.card_def(listener)).join(" ");
    assert!(
        text.contains("fully unlock a Room") && text.contains("enchantment"),
        "{text}"
    );
    s.cast_face("Test Anteroom").pay().pass_all();
    order(&mut s);
    assert_eq!(s.st.player(P0).life, 43);
    assert_eq!(engine_core::player_view(&s.st, P0).hand.len(), 1);
    let id = *s.st.zones.battlefield.last().unwrap();
    unlock(&mut s, id, Door::Right);
    let mut loaded = Script::new(harness::load_json(&harness::save_json(&s.st)).unwrap());
    for g in [&mut s, &mut loaded] {
        order(g);
        assert_eq!(g.st.player(P0).life, 50);
        assert_eq!(engine_core::player_view(&g.st, P0).hand.len(), 2);
        assert!(engine_core::player_view(&g.st, P1).hand.is_empty());
    }
    assert_eq!(s.st.state_hash(), loaded.st.state_hash());
}

#[test]
fn cr_709_5i_unlocking_first_door_in_play_does_not_fully_unlock_or_enter_again() {
    let mut sc = scenario(&[]);
    sc.card(P0, Zone::Battlefield, "Test Listener");
    let room = sc.card(P0, Zone::Battlefield, NAME);
    let mut s = Script::new(sc.build());
    unlock(&mut s, room, Door::Right);
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all();
    assert!(engine_core::player_view(&s.st, P0).hand.is_empty());
    unlock(&mut s, room, Door::Left);
    order(&mut s);
    assert_eq!(engine_core::player_view(&s.st, P0).hand.len(), 1);
}

#[test]
fn cr_603_2d_newly_unlocked_static_can_double_other_door_trigger() {
    let modified=ROOM.replace("Name:Test Anteroom","Name:Test Hall")
        .replace("Name:Test Gallery","Name:Test Stair")
        .replace("SVar:Gain:DB$ GainLife | Defined$ You | LifeAmount$ 3\n", "")
        .replacen("T:Mode$ UnlockDoor | ValidPlayer$ You | ValidCard$ Card.Self | ThisDoor$ True | Execute$ Gain | TriggerDescription$ Text.","S:Mode$ Panharmonicon | ValidCard$ Permanent.YouCtrl | Description$ Text.",1);
    let mut sc = scenario(&[&modified]);
    sc.card(P0, Zone::Hand, "Test Hall // Test Stair");
    let mut s = Script::new(sc.build());
    s.cast_face("Test Hall").pay().pass_all();
    assert!(s.st.stack.is_empty());
    let id = s.st.zones.battlefield[0];
    unlock(&mut s, id, Door::Right);
    order(&mut s);
    assert_eq!(s.st.player(P0).life, 54);
}

#[test]
fn malformed_trigger_filters_and_missing_half_identity_stay_blocked() {
    for bad in [
        ROOM.replace("Card.Self", "Card.Room"),
        ROOM.replace("ThisDoor$ True", "ThisDoor$ False"),
        ROOM.replace("ValidPlayer$ You", "ValidPlayer$ Opponent"),
        ROOM.replace("ThisDoor$ True", "ThisDoor$ True | Unknown$ True"),
        WATCH.replace("Card.Room", "Card"),
        WATCH.replace("ValidPlayer$ You", "ValidPlayer$ Opponent"),
        WATCH.replace("TriggerZones$ Battlefield", "TriggerZones$ Exile"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

#[test]
fn cr_603_3_targets_of_a_paid_unlock_are_chosen_after_the_door_opens() {
    let targeting = ROOM
        .replace("Name:Test Anteroom", "Name:Test Belfry")
        .replace("Name:Test Gallery", "Name:Test Tower")
        .replace("ManaCost:0", "ManaCost:G")
        .replace(
            "DB$ GainLife | Defined$ You | LifeAmount$ 3",
            "DB$ DealDamage | ValidTgts$ Any | NumDmg$ 3",
        );
    let mut sc = scenario(&[&targeting]);
    let id = sc.card(P0, Zone::Battlefield, "Test Belfry // Test Tower");
    sc.card(P0, Zone::Battlefield, "Forest");
    let mut s = Script::new(sc.build());
    unlock(&mut s, id, Door::Left);
    assert_eq!(chars(&s.st, id).name, "Test Belfry");
    s.target_player(P1);
    assert_eq!(s.st.player(P1).life, 40);
    s.pass_all();
    assert_eq!(s.st.player(P1).life, 37);
}
