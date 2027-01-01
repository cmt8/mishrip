//! D-2714. A printed leave trigger can return the entire matching
//! hideaway group without publicly revealing a card.
mod knowledge;
use card_model::{FaceDown, describe::rules_text};
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId,
    client::{EventView, HIDDEN, Seat},
    player_view, seat_view,
    testing::Scenario,
    turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Frost Scout";
const SOURCE: &str = "Name:Test Frost Scout\nManaCost:0\nTypes:Creature Human Scout\nPT:2/1\n\
K:Hideaway:4\n\
R:Event$ Moved | ValidCard$ Card.Self | Destination$ Battlefield | ReplacementResult$ Updated | ReplaceWith$ Tap | Description$ Text.\n\
SVar:Tap:DB$ Tap | Defined$ Self | ETB$ True\n\
T:Mode$ ChangesZone | Origin$ Battlefield | Destination$ Any | ValidCard$ Card.Self | Execute$ Return | TriggerDescription$ Text.\n\
SVar:Return:DB$ ChangeZone | Defined$ ExiledWith | Origin$ Exile | Destination$ Hand\n\
Oracle:Hideaway 4. Arrives tapped. Return the hidden card.";
const COPY: &str = "Name:Test Frost Lens\nManaCost:1\nTypes:Artifact\nA:AB$ CopySpellAbility | Cost$ T | TargetType$ Triggered | ValidTgts$ Card,Emblem | SpellDescription$ Text.\nOracle:Text.";
const BOUNCE: &str = "Name:Test Frost Call\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Battlefield | Destination$ Hand | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const STEAL: &str = "Name:Test Frost Trick\nManaCost:0\nTypes:Instant\nA:SP$ GainControl | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";

fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[SOURCE, COPY, BOUNCE, STEAL], &[]),
        2714,
    );
    sc.turn(A, Step::PrecombatMain);
    sc.cards(A, Hand, &[NAME, "Test Frost Call", "Test Frost Call"]);
    sc.card(B, Hand, "Test Frost Trick");
    sc.library(A, "Island", 12);
    sc.library(B, "Swamp", 7);
    sc
}
fn choose(s: &mut Script, name: &str) -> ObjectId {
    assert_eq!(s.kind(), ChoiceKind::Hideaway);
    assert_eq!(s.options().len(), 4);
    assert!(player_view(&s.st, B).revealed.is_empty());
    s.pick(
        "hide",
        |s, o| matches!(o,OptionDesc::Card{card} if s.name(*card)==name),
    );
    let id = *s.st.zones.exile.last().unwrap();
    assert_eq!(s.st.object(id).face_down, Some(FaceDown::Hideaway));
    id
}
fn recall(s: &mut Script) {
    s.cast("Test Frost Call").target(NAME).pass_all();
}
#[test]
fn returning_the_card_is_private_and_resumes_after_saving() {
    let mut prior = None;
    for name in ["Forest", "Mountain"] {
        let mut sc = scene();
        let top = sc.card(A, Library, name);
        let start = sc.build();
        let actual = start.object(top).card;
        let mut s = Script::new(start.clone());
        s.cast(NAME).pass_all().pass_all();
        let source = s.find(A, Battlefield, NAME).unwrap();
        assert!(s.st.object(source).tapped);
        assert!(
            rules_text(s.st.card_def(source))
                .join(" ")
                .contains("Hideaway 4")
        );
        let id = choose(&mut s, name);
        recall(&mut s);
        assert_eq!(s.st.object(id).zone, Exile);
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut saved] {
            g.pass_all();
            assert!(g.st.zones.exile.is_empty());
            let returned = g.find(A, Hand, name).unwrap();
            assert_eq!(g.st.object(returned).face_down, None);
            assert!(g.st.stack.is_empty());
        }
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
        let mut reports = Vec::new();
        for seat in [Seat::Player(B), Seat::Spectator] {
            let mut view = EventView::new(&start, seat);
            let mut model = knowledge::Model::new(&start, seat);
            let mut seen = Vec::new();
            for event in &s.events {
                let batch = view.redact(std::slice::from_ref(event));
                model.check(event, &batch);
                seen.extend(batch);
            }
            let v = seat_view(&s.st, seat);
            model.check_view(&s.st, &v);
            assert!(seen.iter().any(
                |e| matches!(e,Event::MovedUnseen{old,new:HIDDEN,from:Exile,to:Hand,..} if *old==id)
            ));
            assert!(
                !seen
                    .iter()
                    .any(|e| matches!(e,Event::Identified{card,..} if *card==actual))
            );
            reports.push((v, seen));
        }
        if let Some(expected) = prior {
            assert_eq!(reports, expected);
        }
        prior = Some(reports);
    }
}
#[test]
fn a_copied_entry_trigger_adds_a_second_link() {
    let mut sc = scene();
    sc.card(A, Battlefield, "Test Frost Lens");
    let mut s = Script::new(sc.build());
    s.cast(NAME).pass_all();
    let trigger = s.st.stack[0].id;
    s.activate("Test Frost Lens")
        .target_object(trigger)
        .pass_all()
        .pass_all();
    choose(&mut s, "Island");
    s.pass_all();
    choose(&mut s, "Island");
    assert_eq!(s.st.zones.exile.len(), 2);
    recall(&mut s);
    s.pass_all();
    assert!(s.st.zones.exile.is_empty());
    assert_eq!(
        s.st.zones.hands[A.index()]
            .iter()
            .filter(|&&id| s.name(id) == "Island")
            .count(),
        2
    );
}
#[test]
fn leaving_before_hideaway_resolves_strands_only_the_old_link() {
    let mut sc = scene();
    sc.card(A, Library, "Forest");
    let mut s = Script::new(sc.build());
    s.cast(NAME).pass_all();
    recall(&mut s);
    s.pass_all().pass_all();
    let old = choose(&mut s, "Forest");
    s.cast(NAME).pass_all().pass_all();
    choose(&mut s, "Island");
    recall(&mut s);
    s.pass_all();
    assert!(s.find(A, Hand, "Island").is_some());
    assert_eq!(s.st.zones.exile, [old]);
}
#[test]
fn stealing_the_source_does_not_change_ownership_of_the_card() {
    let mut s = Script::new(scene().build());
    s.cast(NAME).pass_all().pass_all();
    choose(&mut s, "Island");
    s.pass().cast("Test Frost Trick").target(NAME).pass_all();
    assert!(player_view(&s.st, B).exile[0].underneath.is_some());
    recall(&mut s);
    assert_eq!(s.st.stack[0].controller, B);
    s.pass_all();
    assert!(s.find(A, Hand, "Island").is_some());
    assert!(s.find(B, Hand, "Island").is_none());
}
#[test]
fn require_one_printed_hideaway_with_only_one_departure_link() {
    for bad in [
        SOURCE.replace("K:Hideaway:4\n",""),
        SOURCE.replace("K:Hideaway:4","K:Hideaway:4\nK:Hideaway:2"),
        SOURCE.replace("Origin$ Battlefield | Destination$ Any","Origin$ Any | Destination$ Battlefield"),
        SOURCE.replace("Defined$ ExiledWith","Defined$ Remembered"),
        SOURCE.replace("Oracle:", "A:AB$ Play | Cost$ T | Defined$ ExiledWith | Amount$ All | Controller$ You | WithoutManaCost$ True | Optional$ True | SpellDescription$ Text.\nOracle:"),
    ] {assert!(!forge_test_blockers(&bad).is_empty(),"{bad}");}
}
