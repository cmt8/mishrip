//! D-667. See docs/rules-notes/d667-additional-blocks.md.
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, Primitive, Response,
    declaration::Refusal,
    player_view,
    testing::Scenario,
    turn::Step,
    zones::Zone::{Battlefield, Graveyard, Hand},
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const HIGH: &str = "Name:Test Tower\nManaCost:1\nTypes:Enchantment\n\
 S:Mode$ Continuous | Affected$ Creature.YouCtrl | CanBlockAmount$ 1 | Description$ Text.\nOracle:Text.";
const BLOCKER: &str = "Name:Test Wide Guard\nManaCost:2\nTypes:Creature Soldier\nPT:4/6\nOracle:";
const FOX: &str = "Name:Test Trail Fox\nManaCost:2\nTypes:Creature Fox\nPT:1/3\nOracle:";
const LURE: &str = "Name:Test Bait\nManaCost:2\nTypes:Creature Beast\nPT:1/3\nK:All creatures able to block CARDNAME do so.\nOracle:Text.";
const MENACE: &str =
    "Name:Test Dread Fox\nManaCost:2\nTypes:Creature Fox\nPT:1/3\nK:Menace\nOracle:Menace";
const TOLL: &str = "Name:Test Toll\nManaCost:2\nTypes:Creature Scout\nPT:1/3\nS:Mode$ CantBlockUnless | IsPresent$ Card.Self+attacking | ValidCard$ Creature | Cost$ 1 | Description$ Text.\nOracle:Text.";
const LIMIT: &str = "Name:Test Narrow Way\nManaCost:2\nTypes:Artifact\nS:Mode$ BlockRestrict | MaxBlockers$ 1 | Description$ Text.\nOracle:Text.";
const KILL: &str = "Name:Test End\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Permanent | SpellDescription$ Text.\nOracle:Text.";

fn setup(rule: &str, guard: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(
            &[
                rule, guard, FOX, LURE, MENACE, TOLL, LIMIT, KILL, CHARGE, STING,
            ],
            &[],
        ),
        667,
    );
    for p in [A, B, C] {
        sc.library(p, "Forest", 9);
    }
    sc.turn(A, Step::BeginningOfCombat);
    sc.card(B, Battlefield, "Test Tower");
    sc
}
fn attack(sc: Scenario, attackers: &[ObjectId]) -> Script {
    let mut s = Script::new(sc.build());
    s.pass_all();
    for &attacker in attackers {
        s.pick("attack", |_, o| {
            *o == OptionDesc::Attack {
                attacker,
                defender: B,
            }
        });
    }
    s.pass_all();
    s
}
fn block(s: &mut Script, blocker: ObjectId, attacker: ObjectId) {
    s.pick("block", |_, o| {
        *o == OptionDesc::Block { blocker, attacker }
    });
}
fn optional(s: &Script) -> bool {
    assert_eq!(s.kind(), ChoiceKind::DeclareBlockers);
    matches!(s.decision().prim, Primitive::PickN { min: 0, .. })
}

#[test]
fn split_once_in_attack_order_and_preserve_pending_blocks_through_save() {
    let mut sc = setup(HIGH, BLOCKER);
    let attackers = sc.cards(A, Battlefield, &["Test Trail Fox"; 2]);
    let b = sc.card(B, Battlefield, "Test Wide Guard");
    let mut s = attack(sc, &attackers);
    assert!(optional(&s));
    let r = player_view(&s.st, B).declaration_rules.unwrap().rules;
    assert_eq!(r.creatures.len(), 2);
    assert!(matches!(
        r.judge(&[Some(0), Some(0)]),
        Err(Refusal::NotAChoice { .. })
    ));
    assert_eq!(r.judge(&[Some(1), Some(0)]), Ok(()));
    block(&mut s, b, attackers[1]);
    assert_eq!(
        s.options(),
        &[OptionDesc::Block {
            blocker: b,
            attacker: attackers[0]
        }]
    );
    let view = player_view(&s.st, B);
    assert_eq!(view.declaration_rules.unwrap().answered, [Some(1)]);
    let mut s = Script::new(load_json(&save_json(&s.st)).unwrap());
    block(&mut s, b, attackers[0]);
    assert_eq!(s.count(|e| matches!(e, Event::BlockerDeclared { .. })), 2);
    assert_eq!(
        s.st.combat
            .as_ref()
            .unwrap()
            .attackers
            .iter()
            .filter(|a| a.blockers == [b])
            .count(),
        2
    );
    s.pass_all();
    assert_eq!(s.who(), B);
    assert_eq!(s.kind(), ChoiceKind::AssignCombatDamage);
    assert_eq!(
        s.decision().prim,
        Primitive::Allocate {
            total: 4,
            per_min: vec![0; 2],
            per_max: vec![4; 2]
        }
    );
    assert_eq!(
        s.options(),
        attackers
            .iter()
            .map(|&object| OptionDesc::DamageRecipient { object })
            .collect::<Vec<_>>()
    );
    let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
    let start = s.events.len();
    for game in [&mut s, &mut replay] {
        game.respond(Response::Allocate(vec![3, 1]));
    }
    assert_eq!(&s.events[start..], replay.events.as_slice());
    assert_eq!(s.st.state_hash(), replay.st.state_hash());
    assert_eq!(s.st.object(b).damage_marked, 2);
    assert_eq!(s.st.object(attackers[1]).damage_marked, 1);
    assert!(s.find(A, Graveyard, "Test Trail Fox").is_some());
    assert_eq!(s.st.player(B).life, 40);
}

#[test]
fn a_single_creature_cannot_pay_for_menace_twice() {
    for n in [1, 2] {
        let mut sc = setup(HIGH, BLOCKER);
        let attackers = sc.cards(A, Battlefield, &["Test Dread Fox"; 2]);
        let blockers = sc.cards(B, Battlefield, &vec!["Test Wide Guard"; n]);
        let mut s = attack(sc, &attackers);
        if n == 1 {
            assert_ne!(s.kind(), ChoiceKind::DeclareBlockers);
            continue;
        }
        for &b in &blockers {
            for &a in &attackers {
                assert_eq!(optional(&s), b == blockers[0]);
                block(&mut s, b, a);
            }
        }
        assert_eq!(s.count(|e| matches!(e, Event::BlockerDeclared { .. })), 4);
    }
}
#[test]
fn multiple_lures_force_distinct_blocks_but_only_one_creature_counts_against_a_limit() {
    let mut sc = setup(HIGH, BLOCKER);
    sc.card(C, Battlefield, "Test Narrow Way");
    let attackers = sc.cards(
        A,
        Battlefield,
        &["Test Bait", "Test Bait", "Test Trail Fox"],
    );
    let blockers = sc.cards(B, Battlefield, &["Test Wide Guard"; 2]);
    let mut s = attack(sc, &attackers);
    let r = player_view(&s.st, B).declaration_rules.unwrap().rules;
    assert_eq!(r.best(&[]), Some(2));
    assert_eq!(r.judge(&[Some(0), Some(1), None, None]), Ok(()));
    assert!(matches!(
        r.judge(&[Some(0), None, Some(1), None]),
        Err(Refusal::TooMany { actual: 2, .. })
    ));
    assert!(optional(&s));
    assert_eq!(s.options().len(), 2);
    block(&mut s, blockers[0], attackers[1]);
    assert!(!optional(&s));
    block(&mut s, blockers[0], attackers[0]);
    assert_ne!(s.kind(), ChoiceKind::DeclareBlockers);
}

#[test]
fn optional_tax_counts_the_guard_once_even_when_two_attacks_are_blocked() {
    let mut sc = setup(HIGH, BLOCKER);
    let attackers = sc.cards(A, Battlefield, &["Test Toll", "Test Bait"]);
    let b = sc.card(B, Battlefield, "Test Wide Guard");
    sc.card(B, Battlefield, "Test Wide Guard");
    sc.card(B, Battlefield, "Forest");
    let mut s = attack(sc, &attackers);
    let r = player_view(&s.st, B).declaration_rules.unwrap().rules;
    assert_eq!(r.best(&[]), Some(0));
    let x = r.creatures[0].choices[0].option.clone();
    assert_eq!(
        harness::text::planned_price(&player_view(&s.st, B), &[(b, x)].into()),
        Some("{1}".into())
    );
    assert_eq!(r.judge(&[Some(0), Some(1), None, None]), Ok(()));
    assert!(matches!(
        r.judge(&[Some(0), None, Some(1), None]),
        Err(Refusal::CantPay { cost: 2, budget: 1 })
    ));
    for a in attackers {
        assert!(optional(&s));
        block(&mut s, b, a);
    }
    assert_eq!(
        s.count(|e| matches!(
            e,
            Event::BlockCost {
                player: B,
                total: 1
            }
        )),
        1
    );
    s.pay();
    assert_eq!(s.count(|e| matches!(e, Event::BlockerDeclared { .. })), 2);
}
#[test]
fn cumulative_and_unlimited_permissions_can_stop_early() {
    for (rule, towers, slots) in [
        (HIGH.into(), 2, 3),
        (HIGH.replace("CanBlockAmount$ 1", "CanBlockAny$ True"), 1, 4),
    ] {
        let mut sc = setup(&rule, BLOCKER);
        for _ in 1..towers {
            sc.card(B, Battlefield, "Test Tower");
        }
        let attackers = sc.cards(A, Battlefield, &["Test Trail Fox"; 4]);
        let b = sc.card(B, Battlefield, "Test Wide Guard");
        let mut s = attack(sc, &attackers);
        assert_eq!(
            player_view(&s.st, B)
                .declaration_rules
                .unwrap()
                .rules
                .creatures
                .len(),
            slots
        );
        block(&mut s, b, attackers[0]);
        s.respond(Response::Pick(vec![]));
        assert_ne!(s.kind(), ChoiceKind::DeclareBlockers);
        s.pass_all();
        assert_eq!(s.st.player(B).life, 37);
    }
}
#[test]
fn the_second_strike_and_a_removed_attacker_use_only_remaining_pairs() {
    for strike in [false, true] {
        let mut sc = setup(
            HIGH,
            &if strike {
                BLOCKER.replace("Oracle:", "K:Double Strike\nOracle:Double strike")
            } else {
                BLOCKER.into()
            },
        );
        let attackers = sc.cards(A, Battlefield, &["Test Trail Fox"; 2]);
        let b = sc.card(B, Battlefield, "Test Wide Guard");
        sc.card(A, Hand, "Test End");
        let mut s = attack(sc, &attackers);
        for &a in &attackers {
            block(&mut s, b, a);
        }
        if strike {
            s.pass_all().respond(Response::Allocate(vec![4, 0]));
        } else {
            s.cast("Test End").target_object(attackers[0]).pass_all();
        }
        s.pass_all();
        assert_eq!(
            s.count(
                |e| matches!(e,Event::DamageDealt{source,amount:4,combat:true,..}if *source==b)
            ),
            if strike { 2 } else { 1 }
        );
        assert_eq!(s.st.object(b).damage_marked, 1);
    }
}
#[test]
fn unsupported_amounts_stay_blocked() {
    for change in [
        "CanBlockAmount$ 0",
        "CanBlockAmount$ X",
        "CanBlockAny$ False",
        "CanBlockAmount$ 1 | CanBlockAny$ True",
    ] {
        assert!(
            !forge_test_blockers(&HIGH.replace("CanBlockAmount$ 1", change)).is_empty(),
            "{change}"
        );
    }
}

const CHARGE: &str =
    "Name:Test Rush\nManaCost:3\nTypes:Creature Beast\nPT:3/3\nK:Trample\nOracle:Trample";
const STING: &str =
    "Name:Test Quill\nManaCost:1\nTypes:Creature Fox\nPT:1/2\nK:Deathtouch\nOracle:Deathtouch";
#[test]
fn trample_counts_another_attackers_lethal_assignment_in_either_order() {
    for (companion, max) in [("Test Trail Fox", 2), ("Test Quill", 3)] {
        for first in [true, false] {
            let mut sc = setup(HIGH, &BLOCKER.replace("4/6", "0/2"));
            let names = if first {
                ["Test Rush", companion]
            } else {
                [companion, "Test Rush"]
            };
            let attackers = sc.cards(A, Battlefield, &names);
            let b = sc.card(B, Battlefield, "Test Wide Guard");
            let mut s = attack(sc, &attackers);
            for a in attackers {
                block(&mut s, b, a);
            }
            s.pass_all();
            assert_eq!(s.who(), A);
            assert_eq!(s.decision().prim, Primitive::PickNumber { min: 0, max });
            s.respond(Response::Number(max));
            assert_eq!(s.st.player(B).life, 40 - max as i32);
            assert!(s.find(B, Graveyard, "Test Wide Guard").is_some());
        }
    }
}
#[test]
fn either_trampler_can_supply_the_lethal_share_and_each_deals_damage_once() {
    for prepaid in 0..=2 {
        for spill in 0..=(1 + prepaid) {
            for later in 0..=(3 - prepaid) {
                let mut sc = setup(HIGH, &BLOCKER.replace("4/6", "0/2"));
                let attackers = sc.cards(A, Battlefield, &["Test Rush"; 2]);
                let b = sc.card(B, Battlefield, "Test Wide Guard");
                let mut s = attack(sc, &attackers);
                for &a in &attackers {
                    block(&mut s, b, a);
                }
                s.pass_all();
                assert_eq!(
                    s.kind(),
                    ChoiceKind::AssignSharedDamage {
                        attacker: attackers[1],
                        blocker: b
                    }
                );
                let mut s = Script::new(load_json(&save_json(&s.st)).unwrap());
                s.respond(Response::Number(prepaid));
                assert_eq!(
                    s.decision().prim,
                    Primitive::PickNumber {
                        min: 0,
                        max: 1 + prepaid
                    }
                );
                s.respond(Response::Number(spill));
                assert_eq!(
                    s.decision().prim,
                    Primitive::PickNumber {
                        min: 0,
                        max: 3 - prepaid
                    }
                );
                s.respond(Response::Number(later));
                assert_eq!(s.st.player(B).life, 40 - (spill + later) as i32);
                for (i, amount) in [3 - spill, 3 - later].into_iter().enumerate() {
                    let hits: Vec<_> = s
                        .events
                        .iter()
                        .filter_map(|e| match e {
                            Event::DamageDealt {
                                source,
                                target: engine_core::events::DamageTarget::Object(t),
                                amount,
                                ..
                            } if *source == attackers[i] && *t == b => Some(*amount),
                            _ => None,
                        })
                        .collect();
                    assert_eq!(hits, if amount == 0 { vec![] } else { vec![amount] });
                }
            }
        }
    }
}

// D-670. Temporary permissions belong to the affected object, not
// every blocker that its controller declares.
const SHIFT:&str="Name:Test Extra Shift
ManaCost:0
Types:Instant
A:SP$ Pump | ValidTgts$ Creature | CanBlockAny$ True | NumAtt$ +1 | NumDef$ +2 | SpellDescription$ Text.
Oracle:Text.";
const OUTPOST: &str = "Name:Test Outpost
ManaCost:2
Types:Creature Soldier
PT:1/5
A:AB$ Pump | Defined$ Self | Cost$ 0 | CanBlockAmount$ 1 | SpellDescription$ Text.
Oracle:Text.";
#[test]
fn cr_509_1a_resolving_grants_stack_only_for_that_blocker() {
    use card_model::describe::rules_text;
    for unlimited in [false, true] {
        let mut sc = Scenario::new(
            GameConfig::commander(2),
            forge_test_catalog(&[FOX, SHIFT, OUTPOST, BLOCKER], &[]),
            670,
        );
        sc.turn(A, Step::BeginningOfCombat);
        for p in [A, B] {
            sc.library(p, "Forest", 5);
        }
        let foxes = sc.cards(A, Battlefield, &["Test Trail Fox"; 4]);
        let b = sc.card(B, Battlefield, "Test Outpost");
        let ally = sc.card(B, Battlefield, "Test Wide Guard");
        let spell = sc.card(A, Hand, "Test Extra Shift");
        let mut s = Script::new(sc.build());
        if unlimited {
            let text = rules_text(s.st.card_def(spell)).join(" ");
            assert!(
                text.contains("any number of creatures") && text.contains("this turn"),
                "{text}"
            );
            s.cast("Test Extra Shift").target_object(b).pay().pass_all();
            assert_eq!(engine_core::layers::chars(&s.st, b).toughness, Some(7));
        } else {
            let text = rules_text(s.st.card_def(b)).join(" ");
            assert!(
                text.contains("additional creature") && text.contains("this turn"),
                "{text}"
            );
            for _ in 0..2 {
                s.pass().activate("Test Outpost").pay().pass_all();
            }
        }
        s.pass_all();
        for &attacker in &foxes {
            s.pick("attack", |_, o| {
                *o == OptionDesc::Attack {
                    attacker,
                    defender: B,
                }
            });
        }
        s.pass_all();
        let mut s = Script::new(load_json(&save_json(&s.st)).unwrap());
        for &fox in &foxes[..3] {
            block(&mut s, b, fox);
        }
        assert_eq!(
            s.options().contains(&OptionDesc::Block {
                blocker: b,
                attacker: foxes[3]
            }),
            unlimited
        );
        if unlimited {
            block(&mut s, b, foxes[3]);
        }
        block(&mut s, ally, foxes[0]);
        assert!(!s.options().contains(&OptionDesc::Block {
            blocker: ally,
            attacker: foxes[1]
        }));
    }
}
#[test]
fn temporary_blocks_reject_invalid_or_unimplemented_amounts() {
    for bad in [
        "CanBlockAmount$ 0",
        "CanBlockAmount$ -1",
        "CanBlockAmount$ X",
        "CanBlockAmount$ 1 | CanBlockAny$ True",
        "CanBlockAny$ False",
    ] {
        assert!(
            !forge_test_blockers(&SHIFT.replace("CanBlockAny$ True", bad)).is_empty(),
            "{bad}"
        );
    }
}

// D-675. An attacker assigning through the guard contributes nothing to
// its lethal threshold. The other trampler must cover it on its own.
#[test]
fn separate_as_unblocked_answers_precede_shared_trample_assignments() {
    for bypass in 0..=1 {
        let guide = "Name:Test Pathfinder\nManaCost:2\nTypes:Creature Soldier\nPT:1/1\nS:Mode$ AssignCombatDamageAsUnblocked | ValidCard$ Creature.YouCtrl+nonHuman | Optional$ True | Description$ Text.\nOracle:Text.";
        let mut sc = Scenario::new(
            GameConfig::commander(2),
            forge_test_catalog(&[HIGH, guide, CHARGE, &BLOCKER.replace("4/6", "0/2")], &[]),
            675,
        );
        for p in [A, B] {
            sc.library(p, "Forest", 9);
        }
        sc.turn(A, Step::BeginningOfCombat);
        sc.card(B, Battlefield, "Test Tower");
        let attackers = sc.cards(A, Battlefield, &["Test Rush"; 2]);
        sc.card(A, Battlefield, "Test Pathfinder");
        let b = sc.card(B, Battlefield, "Test Wide Guard");
        let mut s = Script::new(sc.build());
        s.pass_all();
        for &attacker in &attackers {
            s.pick("attack", |_, o| {
                *o == OptionDesc::Attack {
                    attacker,
                    defender: B,
                }
            });
        }
        s.respond(Response::Pick(vec![])).pass_all();
        for &a in &attackers {
            block(&mut s, b, a);
        }
        s.pass_all();
        for (i, &attacker) in attackers.iter().enumerate() {
            assert_eq!(
                s.kind(),
                ChoiceKind::AssignAsUnblocked {
                    attacker,
                    has_destination: true
                }
            );
            s = Script::new(load_json(&save_json(&s.st)).unwrap());
            s.respond(Response::Pick(vec![usize::from(i != bypass)]));
        }
        assert_eq!(s.kind(), ChoiceKind::AssignCombatDamage);
        assert_eq!(s.decision().prim, Primitive::PickNumber { min: 0, max: 1 });
        s.respond(Response::Number(1));
        assert_eq!(s.st.player(B).life, 36);
        assert!(s.find(B, Graveyard, "Test Wide Guard").is_some());
    }
}
