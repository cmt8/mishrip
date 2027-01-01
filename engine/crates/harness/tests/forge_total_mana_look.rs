//! D-802. CR 202.3, 401.2, 608.2d, 701.20 (2026-11-06).
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, Response,
    client::{EventView, Seat},
    player_view,
    testing::Scenario,
    turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const BIRD: &str = "Name:Test Courier Bird\nManaCost:1\nTypes:Creature Bird\nPT:1/1\n\
 T:Mode$ ChangesZone | Origin$ Battlefield | Destination$ Graveyard | ValidCard$ Card.Self | Execute$ Choose | TriggerDescription$ Text.\n\
 SVar:Choose:DB$ Charm | Choices$ Look,Heal\n\
 SVar:Look:DB$ Dig | DigNum$ 5 | WithTotalCMC$ 3 | ChangeNum$ Any | ChangeValid$ Card.Permanent+nonLand | DestinationZone$ Battlefield | DestinationZone2$ Library | RestRandomOrder$ True | SpellDescription$ Text.\n\
 SVar:Heal:DB$ GainLife | LifeAmount$ 2 | SpellDescription$ Text.\nOracle:Look at the top five cards. Put the rest on the bottom in a random order.";
const KILL: &str = "Name:Test Ground\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const TWO: &str = "Name:Test Ring\nManaCost:2\nTypes:Artifact\nOracle:";
const FOUR: &str = "Name:Test Bell\nManaCost:4\nTypes:Artifact\nOracle:";

fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(&[BIRD, KILL, TWO, FOUR], &[]),
        802,
    );
    sc.turn(A, Step::PrecombatMain);
    sc.library(B, "Forest", 6);
    sc.library(A, "Forest", 3);
    sc.card(A, Battlefield, "Test Courier Bird");
    sc.card(A, Hand, "Test Ground");
    sc
}
fn start(s: &mut Script, mode: u8) {
    s.cast("Test Ground")
        .target("Test Courier Bird")
        .pass_all()
        .mode(mode)
        .pass_all();
}
#[test]
fn cr_701_20_keep_the_selected_cards_private_until_the_decision_is_complete() {
    let mut sc = scene();
    let ids = sc.cards(
        A,
        Library,
        &[
            "Test Bell",
            "Test Ring",
            "Test Courier Bird",
            "Test Ground",
            "Test Ring",
        ],
    );
    let initial = sc.build();
    let mut s = Script::new(initial.clone());
    let text = rules_text(s.st.card_def(ids[2])).join(" ");
    assert!(text.contains("total mana value 3 or less"), "{text}");
    start(&mut s, 0);
    assert_eq!(s.kind(), ChoiceKind::ChooseCards);
    assert_eq!(s.options().len(), 3);
    s.pick("ring", |_, o| *o == OptionDesc::Card { card: ids[1] });
    assert_eq!(s.options(), [OptionDesc::Card { card: ids[2] }]);
    assert_eq!(player_view(&s.st, A).revealed.len(), 5);
    assert!(player_view(&s.st, B).revealed.is_empty());
    assert!(player_view(&s.st, B).decision.is_none());
    let events = EventView::new(&initial, Seat::Spectator).redact(&s.events);
    assert!(
        !events
            .iter()
            .any(|e| matches!(e,Event::Identified{object,..} if ids.contains(object)))
    );
    let mut copy = Script::new(load_json(&save_json(&s.st)).unwrap());
    for game in [&mut s, &mut copy] {
        game.respond(Response::Pick(vec![0]));
        assert_eq!(game.kind(), ChoiceKind::ChooseCards);
        assert!(game.options().is_empty());
        assert!(game.st.zones.battlefield.is_empty());
        game.respond(Response::Pick(vec![]));
        assert_eq!(game.st.zones.battlefield.len(), 2);
        assert!(game.find(A, Battlefield, "Test Ring").is_some());
        assert!(game.find(A, Battlefield, "Test Courier Bird").is_some());
        assert_eq!(
            game.count(|e| matches!(
                e,
                Event::Revealed { .. } | Event::Shuffled { .. } | Event::SearchedLibrary { .. }
            )),
            0
        );
        let library = game.st.zones.list(Library, A);
        assert_eq!(library.len(), 6);
        assert!(library[3..].iter().all(|&id| game.name(id) == "Forest"));
        assert!(library[..3].iter().all(|&id| game.name(id) != "Forest"));
    }
    assert_eq!(s.st.state_hash(), copy.st.state_hash());
    assert_eq!(
        s.count(|e| matches!(e, Event::LookedAt { player: A, .. })),
        1
    );
}
#[test]
fn a_private_miss_and_a_declined_pick_look_the_same_and_the_other_mode_never_looks() {
    for (mode, match_found) in [(0, false), (0, true), (1, true)] {
        let mut sc = scene();
        sc.card(A, Library, if match_found { "Test Ring" } else { "Island" });
        let mut s = Script::new(sc.build());
        start(&mut s, mode);
        if mode == 0 {
            assert_eq!(s.kind(), ChoiceKind::ChooseCards);
            assert_eq!(s.options().len(), usize::from(match_found));
            assert!(player_view(&s.st, B).revealed.is_empty());
            s.respond(Response::Pick(vec![]));
        } else {
            assert_eq!(s.count(|e| matches!(e, Event::LookedAt { .. })), 0);
            assert_eq!(s.st.player(A).life, 22);
        }
        assert_eq!(s.kind(), ChoiceKind::Priority);
        assert_eq!(s.st.zones.list(Library, A).len(), 4);
        assert!(s.st.zones.battlefield.is_empty());
    }
}
#[test]
fn other_destinations_and_dynamic_or_mandatory_amounts_stay_blocked() {
    for bad in [
        BIRD.replace("WithTotalCMC$ 3", "WithTotalCMC$ Budget"),
        BIRD.replace("ChangeNum$ Any", "ChangeNum$ 2"),
        BIRD.replace("DestinationZone$ Battlefield", "DestinationZone$ Hand"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty());
    }
}
