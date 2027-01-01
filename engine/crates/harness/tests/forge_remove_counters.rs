//! D-150. Removing counters on resolution, docs/rules-notes/d150-remove-counters.md.
use card_model::{CounterKind as C, Keyword};
use engine_core::testing::Scenario;
use engine_core::turn::Step;
use engine_core::zones::Zone;
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, Primitive, Response, player_view,
};
use harness::script::Script;
use harness::{forge_test_blockers, forge_test_catalog};
const P: PlayerId = PlayerId(0);
const Q: PlayerId = PlayerId(1);
const R: PlayerId = PlayerId(2);
const CRAB: &str =
    "Name:Test Brass Crab\nManaCost:U\nTypes:Artifact Creature Crab\nPT:2/2\nOracle:";
const MIST: &str = "Name:Test Falling Mist\nManaCost:U\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Battlefield | Destination$ Hand | ValidTgts$ Permanent | SpellDescription$ Text.\nOracle:Text.";

fn scene(spell: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[CRAB, MIST, spell], &[]),
        150,
    );
    for p in [P, Q, R] {
        sc.library(p, "Forest", 10);
    }
    sc.cards(P, Zone::Battlefield, &["Island"; 5]);
    sc.turn(P, Step::PrecombatMain);
    sc
}
fn wash(effect: &str) -> String {
    format!(
        "Name:Test Wash\nManaCost:U\nTypes:Instant\nA:SP$ {effect} | SpellDescription$ Text.\nOracle:Text."
    )
}
fn prepare(fields: &str) -> (Scenario, ObjectId) {
    let mut sc = scene(&wash(&format!(
        "RemoveCounter | ValidTgts$ Permanent | {fields}"
    )));
    sc.card(P, Zone::Hand, "Test Wash");
    let id = sc.card(Q, Zone::Battlefield, "Test Brass Crab");
    (sc, id)
}
fn cast(sc: Scenario, id: ObjectId) -> Script {
    let mut s = Script::new(sc.build());
    s.cast("Test Wash").target_object(id).pay().pass_all();
    s
}
fn shares(s: &Script, pairs: &[(Option<C>, u32)]) -> Response {
    assert_eq!(s.kind(), ChoiceKind::RemoveCounters);
    assert_eq!(s.who(), P);
    Response::Allocate(
        s.options()
            .iter()
            .map(|o| {
                let OptionDesc::CounterShare { kind, .. } = o else {
                    panic!("{o:?}")
                };
                pairs.iter().find(|(k, _)| k == kind).map_or(0, |(_, n)| *n)
            })
            .collect(),
    )
}

#[test]
fn cr_609_3_remove_only_available_counters_of_a_named_kind() {
    for n in [0, 1, 4] {
        let (mut sc, id) = prepare("CounterType$ P1P1 | CounterNum$ 2");
        if n > 0 {
            sc.counters(id, C::PlusOne, n);
        }
        sc.counters(id, C::SHIELD, 1);
        let s = cast(sc, id);
        assert_eq!(s.st.object(id).counters_of(C::PlusOne), n.saturating_sub(2));
        assert_eq!(s.st.object(id).counters_of(C::SHIELD), 1);
        let removed: Vec<_> = s
            .events
            .iter()
            .filter_map(|e| match e {
                Event::CountersRemoved { n, .. } => Some(*n),
                _ => None,
            })
            .collect();
        assert_eq!(removed, if n == 0 { vec![] } else { vec![n.min(2)] });
    }
}

#[test]
fn cr_122_1b_remove_all_kinds_or_all_of_one_kind() {
    for (kind, lose_keyword) in [("All", true), ("P1P1", false)] {
        let (mut sc, id) = prepare(&format!("CounterType$ {kind} | CounterNum$ All"));
        sc.counters(id, C::PlusOne, 3);
        sc.counters(id, C::of_keyword(Keyword::Flying).unwrap(), 1);
        sc.counters(id, C::STUN, 1);
        let mut s = Script::new(sc.build());
        assert!(engine_core::layers::chars(&s.st, id).has(Keyword::Flying));
        s.cast("Test Wash").target_object(id).pay().pass_all();
        assert_eq!(s.st.object(id).counters_of(C::PlusOne), 0);
        assert_eq!(
            engine_core::layers::chars(&s.st, id).has(Keyword::Flying),
            !lose_keyword
        );
        assert_eq!(
            s.st.object(id).counters_of(C::STUN),
            u32::from(!lose_keyword)
        );
    }
}

#[test]
fn cr_608_2d_distribute_an_exact_number_across_kinds() {
    let (mut sc, id) = prepare("CounterType$ Any | CounterNum$ 3");
    sc.counters(id, C::PlusOne, 3);
    sc.counters(id, C::SHIELD, 1);
    let mut s = cast(sc, id);
    assert!(matches!(
        s.decision().prim,
        Primitive::Allocate { total: 3, .. }
    ));
    assert_eq!(s.options().len(), 2);
    let label = harness::text::option_line(&player_view(&s.st, P), &s.options()[0]);
    assert!(label.contains("Test Brass Crab"), "{label}");
    assert!(
        s.decision()
            .validate(&shares(&s, &[(Some(C::SHIELD), 3)]))
            .is_err()
    );
    assert!(
        s.decision()
            .validate(&shares(&s, &[(Some(C::PlusOne), 2)]))
            .is_err()
    );
    s.respond(shares(&s, &[(Some(C::PlusOne), 2), (Some(C::SHIELD), 1)]));
    assert_eq!(s.st.object(id).counters_of(C::PlusOne), 1);
    assert_eq!(s.st.object(id).counters_of(C::SHIELD), 0);
    assert!(s.st.stack.is_empty());
}

#[test]
fn cr_609_3_when_the_only_choice_is_all() {
    let (mut sc, id) = prepare("CounterType$ Any | CounterNum$ 5");
    sc.counters(id, C::PlusOne, 2);
    sc.counters(id, C::FINALITY, 1);
    let s = cast(sc, id);
    assert!(s.st.object(id).counters.is_empty());
    assert_eq!(s.kind(), ChoiceKind::Priority);
}

#[test]
fn cr_608_2c_leave_zero_some_or_all_and_continue() {
    let spell = "Name:Test Wash\nManaCost:U\nTypes:Instant\n\
       A:SP$ RemoveCounter | ValidTgts$ Permanent | CounterType$ Any | CounterNum$ 5 | UpTo$ True | SubAbility$ More | SpellDescription$ Text.\n\
       SVar:More:DB$ GainLife | LifeAmount$ 2\nOracle:Text.";
    for take in [0, 1, 2] {
        let mut sc = scene(spell);
        sc.card(P, Zone::Hand, "Test Wash");
        let id = sc.card(Q, Zone::Battlefield, "Test Brass Crab");
        sc.counters(id, C::PlusOne, 2);
        let mut s = cast(sc, id);
        assert_eq!(s.st.player(P).life, 40);
        s.respond(shares(&s, &[(Some(C::PlusOne), take), (None, 2 - take)]));
        assert_eq!(s.st.object(id).counters_of(C::PlusOne), 2 - take);
        assert_eq!(s.st.player(P).life, 42);
        assert_eq!(
            s.count(|e| matches!(e, Event::CountersRemoved { .. })),
            usize::from(take > 0)
        );
    }
}

#[test]
fn cr_608_2b_illegal_target_cancels_the_spell() {
    let (mut sc, id) = prepare("CounterType$ Any | CounterNum$ 2 | UpTo$ True");
    sc.card(P, Zone::Hand, "Test Falling Mist");
    sc.counters(id, C::PlusOne, 3);
    let mut s = Script::new(sc.build());
    s.cast("Test Wash").target_object(id).pay();
    s.cast("Test Falling Mist")
        .target_object(id)
        .pay()
        .pass_all()
        .pass_all();
    assert!(s.st.stack.is_empty());
    assert_eq!(s.count(|e| matches!(e, Event::CountersRemoved { .. })), 0);
}

#[test]
fn cr_608_2h_counts_the_board_at_resolution() {
    let spell = "Name:Test Wash\nManaCost:U\nTypes:Instant\n\
       A:SP$ RemoveCounter | ValidTgts$ Permanent | CounterType$ Any | CounterNum$ X | SpellDescription$ Text.\n\
       SVar:X:Count$Valid Creature.YouCtrl\nOracle:Text.";
    let mut sc = scene(spell);
    sc.cards(P, Zone::Hand, &["Test Wash", "Test Falling Mist"]);
    let own = sc.card(P, Zone::Battlefield, "Test Brass Crab");
    sc.card(P, Zone::Battlefield, "Test Brass Crab");
    let id = sc.card(Q, Zone::Battlefield, "Test Brass Crab");
    sc.counters(id, C::PlusOne, 3);
    let mut s = Script::new(sc.build());
    s.cast("Test Wash").target_object(id).pay();
    s.cast("Test Falling Mist")
        .target_object(own)
        .pay()
        .pass_all()
        .pass_all();
    assert_eq!(s.st.object(id).counters_of(C::PlusOne), 2);
}

#[test]
fn cr_608_2f_each_matching_permanent_loses_counters() {
    for (clause, plus, shield) in [
        ("CounterType$ P1P1 | CounterNum$ 2", 1, 2),
        ("CounterType$ P1P1 | AllCounters$ True", 0, 2),
        ("AllCounterTypes$ True", 0, 0),
    ] {
        let mut sc = scene(&wash(&format!(
            "RemoveCounterAll | ValidCards$ Creature | {clause}"
        )));
        sc.card(P, Zone::Hand, "Test Wash");
        let a = sc.card(P, Zone::Battlefield, "Test Brass Crab");
        let b = sc.card(Q, Zone::Battlefield, "Test Brass Crab");
        let land = sc.card(R, Zone::Battlefield, "Island");
        for id in [a, b, land] {
            sc.counters(id, C::PlusOne, 3);
            sc.counters(id, C::SHIELD, 2);
        }
        let mut s = Script::new(sc.build());
        s.cast("Test Wash").pay().pass_all();
        for id in [a, b] {
            assert_eq!(s.st.object(id).counters_of(C::PlusOne), plus);
            assert_eq!(s.st.object(id).counters_of(C::SHIELD), shield);
        }
        assert_eq!(s.st.object(land).counters_of(C::PlusOne), 3);
        assert_eq!(s.st.object(land).counters_of(C::SHIELD), 2);
    }
}

#[test]
fn cr_608_2f_each_opponent_loses_all_counters() {
    let mut sc = scene(&wash(
        "RemoveCounter | Defined$ Opponent | CounterType$ All | CounterNum$ All",
    ));
    sc.card(P, Zone::Hand, "Test Wash");
    let mut st = sc.build();
    for p in &mut st.players {
        p.counters.insert(C::POISON, 5);
        p.counters.insert(C::ENERGY, 2);
    }
    st.generation += 1;
    let mut s = Script::new(st);
    s.cast("Test Wash").pay().pass_all();
    assert_eq!(s.st.player(P).counters_of(C::POISON), 5);
    for p in [Q, R] {
        assert!(s.st.player(p).counters.is_empty());
    }
    assert_eq!(
        s.count(|e| matches!(e, Event::PlayerCountersRemoved { .. })),
        4
    );
}

#[test]
fn cr_115_1_target_opponent_or_permanent() {
    let spell = wash(
        "RemoveCounter | ValidTgts$ Artifact,Creature,Opponent | CounterType$ Any | CounterNum$ 2 | UpTo$ True",
    );
    for player in [true, false] {
        let mut sc = scene(&spell);
        sc.card(P, Zone::Hand, "Test Wash");
        let id = sc.card(P, Zone::Battlefield, "Test Brass Crab");
        sc.counters(id, C::PlusOne, 3);
        let mut st = sc.build();
        st.players[Q.index()].counters.insert(C::ENERGY, 3);
        st.generation += 1;
        let mut s = Script::new(st);
        s.cast("Test Wash");
        assert!(!s.options().iter().any(|o| matches!(
            o,
            OptionDesc::Target {
                target: engine_core::stack::Target::Player(P)
            }
        )));
        if player {
            s.target_player(Q);
        } else {
            s.target_object(id);
        }
        s.pay().pass_all();
        let kind = if player { C::ENERGY } else { C::PlusOne };
        s.respond(shares(&s, &[(Some(kind), 1), (None, 1)]));
        assert_eq!(
            s.st.player(Q).counters_of(C::ENERGY),
            if player { 2 } else { 3 }
        );
        assert_eq!(
            s.st.object(id).counters_of(C::PlusOne),
            if player { 3 } else { 2 }
        );
    }
}

#[test]
fn cr_704_4_state_based_actions_wait_until_all_instructions_finish() {
    let spell = "Name:Test Wash\nManaCost:U\nTypes:Instant\n\
        A:SP$ RemoveCounter | ValidTgts$ Creature | CounterType$ P1P1 | CounterNum$ All | SubAbility$ Grow | SpellDescription$ Text.\n\
        SVar:Grow:DB$ PutCounter | Defined$ Targeted | CounterType$ P1P1 | CounterNum$ 1\nOracle:Text.";
    let seed = "Name:Test Larva\nManaCost:U\nTypes:Creature Insect\nPT:0/0\nOracle:";
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[spell, seed], &[]),
        150,
    );
    sc.cards(P, Zone::Battlefield, &["Island"]);
    sc.card(P, Zone::Hand, "Test Wash");
    let id = sc.card(P, Zone::Battlefield, "Test Larva");
    sc.counters(id, C::PlusOne, 3);
    sc.turn(P, Step::PrecombatMain);
    let s = cast(sc, id);
    assert_eq!(s.st.object(id).counters_of(C::PlusOne), 1);
}

#[test]
fn cr_122_2_activation_and_the_permanent_that_returned() {
    let trinket = "Name:Test Marker\nManaCost:U\nTypes:Artifact\n\
        K:etbCounter:CHARGE:2\nA:AB$ RemoveCounter | Cost$ U | CounterType$ CHARGE | CounterNum$ 1 | SpellDescription$ Text.\nOracle:Text.";
    let mut sc = scene(trinket);
    sc.cards(P, Zone::Hand, &["Test Marker", "Test Falling Mist"]);
    let mut s = Script::new(sc.build());
    s.cast("Test Marker").pay().pass_all();
    let first = s.find(P, Zone::Battlefield, "Test Marker").unwrap();
    let charge = *s.st.object(first).counters.keys().next().unwrap();
    s.activate("Test Marker").pay().pass_all();
    assert_eq!(s.st.object(first).counters_of(charge), 1);
    s.activate("Test Marker").pay();
    s.cast("Test Falling Mist")
        .target_object(first)
        .pay()
        .pass_all()
        .pass_all();
    s.cast("Test Marker").pay().pass_all();
    let next = s.find(P, Zone::Battlefield, "Test Marker").unwrap();
    assert_eq!(s.st.object(next).counters_of(charge), 2);
    assert_eq!(s.count(|e| matches!(e, Event::CountersRemoved { .. })), 1);
}

#[test]
fn unsupported_kinds_recipients_and_cost_semantics_stay_blocked() {
    for fields in [
        "CounterType$ Any | CounterNum$ All",
        "CounterType$ All | CounterNum$ 1",
        "CounterType$ P1P1 | CounterNum$ All | UpTo$ True",
        "CounterType$ POISON | CounterNum$ 1",
        "CounterType$ Any | CounterNum$ 1 | TargetMax$ 2",
        "CounterType$ Any | CounterNum$ 2 | Optional$ True",
        "CounterType$ P1P1 | CounterNum$ 1 | RememberAmount$ True",
        "CounterType$ P1P1 | CounterNum$ 1 | TgtZone$ Exile",
        "CounterType$ Any | CounterNum$ 1 | Defined$ Self",
        "CounterType$ P1P1 | CounterNum$ 1 | UpTo$ False",
    ] {
        let c = wash(&format!("RemoveCounter | ValidTgts$ Permanent | {fields}"));
        assert!(!forge_test_blockers(&c).is_empty(), "{fields}");
    }
    for fields in [
        "AllCounters$ True",
        "AllCounterTypes$ True | CounterType$ P1P1",
        "CounterType$ P1P1 | CounterNum$ 1 | ValidZone$ Exile",
        "CounterType$ Any | CounterNum$ 2",
        "CounterType$ M1M1 | AllCounters$ True | CounterNum$ 4",
    ] {
        let c = wash(&format!(
            "RemoveCounterAll | ValidCards$ Permanent | {fields}"
        ));
        assert!(!forge_test_blockers(&c).is_empty(), "{fields}");
    }
}

#[test]
fn cr_608_2b_followup_still_affects_a_target_whose_power_just_changed() {
    let spell = "Name:Test Wash\nManaCost:U\nTypes:Instant\n\
        A:SP$ Pump | ValidTgts$ Creature.powerLE2 | NumAtt$ +2 | NumDef$ +2 | SubAbility$ Erase | SpellDescription$ Text.\n\
        SVar:Erase:DB$ RemoveCounter | Defined$ Targeted | CounterType$ STUN | CounterNum$ All\nOracle:Text.";
    let mut sc = scene(spell);
    sc.card(P, Zone::Hand, "Test Wash");
    let id = sc.card(Q, Zone::Battlefield, "Test Brass Crab");
    sc.counters(id, C::STUN, 2);
    let s = cast(sc, id);
    assert_eq!(engine_core::layers::chars(&s.st, id).power, Some(4));
    assert_eq!(s.st.object(id).counters_of(C::STUN), 0);
}

#[test]
fn cr_704_5i_last_loyalty_counter_removed_by_a_sacrificed_source() {
    let stone = "Name:Test Blue Stone\nManaCost:U\nTypes:Artifact\n\
        A:AB$ RemoveCounter | Cost$ Sac<1/CARDNAME> | ValidTgts$ Permanent | CounterType$ All | CounterNum$ All | SpellDescription$ Text.\nOracle:Text.";
    let sage = "Name:Test Pale Scholar\nManaCost:2 U\nTypes:Legendary Planeswalker Ajani\nLoyalty:3\n\
        A:AB$ GainLife | Cost$ AddCounter<1/LOYALTY> | Planeswalker$ True | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[stone, sage], &[]),
        150,
    );
    sc.card(P, Zone::Battlefield, "Test Blue Stone");
    let id = sc.card(Q, Zone::Battlefield, "Test Pale Scholar");
    sc.counters(id, C::LOYALTY, 3);
    sc.turn(P, Step::PrecombatMain);
    let mut s = Script::new(sc.build());
    s.activate("Test Blue Stone").target_object(id);
    assert!(s.find(P, Zone::Graveyard, "Test Blue Stone").is_some());
    s.pass_all();
    assert!(s.find(Q, Zone::Graveyard, "Test Pale Scholar").is_some());
}

#[test]
fn cr_608_2d_optional_on_one_kind_does_not_allow_a_different_kind() {
    let (mut sc, id) = prepare("CounterType$ P1P1 | CounterNum$ 1 | Optional$ True");
    sc.counters(id, C::PlusOne, 2);
    sc.counters(id, C::STUN, 1);
    let mut s = cast(sc, id);
    assert_eq!(s.options().len(), 2);
    s.respond(shares(&s, &[(Some(C::PlusOne), 1)]));
    assert_eq!(s.st.object(id).counters_of(C::PlusOne), 1);
    assert_eq!(s.st.object(id).counters_of(C::STUN), 1);
}

#[test]
fn heuristic_keeps_opponents_stun_counter_and_removes_their_shield() {
    use engine_core::Agent;
    let (mut sc, id) = prepare("CounterType$ Any | CounterNum$ 3 | UpTo$ True");
    sc.counters(id, C::STUN, 2);
    sc.counters(id, C::SHIELD, 1);
    let mut s = cast(sc, id);
    let mut agent = ai::HeuristicAgent::new(1, s.st.catalog.clone());
    let r = agent.decide(&player_view(&s.st, P), s.decision());
    s.respond(r);
    assert_eq!(s.st.object(id).counters_of(C::SHIELD), 0);
    assert_eq!(s.st.object(id).counters_of(C::STUN), 2);
}

// CR 700.2a, 601.2c. The set of legal modes can change after
// removing counters, even with only a non-stat counter left.
#[test]
fn clearing_the_last_counter_enables_a_different_mode() {
    let spell = "Name:Test Peel or Crack\nManaCost:U\nTypes:Instant\n\
        A:SP$ Charm | Choices$ Peel,Crack\n\
        SVar:Peel:DB$ RemoveCounter | ValidTgts$ Creature | CounterType$ Any | CounterNum$ 2 | UpTo$ True | SpellDescription$ Peel.\n\
        SVar:Crack:DB$ Destroy | ValidTgts$ Creature.!HasCounters | SpellDescription$ Crack.\nOracle:Text.";
    let mut sc = scene(spell);
    sc.cards(P, Zone::Hand, &["Test Peel or Crack"; 3]);
    let id = sc.card(Q, Zone::Battlefield, "Test Brass Crab");
    sc.counters(id, C::PlusOne, 1);
    sc.counters(id, C::STUN, 1);
    let mut s = Script::new(sc.build());
    for (kind, spare) in [(C::PlusOne, 1), (C::STUN, 0)] {
        s.cast("Test Peel or Crack");
        assert_eq!(s.options(), &[OptionDesc::Mode { index: 0 }]);
        s.mode(0).target_object(id).pay().pass_all();
        s.respond(shares(&s, &[(Some(kind), 1), (None, spare)]));
    }
    s.cast("Test Peel or Crack");
    assert_eq!(s.options().len(), 2);
    s.mode(1).target_object(id).pay().pass_all();
    assert!(!s.st.still_there(id));
}

// D-1515. All choices of counter kind and number belong to resolution.
const THIEF: &str = "Name:Test Tide Thief\nManaCost:1\nTypes:Artifact Creature Rogue\nPT:1/2\n\
A:AB$ RemoveCounter | Cost$ X BP | ValidTgts$ Permanent | CounterType$ Any | CounterNum$ X | UpTo$ True | RememberRemoved$ True | SubAbility$ Boost | SpellDescription$ Text.\n\
SVar:Boost:DB$ Pump | NumAtt$ +Y | Defined$ Self | SubAbility$ Clear\n\
SVar:Clear:DB$ Cleanup | ClearRemembered$ True\nSVar:X:Count$xPaid\nSVar:Y:Count$RememberedSize\nOracle:Text.";

#[test]
fn power_counts_removed_counters_instead_of_the_mana_or_the_limit() {
    for (x, plus, stun, pay_life) in [
        (4, 1, 1, true),
        (3, 0, 0, false),
        (0, 0, 0, true),
        (5, 2, 1, true),
    ] {
        let mut sc = scene(THIEF);
        sc.card(P, Zone::Battlefield, "Swamp");
        let thief = sc.card(P, Zone::Battlefield, "Test Tide Thief");
        let crab = sc.card(Q, Zone::Battlefield, "Test Brass Crab");
        sc.counters(crab, C::PlusOne, 2);
        sc.counters(crab, C::STUN, 1);
        let mut s = Script::new(sc.build());
        let text = card_model::describe::rules_text(s.st.card_def(thief)).join(" ");
        assert!(
            text.contains("up to X counters") && text.contains("+1/+0"),
            "{text}"
        );
        s.activate("Test Tide Thief").x(x);
        s.pick(
            "pay",
            |_, opt| matches!(opt,OptionDesc::PhyrexianMana{choice} if (choice.life>0)==pay_life),
        );
        s.target_object(crab).pay();
        assert_eq!(s.st.player(P).life, if pay_life { 38 } else { 40 });
        assert_eq!(s.st.object(crab).counters_of(C::PlusOne), 2);
        s.pass_all();
        let mut saved = Script::new(harness::load_json(&harness::save_json(&s.st)).unwrap());
        for g in [&mut s, &mut saved] {
            if x > 0 {
                let answer = shares(
                    g,
                    &[
                        (Some(C::PlusOne), plus),
                        (Some(C::STUN), stun),
                        (None, x.min(3) - plus - stun),
                    ],
                );
                g.respond(answer);
            }
            assert_eq!(g.kind(), ChoiceKind::Priority);
            assert_eq!(g.st.object(crab).counters_of(C::PlusOne), 2 - plus);
            assert_eq!(g.st.object(crab).counters_of(C::STUN), 1 - stun);
            let body = engine_core::layers::chars(&g.st, thief);
            assert_eq!(
                (body.power, body.toughness),
                (Some(1 + (plus + stun) as i32), Some(2))
            );
        }
        assert_eq!(harness::save_json(&s.st), harness::save_json(&saved.st));
    }
}

#[test]
fn leaving_in_response_matters_differently_for_source_and_target() {
    for source in [true, false] {
        let mut sc = scene(THIEF);
        let thief = sc.card(P, Zone::Battlefield, "Test Tide Thief");
        let crab = sc.card(Q, Zone::Battlefield, "Test Brass Crab");
        sc.counters(crab, C::STUN, 1);
        sc.card(P, Zone::Hand, "Test Falling Mist");
        let mut s = Script::new(sc.build());
        s.activate("Test Tide Thief").x(1);
        if s.kind() == ChoiceKind::ChoosePhyrexian {
            s.pick(
                "life",
                |_, o| matches!(o,OptionDesc::PhyrexianMana{choice} if choice.life==2),
            );
        }
        s.target_object(crab).pay();
        s.cast("Test Falling Mist")
            .target_object(if source { thief } else { crab })
            .pay()
            .pass_all()
            .pass_all();
        if source {
            s.respond(shares(&s, &[(Some(C::STUN), 1)]));
            assert_eq!(s.st.object(crab).counters_of(C::STUN), 0);
            assert!(s.find(P, Zone::Hand, "Test Tide Thief").is_some());
        } else {
            assert_eq!(engine_core::layers::chars(&s.st, thief).power, Some(1));
        }
        assert_eq!(s.kind(), ChoiceKind::Priority);
        assert!(s.st.stack.is_empty());
    }
}

#[test]
fn power_from_mixed_counters_requires_optional_quantity_and_exact_result() {
    for bad in [
        THIEF.replace(" | UpTo$ True", ""),
        THIEF.replace("Cost$ X BP", "Cost$ BP"),
        THIEF.replace("NumAtt$ +Y", "NumAtt$ +X"),
        THIEF.replace("Count$RememberedSize", "Count$xPaid"),
        THIEF.replace("ClearRemembered$ True", "ClearRemembered$ False"),
        THIEF.replace("ValidTgts$ Permanent", "ValidTgts$ Player"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
