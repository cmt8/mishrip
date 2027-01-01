//! D-172. CR 702.27a, 118.8, 616.1, 707.10. See docs/rules-notes/d172-optional-costs.md.
use card_model::{AbilityDef, OptionalCostKind::Buyback};
use engine_core::testing::Scenario;
use engine_core::turn::Step;
use engine_core::zones::Zone::*;
use engine_core::{ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, Response, player_view};
use harness::{forge_test_blockers, forge_test_catalog, script::Script};

const P: PlayerId = PlayerId(0);
const Q: PlayerId = PlayerId(1);
const NAME: &str = "Test Come Again";
const GIFT: &str = "Name:Test Come Again\nManaCost:U\nTypes:Instant\nK:Buyback:2\n\
    A:SP$ GainLife | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";
const COUNTER: &str = "Name:Test Closing Time\nManaCost:0\nTypes:Instant\n\
    A:SP$ Counter | TargetType$ Spell | ValidTgts$ Card | SpellDescription$ Text.\nOracle:Text.";
const MIRROR: &str = "Name:Test Echo Chamber\nManaCost:0\nTypes:Instant\n\
    A:SP$ CopySpellAbility | ValidTgts$ Instant,Sorcery | TargetType$ Spell | SpellDescription$ Text.\nOracle:Text.";

fn scenario(cards: &[&str], lands: usize) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(cards, &[]),
        172,
    );
    for p in [P, Q] {
        sc.library(p, "Forest", 12);
    }
    sc.turn(P, Step::PrecombatMain);
    for _ in 0..lands {
        sc.card(P, Battlefield, "Island");
    }
    sc
}

fn choose(s: &mut Script, pay: bool) {
    assert_eq!(s.kind(), ChoiceKind::PayOptionalCost(Buyback));
    assert_eq!(s.options().len(), 2);
    s.pick("buyback decision", |_, o| {
        if pay {
            matches!(o, OptionDesc::PayCost { .. })
        } else {
            *o == OptionDesc::Decline
        }
    });
}

#[test]
fn choose_what_you_can_pay_and_make_that_choice_public_on_the_spell() {
    for (lands, paid) in [(1, false), (3, false), (3, true)] {
        let mut sc = scenario(&[GIFT], lands);
        let original = sc.card(P, Hand, NAME);
        let mut s = Script::new(sc.build());
        let def = s.st.card_def(original);
        assert!(
            card_model::describe::rules_text(def)
                .iter()
                .any(|line| line.contains("Buyback {2}"))
        );
        s.cast(NAME);
        if lands == 3 {
            let mut saved = Script::new(harness::load_json(&harness::save_json(&s.st)).unwrap());
            assert_eq!(saved.decision(), s.decision());
            choose(&mut saved, paid);
            choose(&mut s, paid);
            assert_eq!(saved.decision(), s.decision());
        } else {
            assert_eq!(s.kind(), ChoiceKind::PayMana);
        }
        s.pay();
        assert_eq!(
            s.count(|e| matches!(e, Event::AdditionalCostChosen { .. })),
            usize::from(paid)
        );
        assert_eq!(
            player_view(&s.st, Q).stack[0].optional,
            paid.then_some(Buyback)
        );
        assert_eq!(
            s.st.zones
                .battlefield
                .iter()
                .filter(|&&id| s.st.object(id).tapped)
                .count(),
            if paid { 3 } else { 1 }
        );
        s.pass_all();
        assert_eq!(s.st.player(P).life, 41);
        let moved = s
            .find(P, if paid { Hand } else { Graveyard }, NAME)
            .unwrap();
        assert_ne!(original, moved);
    }
}

#[test]
fn countered_or_left_without_targets_does_not_return() {
    let hit = GIFT.replace(
        "GainLife | LifeAmount$ 1",
        "DealDamage | ValidTgts$ Creature | NumDmg$ 2",
    );
    let destroy = "Name:Test Remove Stage\nManaCost:0\nTypes:Instant\n\
        A:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
    let rat = "Name:Test Stage Rat\nManaCost:1\nTypes:Creature Rat\nPT:1/2\nOracle:Text.";
    for counter in [true, false] {
        let mut sc = scenario(&[&hit, COUNTER, destroy, rat], 3);
        sc.card(Q, Battlefield, "Test Stage Rat");
        sc.cards(P, Hand, &[NAME, "Test Closing Time", "Test Remove Stage"]);
        let mut s = Script::new(sc.build());
        s.cast(NAME);
        choose(&mut s, true);
        s.target("Test Stage Rat").pay();
        if counter {
            s.cast("Test Closing Time").target(NAME).pay().pass_all();
        } else {
            s.cast("Test Remove Stage")
                .target("Test Stage Rat")
                .pay()
                .pass_all()
                .pass_all();
        }
        assert!(s.find(P, Graveyard, NAME).is_some());
        assert!(s.find(P, Hand, NAME).is_none());
    }
}

#[test]
fn a_copy_inherits_the_payment_but_is_not_a_card_in_hand() {
    let mut sc = scenario(&[GIFT, MIRROR], 3);
    sc.cards(P, Hand, &[NAME, "Test Echo Chamber"]);
    let mut s = Script::new(sc.build());
    s.cast(NAME);
    choose(&mut s, true);
    s.pay()
        .cast("Test Echo Chamber")
        .target(NAME)
        .pay()
        .pass_all();
    assert_eq!(s.st.stack.len(), 2);
    assert!(s.st.stack.iter().all(|so| so.optional == Some(Buyback)));
    s.pass_all();
    assert!(s.find(P, Hand, NAME).is_none());
    s.pass_all();
    assert_eq!(s.st.player(P).life, 42);
    assert_eq!(s.st.zones.hands[P.index()].len(), 1);
    assert!(s.find(P, Hand, NAME).is_some());
}

#[test]
fn a_land_can_supply_mana_before_it_is_sacrificed() {
    let gift = GIFT.replace("Buyback:2", "Buyback:Sac<1/Land>");
    let mut sc = scenario(&[&gift], 1);
    sc.card(P, Hand, NAME);
    let mut s = Script::new(sc.build());
    s.cast(NAME);
    choose(&mut s, true);
    s.pay();
    assert_eq!(s.kind(), ChoiceKind::Sacrifice);
    s.respond(Response::Pick(vec![0])).pass_all();
    assert!(s.find(P, Graveyard, "Island").is_some());
    assert!(s.find(P, Hand, NAME).is_some());
}

#[test]
fn a_discard_cannot_count_the_spell_itself() {
    let gift = GIFT.replace("Buyback:2", "Buyback:Discard<2/Card>");
    for n in [1, 2] {
        let mut sc = scenario(&[&gift], 1);
        sc.card(P, Hand, NAME);
        for _ in 0..n {
            sc.card(P, Hand, "Forest");
        }
        let mut s = Script::new(sc.build());
        s.cast(NAME);
        if n == 2 {
            choose(&mut s, true);
            s.pay();
            assert_eq!(s.kind(), ChoiceKind::Discard);
            s.respond(Response::Pick(vec![0, 1])).keep_graveyard_order();
        } else {
            s.pay();
        }
        s.pass_all();
        assert_eq!(s.find(P, Hand, NAME).is_some(), n == 2);
    }
}

#[test]
fn buyback_competes_with_rebound_and_flashback_still_applies_to_hand() {
    for flashback in [true, false] {
        for buyback_first in [true, false] {
            let keyword = if flashback {
                "K:Flashback:U"
            } else {
                "K:Rebound"
            };
            let gift = GIFT.replace("K:Buyback:2", &format!("K:Buyback:2\n{keyword}"));
            let mut sc = scenario(&[&gift], 3);
            sc.card(P, if flashback { Graveyard } else { Hand }, NAME);
            let mut s = Script::new(sc.build());
            if flashback {
                s.cast_with(NAME);
            } else {
                s.cast(NAME);
            }
            choose(&mut s, true);
            s.pay().pass_all();
            assert_eq!(s.kind(), ChoiceKind::ChooseReplacement);
            s.pick("choose replacement", |g,o| matches!(o,OptionDesc::Replacement{ability,..}
                if matches!(g.st.catalog.ability(*ability),AbilityDef::OptionalCost{..}) == buyback_first));
            let in_hand = !flashback && buyback_first;
            assert!(
                s.find(P, if in_hand { Hand } else { Exile }, NAME)
                    .is_some()
            );
            assert_eq!(
                s.st.delayed.len(),
                usize::from(!flashback && !buyback_first)
            );
        }
    }
}

#[test]
fn unsupported_costs_and_wrong_card_types_are_rejected() {
    for script in [
        GIFT.replace("Buyback:2", "Buyback:X"),
        GIFT.replace("Buyback:2", "Buyback:Sac<1/CARDNAME>"),
        GIFT.replace("Buyback:2", "Buyback:2\nK:Buyback:3"),
        GIFT.replace("Buyback:2", "Buyback:2\nK:AdditionalCost:1:2"),
        "Name:Test Return Box\nManaCost:2\nTypes:Artifact\nK:Buyback:3\nOracle:Text.".into(),
    ] {
        assert!(!forge_test_blockers(&script).is_empty(), "{script}");
    }
}

#[test]
fn buyback_is_additional_to_the_mandatory_sacrifice() {
    let card = GIFT
        .replace("LifeAmount$ 1", "Cost$ U Sac<1/Creature> | LifeAmount$ T")
        .replace("Oracle:", "SVar:T:Sacrificed$CardToughness\nOracle:");
    let creature = "Name:Test Nimble Wall\nManaCost:2\nTypes:Creature Wall\nPT:1/4\nOracle:Text.";
    for (lands, sacrifice) in [(3, false), (1, true), (3, true)] {
        let mut sc = scenario(&[&card, creature], lands);
        sc.card(P, Hand, NAME);
        if sacrifice {
            sc.card(P, Battlefield, "Test Nimble Wall");
        }
        let mut s = Script::new(sc.build());
        if !sacrifice {
            assert!(!s.can_cast(NAME));
            continue;
        }
        s.cast(NAME);
        if lands == 3 {
            choose(&mut s, true);
        }
        s.pay();
        assert_eq!(s.kind(), ChoiceKind::Sacrifice);
        s.respond(Response::Pick(vec![0])).pass_all();
        assert_eq!(s.st.player(P).life, 44);
        assert_eq!(s.find(P, Hand, NAME).is_some(), lands == 3);
    }
    assert!(!forge_test_blockers(&card.replace("Buyback:2", "Buyback:Sac<1/Creature>")).is_empty());
}
