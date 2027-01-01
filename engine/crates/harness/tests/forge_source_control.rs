//! D-712. See docs/rules-notes/d712-source-control.md.
use card_model::{EffectBoundary, describe::rules_text};
use engine_core::{
    ChoiceKind, Event, GameConfig, PlayerId, Response, layers::controller_of, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Tide Herald";
const BIND: &str = "Name:Test Tide Herald\nManaCost:0\nTypes:Creature Wizard\nPT:2/3\n\
T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ Take | TriggerDescription$ Text.\n\
SVar:Take:DB$ GainControl | ValidTgts$ Creature | LoseControl$ LeavesPlay,LoseControl\nOracle:When this creature enters, gain control of target creature for as long as you control this creature.";
const ACT: &str = "Name:Test Tide Singer\nManaCost:3\nTypes:Creature Wizard\nPT:1/1\n\
A:AB$ GainControl | Cost$ PayLife<1> | ValidTgts$ Creature | LoseControl$ LeavesPlay,LoseControl | SpellDescription$ Text.\nOracle:Pay 1 life: Gain control of target creature for as long as you control this creature.";
const BEAR: &str = "Name:Test Tide Bear\nManaCost:2\nTypes:Creature Bear\nPT:2/2\nOracle:";
const CLAIM: &str = "Name:Test Tide Claim\nManaCost:0\nTypes:Instant\nA:SP$ GainControl | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Gain control of target creature.";
const BORROW: &str = "Name:Test Tide Loan\nManaCost:0\nTypes:Instant\nA:SP$ GainControl | ValidTgts$ Creature | LoseControl$ EOT | SpellDescription$ Text.\nOracle:Gain control of target creature until end of turn.";
const KILL: &str = "Name:Test Tide Fall\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Destroy target creature.";
const PHASE: &str = "Name:Test Tide Mist\nManaCost:0\nTypes:Instant\nA:SP$ Phases | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Target creature phases out.";
fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[BIND, BEAR, ACT, CLAIM, BORROW, KILL, PHASE], &[]),
        712,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 6);
    }
    sc.card(A, Hand, NAME);
    sc
}
fn next_main(s: &mut Script, p: PlayerId) {
    for _ in 0..110 {
        if s.kind() == ChoiceKind::Priority
            && (s.st.turn.active, s.st.turn.step) == (p, Step::PrecombatMain)
        {
            return;
        }
        match s.kind() {
            ChoiceKind::Priority => s.pass(),
            ChoiceKind::DeclareAttackers | ChoiceKind::DeclareBlockers => {
                s.respond(Response::Pick(vec![]))
            }
            other => panic!("unexpected {other:?}"),
        };
    }
    panic!("did not reach next main");
}
#[test]
fn cr_611_2b_the_duration_must_start_on_resolution() {
    for reply in ["Test Tide Claim", "Test Tide Fall", "Test Tide Mist"] {
        let mut sc = scene();
        sc.card(B, Hand, reply);
        let bear = sc.card(B, Battlefield, "Test Tide Bear");
        let mut s = Script::new(sc.build());
        s.cast(NAME).pass_all().target_object(bear);
        let src = s.find(A, Battlefield, NAME).unwrap();
        let words = rules_text(s.st.card_def(src)).join(" ");
        assert!(
            words.contains("gain control of target creature for as long as you control"),
            "{words}"
        );
        s.pass()
            .cast(reply)
            .target_object(src)
            .pass_all()
            .pass_all();
        assert_eq!(controller_of(&s.st, bear), B);
        assert_eq!(
            s.count(|e| matches!(
                e,
                Event::EffectEndsAt {
                    until: EffectBoundary::WhileYouControlSource,
                    ..
                }
            )),
            0
        );
    }
}
#[test]
fn cr_611_2b_temporary_loss_of_the_source_ends_every_link_in_the_chain() {
    let mut sc = scene();
    let singer = sc.card(B, Battlefield, "Test Tide Singer");
    let bear = sc.card(B, Battlefield, "Test Tide Bear");
    sc.card(B, Hand, "Test Tide Loan");
    let mut s = Script::new(sc.build());
    s.cast(NAME).pass_all().target_object(singer).pass_all();
    let src = s.find(A, Battlefield, NAME).unwrap();
    s.activate("Test Tide Singer")
        .target_object(bear)
        .pass_all();
    for id in [singer, bear] {
        assert_eq!(controller_of(&s.st, id), A);
    }
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.pass()
            .cast("Test Tide Loan")
            .target_object(src)
            .pass_all();
        for id in [src, singer, bear] {
            assert_eq!(controller_of(&g.st, id), B);
            assert_eq!(g.st.object(id).last_controller, B);
        }
        next_main(g, B);
        assert_eq!(controller_of(&g.st, src), A);
        for id in [singer, bear] {
            assert_eq!(controller_of(&g.st, id), B);
        }
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
#[test]
fn cr_702_26f_phasing_only_the_source_ends_the_effect() {
    for source in [false, true] {
        let mut sc = scene();
        let bear = sc.card(B, Battlefield, "Test Tide Bear");
        sc.card(A, Hand, "Test Tide Mist");
        let mut s = Script::new(sc.build());
        s.cast(NAME).pass_all().target_object(bear).pass_all();
        let src = s.find(A, Battlefield, NAME).unwrap();
        let phase = if source { src } else { bear };
        s.cast("Test Tide Mist").target_object(phase).pass_all();
        assert_eq!(s.st.object(phase).zone, PhasedOut);
        if source {
            assert_eq!(controller_of(&s.st, bear), B);
        }
        next_main(&mut s, B);
        next_main(&mut s, A);
        assert_eq!(s.st.object(phase).zone, Battlefield);
        assert_eq!(controller_of(&s.st, bear), if source { B } else { A });
    }
}
#[test]
fn cr_613_1b_losing_the_source_retains_independent_effects() {
    for prior in [true, false] {
        let mut sc = scene();
        let bear = sc.card(B, Battlefield, "Test Tide Bear");
        sc.card(A, Hand, "Test Tide Fall");
        sc.card(A, Hand, "Test Tide Claim");
        let mut s = Script::new(sc.build());
        if prior {
            s.cast("Test Tide Claim").target_object(bear).pass_all();
        }
        s.cast(NAME).pass_all().target_object(bear).pass_all();
        assert_eq!(controller_of(&s.st, bear), A);
        s.cast("Test Tide Fall").target(NAME).pass_all();
        assert_eq!(controller_of(&s.st, bear), if prior { A } else { B });
    }
}
#[test]
fn reject_partial_durations_and_incompatible_riders() {
    for bad in [
        BIND.replace("LeavesPlay,LoseControl", "LoseControl"),
        BIND.replace("LeavesPlay,LoseControl", "LeavesPlay"),
        BIND.replace(
            "LeavesPlay,LoseControl",
            "LeavesPlay,LoseControl | AddKWs$ Haste",
        ),
        BIND.replace("ValidTgts$ Creature", "AllValid$ Creature"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

// D-662. The duration can cover a characteristic or a combat rule.
const TIDE_RULE: &str = "Name:Test Tide Warden\nManaCost:0\nTypes:Creature Wizard\nPT:2/2\n\
T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ Ward | TriggerDescription$ Text.\n\
SVar:Ward:DB$ Pump | ValidTgts$ Creature | KW$ HIDDEN CARDNAME can't block. | Duration$ AsLongAsControl\n\
Oracle:When this creature enters, target creature can't block for as long as you control this creature.";
const WATCH: &str = "Test Tide Warden";
fn tide_scene(rule: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::free_for_all(2),
        forge_test_catalog(&[rule, CLAIM, BORROW, BEAR, PHASE, KILL], &[]),
        662,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    sc.card(A, Hand, WATCH);
    sc
}
#[test]
fn a_block_restriction_ends_on_departure_phase_out_or_control_change() {
    use engine_core::OptionDesc;
    for reply in [
        None,
        Some("Test Tide Loan"),
        Some("Test Tide Mist"),
        Some("Test Tide Fall"),
    ] {
        let mut sc = tide_scene(TIDE_RULE);
        let attacker = sc.card(A, Battlefield, "Test Tide Bear");
        let subject = sc.card(B, Battlefield, "Test Tide Bear");
        let other = sc.card(B, Battlefield, "Test Tide Bear");
        if let Some(name) = reply {
            sc.card(B, Hand, name);
        }
        let mut s = Script::new(sc.build());
        s.cast(WATCH).pass_all().target_object(subject).pass_all();
        let src = s.find(A, Battlefield, WATCH).unwrap();
        let text = rules_text(s.st.card_def(src)).join(" ");
        assert!(
            text.contains("can't block for as long as you control"),
            "{text}"
        );
        assert!(
            s.st.lasting
                .iter()
                .any(|e| e.while_controlled && e.about == Some(subject))
        );
        s.st = load_json(&save_json(&s.st)).unwrap();
        if let Some(name) = reply {
            s.pass().cast(name).target_object(src).pass_all();
            assert!(!s.st.lasting.iter().any(|e| e.while_controlled));
        }
        s.pass_all().pass_all();
        s.pick("attack", |_, o| {
            *o == OptionDesc::Attack {
                attacker,
                defender: B,
            }
        })
        .pass_all();
        assert_eq!(s.kind(), ChoiceKind::DeclareBlockers);
        let offered = |id| {
            s.has(|_, o| {
                *o == OptionDesc::Block {
                    blocker: id,
                    attacker,
                }
            })
        };
        // The declaration visits each eligible blocker separately,
        // in battlefield order. Skip the restricted creature entirely.
        assert_eq!(offered(subject), reply.is_some());
        if reply.is_none() {
            assert!(offered(other));
        }
    }
}
#[test]
fn a_keyword_expires_permanently_and_a_rule_cannot_start_after_control_was_lost() {
    use engine_core::layers::chars;
    let grant = TIDE_RULE
        .replace("HIDDEN CARDNAME can't block.", "Indestructible")
        .replace("can't block", "gains indestructible");
    for (rule, early) in [(&*grant, false), (&*grant, true), (TIDE_RULE, true)] {
        let mut sc = tide_scene(rule);
        let bear = sc.card(A, Battlefield, "Test Tide Bear");
        sc.card(B, Hand, "Test Tide Loan");
        let mut s = Script::new(sc.build());
        s.cast(WATCH).pass_all().target_object(bear);
        let src = s.find(A, Battlefield, WATCH).unwrap();
        if !early {
            s.pass_all();
            assert!(chars(&s.st, bear).has(card_model::Keyword::Indestructible));
        }
        s.pass()
            .cast("Test Tide Loan")
            .target_object(src)
            .pass_all();
        if early {
            s.pass_all();
        }
        assert_eq!(controller_of(&s.st, src), B);
        next_main(&mut s, B);
        assert_eq!(controller_of(&s.st, src), A);
        assert!(!chars(&s.st, bear).has(card_model::Keyword::Indestructible));
        assert!(!s.st.lasting.iter().any(|e| e.while_controlled));
    }
    for bad in [
        grant.replace("AsLongAsControl", "UntilLoseControlOfHost"),
        grant.replace("ValidTgts$ Creature", "Defined$ Self"),
        grant.replace("Indestructible |", "Indestructible | Tap$ True |"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
