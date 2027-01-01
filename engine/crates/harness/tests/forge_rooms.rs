//! D-896. Invented split permanents. See docs/rules-notes/d896-rooms.md.

use card_model::{CardType, Color, ManaCost};
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, Response, layers::chars,
    player_view, rooms::Door, testing::Scenario, turn::Step, zones::Zone,
};
use harness::{forge_test_blockers, forge_test_catalog, script::Script};

const P0: PlayerId = PlayerId(0);
const P1: PlayerId = PlayerId(1);
const NAME: &str = "Test Vestibule // Test Observatory";
const ROOM: &str = "Name:Test Vestibule\nManaCost:G\nTypes:Enchantment Room\n\
    S:Mode$ Continuous | Affected$ Card.Creature+YouCtrl+wasCast | AffectedZone$ Stack | AddKeyword$ Convoke | Description$ Text.\n\
    AlternateMode:Split\nOracle:Text.\n\nALTERNATE\n\n\
    Name:Test Observatory\nManaCost:2 U\nTypes:Enchantment Room\n\
    S:Mode$ UntapOtherPlayer | ValidCard$ Creature.YouCtrl | Description$ Text.\nOracle:Text.";
const KEY: &str = "Name:Test Key\nManaCost:1 G\nTypes:Artifact\n\
    S:Mode$ ReduceCost | ValidSpell$ Static.Unlock | Activator$ You | Amount$ 1 | Description$ Text.\nOracle:Text.";
const COPY: &str = "Name:Test Print\nManaCost:0\nTypes:Instant\nA:SP$ CopyPermanent | ValidTgts$ Permanent | SpellDescription$ Text.\nOracle:Text.";
const BEAR: &str = "Name:Test Bear\nManaCost:G\nTypes:Creature Bear\nPT:2/2\nOracle:Text.";
const FLICKER: &str = "Name:Test Rebuild\nManaCost:0\nTypes:Instant\n\
    A:SP$ ChangeZone | Origin$ Battlefield | Destination$ Exile | ValidTgts$ Enchantment | RememberChanged$ True | SubAbility$ Return | SpellDescription$ Text.\n\
    SVar:Return:DB$ ChangeZone | Origin$ Exile | Destination$ Battlefield | Defined$ Remembered | SubAbility$ End\n\
    SVar:End:DB$ Cleanup | ClearRemembered$ True\nOracle:Text.";

fn scenario(extra: &[&str]) -> Scenario {
    let mut scripts = vec![ROOM, KEY, BEAR];
    scripts.extend_from_slice(extra);
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&scripts, &[]),
        896,
    );
    for p in [P0, P1] {
        sc.library(p, "Forest", 12);
    }
    sc.turn(P0, Step::PrecombatMain);
    sc
}

fn quote(s: &Script, id: ObjectId, d: Door) -> Option<ManaCost> {
    s.options().iter().find_map(|o| match o {
        OptionDesc::UnlockDoor { object, door, cost } if *object == id && *door == d => {
            Some(cost.clone())
        }
        _ => None,
    })
}

fn unlock(s: &mut Script, id: ObjectId, d: Door) {
    s.pick(
        "unlock door",
        |_, o| matches!(o,OptionDesc::UnlockDoor {object,door,..} if *object==id&&*door==d),
    );
}

fn room(s: &Script) -> ObjectId {
    s.st.zones
        .battlefield
        .iter()
        .copied()
        .find(|id| s.st.catalog.get(s.st.object(*id).card).name == NAME)
        .unwrap()
}

#[test]
fn cr_709_5_cast_one_half_then_pay_for_the_other_without_using_the_stack() {
    let mut sc = scenario(&[]);
    sc.cards(
        P0,
        Zone::Battlefield,
        &["Forest", "Island", "Island", "Island"],
    );
    let hand = sc.card(P0, Zone::Hand, NAME);
    let mut s = Script::new(sc.build());
    let both = chars(&s.st, hand);
    assert_eq!(both.name, NAME);
    assert_eq!(both.mana_value(), 4);
    assert_eq!(both.abilities.len(), 2);
    assert!(both.colors.contains(&Color::Green) && both.colors.contains(&Color::Blue));
    assert!(!s.can_cast(NAME));
    assert!(
        card_model::describe::rules_text(s.st.card_def(hand))
            .join(" ")
            .contains("unlock")
    );
    s.cast_face("Test Vestibule");
    let spell = chars(&s.st, s.st.stack.last().unwrap().id);
    assert_eq!(spell.mana_value(), 1);
    assert_eq!(spell.name, "Test Vestibule");
    assert_eq!(spell.abilities.len(), 1);
    s.pay().pass_all();
    let id = room(&s);
    let c = chars(&s.st, id);
    assert_eq!(c.name, "Test Vestibule");
    assert_eq!(c.colors, [Color::Green]);
    assert_eq!(c.abilities, spell.abilities);
    assert_eq!(
        s.count(|e| matches!(e,Event::DoorUnlocked{door:Door::Left,object,..} if *object==id)),
        1
    );
    assert!(quote(&s, id, Door::Left).is_none());
    assert_eq!(quote(&s, id, Door::Right).unwrap().mana_value(), 3);
    let hash = s.st.state_hash();
    assert!(engine_core::step(&mut s.st, Response::Pick(vec![usize::MAX])).is_err());
    assert_eq!(s.st.state_hash(), hash);
    unlock(&mut s, id, Door::Right);
    assert_eq!(s.kind(), ChoiceKind::PayMana);
    assert_eq!(chars(&s.st, id).name, "Test Vestibule");
    let mut saved = Script::new(harness::load_json(&harness::save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.pay();
        assert!(g.st.stack.is_empty());
        assert_eq!((g.who(), g.kind()), (P0, ChoiceKind::Priority));
        assert_eq!(chars(&g.st, id).name, NAME);
        assert_eq!(chars(&g.st, id).mana_value(), 4);
        assert_eq!(chars(&g.st, id).abilities, both.abilities);
        assert_eq!(
            g.count(|e| matches!(e,Event::DoorUnlocked{door:Door::Right,object,..} if *object==id)),
            1
        );
        assert!(quote(g, id, Door::Right).is_none());
        for seat in [P0, P1] {
            let v = player_view(&g.st, seat);
            let doors = v
                .battlefield
                .iter()
                .find(|o| o.id == id)
                .unwrap()
                .doors
                .unwrap();
            assert!(doors.left && doors.right);
        }
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}

#[test]
fn cr_116_2m_both_locked_controller_timing_and_stacking_generic_discounts() {
    let mut sc = scenario(&[]);
    let room = sc.card(P0, Zone::Battlefield, NAME);
    let enemy = sc.card(P1, Zone::Battlefield, NAME);
    sc.cards(
        P0,
        Zone::Battlefield,
        &["Test Key", "Test Key", "Test Key", "Island"],
    );
    let mut s = Script::new(sc.build());
    let c = chars(&s.st, room);
    assert!(
        c.name.is_empty() && c.abilities.is_empty() && c.colors.is_empty() && c.mana_cost.is_none()
    );
    assert!(c.is(CardType::Enchantment) && c.has_subtype("Room"));
    assert!(quote(&s, room, Door::Left).is_none());
    assert!(quote(&s, enemy, Door::Right).is_none());
    assert_eq!(quote(&s, room, Door::Right).unwrap().to_text(), "{U}");
    unlock(&mut s, room, Door::Right);
    s.pay();
    assert_eq!(chars(&s.st, room).name, "Test Observatory");
    assert_eq!(chars(&s.st, room).mana_value(), 3);
    assert_eq!(chars(&s.st, room).abilities.len(), 1);
    assert_eq!(chars(&s.st, room).colors, [Color::Blue]);
    assert!(s.has(|_, o| matches!(o, OptionDesc::Pass)));
    let mut sc = scenario(&[]);
    sc.turn(P0, Step::Upkeep);
    sc.cards(P0, Zone::Battlefield, &[NAME, "Forest"]);
    sc.cards(P1, Zone::Battlefield, &[NAME, "Forest"]);
    let mut s = Script::new(sc.build());
    assert!(!s.has(|_, o| matches!(o, OptionDesc::UnlockDoor { .. })));
    s.pass();
    assert!(!s.has(|_, o| matches!(o, OptionDesc::UnlockDoor { .. })));
}

#[test]
fn cr_709_5_copy_and_return_have_both_doors_locked() {
    let mut sc = scenario(&[COPY, FLICKER]);
    sc.cards(P0, Zone::Battlefield, &["Forest", "Forest", "Forest"]);
    sc.cards(P0, Zone::Hand, &[NAME, "Test Print", "Test Rebuild"]);
    let mut s = Script::new(sc.build());
    s.cast_face("Test Vestibule").pay().pass_all();
    let id = room(&s);
    s.cast("Test Print").target_object(id).pay().pass_all();
    let token = *s
        .st
        .zones
        .battlefield
        .iter()
        .find(|o| s.st.object(**o).is_token)
        .unwrap();
    assert!(chars(&s.st, token).name.is_empty());
    assert!(chars(&s.st, token).abilities.is_empty());
    unlock(&mut s, token, Door::Left);
    s.pay();
    assert_eq!(chars(&s.st, token).name, "Test Vestibule");
    s.cast("Test Rebuild").target_object(id).pay().pass_all();
    let returned = *s
        .st
        .zones
        .battlefield
        .iter()
        .find(|o| **o != token && chars(&s.st, **o).has_subtype("Room"))
        .unwrap();
    assert_ne!(id, returned);
    assert!(chars(&s.st, returned).name.is_empty());
    assert_eq!(chars(&s.st, returned).mana_value(), 0);
    assert!(quote(&s, returned, Door::Left).is_some());
}

#[test]
fn cr_709_5_each_door_only_supplies_its_own_abilities() {
    let mut sc = scenario(&[]);
    sc.cards(P0, Zone::Hand, &[NAME, "Test Bear"]);
    let bear = sc.card(P0, Zone::Battlefield, "Test Bear");
    sc.cards(
        P0,
        Zone::Battlefield,
        &["Island", "Island", "Island", "Forest"],
    );
    let mut s = Script::new(sc.build());
    s.cast_face("Test Observatory").pay().pass_all();
    let id = room(&s);
    assert_eq!(chars(&s.st, id).name, "Test Observatory");
    unlock(&mut s, id, Door::Left);
    s.pay();
    assert!(s.can_cast("Test Bear"));
    s.cast("Test Bear").pay().pass_all();
    assert!(s.st.object(bear).tapped);
}

#[test]
fn malformed_rooms_and_discounts_stay_blocked() {
    for bad in [
        ROOM.replacen("Enchantment Room", "Enchantment", 1),
        ROOM.replacen("ManaCost:G", "ManaCost:X G", 1),
        ROOM.replace("AlternateMode:Split", "K:Fuse\nAlternateMode:Split"),
        KEY.replace("You", "Opponent"),
        KEY.replace("Amount$ 1", "Amount$ 0"),
        KEY.replace("Amount$ 1", "Amount$ 2 | AffectedZone$ Hand"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

#[test]
fn cr_709_5b_d_copied_spell_keeps_both_doors_and_unlocks_neither() {
    const ECHO: &str = "Name:Test Echo\nManaCost:0\nTypes:Instant\nA:SP$ CopySpellAbility | ValidTgts$ Permanent | TargetType$ Spell | SpellDescription$ Text.\nOracle:Text.";
    let mut sc = scenario(&[ECHO]);
    sc.cards(P0, Zone::Hand, &[NAME, "Test Echo"]);
    sc.cards(
        P0,
        Zone::Battlefield,
        &["Forest", "Forest", "Island", "Island", "Island"],
    );
    let mut s = Script::new(sc.build());
    s.cast_face("Test Vestibule").pay();
    let spell = s.st.stack[0].id;
    s.cast("Test Echo").target_object(spell).pay().pass_all();
    assert_eq!(chars(&s.st, s.st.stack[1].id).name, "Test Vestibule");
    s.pass_all();
    let token = *s
        .st
        .zones
        .battlefield
        .iter()
        .find(|o| s.st.object(**o).is_token)
        .unwrap();
    assert!(chars(&s.st, token).name.is_empty());
    assert!(!s.has(|_, o| matches!(o, OptionDesc::UnlockDoor { .. })));
    s.pass_all();
    assert!(quote(&s, token, Door::Left).is_some() && quote(&s, token, Door::Right).is_some());
    assert_eq!(s.count(|e| matches!(e, Event::DoorUnlocked { .. })), 1);
    unlock(&mut s, token, Door::Right);
    s.pay();
    assert_eq!(chars(&s.st, token).name, "Test Observatory");
}

#[test]
fn cr_118_7a_free_unlock_does_not_discount_a_spell() {
    let room = ROOM.replace("ManaCost:G", "ManaCost:1");
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[&room, KEY], &[]),
        896,
    );
    for p in [P0, P1] {
        sc.library(p, "Forest", 12);
    }
    sc.turn(P0, Step::PostcombatMain);
    let id = sc.card(P0, Zone::Battlefield, NAME);
    sc.card(P0, Zone::Hand, NAME);
    sc.card(P0, Zone::Battlefield, "Test Key");
    let mut s = Script::new(sc.build());
    assert_eq!(quote(&s, id, Door::Left).unwrap().to_text(), "{0}");
    assert!(!s.has(|_, o| matches!(o, OptionDesc::CastFace { .. })));
    unlock(&mut s, id, Door::Left);
    assert!(s.st.stack.is_empty());
    assert_eq!(chars(&s.st, id).name, "Test Vestibule");
}
