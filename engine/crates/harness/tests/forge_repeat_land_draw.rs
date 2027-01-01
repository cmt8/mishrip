//! D-804. CR 118.12, 305.4, 603.5, 608.2c–d (2026-11-06).
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, Response, player_view, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Trail Scout";
const SCOUT: &str = "Name:Test Trail Scout\nManaCost:0\nTypes:Creature Scout\nPT:1/2\n\
 T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ Start | OptionalDecider$ You | TriggerDescription$ Text.\n\
 SVar:Start:DB$ Repeat | RepeatSubAbility$ Reset | RepeatDefined$ Remembered | RepeatPresent$ Card | RepeatSVarCompare$ EQ1 | SubAbility$ End\n\
 SVar:Reset:DB$ Cleanup | ClearRemembered$ True | SubAbility$ Place\n\
 SVar:Place:DB$ ChangeZone | Origin$ Hand | Destination$ Battlefield | Tapped$ True | ChangeType$ Land.YouOwn | RememberChanged$ True | ForgetOtherRemembered$ True | SubAbility$ Refill\n\
 SVar:Refill:DB$ Draw | Defined$ You | NumCards$ 1 | ConditionDefined$ Remembered | ConditionPresent$ Card\n\
 SVar:End:DB$ Cleanup | ClearRemembered$ True\nOracle:Text.";
const WATCH: &str = "Name:Test Trail Bell\nManaCost:1\nTypes:Artifact\n\
 T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Land.YouCtrl | TriggerZones$ Battlefield | Execute$ Reward | TriggerDescription$ Text.\n\
 SVar:Reward:DB$ GainLife | LifeAmount$ 3\nOracle:Text.";

fn setup(land: bool, watch: bool) -> Script {
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(&[SCOUT, WATCH], &[]),
        804,
    );
    sc.turn(A, Step::PrecombatMain);
    sc.library(B, "Forest", 6);
    sc.cards(A, Library, &["Forest", NAME, "Island"]);
    if watch {
        sc.card(A, Battlefield, "Test Trail Bell");
    }
    sc.card(A, Hand, NAME);
    sc.card(A, Hand, if land { "Forest" } else { "Test Trail Bell" });
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(s.find(A, Hand, NAME).unwrap())).join(" ");
    assert!(
        text.contains("tapped") && text.contains("draw a card and repeat"),
        "{text}"
    );
    s.cast(NAME).pass_all().pass_all();
    assert_eq!(s.kind(), ChoiceKind::ChooseCards);
    s
}

#[test]
fn cr_305_4_a_newly_drawn_land_is_eligible_and_each_enters_tapped() {
    let mut s = setup(true, false);
    s.respond(Response::Pick(vec![0]));
    assert_eq!(s.kind(), ChoiceKind::ChooseCards);
    assert_eq!(s.st.player(A).drawn_this_turn, 1);
    let island = s.find(A, Hand, "Island").unwrap();
    assert_eq!(s.options(), [OptionDesc::Card { card: island }]);
    assert!(player_view(&s.st, B).decision.is_none());
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for game in [&mut s, &mut saved] {
        game.respond(Response::Pick(vec![0]));
        assert_eq!(game.kind(), ChoiceKind::ChooseCards);
        assert!(game.options().is_empty());
        game.respond(Response::Pick(vec![]));
        assert_eq!(game.kind(), ChoiceKind::Priority);
        for name in ["Island", "Forest"] {
            assert!(
                game.st
                    .object(game.find(A, Battlefield, name).unwrap())
                    .tapped
            );
        }
        assert_eq!(game.st.player(A).drawn_this_turn, 2);
        assert_eq!(game.st.player(A).lands_played_this_turn, 0);
        assert_eq!(game.count(|e| matches!(e, Event::Revealed { .. })), 0);
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
#[test]
fn cr_603_3_stop_with_a_land_still_in_hand_before_a_waiting_trigger_resolves() {
    let mut s = setup(true, true);
    s.respond(Response::Pick(vec![0]));
    assert_eq!(s.kind(), ChoiceKind::ChooseCards);
    assert_eq!(s.st.player(A).life, 20);
    s.respond(Response::Pick(vec![]));
    assert_eq!(s.st.stack.len(), 1);
    assert_eq!(s.st.player(A).drawn_this_turn, 1);
    s.pass_all();
    assert_eq!(s.st.player(A).life, 23);
    assert!(s.has(|g, o| matches!(o,OptionDesc::PlayLand{card} if g.name(*card)=="Island")));
}
#[test]
fn cr_402_3_declining_with_and_without_a_land_has_the_same_public_decision() {
    let mut hit = setup(true, false);
    let mut miss = setup(false, false);
    assert_eq!(hit.options().len(), 1);
    assert!(miss.options().is_empty());
    assert_eq!(player_view(&hit.st, B), player_view(&miss.st, B));
    for game in [&mut hit, &mut miss] {
        game.respond(Response::Pick(vec![]));
        assert_eq!(game.kind(), ChoiceKind::Priority);
        assert_eq!(game.st.player(A).drawn_this_turn, 0);
        assert_eq!(game.st.zones.list(Hand, A).len(), 1);
    }
    assert_eq!(player_view(&hit.st, B), player_view(&miss.st, B));
}
#[test]
fn incompatible_loop_conditions_or_hidden_choices_are_rejected() {
    for bad in [
        SCOUT.replace("OptionalDecider$ You", "OptionalDecider$ Opponent"),
        SCOUT.replace("RepeatSVarCompare$ EQ1", "RepeatSVarCompare$ EQ0"),
        SCOUT.replace("Land.YouOwn", "Artifact.YouOwn"),
        SCOUT.replace("ConditionDefined$ Remembered", "ConditionDefined$ Self"),
        SCOUT.replace("ClearRemembered$ True", "ClearRemembered$ False"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty());
    }
}
