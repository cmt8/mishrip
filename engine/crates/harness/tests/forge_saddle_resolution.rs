//! D-2411. CR 113.7a, 608.2h, 702.171 (2026-11-06).
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, Response, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);

const NAME: &str = "Test Plain Mount";
const OLD: &str = "Name:Test Plain Mount\nManaCost:0\nTypes:Creature Horse Mount\nPT:2/3\nK:Saddle:3\n\
 T:Mode$ Attacks | ValidCard$ Card.Self+IsSaddled | TriggerZones$ Battlefield | Execute$ Gain | TriggerDescription$ Text.\n\
 SVar:Gain:DB$ GainLife | LifeAmount$ 2\nOracle:Text.";
const RIDER: &str = "Name:Test Plain Rider\nManaCost:4\nTypes:Creature Bird\nPT:3/3\nOracle:";
const BACK: &str = "Name:Test Plain Wind\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Battlefield | Destination$ Hand | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";

fn scene(cards: &[&str]) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(cards, &[]),
        2411,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B, C] {
        sc.library(p, "Island", 4);
    }
    sc.card(A, Battlefield, NAME);
    sc.card(A, Battlefield, "Test Plain Rider");
    sc.card(A, Hand, "Test Plain Wind");
    sc
}

fn attack(s: &mut Script, saddled: bool) -> ObjectId {
    let mount = s.find(A, Battlefield, NAME).unwrap();
    let rider = s.find(A, Battlefield, "Test Plain Rider").unwrap();
    if saddled {
        s.activate(NAME)
            .pick("ride", |_, o| *o == OptionDesc::Card { card: rider });
        if s.options().contains(&OptionDesc::Decline) {
            s.pick("done", |_, o| *o == OptionDesc::Decline);
        }
        s.pass_all();
    }
    assert_eq!(s.st.object(mount).saddled, saddled);
    s.pass_all().pass_all().pick("attack", |_, o| {
        *o == OptionDesc::Attack {
            attacker: mount,
            defender: B,
        }
    });
    while s.kind() == ChoiceKind::DeclareAttackers {
        s.respond(Response::Pick(vec![]));
    }
    assert_eq!(s.st.stack.len(), 1);
    mount
}

#[test]
fn declaration_only_trigger_retains_its_old_last_known_information_hash() {
    // The historical hash includes this decision version.
    let mut sc = scene(&[OLD, RIDER, BACK]);
    sc.st.config.decision_version = engine_core::DecisionVersion::V2;
    let mut s = Script::new(sc.build());
    let source = attack(&mut s, true);
    s.cast("Test Plain Wind").target_object(source).pass_all();
    assert!(s.st.stack[0].source_lki.is_some());
    assert_eq!(s.st.state_hash(), 6_830_921_799_475_936_005);
    s.st = load_json(&save_json(&s.st)).unwrap();
    s.pass_all();
    assert_eq!(s.st.player(A).life, 42);
}

use card_model::describe::rules_text;
use engine_core::{
    Event,
    actions::{GameAction, execute},
};
use harness::forge_test_blockers;

const MOUNT: &str = "Name:Test Plain Mount\nManaCost:0\nTypes:Creature Horse Mount\nPT:2/3\nK:Flash\nK:Saddle:3\n\
 T:Mode$ Attacks | ValidCard$ Card.Self | TriggerZones$ Battlefield | Execute$ Check | TriggerDescription$ Text.\n\
 SVar:Check:DB$ Dig | DigNum$ 1 | Reveal$ True | ChangeNum$ All | ChangeValid$ Card | DestinationZone$ Hand | RememberChanged$ True | SubAbility$ Mine\n\
 SVar:Mine:DB$ LoseLife | LifeAmount$ Amount | ConditionDefined$ Self | ConditionPresent$ Card.IsSaddled | ConditionCompare$ EQ0 | SubAbility$ Others\n\
 SVar:Others:DB$ LoseLife | Defined$ Opponent | ConditionDefined$ Self | ConditionPresent$ Card.IsSaddled | LifeAmount$ Amount | SubAbility$ Clear\n\
 SVar:Clear:DB$ Cleanup | ClearRemembered$ True\n\
 SVar:Amount:Remembered$CardManaCost\nOracle:Whenever this creature attacks, reveal the top card of your library. Put it into your hand.";
const COPY: &str = "Name:Test Plain Echo\nManaCost:0\nTypes:Instant\nA:SP$ CopySpellAbility | TargetType$ Triggered.YouCtrl | ValidTgts$ Card | SpellDescription$ Text.\nOracle:Copy target triggered ability you control.";

#[test]
fn either_branch_uses_the_original_mount_even_after_a_return_and_reload() {
    for saddled in [false, true] {
        for gone in [false, true] {
            let mut sc = scene(&[MOUNT, RIDER, BACK]);
            let top = sc.card(A, Library, "Test Plain Rider");
            let mut s = Script::new(sc.build());
            let mount = attack(&mut s, saddled);
            let text = rules_text(s.st.card_def(mount)).join(" ");
            assert!(
                text.contains("isn't saddled") && text.contains("is saddled"),
                "{text}"
            );
            if gone {
                s.cast("Test Plain Wind")
                    .target_object(mount)
                    .pass_all()
                    .cast(NAME)
                    .pass_all();
                let fresh = s.find(A, Battlefield, NAME).unwrap();
                assert_ne!(mount, fresh);
                assert!(!s.st.object(fresh).saddled);
            }
            let saved = save_json(&s.st);
            assert_eq!(saved.contains("was_saddled"), saddled && gone);
            s.st = load_json(&saved).unwrap();
            s.pass_all();
            assert_eq!(s.st.player(A).life, if saddled { 40 } else { 36 });
            for p in [B, C] {
                assert_eq!(s.st.player(p).life, if saddled { 36 } else { 40 });
            }
            assert!(s.find(A, Hand, "Test Plain Rider").is_some());
            assert_eq!(
                s.count(|e| matches!(e,Event::Revealed{player:A,cards} if cards==&[top])),
                1
            );
            assert_eq!(s.count(|e| matches!(e, Event::Drew { .. })), 0);
        }
    }
}

#[test]
fn status_can_change_before_resolution_and_copies_keep_the_departed_source() {
    let mut sc = scene(&[MOUNT, RIDER, BACK, COPY]);
    sc.cards(A, Library, &["Test Plain Rider"; 2]);
    sc.card(A, Hand, "Test Plain Echo");
    let mut s = Script::new(sc.build());
    let mount = attack(&mut s, false);
    execute(&mut s.st, GameAction::Saddle { object: mount });
    s.cast("Test Plain Wind").target_object(mount).pass_all();
    let trigger = s.st.stack[0].id;
    s.cast("Test Plain Echo").target_object(trigger).pass_all();
    assert_eq!(s.st.stack.len(), 2);
    s.st = load_json(&save_json(&s.st)).unwrap();
    s.pass_all().pass_all();
    assert_eq!(s.st.player(A).life, 40);
    for p in [B, C] {
        assert_eq!(s.st.player(p).life, 32);
    }
}

#[test]
fn an_empty_library_is_neither_a_draw_attempt_nor_a_loss_of_life() {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[MOUNT, RIDER], &[]),
        2411,
    );
    sc.turn(A, Step::PrecombatMain);
    sc.card(A, Battlefield, NAME);
    sc.card(A, Battlefield, "Test Plain Rider");
    let mut s = Script::new(sc.build());
    attack(&mut s, true);
    s.pass_all();
    assert!(s.st.stack.is_empty());
    for p in [A, B, C] {
        assert_eq!(s.st.player(p).life, 40);
    }
    assert_eq!(
        s.count(|e| matches!(e, Event::DrewFromEmptyLibrary { .. })),
        0
    );
}

#[test]
fn unrelated_objects_and_nonbinary_checks_stay_blocked() {
    for bad in [
        MOUNT.replace(
            "ConditionDefined$ Self",
            "ConditionDefined$ TriggeredTarget",
        ),
        MOUNT.replace("ConditionCompare$ EQ0", "ConditionCompare$ GT1"),
        MOUNT.replace("ValidCard$ Card.Self", "ValidCard$ Creature.YouCtrl"),
        MOUNT.replace("Card.IsSaddled", "Card.IsSaddled+attacking"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

#[test]
fn state_actions_can_take_the_mount_while_the_trigger_is_pending() {
    let fragile=MOUNT.replace("K:Flash", "K:Flash\nS:Mode$ Continuous | AffectedDefined$ Self | Affected$ Creature.attacking | AddToughness$ -3 | Description$ Text.");
    let mut sc = scene(&[&fragile, RIDER, BACK]);
    sc.card(A, Library, "Test Plain Rider");
    let mut s = Script::new(sc.build());
    attack(&mut s, true);
    assert!(s.find(A, Graveyard, NAME).is_some());
    assert!(s.st.stack[0].source_lki.is_some());
    s.st = load_json(&save_json(&s.st)).unwrap();
    s.pass_all();
    assert_eq!(s.st.player(A).life, 40);
    for p in [B, C] {
        assert_eq!(s.st.player(p).life, 36);
    }
}
