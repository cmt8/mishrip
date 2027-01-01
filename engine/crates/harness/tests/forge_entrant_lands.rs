//! D-443. Invented scripts. See docs/rules-notes/d443-entrant-lands.md.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, player_view,
    testing::Scenario,
    turn::Step,
    zones::Zone::{Battlefield, Hand},
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const WATCH: &str = "Name:Test Border Marker\nManaCost:0\nTypes:Artifact\n\
 T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Land.OppCtrl+ControllerControlsMoreLand | TriggerZones$ Battlefield | Execute$ Settle | OptionalDecider$ You | TriggerDescription$ Text.\n\
 SVar:Settle:DB$ ChangeZone | Origin$ Hand | Destination$ Battlefield | ChangeType$ Land.YouCtrl\n\
 Oracle:Whenever a land enters under an opponent's control, if that player controls more lands than you, you may put a land card from your hand onto the battlefield.";
const REMOVE: &str = "Name:Test Border Ruin\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Land | SpellDescription$ Text.\nOracle:Text.";
const TAKE: &str = "Name:Test Border Shift\nManaCost:0\nTypes:Instant\nA:SP$ GainControl | ValidTgts$ Permanent | SpellDescription$ Text.\nOracle:Text.";
const ESTATE: &str = "Name:Test Border Estate\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Hand | Destination$ Battlefield | ChangeType$ Land | ChangeNum$ 1 | SpellDescription$ Text.\nOracle:Text.";

fn setup(lands: usize) -> (Scenario, ObjectId, ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[WATCH, REMOVE, TAKE, ESTATE], &[]),
        443,
    );
    for p in [A, B, C] {
        sc.library(p, "Forest", 12);
    }
    sc.turn(A, Step::PrecombatMain);
    sc.cards(A, Battlefield, &vec!["Island"; lands]);
    sc.card(B, Battlefield, "Forest");
    sc.cards(C, Battlefield, &["Forest"; 5]);
    sc.card(B, Battlefield, "Test Border Marker");
    sc.card(A, Hand, "Test Border Ruin");
    sc.card(A, Hand, "Test Border Estate");
    sc.card(C, Hand, "Test Border Shift");
    let plain = sc.card(A, Hand, "Plains");
    let swamp = sc.card(B, Hand, "Swamp");
    (sc, plain, swamp)
}
fn play(s: &mut Script, id: ObjectId) {
    s.pick("play", |_, o| *o == OptionDesc::PlayLand { card: id });
}

#[test]
fn another_opponents_land_count_cannot_satisfy_the_test() {
    let (sc, plain, _) = setup(0);
    let mut s = Script::new(sc.build());
    play(&mut s, plain);
    assert!(s.st.stack.is_empty());
    assert_eq!(s.count(|e| matches!(e, Event::Triggered { .. })), 0);
}

#[test]
fn the_count_includes_the_entrant_and_rechecks_before_the_optional_action() {
    for lands in [1, 2] {
        let (sc, plain, swamp) = setup(lands);
        let mut s = Script::new(sc.build());
        let src = s.find(B, Battlefield, "Test Border Marker").unwrap();
        let text = rules_text(s.st.card_def(src)).join(" ");
        assert!(
            text.contains("if that player controls more lands than you"),
            "{text}"
        );
        play(&mut s, plain);
        assert_eq!(s.st.stack[0].facts.player, Some(A));
        s.cast("Test Border Ruin")
            .target("Plains")
            .pay()
            .pass_all()
            .pass_all();
        if lands == 1 {
            assert_eq!(s.kind(), ChoiceKind::Priority);
            assert!(s.st.stack.is_empty());
            assert!(s.find(B, Hand, "Swamp").is_some());
            continue;
        }
        assert_eq!((s.kind(), s.who()), (ChoiceKind::MayAbility, B));
        s.pick("yes", |_, o| *o == OptionDesc::Accept);
        assert_eq!(s.kind(), ChoiceKind::ChooseCards);
        assert!(player_view(&s.st, A).decision.is_none());
        let mut restored = Script::new(load_json(&save_json(&s.st)).unwrap());
        let mark = s.events.len();
        for g in [&mut s, &mut restored] {
            g.pick("land", |_, o| *o == OptionDesc::Card { card: swamp });
            assert!(g.st.stack.is_empty());
            assert!(g.find(B, Battlefield, "Swamp").is_some());
            assert_eq!(g.st.player(B).lands_played_this_turn, 0);
        }
        assert_eq!(&s.events[mark..], restored.events);
        assert_eq!(s.st.state_hash(), restored.st.state_hash());
    }
}

#[test]
fn changing_control_does_not_change_which_player_is_compared() {
    let (sc, plain, _) = setup(1);
    let mut s = Script::new(sc.build());
    play(&mut s, plain);
    s.pass()
        .pass()
        .cast("Test Border Shift")
        .target("Plains")
        .pay()
        .pass_all();
    assert_eq!(s.st.stack[0].facts.player, Some(A));
    s.pass_all();
    assert!(s.st.stack.is_empty());
    assert_eq!(s.kind(), ChoiceKind::Priority);
}

#[test]
fn an_unplayed_land_entering_also_triggers_and_the_player_may_decline() {
    let (sc, plain, _) = setup(1);
    let mut s = Script::new(sc.build());
    s.cast("Test Border Estate").pay().pass_all();
    s.pick("land", |_, o| *o == OptionDesc::Card { card: plain });
    assert_eq!(s.count(|e| matches!(e, Event::LandPlayed { .. })), 0);
    assert_eq!(s.st.stack[0].facts.player, Some(A));
    s.pass_all()
        .pick("decline", |_, o| *o == OptionDesc::Decline);
    assert!(s.find(B, Hand, "Swamp").is_some());
}

#[test]
fn reject_mismatched_conditions_and_ambiguous_timing() {
    for bad in [
        WATCH.replace(
            "if that player controls more lands than you",
            "if an opponent controls more lands than you",
        ),
        WATCH.replace("Land.OppCtrl", "Land.YouCtrl"),
        WATCH.replace("Origin$ Any", "Origin$ Graveyard"),
        WATCH.replace(
            "TriggerZones$ Battlefield",
            "TriggerZones$ Battlefield | IsPresent$ Land.YouCtrl",
        ),
        WATCH.replace(
            "ControllerControlsMoreLand",
            "ControllerControlsMoreCreature",
        ),
        WATCH.replace(
            "TriggerZones$ Battlefield",
            "TriggerZones$ Battlefield | NoResolvingCheck$ True",
        ),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "compiled {bad}");
    }
}
