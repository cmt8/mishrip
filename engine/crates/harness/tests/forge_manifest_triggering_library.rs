//! D-1794. The player whose step it is supplies the card. Its owner survives the death.
use card_model::{FaceDown, describe::rules_text};
use engine_core::{
    ChoiceKind, Event, GameConfig, PlayerId, client::Seat, layers::chars, seat_view,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const NAME: &str = "Test Fog Gatherer";
const HOST:&str="Name:Test Fog Gatherer
ManaCost:3 G
Types:Creature Frog
PT:4/4
T:Mode$ Phase | Phase$ Upkeep | ValidPlayer$ Player.Opponent | TriggerZones$ Battlefield | Execute$ Mist | TriggerDescription$ Text.
SVar:Mist:DB$ Manifest | Amount$ 1 | Defined$ ValidLibrary Card.TopLibrary+ControlledBy TriggeredPlayer
T:Mode$ ChangesZone | Origin$ Battlefield | Destination$ Graveyard | ValidCard$ Creature.YouDontOwn+YouCtrl | TriggerZones$ Battlefield | Execute$ Lose | TriggerDescription$ Text.
SVar:Lose:DB$ LoseLife | Defined$ TriggeredCardOwner | LifeAmount$ 3 | SubAbility$ Gain
SVar:Gain:DB$ GainLife | Defined$ You | LifeAmount$ 1
Oracle:Text.";
const DRAW: &str = "Name:Test Fog Look\nManaCost:0\nTypes:Instant\nA:SP$ Draw | NumCards$ 1 | SpellDescription$ Text.\nOracle:Text.";
const KILL: &str = "Name:Test Fog Drop\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const SWEEP: &str = "Name:Test Fog Wave\nManaCost:0\nTypes:Instant\nA:SP$ DestroyAll | ValidCards$ Creature | SpellDescription$ Text.\nOracle:Text.";
const AWAY: &str = "Name:Test Fog Clear\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | ValidTgts$ Card | Origin$ Graveyard | Destination$ Exile | SpellDescription$ Text.\nOracle:Text.";
fn scene(last: PlayerId) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[HOST, DRAW, KILL, SWEEP, AWAY], &[]),
        1794,
    );
    sc.turn(last, Step::End);
    sc.card(A, Battlefield, NAME);
    sc.library(A, "Forest", 5);
    sc.library(C, "Plains", 5);
    sc.cards(
        B,
        Hand,
        &[
            "Test Fog Look",
            "Test Fog Drop",
            "Test Fog Wave",
            "Test Fog Clear",
        ],
    );
    sc
}
fn upkeep(sc: Scenario) -> Script {
    let mut s = Script::new(sc.build());
    s.pass_all();
    assert_eq!(s.st.turn.step, Step::Upkeep);
    s
}
#[test]
fn reads_the_opponents_changed_top_on_resolution_and_only_the_controller_sees_it() {
    let mut sc = scene(A);
    sc.cards(B, Library, &["Island", "Mountain"]);
    let mut s = upkeep(sc);
    assert_eq!(s.st.stack.len(), 1);
    let text = rules_text(s.st.card_def(s.find(A, Battlefield, NAME).unwrap())).join(" ");
    for phrase in [
        "manifest the top card of that player's library",
        "its owner loses 3 life",
        "you gain 1 life",
    ] {
        assert!(text.contains(phrase), "{text}");
    }
    s.cast("Test Fog Look").pass_all();
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.pass_all();
        assert!(g.find(B, Hand, "Mountain").is_some());
        let hidden = *g
            .st
            .zones
            .battlefield
            .iter()
            .find(|&&id| g.st.object(id).owner == B)
            .unwrap();
        let card = g.st.catalog.find("Island").unwrap();
        assert_eq!(g.st.object(hidden).card, card);
        assert_eq!(g.st.object(hidden).face_down, Some(FaceDown::Manifest));
        assert_eq!(chars(&g.st, hidden).controller, A);
        for seat in [
            Seat::Player(A),
            Seat::Player(B),
            Seat::Player(C),
            Seat::Spectator,
        ] {
            let v = seat_view(&g.st, seat);
            let o = v.battlefield.iter().find(|o| o.id == hidden).unwrap();
            assert_eq!(o.underneath, (seat == Seat::Player(A)).then_some(card));
        }
        g.cast("Test Fog Drop").target_object(hidden).pass_all();
        let dead = g.find(B, Graveyard, "Island").unwrap();
        assert_eq!(g.st.stack.len(), 1);
        g.cast("Test Fog Clear").target_object(dead).pass_all();
        assert!(g.find(B, Exile, "Island").is_some());
        g.pass_all();
        assert_eq!([A, B, C].map(|p| g.st.player(p).life), [41, 37, 40]);
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
#[test]
fn simultaneous_deaths_use_the_departed_control_and_owner_even_when_source_dies() {
    let mut sc = scene(A);
    sc.card(B, Library, "Island");
    sc.card(B, Battlefield, NAME);
    let mut s = upkeep(sc);
    s.pass_all();
    s.cast("Test Fog Wave").pass_all().keep_graveyard_order();
    assert_eq!(s.st.stack.len(), 1);
    s.st = load_json(&save_json(&s.st)).unwrap();
    s.pass_all();
    assert_eq!([A, B, C].map(|p| s.st.player(p).life), [41, 37, 40]);
}
#[test]
fn own_upkeep_or_empty_library_yields_no_manifest() {
    for last in [A, C] {
        let mut s = upkeep(scene(last));
        if last == A {
            assert_eq!(s.st.stack.len(), 1);
            s.pass_all();
        }
        assert!(s.st.stack.is_empty());
        assert_eq!(s.kind(), ChoiceKind::Priority);
        assert_eq!(s.st.zones.battlefield.len(), 1);
        assert_eq!(s.count(|e| matches!(e, Event::Drew { .. })), 0);
    }
}
#[test]
fn wrong_event_and_mismatched_owner_references_stay_blocked() {
    for bad in [
        HOST.replace(
            "ControlledBy TriggeredPlayer",
            "ControlledBy TriggeredTarget",
        ),
        HOST.replace(
            "Amount$ 1 | Defined$ ValidLibrary",
            "Amount$ 2 | Defined$ ValidLibrary",
        ),
        HOST.replace("TriggeredCardOwner", "TriggeredPlayer"),
        HOST.replace(
            "LoseLife | Defined$ TriggeredCardOwner",
            "LoseLife | ValidTgts$ Player | Defined$ TriggeredCardOwner",
        ),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
