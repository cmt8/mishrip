//! D-1685–1686. See docs/rules-notes/d1685-chosen-creature.md
//! and docs/rules-notes/d1686-transform-opponent.md.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, Response, client::Seat, layers::chars,
    objects::LinkedValue, seat_view, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);

const GUIDE:&str="Name:Test Gale Scout
ManaCost:0
Types:Creature Fox
PT:2/4
T:Mode$ ChangesZone | ValidCard$ Card.Self | Destination$ Battlefield | Execute$ Mark | TriggerDescription$ Text.
SVar:Mark:DB$ ChooseCard | Mandatory$ True | Choices$ Creature.OppCtrl | SubAbility$ Clouds
SVar:Clouds:DB$ PumpAll | ValidCards$ Creature.Other+!ChosenCardStrict | NumAtt$ -3 | NumDef$ -1
T:Mode$ ChangesZone | ValidCard$ Card.ChosenCardStrict | Origin$ Battlefield | Destination$ Any | TriggerZones$ Battlefield | Execute$ Rise | TriggerDescription$ Text.
SVar:Rise:DB$ SetState | Mode$ Transform | Defined$ Self
AlternateMode:DoubleFaced
Oracle:Text.

ALTERNATE

Name:Test Gale Eagle
ManaCost:no cost
Colors:blue
Types:Creature Bird
PT:3/6
K:Flying
Oracle:Flying";
const FOX: &str =
    "Name:Test Hidden Fox\nManaCost:0\nTypes:Creature Fox\nPT:4/3\nK:Hexproof\nOracle:Hexproof";
const CAT: &str = "Name:Test Hill Cat\nManaCost:0\nTypes:Creature Cat\nPT:3/4\nOracle:";
const REMOVE: &str = "Name:Test Dispatch\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const SWEEP: &str = "Name:Test Cold Wave\nManaCost:0\nTypes:Instant\nA:SP$ DestroyAll | ValidCards$ Creature | SpellDescription$ Text.\nOracle:Text.";
const RETURN: &str = "Name:Test Rewind\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | ValidTgts$ Creature | Origin$ Battlefield | Destination$ Hand | SpellDescription$ Text.\nOracle:Text.";
const TAKE: &str = "Name:Test Friendship\nManaCost:0\nTypes:Instant\nA:SP$ GainControl | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const LOSE: &str = "Name:Test Ending\nManaCost:0\nTypes:Instant\nA:SP$ LoseLife | LifeAmount$ 50 | ValidTgts$ Player | SpellDescription$ Text.\nOracle:Text.";

const TURN: &str = "Name:Test Spin\nManaCost:0\nTypes:Instant\nA:SP$ SetState | ValidTgts$ Permanent | Mode$ Transform | SpellDescription$ Text.\nOracle:Text.";
const GROUP: &str = "Name:Test Spin All\nManaCost:0\nTypes:Instant\nA:SP$ SetState | Defined$ Valid Permanent.Fox | Mode$ Transform | SpellDescription$ Text.\nOracle:Transform all Foxes.";
const QUIET: &str = "Name:Test Mute\nManaCost:0\nTypes:Instant\nA:SP$ Animate | ValidTgts$ Permanent | RemoveAllAbilities$ True | SpellDescription$ Text.\nOracle:Text.";

const BARRIER: &str = "Name:Test Snow Wall\nManaCost:0\nTypes:Artifact\nR:Event$ GameLoss | ActiveZones$ Battlefield | ValidPlayer$ You | Layer$ CantHappen | Description$ Text.\nR:Event$ GameWin | ActiveZones$ Battlefield | ValidPlayer$ Opponent | Layer$ CantHappen | Secondary$ True | Description$ Text.\nOracle:Text.";

fn scene(guide: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(
            &[
                guide, CAT, FOX, REMOVE, SWEEP, RETURN, TAKE, LOSE, TURN, GROUP, QUIET, BARRIER,
            ],
            &[],
        ),
        1685,
    );
    sc.turn(A, Step::PrecombatMain);
    sc.card(A, Hand, "Test Gale Scout");
    for player in [A, B, C] {
        sc.library(player, "Forest", 6);
    }
    sc
}

#[test]
fn only_the_chosen_opposing_creature_avoids_the_modifier_alongside_the_source() {
    let mut sc = scene(GUIDE);
    let own = sc.card(A, Battlefield, "Test Hill Cat");
    let fox = sc.card(B, Battlefield, "Test Hidden Fox");
    let cat = sc.card(C, Battlefield, "Test Hill Cat");
    sc.card(A, Hand, "Test Hill Cat");
    let mut s = Script::new(sc.build());
    s.cast("Test Gale Scout").pay().pass_all().pass_all();
    let source = s.find(A, Battlefield, "Test Gale Scout").unwrap();
    let words = rules_text(s.st.card_def(source)).join(" ");
    assert!(
        words.contains("choose a creature an opponent controls")
            && words.contains("get -3/-1")
            && words.contains("the chosen creature leaves"),
        "{words}"
    );
    assert_eq!(s.kind(), ChoiceKind::ChooseExcludedCreature);
    assert_eq!(
        s.options(),
        [
            OptionDesc::Card { card: fox },
            OptionDesc::Card { card: cat }
        ]
    );
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    let hash = s.st.state_hash();
    assert!(engine_core::step(&mut s.st, Response::Pick(vec![])).is_err());
    assert_eq!(s.st.state_hash(), hash);
    for g in [&mut s, &mut saved] {
        g.respond(Response::Pick(vec![0]));
        assert_eq!(chars(&g.st, own).power, Some(0));
        assert_eq!(chars(&g.st, cat).power, Some(0));
        assert_eq!(chars(&g.st, fox).power, Some(4));
        assert_eq!(chars(&g.st, source).power, Some(2));
        let view = seat_view(&g.st, Seat::Spectator);
        assert_eq!(
            view.battlefield
                .iter()
                .find(|o| o.id == source)
                .unwrap()
                .linked_choices,
            [LinkedValue::Permanent(fox)]
        );
        g.cast("Test Hill Cat").pay().pass_all();
        let new = *g.st.zones.battlefield.last().unwrap();
        assert_eq!(chars(&g.st, new).power, Some(3));
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}

#[test]
fn without_a_legal_choice_other_creatures_are_still_modified() {
    let mut sc = scene(GUIDE);
    let own = sc.card(A, Battlefield, "Test Hill Cat");
    let mut s = Script::new(sc.build());
    s.cast("Test Gale Scout").pay().pass_all().pass_all();
    assert_eq!(s.kind(), ChoiceKind::Priority);
    assert_eq!(chars(&s.st, own).toughness, Some(3));
}

#[test]
fn departure_after_control_change_transforms_the_original_source() {
    let mut sc = scene(GUIDE);
    let cat = sc.card(B, Battlefield, "Test Hill Cat");
    sc.cards(A, Hand, &["Test Friendship", "Test Rewind"]);
    let mut s = Script::new(sc.build());
    s.cast("Test Gale Scout")
        .pay()
        .pass_all()
        .pass_all()
        .respond(Response::Pick(vec![0]));
    let source = s.find(A, Battlefield, "Test Gale Scout").unwrap();
    s.cast("Test Friendship")
        .target_object(cat)
        .pay()
        .pass_all();
    assert_eq!(chars(&s.st, cat).controller, A);
    assert!(s.st.stack.is_empty());
    s.cast("Test Rewind").target_object(cat).pay().pass_all();
    assert_eq!(s.st.stack.len(), 1);
    assert_eq!(s.st.object(source).face, 0);
    s.pass_all();
    assert_eq!(s.st.object(source).face, 1);
    assert!(s.find(B, Hand, "Test Hill Cat").is_some());
}

#[test]
fn both_leaving_in_the_same_batch_uses_the_predeparture_link() {
    let mut sc = scene(GUIDE);
    sc.card(B, Battlefield, "Test Hill Cat");
    sc.card(A, Hand, "Test Cold Wave");
    let mut s = Script::new(sc.build());
    s.cast("Test Gale Scout")
        .pay()
        .pass_all()
        .pass_all()
        .respond(Response::Pick(vec![0]));
    s.cast("Test Cold Wave").pay().pass_all();
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all();
    assert!(s.st.zones.battlefield.is_empty());
    assert_eq!(s.count(|e| matches!(e, Event::Transformed { .. })), 0);
}

#[test]
fn departure_with_an_eliminated_player_still_triggers() {
    let mut sc = scene(GUIDE);
    sc.card(B, Battlefield, "Test Hill Cat");
    sc.card(A, Hand, "Test Ending");
    let mut s = Script::new(sc.build());
    s.cast("Test Gale Scout")
        .pay()
        .pass_all()
        .pass_all()
        .respond(Response::Pick(vec![0]));
    let source = s.find(A, Battlefield, "Test Gale Scout").unwrap();
    s.cast("Test Ending").target_player(B).pay().pass_all();
    assert!(s.st.player(B).has_lost);
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all();
    assert_eq!(s.st.object(source).face, 1);
}

#[test]
fn decline_unbound_choices_changed_filters_and_durations() {
    for bad in [
        GUIDE.replace("Mandatory$ True", "Mandatory$ False"),
        GUIDE.replace("Creature.OppCtrl", "Creature.YouCtrl"),
        GUIDE.replace("!ChosenCardStrict", "ChosenCardStrict"),
        GUIDE.replace("NumDef$ -1", "NumDef$ -1 | Duration$ Permanent"),
        GUIDE.replace("Card.ChosenCardStrict", "Card.ChosenCard"),
        GUIDE.replace(
            "DB$ ChooseCard | Mandatory$ True | Choices$ Creature.OppCtrl | SubAbility$ Clouds",
            "DB$ Draw",
        ),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
fn rivalry() -> String {
    GUIDE.replace("K:Flying\nOracle:Flying","K:Flying
R:Event$ Transform | ValidCard$ Card.Self | ReplaceWith$ Rival | Description$ Text.
SVar:Rival:DB$ ChoosePlayer | Defined$ You | Choices$ Player.Opponent
T:Mode$ LosesGame | ValidPlayer$ Player.Chosen | TriggerZones$ Battlefield | Execute$ Victory | TriggerDescription$ Text.
SVar:Victory:DB$ WinsGame | Defined$ You
Oracle:Text.")
}

#[test]
fn as_transform_choice_precedes_completion_and_loss_trigger_can_be_answered() {
    let mut sc = scene(&rivalry());
    // Preserve the archived hash under its original decision protocol.
    sc.st.config.decision_version = engine_core::DecisionVersion::V1;
    let cat = sc.card(B, Battlefield, "Test Hill Cat");
    sc.cards(A, Hand, &["Test Dispatch", "Test Ending"]);
    let mut s = Script::new(sc.build());
    s.cast("Test Gale Scout")
        .pay()
        .pass_all()
        .pass_all()
        .respond(Response::Pick(vec![0]));
    let source = s.find(A, Battlefield, "Test Gale Scout").unwrap();
    s.cast("Test Dispatch")
        .target_object(cat)
        .pay()
        .pass_all()
        .pass_all();
    assert_eq!(s.kind(), ChoiceKind::AsTransformsOpponent { source });
    // D-2519. A suspended ordinary transformation must replay as it
    // did at 84b4bb59a3d, before watchers could wait for this choice.
    assert!(!save_json(&s.st).contains("\"day_night_switch\""));
    assert_eq!(s.st.state_hash(), 0x12f6_dfc5_f0ba_69c2);
    assert_eq!(
        s.options(),
        [
            OptionDesc::Player { player: B },
            OptionDesc::Player { player: C }
        ]
    );
    assert_eq!(s.count(|e| matches!(e, Event::Transformed { .. })), 0);
    let words = rules_text(s.st.card_def(source)).join(" ");
    assert!(
        words.contains("transforms into Test Gale Eagle, choose an opponent")
            && words.contains("the chosen player loses the game")
            && words.contains("you win the game"),
        "{words}"
    );
    let hash = s.st.state_hash();
    assert!(engine_core::step(&mut s.st, Response::Pick(vec![])).is_err());
    assert_eq!(s.st.state_hash(), hash);
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.respond(Response::Pick(vec![0]));
        let pos = g
            .events
            .iter()
            .position(|e| matches!(e,Event::Transformed{object,..} if *object==source))
            .unwrap();
        assert!(matches!(
            g.events[pos - 1],
            Event::LinkedChoice {
                value: LinkedValue::Opponent(B),
                player: A,
                ..
            }
        ));
        let view = seat_view(&g.st, Seat::Spectator);
        let eagle = view.battlefield.iter().find(|o| o.id == source).unwrap();
        assert_eq!(eagle.name, "Test Gale Eagle");
        assert!(eagle.linked_choices.contains(&LinkedValue::Opponent(B)));
        g.cast("Test Ending").target_player(B).pay().pass_all();
        assert!(g.st.player(B).has_lost);
        let loss = g
            .events
            .iter()
            .position(|e| matches!(e, Event::PlayerLost { player: B, .. }))
            .unwrap();
        assert!(
            g.events[loss + 1..]
                .iter()
                .any(|e| matches!(e,Event::Triggered{source:id,..} if *id==source))
        );
        assert_eq!(g.kind(), ChoiceKind::Priority);
        assert_eq!(g.st.stack.len(), 1);
        g.pass_all();
        assert_eq!(g.st.result.as_ref().unwrap().winner, Some(A));
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}

#[test]
fn look_back_before_the_chosen_owner_leaves_with_the_permanent() {
    let mut sc = scene(&rivalry());
    let source = sc.card(B, Battlefield, "Test Gale Scout");
    sc.cards(A, Hand, &["Test Friendship", "Test Spin", "Test Ending"]);
    let mut s = Script::new(sc.build());
    s.cast("Test Friendship")
        .target_object(source)
        .pay()
        .pass_all();
    s.cast("Test Spin").target_object(source).pay().pass_all();
    assert_eq!(s.who(), A);
    s.respond(Response::Pick(vec![0]));
    s.cast("Test Ending").target_player(B).pay().pass_all();
    assert!(!s.st.still_there(source));
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all();
    assert_eq!(s.st.result.as_ref().unwrap().winner, Some(A));
}

#[test]
fn no_unrelated_loss_and_no_choice_on_arrival_or_after_ability_removal() {
    for case in 0..3 {
        let mut sc = scene(&rivalry());
        let source = sc.card(A, Battlefield, "Test Gale Scout");
        sc.cards(A, Hand, &["Test Mute", "Test Spin", "Test Ending"]);
        if case == 0 {
            sc.st.objects.get_mut(&source).unwrap().face = 1;
        }
        let mut s = Script::new(sc.build());
        if case == 1 {
            s.cast("Test Mute").target_object(source).pay().pass_all();
        }
        if case > 0 {
            s.cast("Test Spin").target_object(source).pay().pass_all();
        }
        if case == 2 {
            s.respond(Response::Pick(vec![1]));
        }
        assert_eq!(s.st.object(source).face, 1);
        assert_eq!(s.kind(), ChoiceKind::Priority);
        s.cast("Test Ending").target_player(B).pay().pass_all();
        assert!(s.st.player(B).has_lost);
        assert!(s.st.stack.is_empty());
        assert!(!s.st.is_over());
    }
}

#[test]
fn simultaneous_transformations_take_choices_in_turn_order_before_events() {
    let mut sc = scene(&rivalry());
    let theirs = sc.card(C, Battlefield, "Test Gale Scout");
    let mine = sc.card(A, Battlefield, "Test Gale Scout");
    sc.card(A, Hand, "Test Spin All");
    let mut s = Script::new(sc.build());
    s.cast("Test Spin All").pay().pass_all();
    for (player, source) in [(A, mine), (C, theirs)] {
        assert_eq!(s.kind(), ChoiceKind::AsTransformsOpponent { source });
        assert_eq!(s.who(), player);
        assert_eq!(s.count(|e| matches!(e, Event::Transformed { .. })), 0);
        s.respond(Response::Pick(vec![0]));
    }
    assert_eq!(s.count(|e| matches!(e, Event::Transformed { .. })), 2);
    assert_eq!(s.kind(), ChoiceKind::Priority);
}

#[test]
fn decline_unbound_player_reference_or_changed_choice() {
    for bad in [
        rivalry().replace("Player.Chosen", "Player.You"),
        rivalry().replace("Choices$ Player.Opponent", "Choices$ Player"),
        rivalry().replace(
            "Choices$ Player.Opponent",
            "Choices$ Player.Opponent | Optional$ True",
        ),
        rivalry().replace(
            "R:Event$ Transform | ValidCard$ Card.Self | ReplaceWith$ Rival | Description$ Text.\n",
            "",
        ),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
#[test]
fn a_prevented_loss_cannot_trigger_and_a_win_can_be_prohibited() {
    for player in [B, C] {
        let mut sc = scene(&rivalry());
        let source = sc.card(A, Battlefield, "Test Gale Scout");
        sc.card(player, Battlefield, "Test Snow Wall");
        sc.cards(A, Hand, &["Test Spin", "Test Ending"]);
        let mut s = Script::new(sc.build());
        s.cast("Test Spin")
            .target_object(source)
            .pay()
            .pass_all()
            .respond(Response::Pick(vec![0]));
        s.cast("Test Ending").target_player(B).pay().pass_all();
        assert_eq!(s.st.player(B).has_lost, player == C);
        assert_eq!(s.st.stack.len(), usize::from(player == C));
        if player == C {
            s.pass_all();
        }
        assert!(!s.st.is_over());
    }
}
