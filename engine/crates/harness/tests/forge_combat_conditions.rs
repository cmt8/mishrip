//! D-271. CR 508.1, 509.1. See docs/rules-notes/d271-combat-conditions.md.
use card_model::CounterKind;
use engine_core::testing::Scenario;
use engine_core::turn::Step;
use engine_core::zones::Zone;
use engine_core::{ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, player_view};
use harness::script::Script;
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const BEAR: &str = "Name:Test Dock Bear\nManaCost:2 G\nTypes:Creature Bear\nPT:3/3\nOracle:";
const STONE: &str = "Name:Test Dock Stone\nManaCost:1\nTypes:Artifact\nOracle:";
const SHIELD: &str = "Name:Test Dock Shield\nManaCost:1\nTypes:Legendary Planeswalker Ajani\nLoyalty:5\nA:AB$ GainLife | Cost$ AddCounter<1/LOYALTY> | Planeswalker$ True | LifeAmount$ 2 | SpellDescription$ Text.\nOracle:Text.";
const SPELL: &str = "Name:Test Dock Lift\nManaCost:0\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";
fn scout(text: &str) -> String {
    format!(
        "Name:Test Dock Scout\nManaCost:1 U\nTypes:Creature Scout\nPT:2/2\n{text}\nOracle:Text."
    )
}
fn scenario(card: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[BEAR, STONE, SHIELD, SPELL, card], &[]),
        271,
    );
    for p in [A, B, C] {
        sc.library(p, "Forest", 10);
    }
    sc.turn(A, Step::BeginningOfCombat);
    sc
}
fn attack(s: &mut Script, id: ObjectId) {
    s.pass_all();
    s.pick("attack", |_, o| {
        *o == OptionDesc::Attack {
            attacker: id,
            defender: B,
        }
    });
    s.pass_all();
}
fn may_block(s: &Script, id: ObjectId) -> bool {
    s.has(|_, o| matches!(o,OptionDesc::Block{blocker,..} if *blocker==id))
}

#[test]
fn a_single_presence_test_controls_both_halves() {
    let card = scout(
        "S:Mode$ CantAttack,CantBlock | ValidCard$ Card.Self | IsPresent$ Artifact.YouCtrl | PresentCompare$ EQ0",
    );
    for controller in [A, B] {
        for artifact in [A, B, C] {
            let mut sc = scenario(&card);
            let id = sc.card(controller, Zone::Battlefield, "Test Dock Scout");
            sc.card(artifact, Zone::Battlefield, "Test Dock Stone");
            if controller == A {
                let mut s = Script::new(sc.build());
                s.pass_all();
                assert_eq!(
                    s.kind() == ChoiceKind::DeclareAttackers,
                    controller == artifact
                );
            } else {
                let bear = sc.card(A, Zone::Battlefield, "Test Dock Bear");
                let mut s = Script::new(sc.build());
                attack(&mut s, bear);
                assert_eq!(may_block(&s, id), controller == artifact);
            }
        }
    }
}

#[test]
fn a_changing_source_test_uses_status_after_the_attackers_tap() {
    for vigilant in [false, true] {
        let rule = "S:Mode$ CantBlockBy | ValidAttacker$ Card.Self | IsPresent$ Card.Self+tapped";
        let card = scout(&format!(
            "{rule}{}",
            if vigilant { "\nK:Vigilance" } else { "" }
        ));
        let mut sc = scenario(&card);
        let id = sc.card(A, Zone::Battlefield, "Test Dock Scout");
        let bear = sc.card(B, Zone::Battlefield, "Test Dock Bear");
        let mut s = Script::new(sc.build());
        attack(&mut s, id);
        assert_eq!(s.st.object(id).tapped, !vigilant);
        assert_eq!(may_block(&s, bear), vigilant);
    }
}

#[test]
fn a_condition_can_change_after_attackers_and_before_blockers() {
    let card = scout(
        "S:Mode$ CantBlockBy | ValidAttacker$ Card.Self | CheckSVar$ X\nSVar:X:Count$ThisTurnCast_Instant.YouCtrl,Sorcery.YouCtrl",
    );
    for cast in [false, true] {
        let mut sc = scenario(&card);
        let id = sc.card(A, Zone::Battlefield, "Test Dock Scout");
        let bear = sc.card(B, Zone::Battlefield, "Test Dock Bear");
        sc.card(A, Zone::Hand, "Test Dock Lift");
        let mut s = Script::new(sc.build());
        s.pass_all();
        s.pick("attack", |_, o| {
            *o == OptionDesc::Attack {
                attacker: id,
                defender: B,
            }
        });
        if cast {
            s.cast("Test Dock Lift").pay().pass_all();
        }
        s.pass_all();
        assert_eq!(may_block(&s, bear), !cast);
    }
}

#[test]
fn defender_counts_do_not_include_other_players_or_unqualified_blockers() {
    let card = scout(
        "S:Mode$ CantBlockBy | ValidAttacker$ Card.Self | ValidBlocker$ Creature.powerGE3 | IsPresent$ Artifact.DefenderCtrl | PresentCompare$ GE2",
    );
    for count in [1, 2] {
        let mut sc = scenario(&card);
        let id = sc.card(A, Zone::Battlefield, "Test Dock Scout");
        let b = sc.card(B, Zone::Battlefield, "Test Dock Bear");
        let pw = sc.card(B, Zone::Battlefield, "Test Dock Shield");
        sc.counters(pw, CounterKind::LOYALTY, 5);
        sc.cards(C, Zone::Battlefield, &["Test Dock Stone"; 2]);
        sc.cards(B, Zone::Battlefield, &vec!["Test Dock Stone"; count]);
        let small = sc.card(B, Zone::Battlefield, "Test Dock Scout");
        let mut s = Script::new(sc.build());
        s.pass_all();
        s.pick("attack planeswalker", |_, o| {
            *o == OptionDesc::AttackPlaneswalker {
                attacker: id,
                planeswalker: pw,
            }
        });
        s.pass_all();
        let s = Script::new(load_json(&save_json(&s.st)).unwrap());
        let v = player_view(&s.st, B);
        assert_eq!(may_block(&s, b), count == 1);
        assert!(
            v.declaration
                .iter()
                .any(|q| q.creature == small && !q.options.is_empty())
        );
    }
}

#[test]
fn compare_blockers_to_the_active_player_only() {
    let card = scout(
        "S:Mode$ CantBlock | ValidCard$ Card.Self | Condition$ NotPlayerTurn | CheckSVar$ CountA | SVarCompare$ GECountB\nSVar:CountA:Count$Valid Creature.ActivePlayerCtrl\nSVar:CountB:Count$Valid Creature.YouCtrl",
    );
    for extra in [false, true] {
        let mut sc = scenario(&card);
        let id = sc.card(A, Zone::Battlefield, "Test Dock Bear");
        let b = sc.card(B, Zone::Battlefield, "Test Dock Scout");
        if extra {
            sc.card(B, Zone::Battlefield, "Test Dock Bear");
        }
        sc.cards(C, Zone::Battlefield, &["Test Dock Bear"; 3]);
        let mut s = Script::new(sc.build());
        attack(&mut s, id);
        assert_eq!(may_block(&s, b), extra);
    }
}

#[test]
fn monarchy_applies_only_to_the_named_player() {
    let card = scout(
        "S:Mode$ CantAttack | ValidCard$ Creature.powerLE3 | Target$ You | Condition$ Monarch",
    );
    for monarch in [None, Some(B), Some(C)] {
        let mut sc = scenario(&card);
        let id = sc.card(A, Zone::Battlefield, "Test Dock Bear");
        sc.card(B, Zone::Battlefield, "Test Dock Scout");
        sc.st.monarch = monarch;
        let mut s = Script::new(sc.build());
        s.pass_all();
        assert_eq!(
            s.options().contains(&OptionDesc::Attack {
                attacker: id,
                defender: B
            }),
            monarch != Some(B)
        );
        assert!(s.options().contains(&OptionDesc::Attack {
            attacker: id,
            defender: C
        }));
    }
}

#[test]
fn threshold_secondary_still_checks_the_actual_graveyard() {
    let card =
        scout("S:Mode$ CantBlock | ValidCard$ Card.Self | Secondary$ True | Condition$ Threshold");
    for count in [6, 7] {
        let mut sc = scenario(&card);
        let id = sc.card(A, Zone::Battlefield, "Test Dock Bear");
        let blocker = sc.card(B, Zone::Battlefield, "Test Dock Scout");
        sc.cards(B, Zone::Graveyard, &vec!["Forest"; count]);
        let mut s = Script::new(sc.build());
        attack(&mut s, id);
        assert_eq!(may_block(&s, blocker), count < 7);
    }
}

#[test]
fn never_drop_extra_conditions_or_other_bindings() {
    for text in [
        "CantAttack | ValidCard$ Card.Self | Secondary$ Maybe",
        "CantAttack | ValidCard$ Card.Self | Condition$ Unknown",
        "CantAttack | ValidCard$ Card.Self | IsPresent$ Artifact.YouCtrl | Condition$ Monarch",
        "CantBlock | ValidCard$ Card.Self | IsPresent$ Artifact.YouCtrl | PresentCompare$ LTX",
        "CantBlockBy | ValidAttacker$ Card.Self | IsPresent$ Artifact.DefenderCtrl | PresentZone$ Exile",
        "CantBlockBy | ValidAttacker$ Card.Self | IsPresent$ Artifact.DefenderCtrl | CheckSVar$ Unknown",
        "CantBlockBy | ValidAttacker$ Card.Self | IsPresent$ Creature.DefenderCtrl+OppCtrl",
        "CantBlockBy | ValidAttacker$ Card.Self | IsPresent$ Artifact.DefenderCtrl | Unknown$ True",
    ] {
        assert!(
            !forge_test_blockers(&scout(&format!("S:Mode$ {text}"))).is_empty(),
            "{text}"
        );
    }
}

#[test]
fn the_largest_opposing_graveyard_is_not_the_total() {
    let card=scout("S:Mode$ CantAttack,CantBlock | ValidCard$ Card.Self | CheckSVar$ X | SVarCompare$ LT3\nSVar:X:PlayerCountOpponents$HighestCardsInGraveyard").replace("Oracle:Text.","Oracle:This creature can't attack or block unless an opponent has three or more cards in their graveyard.");
    for count in [2, 3] {
        let mut sc = scenario(&card);
        sc.card(A, Zone::Battlefield, "Test Dock Scout");
        sc.cards(A, Zone::Graveyard, &["Forest"; 4]);
        sc.cards(B, Zone::Graveyard, &["Forest"; 2]);
        sc.cards(C, Zone::Graveyard, &vec!["Forest"; count]);
        let mut s = Script::new(sc.build());
        s.pass_all();
        assert_eq!(s.kind() == ChoiceKind::DeclareAttackers, count == 3);
    }
}

#[test]
fn both_directions_of_a_hand_limit_keep_the_printed_threshold() {
    for (check, fewer) in [
        (
            "CheckSVar$ X | SVarCompare$ GE2\nSVar:X:Count$ValidHand Card.YouOwn",
            true,
        ),
        (
            "IsPresent$ Card.YouOwn | PresentZone$ Hand | PresentCompare$ LE1",
            false,
        ),
    ] {
        let bound = if fewer {
            "one or fewer cards"
        } else {
            "two or more cards"
        };
        let card = scout(&format!(
            "S:Mode$ CantAttack | ValidCard$ Card.Self | {check}"
        ))
        .replace(
            "Oracle:Text.",
            &format!("Oracle:This creature can't attack unless you have {bound} in hand."),
        );
        for count in [1, 2] {
            let mut sc = scenario(&card);
            sc.card(A, Zone::Battlefield, "Test Dock Scout");
            sc.cards(A, Zone::Hand, &vec!["Island"; count]);
            sc.cards(B, Zone::Hand, &["Island"; 4]);
            let mut s = Script::new(sc.build());
            s.pass_all();
            assert_eq!(
                s.kind() == ChoiceKind::DeclareAttackers,
                (count == 1) == fewer
            );
            let v = player_view(&s.st, B);
            assert!(v.revealed.is_empty());
            assert!(v.players[0].hand.is_none());
        }
    }
}

#[test]
fn the_source_cannot_count_itself_for_another_creature() {
    let card=scout("S:Mode$ CantAttack | ValidCard$ Card.Self | IsPresent$ Creature.YouCtrl+Other+powerGE2 | PresentCompare$ EQ0")
        .replace("Oracle:Text.","Oracle:This creature can't attack unless you control another creature with power 2 or greater.");
    for extra in [false, true] {
        let mut sc = scenario(&card);
        let id = sc.card(A, Zone::Battlefield, "Test Dock Scout");
        if extra {
            sc.card(A, Zone::Battlefield, "Test Dock Bear");
        }
        sc.card(B, Zone::Battlefield, "Test Dock Bear");
        let mut s = Script::new(sc.build());
        s.pass_all();
        assert_eq!(
            s.has(|_, o| matches!(o,OptionDesc::Attack{attacker,..} if *attacker==id)),
            extra
        );
    }
}
