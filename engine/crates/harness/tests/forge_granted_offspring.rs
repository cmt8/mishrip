//! D-2387. CR 610.5, 702.175. See docs/rules-notes/d2387-granted-offspring.md.
use card_model::{OptionalCostKind::Offspring, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, Primitive, Response, layers::chars,
    mana::ManaType::Blue, player_view, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const GIVER: &str = "Test Garden Steward";
const BIRD: &str = "Test Garden Stork";
const GRANT: &str = "Name:Test Garden Steward\nManaCost:G\nTypes:Creature Druid\nPT:1/1\n\
 S:Mode$ Continuous | Affected$ Creature.wasCastByYou | AffectedZone$ Stack | AddKeyword$ Offspring:2 | Description$ Text.\n\
 Oracle:Creature spells you cast gain offspring {2} as you cast them.";
const STORK: &str = "Name:Test Garden Stork\nManaCost:U\nTypes:Creature Bird\nPT:3/4\nOracle:Text.";
const RETURN: &str = "Name:Test Garden Wind\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | ValidTgts$ Creature | Origin$ Battlefield | Destination$ Hand | SpellDescription$ Text.\nOracle:Text.";
const ECHO: &str = "Name:Test Garden Mirror\nManaCost:0\nTypes:Instant\nA:SP$ CopySpellAbility | ValidTgts$ Creature.YouCtrl | TargetType$ Spell | SpellDescription$ Text.\nOracle:Copy target creature spell you control.";
const HUSH: &str = "Name:Test Garden Mist\nManaCost:0\nTypes:Enchantment\nK:Flash\nS:Mode$ Continuous | Affected$ Creature | RemoveAllAbilities$ True | Description$ Text.\nOracle:Text.";

fn scene(grant: &str, printed: bool, mana: usize) -> Scenario {
    let bird = if printed {
        STORK.replace("Oracle:", "K:Offspring:1\nOracle:")
    } else {
        STORK.to_string()
    };
    let mut sc = Scenario::new(
        GameConfig::free_for_all(2),
        forge_test_catalog(&[grant, &bird, RETURN, ECHO, HUSH], &[]),
        2387,
    );
    for p in [A, B] {
        sc.library(p, "Plains", 10);
    }
    sc.turn(A, Step::PrecombatMain);
    sc.cards(
        A,
        Hand,
        &[
            BIRD,
            "Test Garden Wind",
            "Test Garden Mirror",
            "Test Garden Mist",
        ],
    );
    for _ in 0..mana {
        sc.card(A, Battlefield, "Island");
    }
    sc
}
fn grant(s: &mut Script, source: ObjectId, pay: bool) {
    let d = player_view(&s.st, A).decision.unwrap();
    assert_eq!(d.kind, ChoiceKind::PayOptionalCost(Offspring));
    assert_eq!(d.prim, Primitive::PickNumber { min: 0, max: 1 });
    assert_eq!(d.options[0], OptionDesc::Card { card: source });
    assert!(
        matches!(&d.options[1],OptionDesc::PayCost{cost} if cost.mana.as_ref().is_some_and(|m|m.mana_value()==2))
    );
    assert!(player_view(&s.st, B).decision.is_none());
    s.respond(Response::Number(u32::from(pay)));
}
fn birds(s: &Script) -> Vec<ObjectId> {
    s.st.zones
        .battlefield
        .iter()
        .copied()
        .filter(|&id| s.name(id) == BIRD)
        .collect()
}
#[test]
fn one_shot_grant_survives_removal_before_resolution_and_the_trigger_uses_lki() {
    let mut sc = scene(GRANT, false, 3);
    let giver = sc.card(A, Battlefield, GIVER);
    sc.card(A, Hand, "Test Garden Wind");
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(giver)).join(" ");
    assert!(
        text.contains("gain offspring {2} as you cast them"),
        "{text}"
    );
    s.cast(BIRD);
    grant(&mut s, giver, true);
    s.pay()
        .cast("Test Garden Wind")
        .target_object(giver)
        .pay()
        .pass_all();
    assert!(s.find(A, Hand, GIVER).is_some());
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.pass_all();
        let parent = birds(g)[0];
        assert_eq!(g.st.stack.len(), 1);
        g.cast("Test Garden Wind")
            .target_object(parent)
            .pay()
            .pass_all()
            .pass_all();
        let child = birds(g)[0];
        assert!(g.st.object(child).is_token);
        let c = chars(&g.st, child);
        assert_eq!((c.power, c.toughness), (Some(1), Some(1)));
        assert!(g.st.stack.is_empty());
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
#[test]
fn sacrificing_the_grantor_for_mana_leaves_its_trigger_intact() {
    let source = GRANT.replace(
        "Oracle:",
        "A:AB$ Mana | Cost$ Sac<1/CARDNAME> | Produced$ U | SpellDescription$ Text.\nOracle:",
    );
    let mut sc = scene(&source, false, 2);
    let giver = sc.card(A, Battlefield, GIVER);
    let mut s = Script::new(sc.build());
    s.cast(BIRD);
    grant(&mut s, giver, true);
    s.tap(GIVER, Blue).pay();
    assert!(s.find(A, Graveyard, GIVER).is_some());
    s.pass_all().pass_all();
    assert_eq!(birds(&s).len(), 2);
    assert!(s.st.stack.is_empty());
}
#[test]
fn each_grant_and_the_printed_cost_have_independent_choices_and_triggers() {
    for pay in [false, true] {
        let mut sc = scene(GRANT, true, 6);
        let first = sc.card(A, Battlefield, GIVER);
        let second = sc.card(A, Battlefield, GIVER);
        sc.card(B, Battlefield, GIVER);
        let mut s = Script::new(sc.build());
        s.cast(BIRD);
        s.pick("printed", |_, o| matches!(o, OptionDesc::PayCost { .. }));
        grant(&mut s, first, pay);
        s = Script::new(load_json(&save_json(&s.st)).unwrap());
        grant(&mut s, second, true);
        s.pay();
        let grants = &s.st.stack[0].offspring_grants;
        let n = 2 + usize::from(pay);
        assert_eq!(grants.len(), n - 1);
        assert_eq!(grants.last().unwrap().gained_from, Some(second.0));
        s.pass_all();
        assert_eq!(s.kind(), ChoiceKind::OrderTriggers);
        s.respond(Response::Order((0..n).collect()));
        assert_eq!(s.st.stack.len(), n);
        for _ in 0..n {
            s.pass_all();
        }
        assert_eq!(birds(&s).len(), n + 1);
        assert!(s.st.stack.is_empty());
    }
}
#[test]
fn only_the_granted_price_paid_for_the_original_produces_a_copy() {
    let mut sc = scene(GRANT, false, 3);
    let giver = sc.card(A, Battlefield, GIVER);
    let mut s = Script::new(sc.build());
    s.cast(BIRD);
    grant(&mut s, giver, true);
    s.pay()
        .cast("Test Garden Mirror")
        .target(BIRD)
        .pay()
        .pass_all()
        .pass_all();
    assert_eq!(birds(&s).len(), 1);
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all().pass_all();
    assert_eq!(birds(&s).len(), 3);
    assert!(s.st.stack.is_empty());
}
#[test]
fn creature_ability_loss_prevents_the_granted_trigger() {
    let mut sc = scene(GRANT, false, 3);
    let giver = sc.card(A, Battlefield, GIVER);
    let mut s = Script::new(sc.build());
    s.cast(BIRD);
    grant(&mut s, giver, true);
    s.pay().cast("Test Garden Mist").pay().pass_all().pass_all();
    assert!(s.st.stack.is_empty());
    assert_eq!(birds(&s).len(), 1);
}
#[test]
fn unpaid_prices_and_other_players_grants_do_nothing() {
    for (count, ours) in [(3, false), (1, true), (3, true)] {
        let mut sc = scene(GRANT, false, count);
        let giver = sc.card(if ours { A } else { B }, Battlefield, GIVER);
        let mut s = Script::new(sc.build());
        s.cast(BIRD);
        if count == 3 && ours {
            grant(&mut s, giver, false);
        }
        s.pay().pass_all();
        assert!(s.st.stack.is_empty());
        assert_eq!(birds(&s).len(), 1);
    }
}
#[test]
fn accept_both_wordings_only_for_an_unconditional_matching_stack_grant() {
    let old = GRANT.replace(
        "gain offspring {2} as you cast them.",
        "have offspring {2}.",
    );
    assert!(forge_test_blockers(&old).is_empty());
    for bad in [
        GRANT.replace("wasCastByYou", "YouCtrl"),
        GRANT.replace("Stack", "Battlefield"),
        GRANT.replace("Offspring:2", "Offspring:X"),
        GRANT.replace("{2}", "{3}"),
        GRANT.replace("Creature spells", "Artifact spells"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

#[test]
fn test_clients_answer_a_granted_price_and_the_remaining_offer_accounts_for_the_first() {
    use engine_core::Agent;
    let mut sc = scene(GRANT, false, 3);
    let ids = sc.cards(A, Battlefield, &[GIVER, GIVER]);
    let mut s = Script::new(sc.build());
    s.cast(BIRD);
    let view = player_view(&s.st, A);
    let decision = view.decision.as_ref().unwrap();
    let mut heuristic = ai::HeuristicAgent::new(2387, s.st.catalog.clone());
    let mut random = ai::RandomAgent::new(2387);
    for result in [
        heuristic.decide(&view, decision),
        random.decide(&view, decision),
    ] {
        assert!(matches!(result, Response::Number(0..=1)), "{result:?}");
    }
    grant(&mut s, ids[0], true);
    assert_eq!(s.kind(), ChoiceKind::PayMana);
    s.pay().pass_all().pass_all();
    assert_eq!(birds(&s).len(), 2);
    assert!(s.st.stack.is_empty());
}
