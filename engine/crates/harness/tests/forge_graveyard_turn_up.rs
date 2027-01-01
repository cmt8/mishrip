//! D-2379. See docs/rules-notes/d2379-graveyard-turn-up.md.
use card_model::{CardDefId, CounterKind, FaceDown, Keyword, TurnUpKind, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, client::Seat, layers::chars, seat_view,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Scale Drake";
const DRAKE:&str="Name:Test Scale Drake
ManaCost:1 G G
Types:Creature Drake
PT:3/3
K:Deathtouch
K:Megamorph:4 G
T:Mode$ TurnFaceUp | ValidCard$ Permanent.YouCtrl | Execute$ Return | TriggerZones$ Graveyard | OptionalDecider$ You | TriggerDescription$ Text.
SVar:Return:DB$ GenericChoice | Choices$ Visible,Hidden
SVar:Visible:DB$ ChangeZone | Origin$ Graveyard | Destination$ Battlefield | SpellDescription$ Text.
SVar:Hidden:DB$ ChangeZone | Origin$ Graveyard | Destination$ Battlefield | FaceDown$ True | SpellDescription$ Text.
Oracle:You may return this card from your graveyard to the battlefield face up or face down.";
const FOX: &str =
    "Name:Test Scale Fox\nManaCost:1 G\nTypes:Creature Fox\nPT:2/2\nK:Morph:0\nOracle:Text.";
const PURGE: &str = "Name:Test Scale Mist\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | ValidTgts$ Card | Origin$ Graveyard | Destination$ Exile | SpellDescription$ Text.\nOracle:Text.";
const LOCK: &str = "Name:Test Scale Lock\nManaCost:1\nTypes:Artifact\nR:Event$ Moved | Layer$ CantHappen | ActiveZones$ Battlefield | Origin$ Graveyard | Destination$ Battlefield | ValidLKI$ Creature.Other | Prevent$ True | Description$ Text.\nOracle:Text.";
fn setup(card: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[card, FOX, PURGE, LOCK], &[]),
        2379,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 5);
    }
    for _ in 0..8 {
        sc.card(A, Battlefield, "Forest");
    }
    sc.card(B, Hand, "Test Scale Mist");
    sc
}
fn trigger(mut sc: Scenario) -> Script {
    let fox = sc.card(A, Hand, "Test Scale Fox");
    let mut s = Script::new(sc.build());
    s.pick(
        "cast concealed",
        |_, o| matches!(o,OptionDesc::CastFaceDown{card,..} if *card==fox),
    )
    .pay()
    .pass_all();
    assert!(s.st.stack.is_empty());
    s.pick("turn face up", |_, o| {
        matches!(o, OptionDesc::TurnFaceUp { .. })
    })
    .pay();
    s
}
fn choose_face(s: &mut Script) {
    assert_eq!(s.st.stack.len(), 1);
    assert_eq!(s.kind(), ChoiceKind::Priority);
    s.pass_all();
    assert_eq!(s.kind(), ChoiceKind::MayAbility);
    s.pick("return", |_, o| *o == OptionDesc::Accept);
    assert!(matches!(s.kind(), ChoiceKind::ChooseOne { .. }));
    assert_eq!(s.options().len(), 2);
    for (idx, label) in [(0, "face up"), (1, "face down")] {
        assert!(s.has(|_,o|matches!(o,OptionDesc::Instruction{index,text} if *index==idx && text.contains(label))));
    }
}
#[test]
fn only_your_graveyard_card_triggers_and_declining_leaves_it_there() {
    let mut sc = setup(DRAKE);
    let card = sc.card(A, Graveyard, NAME);
    let other = sc.card(B, Graveyard, NAME);
    sc.card(A, Battlefield, NAME);
    let mut s = trigger(sc);
    assert_eq!(s.st.stack.len(), 1);
    let text = rules_text(s.st.card_def(card)).join(" ");
    assert!(
        text.contains("from your graveyard to the battlefield face up or face down")
            && text.matches("from your graveyard").count() == 1,
        "{text}"
    );
    s.pass_all();
    assert_eq!((s.who(), s.kind()), (A, ChoiceKind::MayAbility));
    s.pick("decline", |_, o| *o == OptionDesc::Decline);
    assert_eq!(s.st.object(card).zone, Graveyard);
    assert_eq!(s.st.object(other).zone, Graveyard);
}
#[test]
fn both_faces_chosen_only_at_resolution_replay_and_only_megamorph_works() {
    let mut sc = setup(DRAKE);
    let card = sc.card(A, Graveyard, NAME);
    let mut s = trigger(sc);
    let printed = s.st.object(card).card;
    choose_face(&mut s);
    for face in [0, 1] {
        let mut g = Script::new(load_json(&save_json(&s.st)).unwrap());
        g.pick(
            "face",
            |_, o| matches!(o,OptionDesc::Instruction{index,..} if *index==face),
        );
        assert!(g.st.stack.is_empty());
        assert!(g.st.zones.list(Graveyard, A).is_empty());
        if face == 0 {
            let id = g.find(A, Battlefield, NAME).unwrap();
            assert_eq!(chars(&g.st, id).power, Some(3));
            assert!(chars(&g.st, id).has(Keyword::Deathtouch));
            assert_eq!(g.st.object(id).counters_of(CounterKind::PlusOne), 0);
            continue;
        }
        let id = *g
            .st
            .zones
            .battlefield
            .iter()
            .find(|&&id| g.st.object(id).face_down.is_some())
            .unwrap();
        assert_eq!(g.st.object(id).face_down, Some(FaceDown::Turned));
        assert_eq!(chars(&g.st, id).power, Some(2));
        assert!(!chars(&g.st, id).has(Keyword::Deathtouch));
        for seat in [Seat::Player(A), Seat::Player(B), Seat::Spectator] {
            let view = seat_view(&g.st, seat);
            let obj = view.battlefield.iter().find(|o| o.id == id).unwrap();
            assert_eq!(obj.card, CardDefId::FACE_DOWN);
            assert_eq!(obj.underneath, (seat == Seat::Player(A)).then_some(printed));
        }
        assert!(!g.has(|_, o| matches!(
            o,
            OptionDesc::TurnFaceUp {
                kind: TurnUpKind::ManaCost,
                ..
            }
        )));
        g.pick("megamorph",|_,o|matches!(o,OptionDesc::TurnFaceUp{object,kind:TurnUpKind::Megamorph,..} if *object==id)).pay();
        assert_eq!(g.st.object(id).counters_of(CounterKind::PlusOne), 1);
        assert_eq!(chars(&g.st, id).power, Some(4));
        assert!(g.st.stack.is_empty());
    }
}
#[test]
fn exiling_the_original_in_response_removes_both_return_options() {
    let mut sc = setup(DRAKE);
    let card = sc.card(A, Graveyard, NAME);
    let mut s = trigger(sc);
    s.pass()
        .cast("Test Scale Mist")
        .target_object(card)
        .pay()
        .pass_all()
        .pass_all();
    assert_eq!(s.kind(), ChoiceKind::Priority);
    assert!(s.st.stack.is_empty());
    assert!(s.find(A, Exile, NAME).is_some());
}
#[test]
fn printed_entry_counters_only_exist_on_the_face_up_return() {
    let modified = DRAKE.replace("K:Deathtouch", "K:Deathtouch\nK:etbCounter:P1P1:2");
    for face in [0, 1] {
        let mut sc = setup(&modified);
        sc.card(A, Graveyard, NAME);
        let mut s = trigger(sc);
        choose_face(&mut s);
        s.pick(
            "face",
            |_, o| matches!(o,OptionDesc::Instruction{index,..} if *index==face),
        );
        let total =
            s.st.zones
                .battlefield
                .iter()
                .map(|&id| s.st.object(id).counters_of(CounterKind::PlusOne))
                .sum::<u32>();
        assert_eq!(total, if face == 0 { 2 } else { 0 });
    }
}
#[test]
fn reject_unscoped_triggers_and_changed_face_choices() {
    for (from, to) in [
        ("TriggerZones$ Graveyard", "TriggerZones$ Battlefield"),
        ("Permanent.YouCtrl", "Permanent"),
        (" | OptionalDecider$ You", ""),
        ("Choices$ Visible,Hidden", "Choices$ Visible,Visible"),
        ("FaceDown$ True", "FaceDown$ False"),
        ("FaceDown$ True", "FaceDown$ True | Tapped$ True"),
    ] {
        let bad = DRAKE.replace(from, to);
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

#[test]
fn an_entry_prohibition_prevents_both_returns() {
    let mut sc = setup(DRAKE);
    let card = sc.card(A, Graveyard, NAME);
    sc.card(B, Battlefield, "Test Scale Lock");
    let mut s = trigger(sc);
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all();
    assert_eq!(s.kind(), ChoiceKind::Priority);
    assert_eq!(s.st.object(card).zone, Graveyard);
    assert!(s.st.object(card).face_down.is_none());
}
