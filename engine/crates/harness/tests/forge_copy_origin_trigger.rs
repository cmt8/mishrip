//! D-1879. CR 400.7, 603.12, 611.2b, 614.12a, 707.5, 707.9.
use card_model::{Keyword, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, Response,
    layers::{chars, controller_of},
    testing::Scenario,
    turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Glass Hunter";
const COPY: &str = "Name:Test Glass Hunter\nManaCost:0\nTypes:Creature Wolf\nPT:1/1\n\
K:ETBReplacement:Copy:Model:Optional\n\
SVar:Model:DB$ Clone | Choices$ Creature.Other | AddTypes$ Wolf | AddKeywords$ Reach | AiChoiceLogic$ BestOppCtrl | RememberCloneOrigin$ True | SubAbility$ After | SpellDescription$ Text.\n\
SVar:After:DB$ ImmediateTrigger | RememberObjects$ RememberedCard | Execute$ Frost | SubAbility$ End | TriggerDescription$ Text.\n\
SVar:Frost:DB$ Tap | Defined$ DelayTriggerRemembered | SubAbility$ Hold\n\
SVar:Hold:DB$ Effect | RememberObjects$ DelayTriggerRemembered | ReplacementEffects$ Lock | ForgetOnMoved$ Battlefield | Duration$ AsLongAsControl\n\
SVar:Lock:Event$ Untap | ValidCard$ Card.IsRemembered | ValidStepTurnToController$ You | Layer$ CantHappen | Description$ Text.\n\
SVar:End:DB$ Cleanup | ClearRemembered$ True\nOracle:Text.";
const PLAIN: &str = "Name:Test Glass Blank\nManaCost:0\nTypes:Creature Illusion\nPT:1/1\nK:ETBReplacement:Copy:Choose:Optional\n\
SVar:Choose:DB$ Clone | Choices$ Creature.Other | SpellDescription$ Text.\nOracle:Text.";
const MODEL: &str = "Name:Test Glass Cat\nManaCost:0\nTypes:Creature Cat\nPT:3/3\nOracle:";
const BREAK: &str = "Name:Test Glass Fall\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const STEAL: &str = "Name:Test Glass Shift\nManaCost:0\nTypes:Instant\nA:SP$ GainControl | ValidTgts$ Creature | LoseControl$ EOT | SpellDescription$ Text.\nOracle:Text.";
const STAND: &str = "Name:Test Glass Light\nManaCost:0\nTypes:Instant\nA:SP$ Untap | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(&[COPY, PLAIN, MODEL, BREAK, STEAL, STAND], &[]),
        1879,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 10);
    }
    sc.turn(A, Step::PrecombatMain);
    sc.card(A, Hand, NAME);
    sc
}
fn choose(s: &mut Script, card: ObjectId) {
    assert!(matches!(s.kind(), ChoiceKind::AsEnters { .. }));
    s.pick("copy", |_, o| *o == OptionDesc::Card { card });
}
fn advance(s: &mut Script, p: PlayerId) {
    for _ in 0..120 {
        if s.st.turn.active == p && s.st.turn.step == Step::PrecombatMain {
            return;
        }
        match s.kind() {
            ChoiceKind::Priority => s.pass_all(),
            ChoiceKind::DeclareAttackers | ChoiceKind::DeclareBlockers => {
                s.respond(Response::Pick(vec![]))
            }
            other => panic!("{other:?}"),
        };
    }
    panic!("did not reach main phase");
}

#[test]
fn a_real_trigger_remembers_just_the_chosen_model_and_is_not_copied() {
    let mut sc = scene();
    let cat = sc.card(B, Battlefield, "Test Glass Cat");
    let other = sc.card(A, Battlefield, "Test Glass Cat");
    sc.cards(A, Hand, &["Test Glass Blank", "Test Glass Light"]);
    let mut s = Script::new(sc.build());
    let card = s.find(A, Hand, NAME).unwrap();
    let words = rules_text(s.st.card_def(card)).join(" ");
    assert!(
        words.contains("When you do, tap the copied creature")
            && words.contains("for as long as you control"),
        "{words}"
    );
    s.cast(NAME).pass_all();
    let mut g = Script::new(load_json(&save_json(&s.st)).unwrap());
    assert!(g.options().contains(&OptionDesc::Card { card: other }));
    choose(&mut g, cat);
    let copy = g.find(A, Battlefield, NAME).unwrap();
    assert_eq!(g.st.stack.len(), 1);
    assert_eq!(g.st.stack[0].remembered, [cat]);
    assert!(g.st.stack[0].targets.iter().all(Vec::is_empty));
    assert!(!g.st.object(cat).tapped);
    let mut replay = Script::new(load_json(&save_json(&g.st)).unwrap());
    for game in [&mut g, &mut replay] {
        game.pass_all();
        assert!(game.st.object(cat).tapped);
        assert!(!game.st.object(other).tapped);
        game.cast("Test Glass Blank").pass_all();
        choose(game, copy);
        assert!(game.st.stack.is_empty());
        let second = game.find(A, Battlefield, "Test Glass Blank").unwrap();
        for id in [copy, second] {
            let c = chars(&game.st, id);
            assert!(c.has_subtype("Cat") && c.has_subtype("Wolf") && c.has(Keyword::Reach));
            assert!(!game.st.object(id).tapped);
        }
        advance(game, B);
        assert!(game.st.object(cat).tapped);
        advance(game, A);
        game.cast("Test Glass Light").target_object(cat).pass_all();
        assert!(!game.st.object(cat).tapped);
    }
    assert_eq!(g.st.state_hash(), replay.st.state_hash());
}

#[test]
fn a_source_change_prevents_or_ends_the_restriction_but_never_cancels_the_tap() {
    for (reply, before) in [
        ("Test Glass Shift", true),
        ("Test Glass Shift", false),
        ("Test Glass Fall", true),
        ("Test Glass Fall", false),
    ] {
        let mut sc = scene();
        let cat = sc.card(B, Battlefield, "Test Glass Cat");
        sc.card(B, Hand, reply);
        let mut s = Script::new(sc.build());
        s.cast(NAME).pass_all();
        choose(&mut s, cat);
        let copy = s.find(A, Battlefield, NAME).unwrap();
        if !before {
            s.pass_all();
            assert!(s.st.object(cat).tapped);
        }
        s.pass().cast(reply).target_object(copy).pass_all();
        if before {
            s.pass_all();
        }
        assert!(s.st.object(cat).tapped);
        advance(&mut s, B);
        assert!(!s.st.object(cat).tapped);
        if reply == "Test Glass Shift" {
            assert_eq!(controller_of(&s.st, copy), A);
        }
    }
}

#[test]
fn declining_or_losing_the_remembered_object_does_not_freeze_another_copy() {
    for decline in [true, false] {
        let mut sc = scene();
        let cat = sc.card(B, Battlefield, "Test Glass Cat");
        let other = sc.card(B, Battlefield, "Test Glass Cat");
        sc.card(A, Hand, "Test Glass Fall");
        let mut s = Script::new(sc.build());
        s.cast(NAME).pass_all();
        if decline {
            s.pick("decline", |_, o| *o == OptionDesc::Decline);
            assert!(!s.st.object(cat).tapped);
        } else {
            choose(&mut s, cat);
            s.cast("Test Glass Fall")
                .target_object(cat)
                .pass_all()
                .pass_all();
        }
        assert!(!s.st.object(other).tapped);
        assert!(s.st.stack.is_empty() && s.st.lasting.is_empty());
    }
}

#[test]
fn every_part_of_the_reflexive_chain_is_required() {
    for bad in [
        COPY.replace("BestOppCtrl", "OtherPolicy"),
        COPY.replace("RememberCloneOrigin$ True", "RememberCloneOrigin$ False"),
        COPY.replace("RememberObjects$ RememberedCard", "RememberObjects$ Self"),
        COPY.replace("DB$ Tap", "DB$ Untap"),
        COPY.replace("Defined$ DelayTriggerRemembered", "Defined$ Self"),
        COPY.replace("AsLongAsControl", "EndOfTurn"),
        COPY.replace(
            "ValidStepTurnToController$ You",
            "ValidStepTurnToController$ Opponent",
        ),
        COPY.replace("ClearRemembered$ True", "ClearRemembered$ False"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
