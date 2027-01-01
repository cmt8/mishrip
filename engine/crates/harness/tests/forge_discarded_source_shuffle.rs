//! D-1094. Only the object discarded as a cost can return.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, Event, GameConfig, PlayerId, Response, testing::Scenario, turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Recurrent Rain";
const RAIN:&str="Name:Test Recurrent Rain
ManaCost:2
Types:Creature Bird
PT:1/2
A:AB$ Destroy | Cost$ 1 Discard<1/CARDNAME> | ActivationZone$ Hand | ValidTgts$ Artifact,Enchantment | TargetMin$ 0 | TargetMax$ 1 | SubAbility$ Return | SpellDescription$ Text.
SVar:Return:DB$ ChangeZone | Origin$ Graveyard | Destination$ Library | Shuffle$ True | Defined$ DiscardedCards | SubAbility$ Draw
SVar:Draw:DB$ Draw
Oracle:Text.";
const STONE: &str = "Name:Test Raindrop Stone\nManaCost:1\nTypes:Artifact\nOracle:Text.";
const LIFT: &str = "Name:Test Lift Rain\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Battlefield | Destination$ Hand | ValidTgts$ Artifact | SpellDescription$ Text.\nOracle:Text.";
const RECOVER: &str = "Name:Test Catch Rain\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Graveyard | Destination$ Hand | ValidTgts$ Card.YouCtrl | SpellDescription$ Text.\nOracle:Text.";
const MIST: &str = "Name:Test Rain Mist\nManaCost:1\nTypes:Enchantment\n\
R:Event$ Moved | ValidCard$ Card.!token+OppOwn | Destination$ Graveyard | ActiveZones$ Battlefield | ReplaceWith$ Shift | Description$ Text.\n\
SVar:Shift:DB$ ChangeZone | Origin$ All | Destination$ Exile | Defined$ ReplacedCard | Hidden$ True\nOracle:Text.";

fn scene(card: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[card, STONE, LIFT, RECOVER, MIST], &[]),
        1094,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 6);
    }
    sc.cards(A, Battlefield, &["Forest"; 2]);
    sc.card(A, Hand, NAME);
    sc.card(B, Battlefield, "Test Raindrop Stone");
    sc
}
fn shuffles(s: &Script) -> usize {
    s.count(|e| matches!(e, Event::Shuffled { player: A }))
}
#[test]
fn no_target_or_one_legal_target_shuffles_the_discard_then_draws() {
    for choose in [false, true] {
        let mut sc = scene(RAIN);
        let old = sc.card(A, Graveyard, NAME);
        let mut s = Script::new(sc.build());
        let words = rules_text(s.st.card_def(old)).join(" ");
        assert!(
            words.contains("up to one target")
                && words.contains("from your graveyard into your library"),
            "{words}"
        );
        s.activate(NAME);
        if choose {
            s.target("Test Raindrop Stone");
        } else {
            s.respond(Response::Pick(vec![]));
        }
        s.pay();
        assert_eq!(s.st.zones.graveyards[0].len(), 2);
        assert_eq!(shuffles(&s), 0);
        let mark = s.events.len();
        let mut copy = Script::new(load_json(&save_json(&s.st)).unwrap());
        for game in [&mut s, &mut copy] {
            game.pass_all();
            assert_eq!(
                game.find(B, Graveyard, "Test Raindrop Stone").is_some(),
                choose
            );
            assert_eq!(game.st.zones.graveyards[0], [old]);
            assert_eq!(game.st.zones.hands[0].len(), 1);
            assert_eq!(shuffles(game), 1);
            let moved = game
                .events
                .iter()
                .position(|e| {
                    matches!(
                        e,
                        Event::ZoneChange {
                            from: Graveyard,
                            to: Library,
                            ..
                        }
                    )
                })
                .unwrap();
            let shuffled = game
                .events
                .iter()
                .position(|e| matches!(e, Event::Shuffled { player: A }))
                .unwrap();
            let drawn = game
                .events
                .iter()
                .position(|e| {
                    matches!(
                        e,
                        Event::ZoneChange {
                            from: Library,
                            to: Hand,
                            ..
                        }
                    )
                })
                .unwrap();
            assert!(moved < shuffled && shuffled < drawn);
        }
        assert_eq!(&s.events[mark..], copy.events);
        assert_eq!(s.st.state_hash(), copy.st.state_hash());
    }
}
#[test]
fn one_illegal_target_stops_the_whole_ability_without_refunding_the_cost() {
    let mut sc = scene(RAIN);
    sc.card(A, Hand, "Test Lift Rain");
    let mut s = Script::new(sc.build());
    s.activate(NAME).target("Test Raindrop Stone").pay();
    s.cast("Test Lift Rain")
        .target("Test Raindrop Stone")
        .pass_all()
        .pass_all();
    assert_eq!(shuffles(&s), 0);
    assert!(s.find(A, Graveyard, NAME).is_some());
    assert!(s.st.zones.hands[0].is_empty());
}
#[test]
fn replaced_discard_still_shuffles_and_draws() {
    let mut sc = scene(RAIN);
    sc.card(B, Battlefield, "Test Rain Mist");
    let mut s = Script::new(sc.build());
    s.activate(NAME)
        .respond(Response::Pick(vec![]))
        .pay()
        .pass_all();
    assert!(s.find(A, Exile, NAME).is_some());
    assert_eq!(shuffles(&s), 1);
    assert_eq!(s.st.zones.hands[0].len(), 1);
}
#[test]
fn a_second_discard_of_the_same_card_does_not_restore_the_first_link() {
    let mut sc = scene(RAIN);
    sc.cards(A, Hand, &["Test Catch Rain", "Test Lift Rain"]);
    let mut s = Script::new(sc.build());
    s.activate(NAME).respond(Response::Pick(vec![])).pay();
    let old = s.find(A, Graveyard, NAME).unwrap();
    s.cast("Test Catch Rain").target_object(old).pass_all();
    s.activate(NAME).target("Test Raindrop Stone").pay();
    let new = s.find(A, Graveyard, NAME).unwrap();
    assert_ne!(old, new);
    s.cast("Test Lift Rain")
        .target("Test Raindrop Stone")
        .pass_all()
        .pass_all()
        .pass_all();
    assert_eq!(s.find(A, Graveyard, NAME), Some(new));
    assert_eq!(shuffles(&s), 1);
    assert_eq!(s.st.zones.hands[0].len(), 1);
}
#[test]
fn declining_madness_preserves_the_exact_discard() {
    let card = RAIN.replace("PT:1/2", "PT:1/2\nK:Madness:0");
    let mut s = Script::new(scene(&card).build());
    s.activate(NAME)
        .respond(Response::Pick(vec![]))
        .pay()
        .pass_all();
    assert!(matches!(s.kind(), ChoiceKind::PlayNow { .. }));
    s.respond(Response::Pick(vec![]));
    assert!(s.find(A, Graveyard, NAME).is_some());
    s.pass_all();
    assert!(s.find(A, Graveyard, NAME).is_none());
    assert_eq!(shuffles(&s), 1);
}
#[test]
fn other_discard_payments_and_zones_are_not_the_source() {
    assert!(forge_test_blockers(RAIN).is_empty());
    for bad in [
        RAIN.replace("Discard<1/CARDNAME>", "Discard<1/Card>"),
        RAIN.replace("Discard<1/CARDNAME>", "Discard<1/CARDNAME> Discard<1/Card>"),
        RAIN.replace("Origin$ Graveyard", "Origin$ Exile"),
        RAIN.replace("DiscardedCards", "Remembered"),
        RAIN.replace("Shuffle$ True", "Shuffle$ False"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
