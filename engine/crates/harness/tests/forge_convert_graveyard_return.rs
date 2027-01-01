//! D-2815. CR 119.9, 603.3d, 603.5, 603.12, 608.2b, 701.27g, 701.28a.
//! See docs/rules-notes/d2815-convert-graveyard-return.md.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, layers::chars, stack::Target,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const FRONT: &str = "Test Bronze Finch";
const BACK: &str = "Test Bronze Sled";
const TURN:&str="Name:Test Bronze Finch
ManaCost:4 U
Types:Legendary Artifact Creature Bird
PT:2/2
K:More Than Meets the Eye:1 U
T:Mode$ LifeGained | ValidPlayer$ You | TriggerZones$ Battlefield | Execute$ Turn | OptionalDecider$ You | TriggerDescription$ Text.
SVar:Turn:DB$ SetState | Mode$ Transform | RememberChanged$ True | SubAbility$ Reward
SVar:Reward:DB$ ImmediateTrigger | ConditionPresent$ Card.Self | ConditionDefined$ Remembered | ConditionCompare$ GE1 | Execute$ Back | TriggerDescription$ When you do, return the target.
SVar:Back:DB$ ChangeZone | Origin$ Graveyard | Destination$ Battlefield | Tapped$ True | ValidTgts$ Artifact.cmcLEX+YouOwn | SubAbility$ Clear
SVar:Clear:DB$ Cleanup | ClearRemembered$ True
SVar:X:Count$LifeYouGainedThisTurn
AlternateMode:DoubleFaced
Oracle:More Than Meets the Eye {1}{U}\\nText.

ALTERNATE

Name:Test Bronze Sled
ManaCost:no cost
Colors:blue
Types:Legendary Artifact Vehicle
PT:4/5
K:Living metal
T:Mode$ ChangesZoneAll | ValidCards$ Artifact.YouCtrl+!token | Origin$ Battlefield | Destination$ Graveyard | TriggerZones$ Battlefield | Execute$ Flip | ActivationLimit$ 1 | TriggerDescription$ Text.
SVar:Flip:DB$ SetState | Mode$ Transform
Oracle:Living metal\\nWhenever one or more of your nontoken artifacts are put into a graveyard, turn this permanent over. This ability triggers only once each turn.";
const TWO: &str = "Name:Test Bronze Pebble\nManaCost:2\nTypes:Artifact\nOracle:";
const FOUR: &str = "Name:Test Bronze Compass\nManaCost:4\nTypes:Artifact\nOracle:";
const FIVE: &str = "Name:Test Bronze Ring\nManaCost:5\nTypes:Artifact\nOracle:";
const GAIN: &str = "Name:Test Bronze Sun\nManaCost:0\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 2 | SpellDescription$ Text.\nOracle:Text.";
const LOSE: &str = "Name:Test Bronze Moon\nManaCost:0\nTypes:Instant\nA:SP$ LoseLife | Defined$ You | LifeAmount$ 2 | SpellDescription$ Text.\nOracle:Text.";
const EXILE: &str = "Name:Test Bronze Mist\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Graveyard | Destination$ Exile | ValidTgts$ Card | SpellDescription$ Text.\nOracle:Text.";
const KILL: &str = "Name:Test Bronze Dust\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Artifact | SpellDescription$ Text.\nOracle:Text.";
const SUN: &str = "Test Bronze Sun";
const SMALL: &str = "Test Bronze Pebble";
const BIG: &str = "Test Bronze Compass";
fn scene() -> (Scenario, ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(&[TURN, TWO, FOUR, FIVE, GAIN, LOSE, EXILE, KILL], &[]),
        2815,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 7);
    }
    let source = sc.card(A, Battlefield, FRONT);
    sc.cards(A, Hand, &[SUN, SUN, "Test Bronze Moon", "Test Bronze Dust"]);
    sc.card(B, Hand, "Test Bronze Mist");
    (sc, source)
}
fn choose(s: &mut Script, yes: bool) {
    assert_eq!(s.kind(), ChoiceKind::MayAbility);
    let pick = if yes {
        OptionDesc::Accept
    } else {
        OptionDesc::Decline
    };
    s.pick("convert", |_, o| *o == pick);
}
fn target(id: ObjectId) -> OptionDesc {
    OptionDesc::Target {
        target: Target::Object(id),
    }
}
#[test]
fn two_life_gains_make_one_conversion_and_a_separate_live_target_choice() {
    let (mut sc, source) = scene();
    let small = sc.card(A, Graveyard, SMALL);
    let big = sc.card(A, Graveyard, BIG);
    sc.cards(A, Graveyard, &["Test Bronze Ring", "Forest"]);
    sc.card(B, Graveyard, SMALL);
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(source)).join(" ").to_lowercase();
    assert!(
        text.contains("when you do")
            && text.contains("artifact card")
            && text.contains("life you gained this turn")
            && text.contains("battlefield tapped"),
        "{text}"
    );
    s.cast(SUN).pass_all().cast(SUN).pass_all();
    assert_eq!(s.st.stack.len(), 2);
    s.cast("Test Bronze Moon").pass_all().pass_all();
    choose(&mut s, true);
    assert_eq!(chars(&s.st, source).name, BACK);
    assert_eq!(s.options().len(), 2);
    for card in [small, big] {
        assert!(s.options().contains(&target(card)));
    }
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.target_object(big);
        assert_eq!(g.st.stack.len(), 2);
        g.pass_all();
        let returned = g.find(A, Battlefield, BIG).unwrap();
        assert!(g.st.object(returned).tapped);
        assert_eq!(g.find(A, Graveyard, SMALL), Some(small));
        g.pass_all();
        assert_eq!(g.kind(), ChoiceKind::Priority);
        assert!(g.st.stack.is_empty());
        assert_eq!(g.st.object(source).transforms, 1);
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
#[test]
fn conversion_and_decline_are_both_possible_without_a_legal_artifact() {
    for yes in [false, true] {
        let (mut sc, source) = scene();
        sc.card(A, Graveyard, BIG);
        let mut s = Script::new(sc.build());
        s.cast(SUN).pass_all().pass_all();
        choose(&mut s, yes);
        assert_eq!(chars(&s.st, source).name, if yes { BACK } else { FRONT });
        assert!(s.st.stack.is_empty());
        assert_eq!(s.kind(), ChoiceKind::Priority);
    }
}
#[test]
fn exiling_the_selected_card_stops_only_the_return() {
    let (mut sc, source) = scene();
    let id = sc.card(A, Graveyard, SMALL);
    let mut s = Script::new(sc.build());
    s.cast(SUN).pass_all().pass_all();
    choose(&mut s, true);
    s.target_object(id)
        .pass()
        .cast("Test Bronze Mist")
        .target_object(id)
        .pass_all()
        .pass_all();
    assert!(s.find(A, Exile, SMALL).is_some());
    assert_eq!(s.count(|e| matches!(e, Event::Fizzled { .. })), 1);
    assert_eq!(chars(&s.st, source).name, BACK);
}
#[test]
fn a_departed_source_cannot_convert_and_cannot_return_the_card() {
    let (mut sc, source) = scene();
    let id = sc.card(A, Graveyard, SMALL);
    let mut s = Script::new(sc.build());
    s.cast(SUN)
        .pass_all()
        .cast("Test Bronze Dust")
        .target_object(source)
        .pass_all()
        .pass_all();
    assert_eq!(s.kind(), ChoiceKind::Priority);
    assert!(s.st.stack.is_empty());
    assert_eq!(s.find(A, Graveyard, SMALL), Some(id));
}
#[test]
fn other_conditions_or_graveyard_rewards_remain_blocked() {
    assert!(forge_test_blockers(TURN).is_empty());
    for bad in [
        TURN.replace("Card.Self", "Card.Other"),
        TURN.replace("ConditionCompare$ GE1", "ConditionCompare$ GE2"),
        TURN.replace("Count$LifeYouGainedThisTurn", "Count$LifeYouLostThisTurn"),
        TURN.replace("Artifact.cmcLEX+YouOwn", "Artifact.cmcLEX+OppCtrl"),
        TURN.replace("Tapped$ True", "Tapped$ False"),
        TURN.replace("ClearRemembered$ True", "ClearRemembered$ False"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

#[test]
fn back_face_watches_only_your_nontoken_artifacts() {
    let (mut sc, source) = scene();
    let ours = sc.card(A, Battlefield, SMALL);
    let theirs = sc.card(B, Battlefield, SMALL);
    sc.card(A, Hand, "Test Bronze Dust");
    let mut s = Script::new(sc.build());
    s.cast(SUN).pass_all().pass_all();
    choose(&mut s, true);
    assert_eq!(chars(&s.st, source).name, BACK);
    s.cast("Test Bronze Dust").target_object(theirs).pass_all();
    assert!(s.st.stack.is_empty());
    s.cast("Test Bronze Dust").target_object(ours).pass_all();
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all();
    assert_eq!(chars(&s.st, source).name, FRONT);
    assert_eq!(s.st.object(source).transforms, 2);
}
