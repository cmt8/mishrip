//! D-1742. A single batch of hidden moves, leaving libraries in order.
mod knowledge;
use card_model::{CardDefId, FaceDown, describe::rules_text};
use engine_core::{
    Event, GameConfig, PlayerId,
    client::{EventView, HIDDEN, Seat},
    seat_view,
    testing::Scenario,
    turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const D: PlayerId = PlayerId(3);
const WIPE:&str="Name:Test Curtain
ManaCost:0
Types:Creature Rat
PT:1/1
T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self+wasCast | Execute$ Hide | TriggerDescription$ Text.
SVar:Hide:DB$ RepeatEach | RepeatPlayers$ Player | RepeatSubAbility$ Seal
SVar:Seal:DB$ Dig | DigNum$ Left | ChangeNum$ All | Defined$ Player.IsRemembered | DestinationZone$ Exile | ExileFaceDown$ True | NoReveal$ True
SVar:Left:Count$ValidLibrary Card.RememberedPlayerCtrl/Minus.2
Oracle:Text.";

fn exercise(card: &str, others: bool) {
    let mut sc = Scenario::new(
        GameConfig::commander(4),
        forge_test_catalog(&[card], &[]),
        45,
    );
    sc.turn(A, Step::PrecombatMain);
    let spell = sc.card(A, Hand, "Test Curtain");
    let mut first = sc.cards(A, Library, &["Plains", "Island", "Swamp", "Forest"]);
    let mut second = sc.cards(B, Library, &["Mountain", "Forest", "Swamp"]);
    let exact = sc.cards(C, Library, &["Island", "Mountain"]);
    let short = sc.cards(D, Library, &["Plains"]);
    let start = sc.build();
    let text = rules_text(start.card_def(spell)).join(" ");
    let noun = if others { "opponent" } else { "player" };
    assert!(
        text.contains(&format!(
            "each {noun} exiles all but the bottom two cards of their library face down"
        )),
        "{text}"
    );
    let mut s = Script::new(start.clone());
    s.cast("Test Curtain").pass_all();
    assert_eq!(s.st.stack.len(), 1);
    assert!(s.st.zones.exile.is_empty());
    s.pass_all();
    if !others {
        first.truncate(2);
    }
    second.truncate(2);
    for (seat, expected) in [(A, first), (B, second), (C, exact), (D, short)] {
        assert_eq!(s.st.zones.libraries[seat.index()], expected);
    }
    let count = if others { 1 } else { 3 };
    let restored = load_json(&save_json(&s.st)).unwrap();
    assert_eq!(restored.zones.exile.len(), count);
    for seat in [
        Seat::Player(A),
        Seat::Player(B),
        Seat::Player(C),
        Seat::Spectator,
    ] {
        let mut stream = EventView::new(&start, seat);
        let mut model = knowledge::Model::new(&start, seat);
        let mut hidden = 0;
        for e in &s.events {
            let part = stream.redact(std::slice::from_ref(e));
            model.check(e, &part);
            hidden += part
                .iter()
                .filter(|e| {
                    matches!(
                        e,
                        Event::MovedUnseen {
                            old: HIDDEN,
                            from: Library,
                            to: Exile,
                            ..
                        }
                    )
                })
                .count();
        }
        assert_eq!(hidden, count);
        let view = seat_view(&restored, seat);
        model.check_view(&restored, &view);
        assert_eq!(view.exile.len(), count);
        assert!(
            view.exile
                .iter()
                .all(|card| card.face_down == Some(FaceDown::Exiled)
                    && card.card == CardDefId::FORETOLD
                    && card.underneath.is_none())
        );
        assert!(view.revealed.is_empty());
    }
}

#[test]
fn each_library_supplies_its_own_count_and_no_look_rights() {
    exercise(WIPE, false);
    exercise(
        &WIPE.replace("RepeatPlayers$ Player", "RepeatPlayers$ Player.Opponent"),
        true,
    );
}

#[test]
fn reject_leaking_or_misbound_exile() {
    for variant in [
        WIPE.replace("NoReveal$ True", "NoReveal$ False"),
        WIPE.replace("ExileFaceDown$ True", "ExileFaceDown$ False"),
        WIPE.replace("Defined$ Player.IsRemembered", "Defined$ You"),
        WIPE.replace("Card.RememberedPlayerCtrl", "Card.YouCtrl"),
        WIPE.replace("Minus.2", "Minus.X"),
        WIPE.replace("All", "1"),
        WIPE.replace("NoReveal$ True", "NoReveal$ True | RememberChanged$ True"),
        WIPE.replace("NoReveal$ True", "NoReveal$ True | SubAbility$ Extra")
            + "\nSVar:Extra:DB$ GainLife | LifeAmount$ 1",
    ] {
        assert!(!forge_test_blockers(&variant).is_empty(), "{variant}");
    }
}
