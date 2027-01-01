//! D-607. See docs/rules-notes/d607-unplayed-lands.md.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, Response, player_view, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Bay Scout";
const WATCH: &str = "Name:Test Bay Scout\nManaCost:2\nTypes:Creature Scout\nPT:1/2\n\
 T:Mode$ ChangesZoneAll | ValidCards$ Land.OppCtrl | ValidCause$ LandAbility | InvertValidCause$ True | Destination$ Battlefield | TriggerZones$ Battlefield | ResolvedLimit$ 1 | Execute$ Fetch | OptionalDecider$ You | TriggerDescription$ Text.\n\
 SVar:Fetch:DB$ ChangeZone | Origin$ Library | Destination$ Battlefield | Tapped$ True | ChangeType$ Card.Plains | ChangeNum$ 1 | ShuffleNonMandatory$ True\n\
 Oracle:Whenever one or more lands enter under an opponent's control without being played, you may search your library for a Plains card, put it onto the battlefield tapped, then shuffle. Do this only once each turn.";
const TWO: &str = "Name:Test New Shores\nManaCost:0\nTypes:Instant\nA:SP$ Token | TokenAmount$ 2 | TokenScript$ test_coast | SpellDescription$ Text.\nOracle:Text.";
const PUT: &str = "Name:Test Hidden Bay\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Hand | Destination$ Battlefield | ChangeType$ Land | ChangeNum$ 1 | SpellDescription$ Text.\nOracle:Text.";
const MATCH: &str = "Name:Test Meadow\nManaCost:no cost\nTypes:Land Plains\nOracle:";
const COAST: &str = "Name:Test Coast\nManaCost:no cost\nTypes:Land\nOracle:";
fn scene() -> Script {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[WATCH, TWO, PUT, MATCH], &[("test_coast", COAST)]),
        607,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 9);
    }
    sc.card(B, Library, "Plains");
    sc.card(B, Battlefield, NAME);
    sc.card(B, Hand, "Test New Shores");
    sc.cards(
        A,
        Hand,
        &[
            "Test New Shores",
            "Test New Shores",
            "Test New Shores",
            "Test Hidden Bay",
            "Swamp",
            "Mountain",
        ],
    );
    Script::new(sc.build())
}
fn lands(s: &mut Script) {
    s.cast("Test New Shores").pass_all();
}
fn answer(s: &mut Script, yes: bool) {
    assert_eq!((s.who(), s.kind()), (B, ChoiceKind::MayAbility));
    s.pick("decision", |_, o| {
        *o == if yes {
            OptionDesc::Accept
        } else {
            OptionDesc::Decline
        }
    });
}
#[test]
fn distinguish_playing_a_land_in_hand_from_putting_another_one_onto_the_battlefield() {
    let mut s = scene();
    let text = rules_text(s.st.card_def(s.find(B, Battlefield, NAME).unwrap())).join(" ");
    assert!(
        text.contains("without being played") && text.contains("Do this only once each turn"),
        "{text}"
    );
    let swamp = s.find(A, Hand, "Swamp").unwrap();
    let mountain = s.find(A, Hand, "Mountain").unwrap();
    s.pick("play", |_, o| *o == OptionDesc::PlayLand { card: swamp });
    assert!(s.st.stack.is_empty());
    s.pass().cast("Test New Shores").pass_all();
    assert!(s.st.stack.is_empty());
    s.cast("Test Hidden Bay")
        .pass_all()
        .pick("put", |_, o| *o == OptionDesc::Card { card: mountain });
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all();
    answer(&mut s, true);
    assert_eq!(s.kind(), ChoiceKind::SearchLibrary);
    assert!(player_view(&s.st, A).decision.is_none());
    assert!(player_view(&s.st, A).revealed.is_empty());
    let n = s.events.len();
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.pick("plains", |_, o| matches!(o, OptionDesc::Card { .. }));
        let land = g.find(B, Battlefield, "Plains").unwrap();
        assert!(g.st.object(land).tapped);
        assert_eq!(g.count(|e| matches!(e, Event::Shuffled { player: B })), 1);
        lands(g);
        assert!(g.st.stack.is_empty());
    }
    assert_eq!(&s.events[n..], saved.events);
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
#[test]
fn one_trigger_for_two_lands_and_no_second_search_after_failing_to_find() {
    let mut s = scene();
    lands(&mut s);
    assert_eq!(s.st.stack.len(), 1);
    assert_eq!(s.st.stack[0].facts.amount, 2);
    s.pass_all();
    answer(&mut s, false);
    assert!(s.st.actions_taken_this_turn.is_empty());
    assert_eq!(s.count(|e| matches!(e, Event::Shuffled { .. })), 0);
    lands(&mut s);
    lands(&mut s);
    assert_eq!(s.st.stack.len(), 2);
    s.pass_all();
    answer(&mut s, true);
    s.respond(Response::Pick(vec![]));
    s.pass_all();
    assert!(s.st.stack.is_empty());
    assert_eq!(s.kind(), ChoiceKind::Priority);
    assert_eq!(
        s.count(|e| matches!(e, Event::SearchedLibrary { player: B })),
        1
    );
    assert_eq!(s.count(|e| matches!(e, Event::Shuffled { player: B })), 1);
}
#[test]
fn reject_missing_or_different_cause_and_action_conditions() {
    // The single-script check has no other script defining Plains.
    let watch = WATCH
        .replace("Card.Plains", "Land")
        .replace("a Plains card", "a land card");
    assert!(forge_test_blockers(&watch).is_empty());
    for bad in [
        watch.replace("InvertValidCause$ True", "InvertValidCause$ False"),
        watch.replace("LandAbility", "SpellAbility"),
        watch.replace("Land.OppCtrl", "Land.YouCtrl"),
        watch.replace("ResolvedLimit$ 1", "ResolvedLimit$ 2"),
        watch.replace("Do this only once each turn.", ""),
        watch.replace("without being played", "while being played"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
