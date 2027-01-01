//! D-449. Invented scripts. See docs/rules-notes/d449-entrant-source.md.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId,
    testing::Scenario,
    turn::Step,
    zones::Zone::{Battlefield, Hand},
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const GULL: &str = "Name:Test Dock Gull\nManaCost:0\nTypes:Artifact Creature Bird\nPT:1/2\n\
 T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Artifact.YouCtrl | IsPresent$ Card.Self | TriggerZones$ Battlefield | Execute$ Grow | TriggerDescription$ Text.\n\
 SVar:Grow:DB$ PutCounter | CounterType$ P1P1 | SubAbility$ Run\n\
 SVar:Run:DB$ Effect | RememberObjects$ Self | ExileOnMoved$ Battlefield | StaticAbilities$ Freely\n\
 SVar:Freely:Mode$ CantBlockBy | ValidAttacker$ Card.IsRemembered | Description$ Text.\n\
 Oracle:Whenever an artifact you control enters, put a +1/+1 counter on this creature and it can't be blocked this turn.";
const CRANE: &str = "Name:Test Dock Crane\nManaCost:0\nTypes:Artifact\n\
 T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Artifact | IsPresent$ Card.Self | TriggerZones$ Battlefield | OptionalDecider$ You | Execute$ Ready | TriggerDescription$ Text.\n\
 SVar:Ready:DB$ Untap | Defined$ Self\nOracle:Whenever an artifact enters, you may untap this artifact.";
const BELL: &str = "Name:Test Dock Bell\nManaCost:0\nTypes:Artifact\nOracle:";
const FOX: &str = "Name:Test Dock Fox\nManaCost:0\nTypes:Creature Fox\nPT:1/2\nOracle:";
const REMOVE: &str = "Name:Test Dock Recall\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Battlefield | Destination$ Hand | ValidTgts$ Artifact | SpellDescription$ Text.\nOracle:Text.";
const TAKE: &str = "Name:Test Dock Trade\nManaCost:0\nTypes:Instant\nA:SP$ GainControl | ValidTgts$ Permanent | SpellDescription$ Text.\nOracle:Text.";

fn setup() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[GULL, CRANE, BELL, FOX, REMOVE, TAKE], &[]),
        449,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    sc.card(A, Hand, "Test Dock Bell");
    sc
}

#[test]
fn the_source_sees_its_own_arrival_and_still_receives_the_counter_after_control_changes() {
    let mut sc = setup();
    sc.card(A, Hand, "Test Dock Gull");
    sc.card(B, Hand, "Test Dock Trade");
    let mut s = Script::new(sc.build());
    s.cast("Test Dock Gull").pay().pass_all();
    let gull = s.find(A, Battlefield, "Test Dock Gull").unwrap();
    let text = rules_text(s.st.card_def(gull)).join(" ");
    assert!(
        text.contains("can't be blocked") && !text.contains(", if "),
        "{text}"
    );
    assert_eq!(s.st.stack.len(), 1);
    s.pass()
        .cast("Test Dock Trade")
        .target_object(gull)
        .pay()
        .pass_all()
        .pass_all();
    assert_eq!(engine_core::layers::controller_of(&s.st, gull), B);
    assert_eq!(s.st.object(gull).counters_of(CounterKind::PlusOne), 1);
    s.cast("Test Dock Bell").pay().pass_all();
    assert!(s.st.stack.is_empty());
}

#[test]
fn a_self_alternative_never_requires_the_other_type_or_produces_two_triggers() {
    for artifact in [true, false] {
        let mut gull = GULL.replace(
            "ValidCard$ Artifact.YouCtrl",
            "ValidCard$ Card.Self,Artifact.Other+YouCtrl",
        );
        if !artifact {
            gull = gull.replace("Types:Artifact Creature", "Types:Creature");
        }
        let mut sc = Scenario::new(
            GameConfig::commander(2),
            forge_test_catalog(&[&gull, BELL], &[]),
            449,
        );
        sc.turn(A, Step::PrecombatMain);
        sc.cards(A, Hand, &["Test Dock Gull", "Test Dock Bell"]);
        let mut s = Script::new(sc.build());
        for name in ["Test Dock Gull", "Test Dock Bell"] {
            s.cast(name).pay().pass_all();
            assert_eq!(s.st.stack.len(), 1);
            s.pass_all();
        }
        let id = s.find(A, Battlefield, "Test Dock Gull").unwrap();
        assert_eq!(s.st.object(id).counters_of(CounterKind::PlusOne), 2);
    }
}

#[test]
fn the_last_instruction_changes_which_blocks_are_legal() {
    for bell in [true, false] {
        let mut sc = setup();
        let gull = sc.card(A, Battlefield, "Test Dock Gull");
        sc.card(B, Battlefield, "Test Dock Fox");
        let mut s = Script::new(sc.build());
        if bell {
            s.cast("Test Dock Bell").pay().pass_all().pass_all();
        }
        s.pass_all()
            .pass_all()
            .pick(
                "attack",
                |_, o| matches!(o,OptionDesc::Attack{attacker,..} if *attacker==gull),
            )
            .pass_all();
        assert_eq!(
            s.has(|_, o| matches!(o,OptionDesc::Block{attacker,..} if *attacker==gull)),
            !bell
        );
    }
}

#[test]
fn an_optional_untap_is_a_resolution_choice_for_the_observers_controller() {
    for yes in [true, false] {
        let mut sc = setup();
        let crane = sc.card(B, Battlefield, "Test Dock Crane");
        sc.tapped(crane);
        let mut s = Script::new(sc.build());
        s.cast("Test Dock Bell").pay().pass_all().pass_all();
        assert_eq!((s.kind(), s.who()), (ChoiceKind::MayAbility, B));
        let mark = s.events.len();
        let mut restored = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut restored] {
            g.pick("untap", |_, o| {
                *o == if yes {
                    OptionDesc::Accept
                } else {
                    OptionDesc::Decline
                }
            });
            assert_eq!(g.st.object(crane).tapped, !yes);
        }
        assert_eq!(&s.events[mark..], restored.events);
        assert_eq!(s.st.state_hash(), restored.st.state_hash());
    }
}

#[test]
fn leaving_the_battlefield_does_not_transfer_the_counter_to_another_copy() {
    let mut sc = setup();
    let gull = sc.card(A, Battlefield, "Test Dock Gull");
    sc.card(A, Hand, "Test Dock Recall");
    let mut s = Script::new(sc.build());
    s.cast("Test Dock Bell").pay().pass_all();
    s.cast("Test Dock Recall")
        .target_object(gull)
        .pay()
        .pass_all()
        .pass_all();
    assert!(s.st.stack.is_empty());
    assert!(s.find(A, Hand, "Test Dock Gull").is_some());
    assert!(s.st.lasting.is_empty());
}

#[test]
fn only_a_redundant_battlefield_check_for_a_source_only_action_is_consumed() {
    for bad in [
        CRANE.replace("Card.Self", "Card.Self | PresentZone$ Graveyard"),
        CRANE.replace("Card.Self", "Card.Self | PresentCompare$ EQ0"),
        CRANE.replace("Card.Self", "Card.Self | CheckSVar$ X"),
        CRANE.replace(
            "enters, you may",
            "enters, if this artifact is on the battlefield, you may",
        ),
        CRANE.replace("Defined$ Self", "Defined$ TriggeredCard"),
        CRANE.replace("Untap | Defined$ Self", "GainLife | LifeAmount$ 1"),
        GULL.replace(
            "CantBlockBy | ValidAttacker$ Card.IsRemembered",
            "CantBlock | ValidCard$ Card.IsRemembered",
        ),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "compiled {bad}");
    }
}
