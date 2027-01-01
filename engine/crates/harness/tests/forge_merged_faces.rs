//! CR 708.9, 731.2e–j. One merged object, distinct faces.
use card_model::{CardDefId, FaceDown, Keyword};
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId,
    actions::{GameAction, execute},
    client::{EventView, HIDDEN, Seat},
    copy,
    layers::chars,
    seat_view,
    testing::Scenario,
    zones::Zone::*,
};
use harness::{forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const FOX: &str =
    "Name:Test Meadow Fox\nManaCost:1\nTypes:Creature Fox\nPT:2/2\nK:Vigilance\nOracle:Vigilance";
const MOTH: &str = "Name:Test Meadow Moth\nManaCost:2\nTypes:Creature Insect\nPT:3/1\nK:Flying\nK:Mutate:1\nOracle:Text.";
const CHANGE: &str = "Name:Test Meadow Cat\nManaCost:4\nTypes:Creature Cat\nPT:2/4\nK:Reach\n\
A:AB$ SetState | Cost$ 0 | Defined$ Self | Mode$ Transform | SpellDescription$ Text.\n\
AlternateMode:DoubleFaced\nOracle:Text.\n\nALTERNATE\n\n\
Name:Test Meadow Leopard\nManaCost:no cost\nTypes:Creature Cat\nPT:5/5\nK:Trample\nOracle:Trample";
const BOUND: &str = "Name:Test Day Lynx\nManaCost:1\nTypes:Creature Cat\nPT:1/3\nK:Daybound\n\
AlternateMode:DoubleFaced\nOracle:Daybound\n\nALTERNATE\n\n\
Name:Test Night Lynx\nManaCost:no cost\nTypes:Creature Cat\nPT:4/4\nK:Nightbound\nOracle:Nightbound";
const RETURN: &str = "Name:Test Meadow Breeze\nManaCost:0\nTypes:Instant\n\
A:SP$ ChangeZone | ValidTgts$ Creature | Origin$ Battlefield | Destination$ Hand | SpellDescription$ Text.\nOracle:Text.";
fn setup(name: &str, hidden: bool) -> (Script, ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[FOX, MOTH, CHANGE, RETURN, BOUND], &[]),
        1422,
    );
    let id = sc.card(A, Battlefield, name);
    if hidden {
        sc.st.objects.get_mut(&id).unwrap().face_down = Some(FaceDown::Manifest);
    }
    sc.cards(A, Battlefield, &["Forest"; 3]);
    sc.cards(A, Hand, &["Test Meadow Breeze", "Test Meadow Moth"]);
    (Script::new(sc.build()), id)
}
fn merge(s: &mut Script, id: ObjectId, above: bool) {
    s.cast_with("Test Meadow Moth")
        .target_object(id)
        .pay()
        .pass_all();
    assert!(matches!(s.kind(), ChoiceKind::Mutate { .. }));
    s.pick("position", |_, o| *o == OptionDesc::Mutate { above });
    s.st = load_json(&save_json(&s.st)).unwrap();
}
#[test]
fn transform_only_the_double_faced_component_and_skip_the_older_pending_transform() {
    for above in [false, true] {
        let (mut s, id) = setup("Test Meadow Cat", false);
        merge(&mut s, id, above);
        assert!(!copy::double_faced(&s.st.catalog, s.st.object(id)));
        execute(
            &mut s.st,
            GameAction::FaceDown {
                object: id,
                how: FaceDown::Manifest,
            },
        );
        assert!(s.st.object(id).face_down.is_none());
        assert!(chars(&s.st, id).has(Keyword::Reach));
        for _ in 0..2 {
            s.pick(
                "transform",
                |_, o| matches!(o,OptionDesc::ActivateAbility{source,..} if *source==id),
            )
            .pay();
        }
        s.pass_all();
        s.st = load_json(&save_json(&s.st)).unwrap();
        s.pass_all();
        let o = s.st.object(id);
        assert_eq!(
            (o.transforms, o.face, o.merged[0].face),
            (1, u8::from(!above), u8::from(above))
        );
        let c = chars(&s.st, id);
        assert!(c.has(Keyword::Trample) && !c.has(Keyword::Reach) && c.has(Keyword::Flying));
        assert_eq!(
            c.name,
            if above {
                "Test Meadow Moth"
            } else {
                "Test Meadow Leopard"
            }
        );
        assert_eq!(c.mana_value(), if above { 2 } else { 4 });
    }
}
#[test]
fn a_hidden_lower_card_is_revealed_when_bounced_without_identifying_its_new_hand_object() {
    let (mut s, id) = setup("Test Meadow Fox", true);
    let card = s.st.object(id).card;
    let mut watch = EventView::new(&s.st, Seat::Player(B));
    merge(&mut s, id, true);
    let seen = watch.redact(&s.events);
    assert!(!seen.iter().any(|e| matches!(
        e,
        Event::RevealedComponent { .. } | Event::TurnedFaceUp { .. }
    )));
    let view = seat_view(&s.st, Seat::Player(B));
    let lower = &view
        .battlefield
        .iter()
        .find(|o| o.id == id)
        .unwrap()
        .components[1];
    assert_eq!((lower.card, lower.underneath), (CardDefId::FACE_DOWN, None));
    assert!(!chars(&s.st, id).has(Keyword::Vigilance));
    let start = s.events.len();
    s.cast("Test Meadow Breeze")
        .target_object(id)
        .pay()
        .pass_all();
    let seen = watch.redact(&s.events[start..]);
    assert!(seen.iter().any(
        |e| matches!(e,Event::RevealedComponent{object,card:c,owner:A} if *object==id && *c==card)
    ));
    assert_eq!(
        seen.iter()
            .filter(|e| matches!(e,Event::MovedUnseen{old,new:HIDDEN,to:Hand,..} if *old==id))
            .count(),
        2
    );
    assert!(s.find(A, Hand, "Test Meadow Fox").is_some());
    assert!(s.find(A, Hand, "Test Meadow Moth").is_some());
}
#[test]
fn day_and_night_follow_the_bound_face_under_a_single_faced_card() {
    use engine_core::turn::TimeOfDay::{Day, Night};
    let (mut s, id) = setup("Test Day Lynx", false);
    merge(&mut s, id, true);
    assert!(chars(&s.st, id).has(Keyword::Daybound));
    for (now, face) in [(Night, 1), (Day, 0)] {
        execute(&mut s.st, GameAction::SetTimeOfDay(now));
        s.pass_all();
        assert_eq!(s.st.object(id).face, 0);
        assert_eq!(s.st.object(id).merged[0].face, face);
        assert_eq!(chars(&s.st, id).has(Keyword::Nightbound), face == 1);
    }
}
#[test]
fn the_face_down_permanent_turns_up_as_a_unit() {
    let (mut s, id) = setup("Test Meadow Fox", true);
    merge(&mut s, id, false);
    assert!(s.st.object(id).face_down.is_some());
    assert!(!chars(&s.st, id).has(Keyword::Flying));
    s.pick(
        "turn up",
        |_, o| matches!(o,OptionDesc::TurnFaceUp{object,..} if *object==id),
    )
    .pay();
    assert!(chars(&s.st, id).has(Keyword::Vigilance));
    assert!(chars(&s.st, id).has(Keyword::Flying));
    execute(
        &mut s.st,
        GameAction::FaceDown {
            object: id,
            how: FaceDown::Manifest,
        },
    );
    assert_eq!(
        s.st.object(id).merged[0].face_down,
        Some(FaceDown::Manifest)
    );
    execute(&mut s.st, GameAction::TurnFaceUp { object: id });
    assert_eq!(s.st.object(id).merged[0].face_down, None);
    assert!(chars(&s.st, id).has(Keyword::Flying));
}
#[test]
fn an_instant_component_prevents_turning_up() {
    let (mut s, id) = setup("Test Meadow Breeze", true);
    merge(&mut s, id, false);
    assert!(!s.has(|_, o| matches!(o,OptionDesc::TurnFaceUp{object,..} if *object==id)));
    execute(&mut s.st, GameAction::TurnFaceUp { object: id });
    assert!(s.st.object(id).face_down.is_some());
    assert!(!chars(&s.st, id).has(Keyword::Flying));
}
