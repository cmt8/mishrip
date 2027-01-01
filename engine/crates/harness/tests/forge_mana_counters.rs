//! D-252. Invented cards. See docs/rules-notes/d252-mana-counters.md.
use card_model::CounterKind as C;
use engine_core::mana::ManaType::{Blue, Red};
use engine_core::testing::Scenario;
use engine_core::zones::Zone::{Battlefield, Graveyard, Hand};
use engine_core::{ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, Response};
use harness::script::Script;
use harness::{forge_test_blockers, forge_test_catalog};

const P: PlayerId = PlayerId(0);
const Q: PlayerId = PlayerId(1);
const CELL: &str = "Name:Test Cloud Cell\nManaCost:0\nTypes:Artifact\n\
    A:AB$ Mana | Cost$ SubCounter<1/CHARGE> | Produced$ U | SpellDescription$ Text.\n\
    A:AB$ Mana | Cost$ SubCounter<2/CHARGE> | Produced$ R | SpellDescription$ Text.\nOracle:Text.";
const BANK: &str = "Name:Test Cloud Bank\nManaCost:0\nTypes:Artifact\n\
    A:AB$ Mana | Cost$ T PayEnergy<1> | Produced$ Any | SpellDescription$ Text.\nOracle:Text.";
const NAME: &str = "Test Cloud Gate";

fn setup(extra: &[&str], cost: &str) -> Scenario {
    let goal = format!("Name:{NAME}\nManaCost:{cost}\nTypes:Artifact\nOracle:");
    let mut cards = vec![CELL, BANK, &goal];
    cards.extend_from_slice(extra);
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&cards, &[]),
        252,
    );
    for p in [P, Q] {
        sc.library(p, "Forest", 10);
    }
    sc.card(P, Hand, NAME);
    sc
}
fn offered(s: &Script, id: ObjectId) -> bool {
    s.has(|_, o| matches!(o,OptionDesc::ActivateAbility{source,..} if *source==id))
}
fn mana(s: &Script, id: ObjectId) -> bool {
    s.has(|_, o| matches!(o,OptionDesc::TapForMana{source,..} if *source==id))
}

#[test]
fn cr_118_3_two_abilities_share_one_permanents_supply() {
    for n in 1..=3 {
        let mut sc = setup(&[], "U R");
        let id = sc.card(P, Battlefield, "Test Cloud Cell");
        sc.counters(id, C::CHARGE, n);
        sc.counters(id, C::SHIELD, 8);
        let mut s = Script::new(sc.build());
        assert_eq!(s.can_cast(NAME), n == 3);
        if n == 3 {
            s.cast(NAME).tap("Test Cloud Cell", Red);
            assert_eq!(s.st.object(id).counters_of(C::CHARGE), 1);
            s.tap("Test Cloud Cell", Blue).pass_all();
            assert_eq!(s.st.object(id).counters_of(C::CHARGE), 0);
            assert_eq!(s.st.object(id).counters_of(C::SHIELD), 8);
            assert!(!s.st.object(id).tapped);
            assert!(!mana(&s, id));
        }
    }
}

#[test]
fn cr_605_3c_repeat_without_a_tap_symbol_even_while_tapped_or_sick() {
    let rock = "Name:Test Cloud Runner\nManaCost:0\nTypes:Artifact Creature Golem\nPT:0/0\n\
        A:AB$ Mana | Cost$ SubCounter<1/P1P1> | Produced$ U | SpellDescription$ Text.\nOracle:Text.";
    let mut sc = setup(&[rock], "U U");
    let id = sc.card(P, Battlefield, "Test Cloud Runner");
    sc.counters(id, C::PlusOne, 2);
    sc.sick(id);
    sc.tapped(id);
    let mut s = Script::new(sc.build());
    s.cast(NAME).tap("Test Cloud Runner", Blue);
    assert_eq!(s.st.object(id).counters_of(C::PlusOne), 1);
    assert!(s.st.object(id).tapped);
    s.tap("Test Cloud Runner", Blue);
    assert!(s.find(P, Graveyard, "Test Cloud Runner").is_some());
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all();
    assert!(s.find(P, Battlefield, NAME).is_some());
}

#[test]
fn cr_601_2g_fixed_removal_and_tap_are_reserved_for_the_outer_ability() {
    let machine = "Name:Test Cloud Engine\nManaCost:0\nTypes:Artifact\n\
        A:AB$ Mana | Cost$ SubCounter<1/CHARGE> | Produced$ U | SpellDescription$ Text.\n\
        A:AB$ GainLife | Cost$ U T SubCounter<2/CHARGE> | LifeAmount$ 4 | SpellDescription$ Text.\nOracle:Text.";
    for n in 2..=3 {
        let mut sc = setup(&[machine], "U");
        let id = sc.card(P, Battlefield, "Test Cloud Engine");
        sc.counters(id, C::CHARGE, n);
        let mut s = Script::new(sc.build());
        assert_eq!(offered(&s, id), n == 3);
        if n == 3 {
            s.activate("Test Cloud Engine")
                .tap("Test Cloud Engine", Blue)
                .pass_all();
            assert!(s.st.object(id).tapped);
            assert_eq!(s.st.object(id).counters_of(C::CHARGE), 0);
            assert_eq!(s.st.player(P).life, 44);
        }
    }
}

#[test]
fn cr_601_2h_mixed_outer_removal_cannot_reuse_the_same_counter() {
    let vault = "Name:Test Cloud Vault\nManaCost:0\nTypes:Artifact\n\
        A:AB$ GainLife | Cost$ U RemoveAnyCounter<2/Any/Artifact> | LifeAmount$ 3 | SpellDescription$ Text.\nOracle:Text.";
    for n in 1..=2 {
        let mut sc = setup(&[vault], "U");
        let outer = sc.card(P, Battlefield, "Test Cloud Vault");
        let cell = sc.card(P, Battlefield, "Test Cloud Cell");
        sc.counters(outer, C::SHIELD, 1);
        sc.counters(cell, C::CHARGE, n);
        let mut s = Script::new(sc.build());
        assert_eq!(offered(&s, outer), n == 2);
        if n == 2 {
            s.activate("Test Cloud Vault").tap("Test Cloud Cell", Blue);
            if s.kind() == ChoiceKind::RemoveCounters {
                s.respond(Response::Allocate(vec![1, 1]));
            }
            s.pass_all();
            assert_eq!(s.st.player(P).life, 43);
            assert_eq!(s.st.object(cell).counters_of(C::CHARGE), 0);
            assert_eq!(s.st.object(outer).counters_of(C::SHIELD), 0);
        }
    }
}

#[test]
fn cr_107_14_all_sources_share_the_players_energy_including_the_announced_cost() {
    let vault = "Name:Test Cloud Valve\nManaCost:0\nTypes:Artifact\n\
        A:AB$ GainLife | Cost$ U PayEnergy<1> | LifeAmount$ 2 | SpellDescription$ Text.\nOracle:Text.";
    for n in 0..=2 {
        let mut sc = setup(&[vault], "U R");
        let outer = sc.card(P, Battlefield, "Test Cloud Valve");
        let a = sc.card(P, Battlefield, "Test Cloud Bank");
        sc.card(P, Battlefield, "Test Cloud Bank");
        if n > 0 {
            sc.st.players[0].counters.insert(C::ENERGY, n);
        }
        sc.st.players[1].counters.insert(C::ENERGY, 8);
        let mut s = Script::new(sc.build());
        assert_eq!(mana(&s, a), n >= 1);
        assert_eq!(offered(&s, outer), n == 2);
        assert_eq!(s.can_cast(NAME), n == 2);
        if n == 2 {
            s.activate("Test Cloud Valve")
                .tap("Test Cloud Bank", Blue)
                .pass_all();
            assert!(s.st.object(a).tapped);
            assert_eq!(s.st.player(P).counters_of(C::ENERGY), 0);
            assert_eq!(s.st.player(Q).counters_of(C::ENERGY), 8);
            assert_eq!(s.st.player(P).life, 42);
        }
    }
}

#[test]
fn cr_106_6_restricted_counter_mana_cannot_pay_for_a_spell() {
    let device = "Name:Test Cloud Power\nManaCost:0\nTypes:Artifact\n\
        A:AB$ Mana | Cost$ SubCounter<1/CHARGE> | Produced$ C | Amount$ 2 | RestrictValid$ Activated | SpellDescription$ Text.\n\
        A:AB$ GainLife | Cost$ 2 | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";
    let mut sc = setup(&[device], "2");
    let id = sc.card(P, Battlefield, "Test Cloud Power");
    sc.counters(id, C::CHARGE, 1);
    let mut s = Script::new(sc.build());
    assert!(!s.can_cast(NAME));
    assert!(offered(&s, id));
    s.activate("Test Cloud Power").pay().pass_all();
    assert_eq!(s.st.player(P).life, 41);
    assert_eq!(s.st.object(id).counters_of(C::CHARGE), 0);
}

#[test]
fn reject_mixed_costs_and_amounts_that_can_change_after_payment() {
    for cost in [
        "SubCounter<1/CHARGE> PayEnergy<1>",
        "T SubCounter<1/P1P1> PayLife<1>",
        "1 PayEnergy<1>",
        "SubCounter<1/LOYALTY>",
        "SubCounter<0/CHARGE>",
    ] {
        let text = format!(
            "Name:Test Cloud Test\nManaCost:0\nTypes:Artifact\nA:AB$ Mana | Cost$ {cost} | Produced$ U | SpellDescription$ Text.\nOracle:Text."
        );
        assert!(!forge_test_blockers(&text).is_empty(), "{cost}");
    }
    let changing = "Name:Test Cloud Shift\nManaCost:0\nTypes:Artifact\n\
        A:AB$ Mana | Cost$ SubCounter<1/CHARGE> | Produced$ U | Amount$ X | SpellDescription$ Text.\n\
        SVar:X:Count$CardCounters.CHARGE\nOracle:Text.";
    assert!(!forge_test_blockers(changing).is_empty());
}

#[test]
fn cr_605_3b_spend_the_energy_once_for_all_three_units() {
    let device = "Name:Test Cloud Dynamo\nManaCost:0\nTypes:Artifact\n\
        A:AB$ Mana | Cost$ T PayEnergy<3> | Produced$ Combo Any | Amount$ 3 | SpellDescription$ Text.\nOracle:Text.";
    let mut sc = setup(&[device], "U U R");
    let source = sc.card(P, Battlefield, "Test Cloud Dynamo");
    sc.st.players[0].counters.insert(C::ENERGY, 3);
    let mut s = Script::new(sc.build());
    s.cast(NAME).tap("Test Cloud Dynamo", Red);
    assert!(s.st.object(source).tapped);
    assert_eq!(s.st.player(P).counters_of(C::ENERGY), 0);
    s.pass_all();
    assert!(s.find(P, Battlefield, NAME).is_some());
}

#[test]
fn cr_601_2g_preserve_a_sacrificable_holder_while_spending_a_counter() {
    let vault = "Name:Test Cloud Store\nManaCost:0\nTypes:Artifact\n\
        A:AB$ GainLife | Cost$ U RemoveAnyCounter<1/Any/Artifact> | LifeAmount$ 3 | SpellDescription$ Text.\nOracle:Text.";
    let shell = "Name:Test Cloud Shell\nManaCost:0\nTypes:Artifact\n\
        A:AB$ Mana | Cost$ Sac<1/CARDNAME> | Produced$ U | SpellDescription$ Text.\nOracle:Text.";
    let mut sc = setup(&[vault, shell], "U");
    let outer = sc.card(P, Battlefield, "Test Cloud Store");
    let cell = sc.card(P, Battlefield, "Test Cloud Cell");
    let other = sc.card(P, Battlefield, "Test Cloud Shell");
    for id in [cell, other] {
        sc.counters(id, C::CHARGE, 1);
    }
    let mut s = Script::new(sc.build());
    assert!(offered(&s, outer));
    s.activate("Test Cloud Store").tap("Test Cloud Cell", Blue);
    if s.kind() == ChoiceKind::RemoveCounters {
        s.respond(Response::Allocate(vec![1]));
    }
    s.pass_all();
    assert_eq!(s.st.player(P).life, 43);
    assert_eq!(s.st.object(cell).counters_of(C::CHARGE), 0);
    assert_eq!(s.st.object(other).counters_of(C::CHARGE), 0);
}
