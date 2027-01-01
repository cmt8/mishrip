//! D-233. See docs/rules-notes/d233-counter-costs.md.
use card_model::{CounterKind as C, Keyword};
use engine_core::stack::Target;
use engine_core::testing::Scenario;
use engine_core::turn::Step;
use engine_core::zones::Zone::{Battlefield, Graveyard};
use engine_core::{ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, Response};
use harness::script::Script;
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json};
const P: PlayerId = PlayerId(0);
const Q: PlayerId = PlayerId(1);
const BUG: &str =
    "Name:Test Bronze Bug\nManaCost:1\nTypes:Artifact Creature Insect\nPT:2/2\nOracle:";
const TREE: &str =
    "Name:Test Silver Tree\nManaCost:2\nTypes:Creature Treefolk\nPT:1/4\nK:Shroud\nOracle:";
const BEAD: &str = "Name:Test Bead\nManaCost:1\nTypes:Artifact\nA:AB$ Mana | Cost$ T Sac<1/CARDNAME> | Produced$ U | SpellDescription$ Text.\nOracle:Text.";
const ALTAR: &str = "Name:Test Altar\nManaCost:1\nTypes:Artifact\nA:AB$ Mana | Cost$ Sac<1/Creature> | Produced$ C | SpellDescription$ Text.\nOracle:Text.";
const NAME: &str = "Test Locket";

fn ability(cost: &str) -> String {
    format!(
        "Name:{NAME}\nManaCost:1\nTypes:Artifact\nA:AB$ GainLife | Cost$ {cost} | LifeAmount$ 2 | SpellDescription$ Text.\nOracle:Text."
    )
}
fn scene(text: &str) -> (Scenario, ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[text, BUG, TREE, BEAD, ALTAR], &[]),
        233,
    );
    for p in [P, Q] {
        sc.library(p, "Forest", 12);
    }
    sc.turn(P, Step::PrecombatMain);
    let source = sc.card(P, Battlefield, NAME);
    (sc, source)
}
fn offered(s: &Script, source: ObjectId) -> bool {
    s.has(|_, o| matches!(o,OptionDesc::ActivateAbility{source:id,..} if *id==source))
}
fn pay(s: &mut Script, pairs: &[(ObjectId, C, u32)]) {
    assert_eq!(s.kind(), ChoiceKind::RemoveCounters);
    let shares = s
        .options()
        .iter()
        .map(|o| {
            let OptionDesc::CounterShare {
                from: Target::Object(id),
                kind: Some(k),
            } = o
            else {
                panic!("{o:?}")
            };
            pairs
                .iter()
                .find(|&&(other, kind, _)| other == *id && *k == kind)
                .map_or(0, |p| p.2)
        })
        .collect();
    s.respond(Response::Allocate(shares));
}

#[test]
fn cr_118_3_the_named_source_must_supply_every_counter() {
    for n in 0..=2 {
        let (mut sc, id) = scene(&ability("1 RemoveAnyCounter<2/Any/CARDNAME/this artifact>"));
        let other = sc.card(P, Battlefield, "Test Bronze Bug");
        sc.card(P, Battlefield, "Island");
        sc.counters(other, C::CHARGE, 5);
        if n > 0 {
            sc.counters(id, C::SHIELD, n);
        }
        let mut s = Script::new(sc.build());
        assert_eq!(offered(&s, id), n == 2);
        if n == 2 {
            s.activate(NAME).pay().pass_all();
            assert_eq!(s.st.object(id).counters_of(C::SHIELD), 0);
            assert_eq!(s.st.object(other).counters_of(C::CHARGE), 5);
        }
    }
}

#[test]
fn cr_122_choose_distinct_kinds_before_the_stack_object_resolves() {
    let (mut sc, id) = scene(&ability("T RemoveAnyCounter<2/Any/NICKNAME>"));
    let flying = C::of_keyword(Keyword::Flying).unwrap();
    sc.counters(id, flying, 1);
    sc.counters(id, C::CHARGE, 2);
    let mut s = Script::new(sc.build());
    s.activate(NAME);
    assert_eq!(s.kind(), ChoiceKind::RemoveCounters);
    assert!(!s.st.object(id).tapped);
    let mut s = Script::new(load_json(&save_json(&s.st)).unwrap());
    pay(&mut s, &[(id, flying, 1), (id, C::CHARGE, 1)]);
    assert!(s.st.object(id).tapped);
    assert!(!engine_core::layers::chars(&s.st, id).has(Keyword::Flying));
    assert_eq!(s.st.object(id).counters_of(C::CHARGE), 1);
    assert_eq!(s.st.player(P).life, 40);
    s.pass_all();
    assert_eq!(s.st.player(P).life, 42);
}

#[test]
fn cr_115_payment_is_not_targeting_and_alternatives_do_not_double_count() {
    for n in 1..=2 {
        let (mut sc, id) = scene(&ability("RemoveAnyCounter<3/Any/Creature;Artifact>"));
        let bug = sc.card(P, Battlefield, "Test Bronze Bug");
        let tree = sc.card(P, Battlefield, "Test Silver Tree");
        let theirs = sc.card(Q, Battlefield, "Test Silver Tree");
        sc.counters(bug, C::PlusOne, n);
        sc.counters(tree, C::CHARGE, 1);
        sc.counters(theirs, C::CHARGE, 10);
        let mut s = Script::new(sc.build());
        assert_eq!(offered(&s, id), n == 2);
        if n == 2 {
            s.activate(NAME).pass_all();
            assert_eq!(s.st.object(tree).counters_of(C::CHARGE), 0);
            assert_eq!(s.st.object(bug).counters_of(C::PlusOne), 0);
            assert_eq!(s.st.object(theirs).counters_of(C::CHARGE), 10);
        }
    }
}
#[test]
fn cr_601_2h_remove_a_named_kind_from_among_many_then_sacrifice() {
    let (mut sc, id) = scene(&ability(
        "T RemoveAnyCounter<3/CHARGE/Permanent/permanents> Sac<1/CARDNAME>",
    ));
    let bug = sc.card(P, Battlefield, "Test Bronze Bug");
    sc.counters(id, C::CHARGE, 2);
    sc.counters(bug, C::CHARGE, 3);
    sc.counters(bug, C::SHIELD, 1);
    let mut s = Script::new(sc.build());
    s.activate(NAME);
    assert_eq!(s.options().len(), 2);
    pay(&mut s, &[(id, C::CHARGE, 2), (bug, C::CHARGE, 1)]);
    assert!(s.find(P, Graveyard, NAME).is_some());
    assert_eq!(s.st.object(bug).counters_of(C::CHARGE), 2);
    assert_eq!(s.st.object(bug).counters_of(C::SHIELD), 1);
}
#[test]
fn cr_118_3_other_excludes_the_source() {
    let (mut sc, id) = scene(&ability(
        "T RemoveAnyCounter<1/Any/Artifact.Other/another artifact>",
    ));
    sc.counters(id, C::CHARGE, 1);
    let s = Script::new(sc.build());
    assert!(!offered(&s, id));
}

#[test]
fn cr_601_2g_preserve_enough_counters_when_sacrificing_for_mana() {
    for extra in [false, true] {
        let (mut sc, id) = scene(&ability("U RemoveAnyCounter<2/Any/Permanent>"));
        let keep = sc.card(P, Battlefield, "Test Bead");
        sc.counters(keep, C::CHARGE, 2);
        if extra {
            let spend = sc.card(P, Battlefield, "Test Bead");
            sc.counters(spend, C::CHARGE, 1);
        }
        let mut s = Script::new(sc.build());
        assert_eq!(offered(&s, id), extra);
        if extra {
            s.activate(NAME);
            assert!(!s.has(|_, o| matches!(o,OptionDesc::TapForMana{source,..} if *source==keep)));
            s.pay().pass_all();
            assert_eq!(s.st.object(keep).counters_of(C::CHARGE), 0);
            assert!(s.find(P, Graveyard, "Test Bead").is_some());
        }
    }
}

#[test]
fn cr_601_2g_choose_sacrifices_that_leave_a_possible_allocation() {
    for extra in [false, true] {
        let (mut sc, id) = scene(&ability("1 RemoveAnyCounter<2/Any/Creature>"));
        sc.card(P, Battlefield, "Test Altar");
        let keep = sc.card(P, Battlefield, "Test Bronze Bug");
        sc.counters(keep, C::PlusOne, 2);
        if extra {
            sc.card(P, Battlefield, "Test Silver Tree");
        }
        let mut s = Script::new(sc.build());
        assert_eq!(offered(&s, id), extra);
        if extra {
            s.activate(NAME).pay();
            assert_eq!(s.kind(), ChoiceKind::Sacrifice);
            assert_eq!(s.options().len(), 1);
            s.pick(
                "sacrifice",
                |_, o| matches!(o,OptionDesc::Card{card} if *card!=keep),
            )
            .pass_all();
            assert_eq!(s.st.object(keep).counters_of(C::PlusOne), 0);
        }
    }
}
#[test]
fn cr_601_2g_tapping_is_compatible_with_counter_payment() {
    let (mut sc, _) = scene(&ability("U RemoveAnyCounter<1/Any/Land>"));
    let land = sc.card(P, Battlefield, "Island");
    sc.counters(land, C::CHARGE, 1);
    let mut s = Script::new(sc.build());
    s.activate(NAME).pay().pass_all();
    assert!(s.st.object(land).tapped);
    assert_eq!(s.st.object(land).counters_of(C::CHARGE), 0);
}

#[test]
fn cr_118_12_optional_payment_during_resolution() {
    let trigger = "Name:Test Locket\nManaCost:1\nTypes:Artifact\nT:Mode$ Phase | Phase$ Upkeep | ValidPlayer$ You | TriggerZones$ Battlefield | Execute$ Trig | TriggerDescription$ Text.\nSVar:Trig:DB$ Sacrifice | UnlessPayer$ You | UnlessCost$ RemoveAnyCounter<1/Any/Permanent>\nOracle:Text.";
    for have in [false, true] {
        let (mut sc, id) = scene(trigger);
        if have {
            sc.counters(id, C::CHARGE, 1);
        }
        sc.turn(Q, Step::End);
        let mut s = Script::new(sc.build());
        s.pass_all().pass_all();
        if have {
            s.pick("pay", |_, o| *o == OptionDesc::Accept);
            assert_eq!(s.st.object(id).counters_of(C::CHARGE), 0);
        }
        assert_eq!(s.find(P, Battlefield, NAME).is_some(), have);
    }
}
#[test]
fn reject_unmodeled_counter_costs() {
    for cost in [
        "RemoveAnyCounter<0/Any/CARDNAME>",
        "RemoveAnyCounter<X/Any/CARDNAME>",
        "RemoveAnyCounter<1/Any/Creature.OppCtrl>",
        "RemoveAnyCounter<1/ENERGY/Creature>",
        "RemoveAnyCounter<1/Any/Permanent.tapped>",
        "RemoveAnyCounter<1/Any/Permanent> SubCounter<1/P1P1>",
        "RemoveAnyCounter<1/Any/Permanent> RemoveAnyCounter<1/Any/Permanent>",
        "RemoveAnyCounter<1/Any/Permanent> Sac<1/Creature>",
    ] {
        assert!(!forge_test_blockers(&ability(cost)).is_empty(), "{cost}");
    }
    let mana = ability("T RemoveAnyCounter<1/Any/Permanent>")
        .replace("GainLife", "Mana")
        .replace("LifeAmount$ 2", "Produced$ G");
    assert!(!forge_test_blockers(&mana).is_empty());
}
