//! D-388. Invented games. See docs/rules-notes/d388-tap-entrant.md.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId,
    events::TapCause,
    player_view,
    testing::Scenario,
    turn::Step,
    zones::Zone::{Battlefield, Hand},
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const P: PlayerId = PlayerId(0);
const Q: PlayerId = PlayerId(1);
const WATCH: &str = "Name:Test Moor Warden\nManaCost:2\nTypes:Creature Cat\nPT:1/3\n\
 T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Creature.OppCtrl+untapped,Artifact.OppCtrl+untapped | TriggerZones$ Battlefield | Execute$ Reward | TriggerDescription$ Text.\n\
 SVar:Reward:DB$ Token | TokenScript$ w_1_1_test_cub | TokenOwner$ You | UnlessCost$ tapXType<1/Card.TriggeredCard/that card> | UnlessPayer$ TriggeredCardLKIController\nOracle:Text.";
const CUB: &str = "Name:Test Moor Cub\nManaCost:no cost\nTypes:Creature Cat\nPT:1/1\nOracle:Text.";
const FOX: &str = "Name:Test Brass Fox\nManaCost:0\nTypes:Artifact Creature Fox\nPT:2/1\nOracle:";
const SLEEP: &str = "Name:Test Drowsy Fox\nManaCost:0\nTypes:Creature Fox\nPT:2/1\n\
 R:Event$ Moved | ValidCard$ Card.Self | Destination$ Battlefield | ReplacementResult$ Updated | ReplaceWith$ Rest | Description$ Text.\nSVar:Rest:DB$ Tap | Defined$ Self | ETB$ True\nOracle:This creature enters tapped.";
const TAP: &str = "Name:Test Moor Mist\nManaCost:0\nTypes:Instant\nA:SP$ Tap | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const RETURN: &str = "Name:Test Moor Recall\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Battlefield | Destination$ Hand | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const STEAL: &str = "Name:Test Moor Charm\nManaCost:0\nTypes:Instant\nA:SP$ GainControl | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";

fn setup() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(
            &[WATCH, FOX, SLEEP, TAP, RETURN, STEAL],
            &[("w_1_1_test_cub", CUB)],
        ),
        388,
    );
    for p in [P, Q] {
        sc.library(p, "Forest", 8);
    }
    sc.turn(P, Step::PrecombatMain);
    sc.card(Q, Battlefield, "Test Moor Warden");
    sc.cards(
        P,
        Hand,
        &[
            "Test Brass Fox",
            "Test Drowsy Fox",
            "Test Moor Mist",
            "Test Moor Recall",
        ],
    );
    sc.card(Q, Hand, "Test Moor Charm");
    sc
}

fn enter() -> (Script, ObjectId) {
    let mut s = Script::new(setup().build());
    s.cast("Test Brass Fox").pay().pass_all();
    let entrant = s.find(P, Battlefield, "Test Brass Fox").unwrap();
    assert_eq!(s.st.stack.len(), 1);
    assert_eq!(s.st.stack[0].subject, Some(entrant));
    (s, entrant)
}

#[test]
fn an_artifact_creature_prompts_its_controller_once_and_can_pay_immediately() {
    for paid in [false, true] {
        let (mut s, id) = enter();
        let source = s.find(Q, Battlefield, "Test Moor Warden").unwrap();
        let text = rules_text(s.st.card_def(source)).join(" ");
        assert!(
            text.contains("they may tap that permanent. If they don't, you create"),
            "{text}"
        );
        assert!(s.st.object(id).summoning_sick);
        s.pass_all();
        assert_eq!((s.kind(), s.who()), (ChoiceKind::PayUnlessCost, P));
        assert!(player_view(&s.st, Q).decision.is_none());
        let mark = s.events.len();
        let mut restored = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut restored] {
            let choice = if paid {
                OptionDesc::Accept
            } else {
                OptionDesc::Decline
            };
            g.pick("tap", |_, o| *o == choice);
            assert!(g.st.stack.is_empty());
            assert_eq!(g.st.object(id).tapped, paid);
            assert_eq!(g.find(Q, Battlefield, "Test Moor Cub").is_some(), !paid);
            assert_eq!(
                g.count(|e| matches!(e,Event::Tapped{object,cause:TapCause::Cost}if *object==id)),
                usize::from(paid)
            );
            assert_eq!(
                g.count(|e| matches!(e,Event::UnlessPaid{player:P,paid:yes,..}if *yes==paid)),
                1
            );
        }
        assert_eq!(&s.events[mark..], restored.events);
        assert_eq!(s.st.state_hash(), restored.st.state_hash());
    }
}

#[test]
fn a_departed_or_already_tapped_permanent_cannot_pay_and_has_no_substitute() {
    for response in ["Test Moor Recall", "Test Moor Mist"] {
        let mut sc = setup();
        let other = sc.card(P, Battlefield, "Test Brass Fox");
        let mut s = Script::new(sc.build());
        s.cast("Test Brass Fox").pay().pass_all();
        let id = s.st.stack[0].subject.unwrap();
        s.cast(response)
            .target_object(id)
            .pay()
            .pass_all()
            .pass_all();
        assert!(s.st.stack.is_empty());
        assert_eq!(s.kind(), ChoiceKind::Priority);
        assert!(!s.st.object(other).tapped);
        assert!(s.find(Q, Battlefield, "Test Moor Cub").is_some());
        assert_eq!(
            s.count(|e| matches!(
                e,
                Event::UnlessPaid {
                    player: P,
                    paid: false,
                    ..
                }
            )),
            1
        );
    }
}

#[test]
fn control_changes_do_not_replace_the_original_decider() {
    let (mut s, id) = enter();
    s.pass()
        .cast("Test Moor Charm")
        .target_object(id)
        .pay()
        .pass_all()
        .pass_all();
    assert_eq!((s.kind(), s.who()), (ChoiceKind::PayUnlessCost, P));
    s.pick("tap", |_, o| *o == OptionDesc::Accept);
    assert!(s.st.object(id).tapped);
    assert!(s.find(Q, Battlefield, "Test Moor Cub").is_none());
}

#[test]
fn tapped_entrants_never_offer_payment() {
    let mut s = Script::new(setup().build());
    s.cast("Test Drowsy Fox").pay().pass_all();
    let id = s.find(P, Battlefield, "Test Drowsy Fox").unwrap();
    assert!(s.st.object(id).tapped);
    assert!(s.st.stack.is_empty());
    assert!(s.find(Q, Battlefield, "Test Moor Cub").is_none());
}

#[test]
fn unrelated_payers_counts_and_objects_stay_blocked() {
    let simple = WATCH.replace(
        "Token | TokenScript$ w_1_1_test_cub | TokenOwner$ You",
        "GainLife | LifeAmount$ 1",
    );
    assert!(forge_test_blockers(&simple).is_empty());
    for bad in [
        simple.replace("TriggeredCardLKIController", "TriggeredCardController"),
        simple.replace("1/Card.", "2/Card."),
        simple.replace("Card.TriggeredCard", "Card.Self"),
        simple.replace("OppCtrl", "YouCtrl"),
        simple.replace("+untapped", ""),
        simple.replace("UnlessCost$", "UnlessSwitched$ True | UnlessCost$"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "compiled {bad}");
    }
}
