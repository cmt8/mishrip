//! D-1600. CR 509.3, 603.2c, 701.14. See docs/rules-notes/d1600-grouped-fights.md.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, Primitive, Response, layers::chars,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const RING: &str = "Name:Test Duel Ring\nManaCost:2\nTypes:Enchantment\n\
T:Mode$ FightOnce | ValidCard$ Creature.YouCtrl | TriggerZones$ Battlefield | Execute$ Benefit | TriggerDescription$ Text.\n\
T:Mode$ AttackerBlockedOnce | ValidCard$ Creature.YouCtrl | TriggerZones$ Battlefield | Execute$ Benefit | Secondary$ True | TriggerDescription$ Text.\n\
SVar:Benefit:DB$ Draw\n\
T:Mode$ Phase | Phase$ BeginCombat | ValidPlayer$ You | Execute$ Press | TriggerZones$ Battlefield | TriggerDescription$ Text.\n\
SVar:Press:AB$ Pump | Cost$ 1 GU | ValidTgts$ Creature | NumAtt$ Double | KW$ HIDDEN CARDNAME must be blocked if able.\n\
Oracle:At the beginning of combat, you may pay {1}{G/U}. If you do, double target creature's power until end of turn. That creature must be blocked this combat if able.";
const DUEL: &str = "Name:Test Ring Clash\nManaCost:0\nTypes:Instant\nA:SP$ Fight | ValidTgts$ Creature | TargetMin$ 2 | TargetMax$ 2 | SpellDescription$ Text.\nOracle:Text.";
const FOG: &str = "Name:Test Ring Mist\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const MOUSE: &str = "Name:Test Duel Mouse\nManaCost:1\nTypes:Creature Mouse\nPT:0/4\nOracle:";
const CAT: &str = "Name:Test Duel Cat\nManaCost:1\nTypes:Creature Cat\nPT:1/4\nOracle:";
const GROUP: &str = "Name:Test Ring Trial\nManaCost:0\nTypes:Sorcery\n\
A:SP$ RepeatEach | RepeatCards$ Creature.OppCtrl | ChooseOrder$ True | UseImprinted$ True | RepeatSubAbility$ Create | ChangeZoneTable$ True | SpellDescription$ Text.\n\
SVar:Create:DB$ Token | TokenScript$ test_guard | TokenOwner$ You | RememberTokens$ True | SubAbility$ Battle\n\
SVar:Battle:DB$ Fight | Defined$ Imprinted & Remembered | SubAbility$ Cleanup\n\
SVar:Cleanup:DB$ Cleanup | ClearRemembered$ True\nOracle:Text.";
const GUARD: &str =
    "Name:Test Duel Guard\nManaCost:no cost\nTypes:Creature Soldier\nPT:1/2\nOracle:";
fn scene(step: Step) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(
            &[RING, DUEL, FOG, MOUSE, CAT, GROUP],
            &[("test_guard", GUARD)],
        ),
        1600,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 10);
    }
    sc.turn(A, step);
    sc.card(A, Battlefield, "Test Duel Ring");
    sc
}
#[test]
fn a_fight_needs_both_creatures_and_no_damage() {
    for (owner, remove) in [(A, false), (A, true), (B, false)] {
        let mut sc = scene(Step::PrecombatMain);
        let pair = sc.cards(owner, Battlefield, &["Test Duel Mouse"; 2]);
        sc.cards(A, Hand, &["Test Ring Clash", "Test Ring Mist"]);
        let mut s = Script::new(sc.build());
        s.cast("Test Ring Clash")
            .target_object(pair[0])
            .target_object(pair[1]);
        if remove {
            s.cast("Test Ring Mist").target_object(pair[0]).pass_all();
        }
        s.pass_all();
        assert_eq!(s.count(|e| matches!(e, Event::DamageDealt { .. })), 0);
        assert_eq!(s.st.stack.len(), usize::from(owner == A && !remove));
    }
}
#[test]
fn all_simultaneous_fights_are_one_occurrence() {
    let mut sc = scene(Step::PrecombatMain);
    sc.cards(B, Battlefield, &["Test Duel Mouse"; 2]);
    sc.card(A, Hand, "Test Ring Trial");
    let mut s = Script::new(sc.build());
    s.cast("Test Ring Trial").pass_all();
    assert!(matches!(s.kind(), ChoiceKind::ChooseFighter { .. }));
    s.respond(Response::Pick(vec![0]));
    assert_eq!(s.count(|e| matches!(e, Event::DamageDealt { .. })), 2);
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all();
    assert!(s.find(A, Hand, "Forest").is_some());
}
#[test]
fn two_attackers_becoming_blocked_together_trigger_once() {
    let mut sc = scene(Step::BeginningOfCombat);
    sc.card(B, Battlefield, "Test Duel Ring");
    let attackers = sc.cards(A, Battlefield, &["Test Duel Cat"; 2]);
    let defenders = sc.cards(B, Battlefield, &["Test Duel Mouse"; 2]);
    let mut s = Script::new(sc.build());
    let ring = s.find(A, Battlefield, "Test Duel Ring").unwrap();
    let text = rules_text(s.st.card_def(ring)).join(" ");
    assert!(
        text.contains("one or more creatures you control fight or become blocked"),
        "{text}"
    );
    assert!(text.contains("this combat"), "{text}");
    s.pass_all();
    for &attacker in &attackers {
        s.pick("attack", |_, o| {
            *o == OptionDesc::Attack {
                attacker,
                defender: B,
            }
        });
    }
    s.pass_all();
    for (attacker, blocker) in attackers.into_iter().zip(defenders) {
        s.pick("block", |_, o| {
            *o == OptionDesc::Block { blocker, attacker }
        });
    }
    assert_eq!(s.st.stack.len(), 1);
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.pass_all();
        assert!(g.find(A, Hand, "Forest").is_some());
        assert!(g.find(B, Hand, "Forest").is_none());
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
#[test]
fn optional_payment_and_the_two_durations() {
    for pay in [true, false] {
        let mut sc = scene(Step::PrecombatMain);
        let attacker = sc.card(A, Battlefield, "Test Duel Cat");
        sc.card(B, Battlefield, "Test Duel Mouse");
        sc.cards(A, Battlefield, &["Island", "Island"]);
        let mut s = Script::new(sc.build());
        s.pass_all().target_object(attacker).pass_all();
        assert_eq!(s.kind(), ChoiceKind::PayUnlessCost);
        s.pick("payment", |_, o| {
            *o == if pay {
                OptionDesc::Accept
            } else {
                OptionDesc::Decline
            }
        })
        .pay();
        assert_eq!(chars(&s.st, attacker).power, Some(if pay { 2 } else { 1 }));
        s.pass_all()
            .pick("attack", |_, o| {
                *o == OptionDesc::Attack {
                    attacker,
                    defender: B,
                }
            })
            .pass_all();
        assert_eq!(s.kind(), ChoiceKind::DeclareBlockers);
        assert_eq!(
            matches!(s.decision().prim, Primitive::PickN { min: 0, .. }),
            !pay
        );
        if !pay {
            s.respond(Response::Pick(vec![]));
            assert!(s.st.stack.is_empty());
            continue;
        }
        s.respond(Response::Pick(vec![0]));
        for _ in 0..18 {
            if s.st.turn.step == Step::PostcombatMain {
                break;
            }
            s.pass_all();
        }
        assert_eq!(s.st.turn.step, Step::PostcombatMain);
        assert!(s.st.lasting.is_empty());
        assert_eq!(chars(&s.st, attacker).power, Some(2));
    }
}
#[test]
fn unsupported_selectors_and_single_fighters_stay_blocked() {
    for invalid in [
        RING.replace("Creature.YouCtrl", "Creature.OppCtrl"),
        RING.replace("FightOnce", "Fight"),
        RING.replace(
            "AttackerBlockedOnce",
            "AttackerBlockedOnce | ValidBlocker$ Creature.Black",
        ),
    ] {
        assert!(!forge_test_blockers(&invalid).is_empty(), "{invalid}");
    }
}
