//! D-794. CR 400.3, 701.24c–d. One shuffle per affected library.
use card_model::describe::rules_text;
use engine_core::{Event, GameConfig, PlayerId, testing::Scenario, turn::Step, zones::Zone::*};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Silver Flask";
const FLASK:&str="Name:Test Silver Flask
ManaCost:1
Types:Artifact
A:AB$ GainLife | Cost$ 1 T | LifeAmount$ 3 | SubAbility$ Flask | SpellDescription$ Text.
SVar:Flask:DB$ ChangeZone | Defined$ Self | Origin$ Battlefield | Destination$ Library | RememberChanged$ True | Shuffle$ False | SubAbility$ Bin
SVar:Bin:DB$ ChangeZoneAll | ChangeType$ Card.YouCtrl | Origin$ Graveyard | Destination$ Library | RememberChanged$ True | Shuffle$ False | SubAbility$ Mix
SVar:Mix:DB$ Shuffle | Defined$ RememberedOwner | SubAbility$ Clear
SVar:Clear:DB$ Cleanup | ClearRemembered$ True
Oracle:Text.";
const CLAIM: &str = "Name:Test Flask Theft\nManaCost:0\nTypes:Instant\nA:SP$ GainControl | ValidTgts$ Permanent | SpellDescription$ Text.\nOracle:Text.";
const LIFT: &str = "Name:Test Flask Lift\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Battlefield | Destination$ Hand | ValidTgts$ Artifact | SpellDescription$ Text.\nOracle:Text.";
fn setup(owner: PlayerId, empty: bool) -> Script {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[FLASK, CLAIM, LIFT], &[]),
        794,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 5);
    }
    let id = sc.card(owner, Battlefield, NAME);
    sc.card(A, Battlefield, "Forest");
    sc.cards(A, Hand, &["Test Flask Theft", "Test Flask Lift"]);
    if !empty {
        sc.cards(A, Graveyard, &["Island", "Mountain"]);
    }
    sc.card(B, Graveyard, "Swamp");
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(id)).join(" ");
    assert!(
        text.contains("gain 3 life") && text.contains("shuffle this artifact and your graveyard"),
        "{text}"
    );
    if owner != A {
        s.cast("Test Flask Theft").target_object(id).pass_all();
    }
    s.activate(NAME).pay();
    s
}
fn shuffles(s: &Script) -> Vec<PlayerId> {
    s.events
        .iter()
        .filter_map(|e| {
            if let Event::Shuffled { player } = e {
                Some(*player)
            } else {
                None
            }
        })
        .collect()
}
#[test]
fn your_own_permanent_and_graveyard_go_into_one_library_once() {
    for empty in [false, true] {
        let mut s = setup(A, empty);
        s.pass_all();
        assert_eq!(s.st.player(A).life, 43);
        assert_eq!(shuffles(&s), [A]);
        assert!(s.find(A, Library, NAME).is_some());
        assert!(s.st.zones.graveyards[0].is_empty());
        assert!(s.find(B, Graveyard, "Swamp").is_some());
    }
}
#[test]
fn a_borrowed_source_affects_both_libraries_even_if_it_has_left() {
    for gone in [false, true] {
        let mut s = setup(B, false);
        if gone {
            s.cast("Test Flask Lift").target(NAME).pass_all();
        }
        let mut copy = Script::new(load_json(&save_json(&s.st)).unwrap());
        for game in [&mut s, &mut copy] {
            game.pass_all();
            assert_eq!(game.st.player(A).life, 43);
            assert_eq!(shuffles(game), [A, B]);
            assert!(
                game.find(B, if gone { Hand } else { Library }, NAME)
                    .is_some()
            );
            assert!(game.find(B, Graveyard, "Swamp").is_some());
            assert!(game.st.zones.graveyards[0].is_empty());
            assert!(game.find(A, Library, "Island").is_some());
            assert!(game.find(A, Library, "Test Flask Theft").is_some());
            let last_move = game
                .events
                .iter()
                .rposition(|e| matches!(e, Event::ZoneChange { to: Library, .. }))
                .unwrap();
            assert!(
                last_move
                    < game
                        .events
                        .iter()
                        .position(|e| matches!(e, Event::Shuffled { .. }))
                        .unwrap()
            );
        }
        assert_eq!(s.st.state_hash(), copy.st.state_hash());
    }
}
#[test]
fn unrelated_owners_move_sets_and_shuffle_flags_stay_blocked() {
    assert!(forge_test_blockers(FLASK).is_empty());
    for bad in [
        FLASK.replace("RememberedOwner", "You"),
        FLASK.replace("Card.YouCtrl", "Card"),
        FLASK.replace("Shuffle$ False", "Shuffle$ True"),
        FLASK.replace("ClearRemembered$ True", "ClearRemembered$ False"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
