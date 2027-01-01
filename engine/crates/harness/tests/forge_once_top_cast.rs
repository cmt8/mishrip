//! D-1292. One private cast across both trigger events.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, Primitive, Response,
    client::{EventView, Seat},
    player_view,
    testing::Scenario,
    turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const WATCH:&str="Name:Test Paper Sky
ManaCost:2
Types:Artifact
T:Mode$ Scry | ValidPlayer$ You | TriggerZones$ Battlefield | Execute$ Top | PresentDefined$ Remembered | IsPresent$ Card | PresentCompare$ EQ0 | TriggerDescription$ Text.
T:Mode$ Surveil | ValidPlayer$ You | TriggerZones$ Battlefield | Execute$ Top | Secondary$ True | PresentDefined$ Remembered | IsPresent$ Card | PresentCompare$ EQ0 | TriggerDescription$ Text.
SVar:Top:DB$ PeekAndReveal | NoReveal$ True | SubAbility$ Now
SVar:Now:DB$ Play | Defined$ TopOfLibrary | WithoutManaCost$ True | ValidSA$ Spell | Optional$ True | RememberPlayed$ True | ConditionDefined$ Remembered | ConditionPresent$ Card | ConditionCompare$ EQ0
T:Mode$ ChangesZone | Origin$ Battlefield | Destination$ Any | ValidCard$ Card.Self | Execute$ Forget | Static$ True
T:Mode$ TurnBegin | ValidPlayer$ Player | Execute$ Forget | Static$ True
SVar:Forget:DB$ Cleanup | ClearRemembered$ True
Oracle:Text.";
const LOOK: &str = "Name:Test Read\nManaCost:0\nTypes:Instant\nA:SP$ Scry | ScryNum$ 1 | SpellDescription$ Text.\nOracle:Text.";
const SORT: &str = "Name:Test Sort\nManaCost:0\nTypes:Instant\nA:SP$ Surveil | Amount$ 1 | SpellDescription$ Text.\nOracle:Text.";
const FOX: &str = "Name:Test Long Fox\nManaCost:5 G\nTypes:Creature Fox\nPT:4/4\nOracle:";
fn scene(top: &str) -> Script {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[WATCH, LOOK, SORT, FOX], &[]),
        1292,
    );
    sc.turn(A, Step::PrecombatMain);
    let source = sc.card(A, Battlefield, "Test Paper Sky");
    sc.cards(
        A,
        Hand,
        &["Test Read", "Test Read", "Test Sort", "Test Sort"],
    );
    sc.cards(A, Library, &["Forest", "Island", "Test Long Fox", top]);
    sc.library(B, "Forest", 8);
    let s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(source)).join(" ");
    assert!(
        text.contains("Whenever you scry or surveil")
            && text.contains("look at the top card")
            && text.contains("Do this only once each turn"),
        "{text}"
    );
    s
}
fn look(s: &mut Script, name: &str, drop: bool) {
    s.cast(name).pass_all();
    assert_eq!(
        s.kind(),
        if name == "Test Read" {
            ChoiceKind::ScryBottom
        } else {
            ChoiceKind::SurveilGraveyard
        }
    );
    s.respond(Response::Pick(if drop { vec![0] } else { vec![] }));
}
#[test]
fn decline_preserves_identity_and_both_events_share_one_completed_cast() {
    let mut s = scene("Test Long Fox");
    let top = *s.st.zones.list(Library, A).last().unwrap();
    look(&mut s, "Test Read", false);
    s.pass_all();
    assert_eq!(s.options(), [OptionDesc::Card { card: top }]);
    s.respond(Response::Pick(vec![]));
    assert!(s.st.actions_taken_this_turn.is_empty());
    assert_eq!(*s.st.zones.list(Library, A).last().unwrap(), top);
    look(&mut s, "Test Sort", false);
    s.pass_all();
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        assert_eq!(g.options(), [OptionDesc::Card { card: top }]);
        g.respond(Response::Pick(vec![0]));
        assert_eq!(g.st.actions_taken_this_turn.len(), 1);
        assert_eq!(g.st.stack.len(), 1);
        g.pass_all();
        assert!(g.find(A, Battlefield, "Test Long Fox").is_some());
        look(g, "Test Read", false);
        assert!(g.st.stack.is_empty());
        look(g, "Test Sort", false);
        assert!(g.st.stack.is_empty());
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
#[test]
fn after_a_surveil_the_permission_is_for_the_new_top_card_and_expires_on_the_turn_boundary() {
    let mut s = scene("Forest");
    let second = s.st.zones.list(Library, A)[2];
    look(&mut s, "Test Sort", true);
    s.pass_all();
    assert_eq!(s.options(), [OptionDesc::Card { card: second }]);
    s.respond(Response::Pick(vec![0])).pass_all();
    for _ in 0..20 {
        if s.st.turn.active == B {
            break;
        }
        s.pass_all();
    }
    assert_eq!(s.st.turn.active, B);
    assert!(s.st.actions_taken_this_turn.is_empty());
    s.pass();
    look(&mut s, "Test Read", false);
    assert_eq!(s.st.stack.len(), 1);
}
#[test]
fn a_pending_second_trigger_may_look_but_cannot_offer_a_second_cast() {
    let mut s = scene("Test Long Fox");
    look(&mut s, "Test Read", false);
    look(&mut s, "Test Sort", false);
    assert_eq!(s.st.stack.len(), 2);
    s.pass_all().respond(Response::Pick(vec![0])).pass_all();
    assert_eq!(s.st.stack.len(), 1);
    let mark = s.events.len();
    s.pass_all();
    assert_eq!(s.kind(), ChoiceKind::Priority);
    assert!(s.st.stack.is_empty());
    assert!(
        s.events[mark..]
            .iter()
            .any(|e| matches!(e, Event::LookedAt { player: A, .. }))
    );
    assert_eq!(s.st.actions_taken_this_turn.len(), 1);
    assert!(s.find(A, Library, "Test Long Fox").is_some());
}
#[test]
fn no_card_or_playability_leak_and_no_free_land_play() {
    let mut before = None;
    for name in ["Test Long Fox", "Forest"] {
        let mut s = scene(name);
        let mut stream = EventView::new(&s.st, Seat::Player(B));
        let top = *s.st.zones.list(Library, A).last().unwrap();
        look(&mut s, "Test Read", false);
        s.pass_all();
        assert_eq!(
            s.decision().prim,
            Primitive::PickN {
                min: 0,
                max: usize::from(name != "Forest")
            }
        );
        assert_eq!(player_view(&s.st, A).revealed[0].id, top);
        let mid = player_view(&s.st, B);
        assert!(mid.revealed.is_empty());
        s.respond(Response::Pick(vec![]));
        assert_eq!(*s.st.zones.list(Library, A).last().unwrap(), top);
        assert!(s.st.actions_taken_this_turn.is_empty());
        let now = (mid, stream.redact(&s.events), player_view(&s.st, B));
        if let Some(old) = before {
            assert_eq!(old, now);
        }
        before = Some(now);
    }
}
#[test]
fn both_event_lines_and_the_exact_lifetime_are_required() {
    for bad in [
        WATCH.replace("NoReveal$ True", "NoReveal$ False"),
        WATCH.replace(
            "Card | ConditionCompare$ EQ0",
            "Card | ConditionCompare$ EQ1",
        ),
        WATCH.replace("ValidPlayer$ Player", "ValidPlayer$ You"),
        WATCH.replace("Optional$ True", "Optional$ False"),
        WATCH.replace("WithoutManaCost$ True", "WithoutManaCost$ False"),
        WATCH.replace("Secondary$ True", "Secondary$ False"),
        WATCH.replace("Static$ True", "Static$ False"),
        WATCH.replace("ValidCard$ Card.Self", "ValidCard$ Creature"),
        WATCH.replace("RememberPlayed$ True", "RememberPlayed$ False"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
