//! CR 118.3, 601.2h–i, 701.9. See docs/rules-notes/d184-random-discard.md.
use card_model::OptionalCostKind::Buyback;
use engine_core::testing::Scenario;
use engine_core::turn::Step;
use engine_core::zones::Zone::*;
use engine_core::{ChoiceKind, Event, GameConfig, OptionDesc, PlayerId};
use harness::{forge_test_blockers, forge_test_catalog, script::Script};

const P: PlayerId = PlayerId(0);
const Q: PlayerId = PlayerId(1);
const BET: &str = "Name:Test Risky Bet\nManaCost:U\nTypes:Instant\n\
    A:SP$ GainLife | Cost$ U Discard<2/Random> | LifeAmount$ 4 | SpellDescription$ Text.\nOracle:Text.";
const GAMBLE: &str = "Name:Test Risky License\nManaCost:0\nTypes:Artifact\n\
    A:AB$ GainLife | Cost$ Discard<1/Random> | LifeAmount$ 3 | SpellDescription$ Text.\nOracle:Text.";
const EXTRA: &str = "Name:Test Risky Encore\nManaCost:U\nTypes:Instant\nK:Buyback:PayLife<3> Discard<1/Random>\n\
    A:SP$ GainLife | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";
const UNLESS: &str = "Name:Test Risky Bargain\nManaCost:0\nTypes:Creature Cat\nPT:3/3\n\
    T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ Toll | TriggerDescription$ Text.\n\
    SVar:Toll:DB$ Sacrifice | SacValid$ Self | UnlessCost$ Discard<1/Random> | UnlessPayer$ You\nOracle:Text.";

fn scene(seed: u64) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[BET, GAMBLE, EXTRA, UNLESS], &[]),
        seed,
    );
    for p in [P, Q] {
        sc.library(p, "Forest", 12);
    }
    sc.turn(P, Step::PrecombatMain);
    sc.card(P, Battlefield, "Island");
    sc
}

fn discards(s: &Script) -> usize {
    assert!(s.answered.iter().all(|d| d.kind != ChoiceKind::Discard));
    assert_eq!(
        s.count(|e| matches!(e, Event::Revealed { .. } | Event::LookedAt { .. })),
        0
    );
    s.count(|e| matches!(e,Event::Discarded{player,..} if *player==P))
}

#[test]
fn the_spell_is_never_in_the_pool_even_when_testing_payability() {
    let mut sc = scene(1);
    sc.cards(P, Hand, &["Test Risky Bet", "Forest"]);
    let s = Script::new(sc.build());
    assert!(!s.can_cast("Test Risky Bet"));
}

#[test]
fn discard_two_distinct_cards_without_a_decision_and_replay_the_payment() {
    let mut outcomes = std::collections::BTreeSet::new();
    for seed in 0..16 {
        let mut sc = scene(seed);
        sc.cards(P, Hand, &["Forest", "Swamp", "Test Risky Bet", "Mountain"]);
        let mut s = Script::new(sc.build());
        s.cast("Test Risky Bet");
        let mut saved = Script::new(harness::load_json(&harness::save_json(&s.st)).unwrap());
        s.pay().keep_graveyard_order();
        saved.pay().keep_graveyard_order();
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
        assert_eq!(s.st.zones.hands[0].len(), 1);
        assert_eq!(s.st.zones.graveyards[0].len(), 2);
        assert_eq!(discards(&s), 2);
        outcomes.insert(s.name(s.st.zones.hands[0][0]));
        s.pass_all();
        assert_eq!(s.st.player(P).life, 44);
    }
    assert_eq!(outcomes.len(), 3);
}

#[test]
fn random_activation_payment_is_due_before_resolution() {
    let mut sc = scene(14);
    sc.card(P, Battlefield, "Test Risky License");
    sc.card(P, Hand, "Mountain");
    let mut s = Script::new(sc.build());
    s.activate("Test Risky License").pay();
    assert_eq!(s.st.player(P).life, 40);
    assert_eq!(discards(&s), 1);
    assert!(s.find(P, Graveyard, "Mountain").is_some());
    assert!(!s.has(|_, o| matches!(o, OptionDesc::ActivateAbility { .. })));
    s.pass_all();
    assert_eq!(s.st.player(P).life, 43);
}

#[test]
fn nonrandom_life_payment_precedes_discard_and_cast_triggers_follow_it() {
    for pay in [false, true] {
        let mut sc = scene(15);
        sc.card(P, Hand, "Test Risky Encore");
        sc.card(P, Hand, "Forest");
        let mut s = Script::new(sc.build());
        s.cast("Test Risky Encore");
        assert_eq!(s.kind(), ChoiceKind::PayOptionalCost(Buyback));
        assert!(
            s.options()
                .iter()
                .any(|o| matches!(o,OptionDesc::PayCost{cost}
            if card_model::describe::cost_text(cost) == "Pay 3 life, Discard a card at random"))
        );
        s.pick("choose payment", |_, o| {
            if pay {
                matches!(o, OptionDesc::PayCost { .. })
            } else {
                *o == OptionDesc::Decline
            }
        })
        .pay();
        assert_eq!(discards(&s), usize::from(pay));
        if pay {
            let loss = s
                .events
                .iter()
                .position(|e| matches!(e, Event::LifeChanged { delta: -3, .. }))
                .unwrap();
            let discard = s
                .events
                .iter()
                .position(|e| matches!(e, Event::Discarded { .. }))
                .unwrap();
            let cast = s
                .events
                .iter()
                .position(|e| matches!(e, Event::SpellCast { .. }))
                .unwrap();
            assert!(loss < discard && discard < cast);
        }
        s.pass_all();
        assert_eq!(s.find(P, Hand, "Test Risky Encore").is_some(), pay);
        assert_eq!(s.st.player(P).life, if pay { 38 } else { 41 });
    }
}

#[test]
fn a_random_payment_while_resolving_an_enters_ability() {
    let mut sc = scene(16);
    sc.cards(P, Hand, &["Test Risky Bargain", "Forest", "Plains"]);
    let mut s = Script::new(sc.build());
    s.cast("Test Risky Bargain").pay().pass_all().pass_all();
    assert_eq!(s.kind(), ChoiceKind::PayUnlessCost);
    s.pick("pay", |_, o| *o == OptionDesc::Accept).pay();
    assert_eq!(discards(&s), 1);
    assert!(s.find(P, Battlefield, "Test Risky Bargain").is_some());
    assert_eq!(s.st.zones.hands[0].len(), 1);
}

#[test]
fn block_ambiguous_card_pools_and_counts() {
    for cost in [
        "Discard<0/Random>",
        "Discard<X/Random>",
        "Discard<1/Random> Discard<1/Card>",
        "Discard<1/Random> Return<1/Land>",
        "Discard<1/Random> ExileFromHand<1/Card>",
    ] {
        assert!(
            !forge_test_blockers(&GAMBLE.replace("Discard<1/Random>", cost)).is_empty(),
            "{cost}"
        );
    }
}
