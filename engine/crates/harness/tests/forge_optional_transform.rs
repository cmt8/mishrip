//! D-908. CR 608.2c–d and 701.27g.
use card_model::{CardType, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, Response, layers::chars, mana::ManaType,
    player_view, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const MAP: &str = "Name:Test Cabin Map\nManaCost:2\nTypes:Artifact Equipment\n\
 T:Mode$ DamageDone | ValidSource$ Creature.EquippedBy | ValidTarget$ Player | CombatDamage$ True | Execute$ Turn | TriggerDescription$ Text.\n\
 SVar:Turn:DB$ SetState | Defined$ Self | Mode$ Transform | Optional$ True\n\
 A:AB$ SetState | Cost$ 0 | Defined$ Self | Mode$ Transform | SpellDescription$ Text.\n\
 AlternateMode:DoubleFaced\nOracle:Whenever equipped creature deals combat damage to a player, you may transform Test Cabin Map.\n\nALTERNATE\n\n\
 Name:Test Cabin Grove\nManaCost:no cost\nTypes:Land\n\
 A:AB$ Mana | Cost$ T | Produced$ Any | Amount$ 3 | SpellDescription$ Text.\nOracle:Text.";
const MIST: &str = "Name:Test Cabin Mist\nManaCost:2\nTypes:Enchantment\n\
 T:Mode$ Phase | Phase$ Upkeep | ValidPlayer$ You | TriggerZones$ Battlefield | Execute$ Look | TriggerDescription$ Text.\n\
 SVar:Look:DB$ Surveil | Amount$ 1 | SubAbility$ Turn\n\
 SVar:Turn:DB$ SetState | Defined$ Self | Mode$ Transform | Optional$ True | ConditionPresent$ Card.YouOwn | ConditionZone$ Graveyard | ConditionCompare$ GE3\n\
 AlternateMode:DoubleFaced\nOracle:At the beginning of your upkeep, surveil 1. Then if you have three or more cards in your graveyard, you may transform Test Cabin Mist.\n\nALTERNATE\n\n\
 Name:Test Cabin Lake\nManaCost:no cost\nTypes:Land\nA:AB$ Mana | Cost$ T | Produced$ U | Amount$ 1 | SpellDescription$ Text.\nOracle:Text.";
const PILOT: &str = "Name:Test Cabin Guide\nManaCost:2\nTypes:Creature Pilot\nPT:2/2\nOracle:";
const CUT: &str = "Name:Test Cabin Cut\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Artifact | SpellDescription$ Text.\nOracle:Text.";
fn setup() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[MAP, MIST, PILOT, CUT], &[]),
        908,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    sc
}
#[test]
fn check_the_graveyard_only_after_surveil_and_allow_a_decline() {
    for (mill, accept) in [(false, false), (true, false), (true, true)] {
        let mut sc = setup();
        sc.turn(B, Step::End);
        let mist = sc.card(A, Battlefield, "Test Cabin Mist");
        sc.cards(A, Graveyard, &["Forest"; 2]);
        sc.cards(B, Graveyard, &["Forest"; 4]);
        let mut s = Script::new(sc.build());
        s.pass_all().pass_all();
        assert_eq!(s.kind(), ChoiceKind::SurveilGraveyard);
        assert!(player_view(&s.st, B).decision.is_none());
        s.respond(Response::Pick(if mill { vec![0] } else { Vec::new() }));
        if mill {
            assert_eq!(s.kind(), ChoiceKind::MayAbility);
            s.pick("choose", |_, o| {
                *o == if accept {
                    OptionDesc::Accept
                } else {
                    OptionDesc::Decline
                }
            });
        }
        assert_eq!(s.kind(), ChoiceKind::Priority);
        assert_eq!(chars(&s.st, mist).is(CardType::Land), accept);
    }
}
#[test]
fn equipment_can_become_a_land_or_stay_attached_but_cannot_transform_twice() {
    for action in ["yes", "no", "gone", "earlier", "unequipped"] {
        let mut sc = setup();
        sc.turn(A, Step::BeginningOfCombat);
        let map = sc.card(A, Battlefield, "Test Cabin Map");
        let pilot = sc.card(A, Battlefield, "Test Cabin Guide");
        if action != "unequipped" {
            sc.attach(map, pilot);
        }
        sc.card(A, Hand, "Test Cabin Cut");
        let mut s = Script::new(sc.build());
        let text = rules_text(s.st.card_def(map)).join(" ").to_lowercase();
        assert!(text.contains("you may transform"), "{text}");
        s.pass_all()
            .pick("attack", |_, o| {
                *o == OptionDesc::Attack {
                    attacker: pilot,
                    defender: B,
                }
            })
            .pass_all()
            .pass_all();
        assert_eq!(s.st.player(B).life, 38);
        if action == "unequipped" {
            assert!(s.st.stack.is_empty());
            continue;
        }
        assert_eq!(s.st.stack.len(), 1);
        if action == "gone" {
            s.cast("Test Cabin Cut").target_object(map).pass_all();
        } else if action == "earlier" {
            s.activate("Test Cabin Map").pass_all();
        }
        s.pass_all();
        if action == "gone" || action == "earlier" {
            assert_eq!(s.kind(), ChoiceKind::Priority);
            if action == "earlier" {
                assert_eq!(s.st.object(map).face, 1);
            }
            continue;
        }
        assert_eq!(s.kind(), ChoiceKind::MayAbility);
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        let mark = s.events.len();
        for g in [&mut s, &mut saved] {
            g.pick("choose", |_, o| {
                *o == if action == "yes" {
                    OptionDesc::Accept
                } else {
                    OptionDesc::Decline
                }
            });
            if action == "yes" {
                assert_eq!(g.st.object(map).attached_to, None);
                assert!(chars(&g.st, map).is(CardType::Land));
                g.tap("Test Cabin Grove", ManaType::Green);
                assert!(g.st.object(map).tapped);
            } else {
                assert_eq!(g.st.object(map).attached_to, Some(pilot));
                assert!(chars(&g.st, map).is(CardType::Artifact));
            }
        }
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
        assert_eq!(&s.events[mark..], saved.events);
    }
}
#[test]
fn reject_unknown_choices_or_an_unrelated_subject() {
    for bad in [
        MIST.replace("Optional$ True", "Optional$ Never"),
        MIST.replace("Defined$ Self", "Defined$ Remembered"),
        MIST.replace("Defined$ Self", "ValidTgts$ Creature"),
        MIST.replace("Optional$ True", "Optional$ True | SubAbility$ End")
            .replace(
                "AlternateMode",
                "SVar:End:DB$ GainLife | LifeAmount$ 3\nAlternateMode",
            ),
        MIST.replace("Mode$ Transform", "Mode$ Flip"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
