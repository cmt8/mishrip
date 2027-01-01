//! D-2614. Entry and turn-up use the same model, but different events.
use card_model::{CounterKind::PlusOne, FaceDown, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, Primitive, Response,
    actions::{GameAction, execute},
    copy,
    layers::chars,
    testing::Scenario,
    turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Folding Mask";
const MASK:&str="Name:Test Folding Mask
ManaCost:0
Types:Creature Shapeshifter
PT:0/0
K:Morph:1 U
K:ETBReplacement:Copy:Echo:Optional
SVar:Echo:DB$ Clone | Choices$ Creature.Other | AddTriggers$ Fold | AddSVars$ Hide,Fold | Duration$ UntilFacedown
SVar:Fold:Mode$ Phase | Phase$ Upkeep | ValidPlayer$ You | TriggerZones$ Battlefield | Execute$ Hide | OptionalDecider$ You
SVar:Hide:DB$ SetState | Defined$ Self | Mode$ TurnFaceDown
R:Event$ TurnFaceUp | ValidCard$ Card.Self | Optional$ True | ReplaceWith$ Echo | ActiveZones$ Battlefield | Secondary$ True | ReplacementResult$ Updated
Oracle:Text.";
const MODEL:&str="Name:Test Folded Sentry
ManaCost:2
Types:Creature Bird
PT:1/2
K:Shroud
K:etbCounter:P1P1:1
R:Event$ TurnFaceUp | ValidCard$ Card.Self | ReplaceWith$ Grow | ActiveZones$ Battlefield | Description$ Text.
SVar:Grow:DB$ PutCounter | Defined$ Self | CounterNum$ 3 | CounterType$ P1P1
T:Mode$ TurnFaceUp | ValidCard$ Card.Self | Execute$ Mend | TriggerDescription$ Text.
SVar:Mend:DB$ GainLife | LifeAmount$ 4
T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ Spring | TriggerDescription$ Text.
SVar:Spring:DB$ GainLife | LifeAmount$ 1
Oracle:Text.";
const OTHER: &str = "Name:Test Folded Runaway\nManaCost:0\nTypes:Creature Fox\nPT:3/2\nOracle:";
const CLONE: &str = "Name:Test Cast Glass\nManaCost:0\nTypes:Creature Shapeshifter\nPT:0/0\n\
 K:ETBReplacement:Copy:Glass:Optional\nSVar:Glass:DB$ Clone | Choices$ Creature.Other\nOracle:Text.";
fn scene() -> (Scenario, ObjectId, ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[MASK, MODEL, OTHER, CLONE, CHOOSER], &[]),
        2614,
    );
    sc.turn(A, Step::PostcombatMain);
    for p in [A, B] {
        sc.library(p, "Island", 8);
    }
    for _ in 0..6 {
        sc.card(A, Battlefield, "Island");
    }
    sc.cards(A, Hand, &[NAME, "Test Cast Glass"]);
    let sentry = sc.card(B, Battlefield, "Test Folded Sentry");
    sc.counters(sentry, PlusOne, 5);
    let fox = sc.card(A, Battlefield, "Test Folded Runaway");
    (sc, sentry, fox)
}
fn choose(s: &mut Script, model: ObjectId) {
    s.pick("model", |_, o| *o == OptionDesc::Card { card: model });
}
fn face_up(s: &mut Script, id: ObjectId) {
    s.pick(
        "turn up",
        |_, o| matches!(o,OptionDesc::TurnFaceUp{object,..}if *object==id),
    )
    .pay();
    assert_eq!(s.kind(), ChoiceKind::ChooseCopyModel);
    assert_eq!(s.decision().prim, Primitive::PickN { min: 0, max: 1 });
    assert!(!s.options().contains(&OptionDesc::Card { card: id }));
}
fn upkeep(s: &mut Script) {
    for _ in 0..140 {
        if s.st.turn.step == Step::Upkeep && s.st.turn.active == A && !s.st.stack.is_empty() {
            assert_eq!(s.st.stack.len(), 1);
            s.pass_all();
            return;
        }
        match s.kind() {
            ChoiceKind::Priority => s.pass(),
            ChoiceKind::DeclareAttackers | ChoiceKind::DeclareBlockers => {
                s.respond(Response::Pick(vec![]))
            }
            other => panic!("{other:?}"),
        };
    }
    panic!("no upkeep");
}
fn entered(s: &mut Script, model: ObjectId) -> ObjectId {
    s.cast(NAME).pass_all();
    assert!(matches!(s.kind(), ChoiceKind::AsEnters { .. }));
    assert!(s.options().contains(&OptionDesc::Decline));
    choose(s, model);
    s.find(A, Battlefield, NAME).unwrap()
}
fn morph(s: &mut Script) -> ObjectId {
    let card = s.find(A, Hand, NAME).unwrap();
    s.pick(
        "face down",
        |_, o| matches!(o,OptionDesc::CastFaceDown{card:id,..} if *id==card),
    )
    .pay()
    .pass_all();
    s.st.zones
        .battlefield
        .iter()
        .copied()
        .find(|&id| s.st.object(id).face_down.is_some())
        .unwrap()
}
fn resume(s: &Script) -> Script {
    Script::new(load_json(&save_json(&s.st)).unwrap())
}

#[test]
fn entry_and_turn_up_share_a_non_targeting_choice_but_not_the_event() {
    let (sc, sentry, fox) = scene();
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(s.find(A, Hand, NAME).unwrap()))
        .join(" ")
        .to_lowercase();
    assert!(
        text.contains("turn")
            && text.contains("face up")
            && text.contains("until it is turned face down"),
        "{text}"
    );
    let id = entered(&mut s, sentry);
    assert_eq!(s.st.object(id).counters_of(PlusOne), 1);
    assert_eq!(chars(&s.st, id).power, Some(2));
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all();
    assert_eq!(s.st.player(A).life, 41);
    let mut s = resume(&s);
    upkeep(&mut s);
    s.pick("hide", |_, o| *o == OptionDesc::Accept);
    assert_eq!(s.st.object(id).face_down, Some(FaceDown::Turned));
    assert!(s.st.object(id).copy.is_none());
    assert_eq!(chars(&s.st, id).power, Some(3));
    face_up(&mut s, id);
    assert!(s.options().contains(&OptionDesc::Card { card: sentry }));
    assert!(s.options().contains(&OptionDesc::Card { card: fox }));
    let mut saved = resume(&s);
    for g in [&mut s, &mut saved] {
        choose(g, sentry);
        assert_eq!(g.st.object(id).counters_of(PlusOne), 4);
        assert_eq!(chars(&g.st, id).name, "Test Folded Sentry");
        assert_eq!(chars(&g.st, id).power, Some(5));
        assert_eq!(g.st.stack.len(), 1);
        g.pass_all();
        assert_eq!(g.st.player(A).life, 45);
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
#[test]
fn original_morph_can_choose_a_new_model_and_can_decline_the_upkeep_trigger() {
    let (sc, sentry, fox) = scene();
    let mut s = Script::new(sc.build());
    let id = morph(&mut s);
    face_up(&mut s, id);
    choose(&mut s, fox);
    assert_eq!(chars(&s.st, id).name, "Test Folded Runaway");
    upkeep(&mut s);
    s.pick("stay", |_, o| *o == OptionDesc::Decline);
    assert_eq!(chars(&s.st, id).name, "Test Folded Runaway");
    upkeep(&mut s);
    s.pick("hide", |_, o| *o == OptionDesc::Accept);
    let mut s = resume(&s);
    face_up(&mut s, id);
    choose(&mut s, sentry);
    assert_eq!(chars(&s.st, id).name, "Test Folded Sentry");
    assert_eq!(s.st.object(id).counters_of(PlusOne), 3);
}
#[test]
fn declining_either_replacement_leaves_zero_toughness() {
    for hidden in [true, false] {
        let (sc, _, _) = scene();
        let mut s = Script::new(sc.build());
        if hidden {
            let id = morph(&mut s);
            face_up(&mut s, id);
            s.respond(Response::Pick(vec![]));
        } else {
            s.cast(NAME)
                .pass_all()
                .pick("decline", |_, o| *o == OptionDesc::Decline);
        }
        assert!(s.find(A, Graveyard, NAME).is_some());
    }
}
#[test]
fn copies_inherit_upkeep_without_the_original_duration_or_morph() {
    let (sc, _, fox) = scene();
    let mut s = Script::new(sc.build());
    let id = entered(&mut s, fox);
    s.cast("Test Cast Glass").pass_all();
    choose(&mut s, id);
    let glass = s.find(A, Battlefield, "Test Cast Glass").unwrap();
    execute(
        &mut s.st,
        GameAction::FaceDown {
            object: id,
            how: FaceDown::Turned,
        },
    );
    upkeep(&mut s);
    s.pick("hide", |_, o| *o == OptionDesc::Accept);
    assert!(s.st.object(glass).face_down.is_some());
    assert!(s.st.object(glass).copy.is_some());
    assert!(s.has(|_, o| matches!(o,OptionDesc::TurnFaceUp{object,..} if *object==id)));
    assert!(!s.has(|_, o| matches!(o,OptionDesc::TurnFaceUp{object,..} if *object==glass)));
}
#[test]
fn a_later_copy_can_expire_before_or_after_turning_down() {
    for down_first in [true, false] {
        let (sc, sentry, fox) = scene();
        let mut s = Script::new(sc.build());
        let id = entered(&mut s, fox);
        let values = copy::values(&s.st, sentry);
        execute(
            &mut s.st,
            GameAction::BecomeCopy {
                object: id,
                origin: None,
                values,
                until_end_of_turn: true,
            },
        );
        assert_eq!(chars(&s.st, id).name, "Test Folded Sentry");
        let mut s = resume(&s);
        let down = GameAction::FaceDown {
            object: id,
            how: FaceDown::Turned,
        };
        if down_first {
            execute(&mut s.st, down);
            assert!(s.st.object(id).copy.is_some());
            execute(&mut s.st, GameAction::ExpireEndOfTurn);
        } else {
            execute(&mut s.st, GameAction::ExpireEndOfTurn);
            assert_eq!(chars(&s.st, id).name, "Test Folded Runaway");
            execute(&mut s.st, down);
        }
        assert!(s.st.object(id).copy.is_none());
    }
}
#[test]
fn other_durations_and_non_optional_grants_remain_blocked() {
    assert!(forge_test_blockers(MASK).is_empty());
    for bad in [
        MASK.replace("UntilFacedown", "UntilUntap"),
        MASK.replace("OptionalDecider$ You", "OptionalDecider$ Opponent"),
        MASK.replace("Optional$ True", "Optional$ False"),
        MASK.replace("Creature.Other", "Creature.YouCtrl"),
        MASK.replace("TurnFaceDown", "TurnFaceUp"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

const CHOOSER: &str = "Name:Test Folding Idol\nManaCost:2\nTypes:Creature Golem\nPT:2/3\n\
  K:ETBReplacement:Other:Ask\nSVar:Ask:DB$ ChooseType | Defined$ You | Type$ Creature\nS:Mode$ Continuous | Affected$ Creature.ChosenType+YouCtrl | AddPower$ 1 | Description$ Text.\nOracle:As this enters, choose a creature type. Creatures you control of the chosen type get +1/+0.";

#[test]
fn save_while_the_chosen_model_has_another_entry_decision_pending() {
    let (mut sc, _, _) = scene();
    let model = sc.card(B, Battlefield, "Test Folding Idol");
    let mut s = Script::new(sc.build());
    s.cast(NAME).pass_all();
    choose(&mut s, model);
    assert!(matches!(s.kind(), ChoiceKind::Choose { .. }));
    let mut saved = resume(&s);
    for g in [&mut s, &mut saved] {
        g.pick(
            "type",
            |_, o| matches!(o,OptionDesc::CreatureType{name} if name.name()=="Bird"),
        );
        let id = g.find(A, Battlefield, NAME).unwrap();
        assert_eq!(chars(&g.st, id).name, "Test Folding Idol");
        assert!(!g.st.object(id).chosen.is_empty());
        execute(
            &mut g.st,
            GameAction::FaceDown {
                object: id,
                how: FaceDown::Turned,
            },
        );
        assert!(g.st.object(id).copy.is_none());
    }
    assert_eq!(saved.st.state_hash(), s.st.state_hash());
}

#[test]
fn cleanup_must_not_restore_an_older_expired_effect_after_turning_down() {
    let (sc, sentry, fox) = scene();
    let mut s = Script::new(sc.build());
    let id = entered(&mut s, fox);
    // The first cleanup deadline survives the face-down event.
    // A later cleanup effect expires together with that first one.
    for model in [sentry, fox] {
        let values = copy::values(&s.st, model);
        execute(
            &mut s.st,
            GameAction::BecomeCopy {
                object: id,
                origin: None,
                values,
                until_end_of_turn: true,
            },
        );
        if model == sentry {
            execute(
                &mut s.st,
                GameAction::FaceDown {
                    object: id,
                    how: FaceDown::Turned,
                },
            );
        }
    }
    execute(&mut s.st, GameAction::ExpireEndOfTurn);
    assert!(s.st.object(id).copy.is_none());
}
