//! D-1800. See docs/rules-notes/d1800-turn-face-down.md.
use card_model::{CardDefId, CardType, CounterKind, FaceDown, TurnUpKind, describe::rules_text};
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, Response,
    client::{EventView, HIDDEN, Seat},
    layers::chars,
    seat_view,
    testing::Scenario,
    turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const FOG:&str="Name:Test Silver Haze
ManaCost:0
Types:Instant
A:SP$ SetState | ValidTgts$ Creature | Mode$ TurnFaceDown | FaceDownSetType$ Artifact & Creature & Cyberman | FaceDownPower$ 2 | FaceDownToughness$ 2 | SpellDescription$ Text.
Oracle:Text.";
const RAIDER:&str="Name:Test Quiet Raider
ManaCost:2
Types:Creature Scout
PT:1/2
T:Mode$ DamageDone | ValidSource$ Card.Self | ValidTarget$ Player | Execute$ Hide | CombatDamage$ True | TriggerDescription$ Text.
SVar:Hide:DB$ Dig | Defined$ TriggeredTarget | DigNum$ 2 | GainControl$ True | ChangeNum$ All | DestinationZone$ Battlefield | FaceDown$ True | FaceDownPower$ 2 | FaceDownToughness$ 2 | FaceDownSetType$ Artifact & Creature & Cyberman
Oracle:Text.";
const BAT:&str="Name:Test Restless Bat
ManaCost:U
Types:Creature Bat
PT:5/3
K:Flying
K:Morph:U
A:AB$ SetState | Cost$ 0 | Defined$ Self | Mode$ TurnFaceDown | SpellDescription$ Text.
T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ Learn | TriggerDescription$ Text.
SVar:Learn:DB$ Draw | NumCards$ 2
Oracle:Text.";
const CAT: &str = "Name:Test Mild Cat
ManaCost:2
Types:Creature Cat
PT:3/1
A:AB$ SetState | Cost$ 0 | Defined$ Self | Mode$ Transform | SpellDescription$ Text.
AlternateMode:DoubleFaced
Oracle:Text.

ALTERNATE

Name:Test Angry Cat
ManaCost:no cost
Types:Creature Cat
PT:5/5
Oracle:";
const COPY: &str = "Name:Test Quiet Mirror\nManaCost:0\nTypes:Instant\nA:SP$ CopyPermanent | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const STOP: &str = "Name:Test Closed Arch\nManaCost:2\nTypes:Artifact\nR:Event$ Moved | ActiveZones$ Battlefield | Origin$ Graveyard,Library | Destination$ Battlefield | ValidLKI$ Creature.Other | Prevent$ True | Layer$ CantHappen | Description$ Text.\nOracle:Text.";
const LIFT: &str = "Name:Test Quiet Wind\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | ValidTgts$ Creature | Origin$ Battlefield | Destination$ Hand | SpellDescription$ Text.\nOracle:Text.";

fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::free_for_all(3),
        forge_test_catalog(&[FOG, RAIDER, BAT, CAT, COPY, STOP, LIFT], &[]),
        1800,
    );
    sc.turn(A, Step::PrecombatMain);
    sc.card(A, Battlefield, "Island");
    sc.library(A, "Plains", 10);
    sc
}
fn cyberman(s: &Script, id: ObjectId, size: i32) {
    let c = chars(&s.st, id);
    assert!(c.is(CardType::Creature) && c.is(CardType::Artifact));
    assert_eq!(c.subtypes, ["Cyberman"]);
    assert_eq!((c.power, c.toughness), (Some(size), Some(size)));
    assert!(c.name.is_empty() && c.colors.is_empty() && c.mana_cost.is_none());
    assert!(c.abilities.is_empty() && c.keywords.is_empty());
}
#[test]
fn keeps_the_permanent_and_its_counters_but_only_copies_the_new_face() {
    let mut sc = scene();
    let bat = sc.card(A, Battlefield, "Test Restless Bat");
    sc.tapped(bat);
    sc.counters(bat, CounterKind::PlusOne, 1);
    sc.cards(A, Hand, &["Test Silver Haze", "Test Quiet Mirror"]);
    let mut s = Script::new(sc.build());
    s.cast("Test Silver Haze")
        .target_object(bat)
        .pay()
        .pass_all();
    cyberman(&s, bat, 3);
    assert!(s.st.object(bat).tapped);
    assert_eq!(s.st.object(bat).face_down, Some(FaceDown::Cyberman));
    s.cast("Test Quiet Mirror")
        .target_object(bat)
        .pay()
        .pass_all();
    let copy = *s
        .st
        .zones
        .battlefield
        .iter()
        .find(|&&id| s.st.object(id).is_token)
        .unwrap();
    cyberman(&s, copy, 2);
    assert!(s.st.object(copy).face_down.is_none());
    assert!(!s.has(|_,o|matches!(o,OptionDesc::TurnFaceUp{object,kind:TurnUpKind::ManaCost,..} if *object==bat)));
    s.pick(
        "morph",
        |_, o| matches!(o,OptionDesc::TurnFaceUp{object,kind:TurnUpKind::Morph,..} if *object==bat),
    )
    .pay();
    assert_eq!(chars(&s.st, bat).power, Some(6));
    assert!(s.st.object(bat).tapped);
    assert_eq!(s.count(|e| matches!(e, Event::Drew { .. })), 0);
    cyberman(&s, copy, 2);
}
#[test]
fn turning_down_has_no_effect_on_a_face_down_double_faced_or_departed_target() {
    let mut sc = scene();
    let bat = sc.card(A, Battlefield, "Test Restless Bat");
    let cat = sc.card(A, Battlefield, "Test Mild Cat");
    let runner = sc.card(A, Battlefield, "Test Quiet Raider");
    sc.cards(A, Hand, &["Test Silver Haze"; 3]);
    sc.card(A, Hand, "Test Quiet Wind");
    let mut s = Script::new(sc.build());
    s.activate("Test Restless Bat").pay().pass_all();
    assert_eq!(s.st.object(bat).face_down, Some(FaceDown::Turned));
    s.cast("Test Silver Haze")
        .target_object(bat)
        .pay()
        .pass_all();
    assert!(!chars(&s.st, bat).is(CardType::Artifact));
    assert_eq!(s.st.object(bat).face_down, Some(FaceDown::Turned));
    s.cast("Test Silver Haze")
        .target_object(cat)
        .pay()
        .pass_all();
    assert!(s.st.object(cat).face_down.is_none());
    s.cast("Test Silver Haze")
        .target_object(runner)
        .pay()
        .cast("Test Quiet Wind")
        .target_object(runner)
        .pay()
        .pass_all()
        .pass_all();
    assert!(!s.st.still_there(runner));
    assert_eq!(s.count(|e| matches!(e, Event::FaceDown { .. })), 1);
}
fn attack(mut sc: Scenario) -> Script {
    sc.turn(A, Step::BeginningOfCombat);
    let attacker = sc.card(A, Battlefield, "Test Quiet Raider");
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(attacker)).join(" ");
    assert!(
        text.contains("top two cards of that player's library"),
        "{text}"
    );
    s.pass_all()
        .pick("attack", |_, o| {
            *o == OptionDesc::Attack {
                attacker,
                defender: B,
            }
        })
        .pass_all();
    while s.kind() == ChoiceKind::DeclareBlockers {
        s.respond(Response::Pick(vec![]));
    }
    s.pass_all();
    assert_eq!(s.st.stack.len(), 1);
    s
}
#[test]
fn only_the_controller_can_see_the_faces_from_the_damaged_library() {
    let mut sc = scene();
    let spare = sc.card(B, Library, "Mountain");
    let first = sc.card(B, Library, "Test Silver Haze");
    let second = sc.card(B, Library, "Test Restless Bat");
    let mut s = attack(sc);
    s.st = load_json(&save_json(&s.st)).unwrap();
    let hidden = [s.st.object(first).card, s.st.object(second).card];
    let mut owner = EventView::new(&s.st, Seat::Player(B));
    let mut public = EventView::new(&s.st, Seat::Spectator);
    let offset = s.events.len();
    s.pass_all();
    let events = owner.redact(&s.events[offset..]);
    assert_eq!(public.redact(&s.events[offset..]), events);
    assert!(!events.iter().any(
        |e| matches!(e,Event::Identified{card,..} if hidden.contains(card))
            || matches!(e, Event::Revealed { .. })
    ));
    assert_eq!(s.st.zones.libraries[B.index()], [spare]);
    assert_eq!(s.count(|e| matches!(e, Event::Drew { .. })), 0);
    for face in hidden {
        let id = *s
            .st
            .zones
            .battlefield
            .iter()
            .find(|&&id| s.st.object(id).card == face)
            .unwrap();
        cyberman(&s, id, 2);
        assert_eq!(s.st.object(id).owner, B);
        assert_eq!(chars(&s.st, id).controller, A);
        assert!(events.iter().any(|e|matches!(e,Event::Identified{object,card:CardDefId::FACE_DOWN_CYBERMAN,..} if *object==id)));
        assert!(
            events
                .iter()
                .any(|e| matches!(e,Event::MovedUnseen{owner:B,old:HIDDEN,new,..} if *new==id))
        );
        for seat in [
            Seat::Player(A),
            Seat::Player(B),
            Seat::Player(C),
            Seat::Spectator,
        ] {
            let view = seat_view(&s.st, seat);
            let object = view.battlefield.iter().find(|o| o.id == id).unwrap();
            assert_eq!(object.underneath, (seat == Seat::Player(A)).then_some(face));
        }
        assert!(!s.has(|_,o|matches!(o,OptionDesc::TurnFaceUp{object,kind:TurnUpKind::ManaCost,..} if *object==id)));
    }
}
#[test]
fn one_available_card_or_prevented_move() {
    for prevent in [false, true] {
        let mut sc = scene();
        if prevent {
            sc.card(C, Battlefield, "Test Closed Arch");
        }
        let cat = sc.card(B, Library, "Test Mild Cat");
        let mut s = attack(sc);
        s.pass_all();
        if prevent {
            assert!(s.st.still_there(cat));
            assert!(s.st.object(cat).face_down.is_none());
            assert_eq!(s.count(|e| matches!(e, Event::ManifestPrevented { .. })), 1);
        } else {
            assert!(!s.st.still_there(cat));
            let id = *s
                .st
                .zones
                .battlefield
                .iter()
                .find(|&&id| s.st.object(id).owner == B)
                .unwrap();
            cyberman(&s, id, 2);
        }
    }
}
#[test]
fn reject_other_values_targets_and_sources() {
    for bad in [
        FOG.replace("Cyberman", "Bird"),
        FOG.replace("Power$ 2", "Power$ 3"),
        FOG.replace(" | FaceDownToughness$ 2", ""),
        FOG.replace("ValidTgts$ Creature", "ValidTgts$ Player"),
        RAIDER.replace("GainControl$ True", "GainControl$ False"),
        RAIDER.replace("Defined$ TriggeredTarget", "Defined$ You"),
        RAIDER.replace("ChangeNum$ All", "ChangeNum$ 1"),
        RAIDER.replace("DigNum$ 2", "DigNum$ 0"),
        RAIDER.replace("DestinationZone$ Battlefield", "DestinationZone$ Exile"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
