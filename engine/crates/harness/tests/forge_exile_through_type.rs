//! D-2602. See docs/rules-notes/d2602-exile-through-type.md.
use card_model::{CardDefId, FaceDown, describe::rules_text};
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, PlayerId, Response, client::Seat, layers::chars,
    seat_view, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const NAME: &str = "Test Dusk Specter";
const WATCHER:&str="Name:Test Dusk Specter
ManaCost:0
Types:Creature Nightmare Horror
PT:2/3
S:Mode$ Continuous | AffectedDefined$ Self | AddPower$ X | AddToughness$ X | Description$ Text.
SVar:X:Count$ValidExile Card.OppOwn
T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self,Nightmare.Other+YouCtrl,Horror.Other+YouCtrl | Execute$ Seek | TriggerZones$ Battlefield | TriggerDescription$ Text.
SVar:Seek:DB$ DigUntil | ValidTgts$ Opponent | Valid$ Land | ValidDescription$ land | FoundDestination$ Exile | RevealedDestination$ Exile | IsCurse$ True
Oracle:Whenever this or a qualifying ally enters, target opponent exiles cards from the top of their library until they exile a land card.";
const OWN:&str="Name:Test Dusk Counter
ManaCost:0
Types:Creature Elemental
PT:*/1+*
S:Mode$ Continuous | CharacteristicDefining$ True | SetPower$ X | SetToughness$ Y | Description$ Text.
SVar:X:Count$ValidExile Card.YouOwn
SVar:Y:Count$ValidExile Card.YouOwn/Plus.1
Oracle:Text.";
const BOTH: &str =
    "Name:Test Dusk Twin\nManaCost:0\nTypes:Creature Nightmare Horror\nPT:1/1\nOracle:";
const FOX: &str = "Name:Test Dusk Fox\nManaCost:0\nTypes:Creature Fox\nPT:1/1\nOracle:";
const TAKE: &str = "Name:Test Dusk Theft\nManaCost:0\nTypes:Instant\nA:SP$ GainControl | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const LOSS: &str = "Name:Test Dusk Debt\nManaCost:0\nTypes:Instant\nA:SP$ LoseLife | ValidTgts$ Player | LifeAmount$ 1\nOracle:Text.";
const PULL: &str = "Name:Test Unfold\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | ValidTgts$ Card.faceUp | Origin$ Exile | ChangeNum$ 1 | Destination$ Graveyard\nOracle:Text.";
const WATCH: &str = "Name:Test Shelf Warden\nManaCost:2\nTypes:Creature Bird\nPT:1/2\n\
 T:Mode$ ChangesZoneAll | Origin$ Library | Destination$ Exile | ValidCards$ Card.!token | TriggerZones$ Battlefield | Execute$ Rise | TriggerDescription$ Whenever one or more cards leave libraries for exile, gain 3 life.\n\
 SVar:Rise:DB$ GainLife | LifeAmount$ 3\nOracle:Whenever one or more cards are exiled from libraries, you gain 3 life.";

fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[WATCHER, OWN, BOTH, FOX, TAKE, LOSS, PULL, WATCH], &[]),
        2602,
    );
    sc.turn(A, Step::PrecombatMain);
    sc.library(A, "Island", 7);
    sc.library(C, "Forest", 5);
    sc
}
fn stats(s: &Script, id: ObjectId) -> (i32, i32) {
    let c = chars(&s.st, id);
    (c.power.unwrap(), c.toughness.unwrap())
}
#[test]
fn exile_each_actual_card_including_the_land_with_no_separate_reveal() {
    let mut sc = scene();
    let spell = sc.card(A, Hand, NAME);
    sc.card(C, Battlefield, "Test Shelf Warden");
    sc.cards(
        B,
        Library,
        &["Mountain", "Forest", "Test Dusk Fox", "Test Dusk Twin"],
    );
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(spell)).join(" ");
    assert!(
        text.contains("cards your opponents own in exile")
            && text.contains("target opponent exiles cards")
            && text.contains("until they exile a land card"),
        "{text}"
    );
    s.cast(NAME).pass_all().target_player(B);
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.pass_all();
        if g.kind() == ChoiceKind::OrderTriggers {
            g.respond(Response::Order(vec![0, 1, 2]));
        }
        let id = g.find(A, Battlefield, NAME).unwrap();
        assert_eq!(stats(g, id), (5, 6));
        assert_eq!(g.st.zones.list(Library, B).len(), 1);
        assert_eq!(g.st.zones.list(Library, C).len(), 5);
        assert_eq!(g.st.stack.len(), 3);
        assert_eq!(g.st.zones.exile.len(), 3);
        assert!(g.find(B, Exile, "Forest").is_some());
        assert!(g.find(B, Library, "Mountain").is_some());
        assert!(!g.events.iter().any(|e| matches!(e, Event::Revealed { .. })));
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}

#[test]
fn owner_relations_include_hidden_cards_without_disclosing_them_and_follow_control() {
    let mut sc = scene();
    let watcher = sc.card(A, Battlefield, NAME);
    let counter = sc.card(A, Battlefield, "Test Dusk Counter");
    let hand = sc.card(A, Hand, "Test Dusk Counter");
    let another = sc.card(B, Graveyard, "Test Dusk Counter");
    let own = sc.card(A, Exile, "Plains");
    let other = sc.card(B, Exile, "Island");
    sc.card(B, Exile, "Forest");
    sc.card(B, Exile, "Swamp");
    let hidden = sc.card(C, Exile, "Mountain");
    sc.st.objects.get_mut(&hidden).unwrap().face_down = Some(FaceDown::Exiled);
    sc.cards(A, Hand, &["Test Unfold", "Test Unfold"]);
    sc.card(B, Hand, "Test Dusk Theft");
    let mut s = Script::new(sc.build());
    assert_eq!(stats(&s, watcher), (6, 7));
    assert_eq!(stats(&s, counter), (1, 2));
    assert_eq!(stats(&s, hand), (1, 2));
    assert_eq!(stats(&s, another), (3, 4));
    for seat in [
        Seat::Player(A),
        Seat::Player(B),
        Seat::Player(C),
        Seat::Spectator,
    ] {
        let view = seat_view(&s.st, seat);
        let back = view.exile.iter().find(|v| v.face_down.is_some()).unwrap();
        assert_eq!(back.card, CardDefId::FORETOLD);
        assert!(back.underneath.is_none() && view.revealed.is_empty());
    }
    s.cast("Test Unfold").target_object(other).pass_all();
    assert_eq!(stats(&s, watcher), (5, 6));
    assert_eq!(stats(&s, another), (2, 3));
    s.cast("Test Unfold").target_object(own).pass_all();
    assert_eq!(stats(&s, counter), (0, 1));
    assert_eq!(stats(&s, hand), (0, 1));
    s.pass()
        .cast("Test Dusk Theft")
        .target_object(watcher)
        .pass_all();
    assert_eq!(chars(&s.st, watcher).controller, B);
    assert_eq!(stats(&s, watcher), (3, 4));
}

#[test]
fn a_single_other_creature_with_both_subtypes_triggers_once_and_empty_libraries_remain_legal() {
    for size in [0, 3] {
        let mut sc = scene();
        sc.library(B, "Test Dusk Fox", size);
        let watcher = sc.card(A, Battlefield, NAME);
        sc.cards(A, Hand, &["Test Dusk Fox", "Test Dusk Twin"]);
        let mut s = Script::new(sc.build());
        s.cast("Test Dusk Fox").pass_all();
        assert!(s.st.stack.is_empty());
        s.cast("Test Dusk Twin").pass_all().target_player(B);
        assert_eq!(s.st.stack.len(), 1);
        s.pass_all();
        assert_eq!(s.kind(), ChoiceKind::Priority);
        assert!(s.st.in_game(B));
        assert_eq!(s.st.zones.exile.len(), size);
        assert_eq!(stats(&s, watcher), (2 + size as i32, 3 + size as i32));
    }
}

#[test]
fn a_departing_target_does_not_transfer_the_exile_to_a_remaining_opponent() {
    let mut sc = scene();
    sc.library(B, "Island", 4);
    sc.life(B, 1);
    sc.cards(A, Hand, &[NAME, "Test Dusk Debt"]);
    let mut s = Script::new(sc.build());
    s.cast(NAME)
        .pass_all()
        .target_player(B)
        .cast("Test Dusk Debt")
        .target_player(B)
        .pass_all();
    assert!(!s.st.in_game(B));
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.pass_all();
        assert!(g.st.stack.is_empty());
        assert!(g.st.zones.exile.is_empty());
        assert_eq!(g.st.zones.list(Library, C).len(), 5);
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}

#[test]
fn reject_a_public_reveal_or_different_destination_filter_or_owner() {
    for (from, to) in [
        ("Valid$ Land", "Valid$ Creature"),
        ("FoundDestination$ Exile", "FoundDestination$ Hand"),
        (
            "RevealedDestination$ Exile",
            "RevealedDestination$ Graveyard",
        ),
        ("IsCurse$ True", "RememberFound$ True"),
        ("target opponent exiles", "target opponent reveals"),
        ("Card.OppOwn", "Card.OppOwn+faceUp"),
    ] {
        assert!(
            !forge_test_blockers(&WATCHER.replace(from, to)).is_empty(),
            "{from}"
        );
    }
}

#[test]
fn stop_on_a_first_card_of_the_requested_type_without_exiling_the_next() {
    let first = WATCHER
        .replace("Valid$ Land", "Valid$ Creature")
        .replace("a land card", "a creature card")
        .replace("ValidDescription$ land", "ValidDescription$ creature");
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(&[&first, FOX], &[]),
        2602,
    );
    sc.turn(A, Step::PrecombatMain);
    sc.card(A, Hand, NAME);
    sc.cards(B, Library, &["Mountain", "Test Dusk Fox"]);
    let mut s = Script::new(sc.build());
    s.cast(NAME).pass_all().target_player(B).pass_all();
    assert!(s.find(B, Exile, "Test Dusk Fox").is_some());
    assert!(s.find(B, Library, "Mountain").is_some());
}
