//! D-940. CR 508.1d,k, 509.1c–g, 802.4.
//! See docs/rules-notes/d940-block-payments.md.
use engine_core::declaration::Refusal;
use engine_core::events::Event;
use engine_core::testing::Scenario;
use engine_core::turn::Step;
use engine_core::zones::Zone::Battlefield as Field;
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, Primitive, Response, player_view,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);

const TOLL: &str = "Name:Test Toll Guardian\nManaCost:2 W\nTypes:Creature Soldier\nPT:3/4\n\
    S:Mode$ CantAttackUnless | IsPresent$ Card.Self+untapped | ValidCard$ Creature | Target$ You,Planeswalker.YouCtrl | Cost$ 1 | Description$ Text.\n\
    S:Mode$ CantBlockUnless | IsPresent$ Card.Self+attacking | ValidCard$ Creature | Cost$ 1 | Description$ Text.\nOracle:Text.";
const MUST: &str = "Name:Test Loyal Scout\nManaCost:1\nTypes:Creature Scout\nPT:1/1\n\
    S:Mode$ MustBlock | ValidCreature$ Card.Self\nOracle:Text.";
const ELF: &str = "Name:Test Toll Guide\nManaCost:G\nTypes:Creature Elf\nPT:1/1\n\
    A:AB$ Mana | Cost$ T | Produced$ G | SpellDescription$ Text.\nOracle:Text.";
const LAMP: &str = "Name:Test Toll Lantern\nManaCost:0\nTypes:Artifact Creature Construct\nPT:1/1\n\
    A:AB$ Mana | Cost$ Sac<1/CARDNAME> | Produced$ G | SpellDescription$ Text.\nOracle:Text.";

fn setup(toll: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[toll, MUST, ELF, LAMP], &[]),
        940,
    );
    for p in [A, B, C] {
        sc.library(p, "Forest", 10);
    }
    sc.turn(A, Step::BeginningOfCombat);
    sc
}

fn attack(s: &mut Script, attacker: ObjectId, defender: PlayerId) {
    s.pick("attack", |_, o| {
        *o == OptionDesc::Attack { attacker, defender }
    });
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
fn cr_611_3_the_source_must_be_untapped_for_the_attack_cost() {
    for tapped in [false, true] {
        let mut sc = setup(TOLL);
        let attacker = sc.card(A, Field, "Test Loyal Scout");
        let toll = sc.card(B, Field, "Test Toll Guardian");
        if tapped {
            sc.tapped(toll);
        }
        let mut s = Script::new(sc.build());
        s.pass_all();
        assert_eq!(s.kind(), ChoiceKind::DeclareAttackers);
        let text = card_model::describe::rules_text(s.st.card_def(toll)).join(" ");
        assert!(
            text.contains("untapped") && text.contains("attacking") && text.contains("can't block"),
            "{text}"
        );
        assert_eq!(
            s.options().contains(&OptionDesc::Attack {
                attacker,
                defender: B
            }),
            tapped
        );
        assert!(s.options().contains(&OptionDesc::Attack {
            attacker,
            defender: C
        }));
    }
}

#[test]
fn cr_509_1c_an_inactive_source_does_not_release_a_required_block() {
    let mut sc = setup(TOLL);
    let attacker = sc.card(A, Field, "Test Loyal Scout");
    sc.card(A, Field, "Test Toll Guardian");
    let blocker = sc.card(B, Field, "Test Loyal Scout");
    let mut s = Script::new(sc.build());
    s.pass_all();
    attack(&mut s, attacker, B);
    s.respond(Response::Pick(vec![])).pass_all();
    assert!(!optional(&s));
    block(&mut s, blocker, attacker);
    assert_eq!(s.count(|e| matches!(e, Event::BlockCost { .. })), 0);
}

#[test]
fn cr_509_1c_never_force_payment_but_reserve_enough_for_menace() {
    for n in [1, 2] {
        let mut sc = setup(&TOLL.replace("PT:3/4", "PT:3/4\nK:Menace"));
        let attacker = sc.card(A, Field, "Test Toll Guardian");
        let blockers = sc.cards(B, Field, &["Test Loyal Scout"; 3]);
        sc.cards(B, Field, &vec!["Forest"; n]);
        let mut s = Script::new(sc.build());
        s.pass_all();
        attack(&mut s, attacker, B);
        s.pass_all();
        if n == 1 {
            assert_eq!(s.kind(), ChoiceKind::Priority);
            assert!(
                s.st.combat.as_ref().unwrap().attackers[0]
                    .blockers
                    .is_empty()
            );
            continue;
        }
        let v = player_view(&s.st, B);
        assert_eq!(v.declaration[0].costs, [1]);
        assert!(harness::text::option_line(&v, &s.options()[0]).contains("{1}"));
        let picks = blockers[..2]
            .iter()
            .map(|&blocker| (blocker, OptionDesc::Block { blocker, attacker }))
            .collect();
        assert_eq!(
            harness::text::planned_price(&v, &picks).as_deref(),
            Some("{2}")
        );
        let r = v.declaration_rules.unwrap().rules;
        assert_eq!(r.judge(&[None; 3]), Ok(()));
        assert!(matches!(
            r.judge(&[Some(0); 3]),
            Err(Refusal::CantPay { cost: 3, budget: 2 })
        ));
        assert!(matches!(
            r.judge(&[Some(0), None, None]),
            Err(Refusal::Menace { .. })
        ));
        assert!(optional(&s));
        block(&mut s, blockers[0], attacker);
        assert!(optional(&s));
        s.respond(Response::Pick(vec![]));
        assert!(!optional(&s));
        let before = s.st.state_hash();
        assert!(engine_core::step(&mut s.st, Response::Pick(vec![])).is_err());
        assert_eq!(s.st.state_hash(), before);
        block(&mut s, blockers[2], attacker);
        assert_eq!(s.kind(), ChoiceKind::PayMana);
        assert_eq!(
            s.count(|e| matches!(
                e,
                Event::BlockCost {
                    player: B,
                    total: 2
                }
            )),
            1
        );
        assert_eq!(s.count(|e| matches!(e, Event::BlockerDeclared { .. })), 0);
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        for game in [&mut s, &mut saved] {
            game.pay();
            assert_eq!(
                game.st.combat.as_ref().unwrap().attackers[0].blockers,
                [blockers[0], blockers[2]]
            );
            assert_eq!(
                game.count(|e| matches!(
                    e,
                    Event::ManaPaid {
                        player: B,
                        amount: 2,
                        ..
                    }
                )),
                1
            );
        }
        assert_eq!(saved.st.state_hash(), s.st.state_hash());
    }
}

#[test]
fn cr_509_1e_g_a_blocker_can_tap_but_cannot_leave_and_still_block() {
    for (name, stays) in [("Test Toll Guide", true), ("Test Toll Lantern", false)] {
        let mut sc = setup(TOLL);
        let attacker = sc.card(A, Field, "Test Toll Guardian");
        let b = sc.card(B, Field, name);
        let mut s = Script::new(sc.build());
        s.pass_all();
        attack(&mut s, attacker, B);
        s.pass_all();
        block(&mut s, b, attacker);
        s.pay();
        let a = &s.st.combat.as_ref().unwrap().attackers[0];
        assert_eq!(a.blocked, stays);
        assert_eq!(a.blockers.contains(&b), stays);
        assert_eq!(s.st.still_there(b), stays);
        if stays {
            assert!(s.st.object(b).tapped);
        }
    }
}

#[test]
fn cr_508_1k_sacrificed_attackers_never_attack() {
    let mut sc = setup(TOLL);
    let a = sc.card(A, Field, "Test Toll Lantern");
    sc.card(B, Field, "Test Toll Guardian");
    let mut s = Script::new(sc.build());
    s.pass_all();
    attack(&mut s, a, B);
    s.pay();
    assert!(!s.st.still_there(a));
    assert_eq!(s.count(|e| matches!(e, Event::AttackerDeclared { .. })), 0);
}

#[test]
fn cr_802_4_each_defender_pays_the_combined_taxes_for_their_own_blocks() {
    let mut sc = setup(TOLL);
    let a = sc.cards(A, Field, &["Test Toll Guardian"; 2]);
    let b = sc.card(B, Field, "Test Loyal Scout");
    let c = sc.card(C, Field, "Test Loyal Scout");
    for p in [B, C] {
        sc.cards(p, Field, &["Forest"; 2]);
    }
    let mut s = Script::new(sc.build());
    s.pass_all();
    attack(&mut s, a[0], B);
    attack(&mut s, a[1], C);
    s.pass_all();
    for (p, blocker, attacker) in [(B, b, a[0]), (C, c, a[1])] {
        assert!(optional(&s));
        assert_eq!(player_view(&s.st, p).declaration[0].costs, [2]);
        if p == C {
            assert_eq!(s.st.combat.as_ref().unwrap().attackers[0].blockers, [b]);
            assert_eq!(s.count(|e| matches!(e, Event::BlockerDeclared { .. })), 1);
            s = Script::new(load_json(&save_json(&s.st)).unwrap());
        }
        block(&mut s, blocker, attacker);
        assert_eq!(s.kind(), ChoiceKind::PayMana);
        assert_eq!(
            s.count(|e| matches!(e,Event::BlockCost{player,total:2} if *player==p)),
            1
        );
        s.pay();
        assert_eq!(
            s.count(|e| matches!(e,Event::ManaPaid{player,amount:2,..} if *player==p)),
            1
        );
    }
    let combat = s.st.combat.as_ref().unwrap();
    assert_eq!(combat.attackers[0].blockers, [b]);
    assert_eq!(combat.attackers[1].blockers, [c]);
}

#[test]
fn only_uniform_generic_block_prices_are_supported() {
    for card in [
        TOLL.replace(
            "ValidCard$ Creature | Cost$ 1",
            "ValidCard$ Creature.YouCtrl | Cost$ 1",
        ),
        TOLL.replace("Cost$ 1", "Cost$ WP"),
        TOLL.replace("attacking |", "attacking | Attacker$ Card.Self |"),
        TOLL.replace("attacking |", "attacking | FutureConstraint$ True |"),
    ] {
        assert!(!forge_test_blockers(&card).is_empty());
    }
}

#[test]
fn cr_509_1c_each_answer_extends_to_an_affordable_complete_plan() {
    for mana in 1..=3 {
        let mut sc = setup(&TOLL.replace("PT:3/4", "PT:3/4\nK:Menace"));
        let menace = sc.card(A, Field, "Test Toll Guardian");
        let plain = sc.card(A, Field, "Test Loyal Scout");
        sc.cards(B, Field, &["Test Loyal Scout"; 3]);
        sc.cards(B, Field, &vec!["Forest"; mana]);
        let mut s = Script::new(sc.build());
        s.pass_all();
        attack(&mut s, menace, B);
        attack(&mut s, plain, B);
        s.pass_all();
        let rules = player_view(&s.st, B).declaration_rules.unwrap().rules;
        let answers = [None, Some(0usize), Some(1usize)];
        let mut valid = Vec::new();
        for a in answers {
            for b in answers {
                for c in answers {
                    let plan = [a, b, c];
                    let ok = plan.iter().flatten().count() <= mana
                        && plan.iter().filter(|&&x| x == Some(0)).count() != 1;
                    assert_eq!(rules.judge(&plan).is_ok(), ok);
                    if ok {
                        valid.push(plan);
                    }
                }
            }
        }
        for plan in &valid {
            for i in 0..3 {
                let fixed: Vec<_> = plan[..i].iter().copied().map(Some).collect();
                let (legal, work) = rules.legal_with_work(&fixed, i);
                assert!(work.flows <= 4);
                for a in answers {
                    let possible = valid.iter().any(|p| p[..i] == plan[..i] && p[i] == a);
                    assert_eq!(a.map_or(legal.none, |k| legal.choices[k]), possible);
                }
            }
        }
    }
}
