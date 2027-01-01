//! D-326. See docs/rules-notes/d326-escape.md.
use card_model::{AbilityDef, AltKind, CounterKind};
use engine_core::testing::Scenario;
use engine_core::zones::Zone::{Battlefield, Exile, Graveyard, Hand};
use engine_core::{ChoiceKind, GameConfig, OptionDesc, PlayerId, Primitive, Response};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const GRANT: &str = "Name:Test Last Door\nManaCost:R\nTypes:Enchantment\n\
    S:Mode$ Continuous | Affected$ Card.YouOwn+nonLand | AffectedZone$ Graveyard | AddKeyword$ Escape:CardManaCost ExileFromGrave<3/Card.Other/other> | Description$ Text.\nOracle:Text.";
const SPARK: &str = "Name:Test Ember Salve\nManaCost:R\nTypes:Instant\n\
    A:SP$ GainLife | LifeAmount$ 3 | SpellDescription$ Text.\nOracle:Text.";
const GIANT: &str = "Name:Test Hot Giant\nManaCost:R\nTypes:Creature Giant\nPT:4/4\n\
    K:Escape:R R ExileFromGrave<2/Card.Other/other>\n\
    T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ Stay | TriggerDescription$ Text.\n\
    SVar:Stay:DB$ Sacrifice | SacValid$ Self | ConditionNotPresent$ Card.Self+escaped\nOracle:When this creature enters, sacrifice it unless it escaped.";
const RIDER: &str = "Name:Test Hot Rider\nManaCost:3 R\nTypes:Creature Knight\nPT:2/1\n\
    K:Escape:R ExileFromGrave<2/Card.Other/other>\n\
    K:etbCounter:P1P1:2:ValidCard$ Card.Self+escaped:CARDNAME escapes with two +1/+1 counters on it.\nOracle:Text.";

fn setup(extra: &[&str], lands: usize, spares: usize) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(extra, &[]),
        326,
    );
    for p in [A, B] {
        sc.library(p, "Island", 10);
    }
    for _ in 0..lands {
        sc.card(A, Battlefield, "Mountain");
    }
    for _ in 0..spares {
        sc.card(A, Graveyard, "Mountain");
    }
    sc
}
fn exiles(s: &mut Script, n: usize) {
    assert_eq!(s.kind(), ChoiceKind::ExileFromGraveyard);
    assert_eq!(s.decision().prim, Primitive::PickN { min: n, max: n });
    s.respond(Response::Pick((0..n).collect()));
}

#[test]
fn cr_702_138a_granted_cost_needs_mana_and_three_other_cards_and_can_be_reused() {
    for (mana, n) in [(0, 3), (1, 2), (2, 6)] {
        let mut sc = setup(&[GRANT, SPARK], mana, n);
        sc.card(A, Battlefield, "Test Last Door");
        let spell = sc.card(A, Graveyard, "Test Ember Salve");
        sc.card(B, Graveyard, "Test Ember Salve");
        let mut s = Script::new(sc.build());
        assert!(!s.can_cast("Test Ember Salve"));
        let options: Vec<_> = s
            .options()
            .iter()
            .filter_map(|o| {
                let OptionDesc::CastWith { card, ability, .. } = o else {
                    return None;
                };
                let AbilityDef::AlternativeCost(cost) = s.st.catalog.ability(*ability) else {
                    return None;
                };
                matches!(cost.kind, AltKind::Escape { .. }).then_some(*card)
            })
            .collect();
        if mana == 0 || n == 2 {
            assert!(options.is_empty());
            continue;
        }
        assert_eq!(options, [spell]);
        for left in [6, 3] {
            s.cast_with("Test Ember Salve").pay();
            assert_eq!(s.options().len(), left);
            assert!(!s.options().contains(&OptionDesc::Card { card: spell }));
            s.st = load_json(&save_json(&s.st)).unwrap();
            exiles(&mut s, 3);
            s.pass_all();
            assert!(s.find(A, Graveyard, "Test Ember Salve").is_some());
        }
        assert!(!s.can_cast_with("Test Ember Salve"));
        assert_eq!(s.st.player(A).life, 26);
        assert_eq!(s.st.zones.exile.len(), 6);
    }
}

#[test]
fn cr_702_138b_ordinary_cast_sacrifices_and_escape_keeps_the_permanent() {
    let mut sc = setup(&[GIANT], 3, 2);
    sc.card(A, Hand, "Test Hot Giant");
    let mut s = Script::new(sc.build());
    assert!(!s.can_cast_with("Test Hot Giant"));
    s.cast("Test Hot Giant").pay().pass_all().pass_all();
    assert!(s.find(A, Graveyard, "Test Hot Giant").is_some());
    s.cast_with("Test Hot Giant").pay();
    exiles(&mut s, 2);
    s.pass_all();
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all();
    assert!(s.find(A, Battlefield, "Test Hot Giant").is_some());
}

#[test]
fn cr_702_138c_conditional_entry_counters_and_normal_recast() {
    let mut sc = setup(&[RIDER], 5, 2);
    sc.card(A, Hand, "Test Hot Rider");
    sc.card(A, Graveyard, "Test Hot Rider");
    let mut s = Script::new(sc.build());
    s.cast("Test Hot Rider").pay().pass_all();
    let normal = s.find(A, Battlefield, "Test Hot Rider").unwrap();
    assert_eq!(s.st.object(normal).counters_of(CounterKind::PlusOne), 0);
    s.cast_with("Test Hot Rider").pay();
    exiles(&mut s, 2);
    s.pass_all();
    let escaped = *s.st.zones.battlefield.last().unwrap();
    assert_ne!(escaped, normal);
    assert_eq!(s.st.object(escaped).counters_of(CounterKind::PlusOne), 2);
}

#[test]
fn cr_702_66_graveyard_payment_cannot_spend_a_card_twice() {
    let delve = SPARK
        .replace("ManaCost:R", "ManaCost:2 R")
        .replace("A:SP", "K:Delve\nA:SP");
    for n in [4, 5] {
        let mut sc = setup(&[GRANT, &delve], 1, n);
        sc.card(A, Battlefield, "Test Last Door");
        sc.card(A, Graveyard, "Test Ember Salve");
        let mut s = Script::new(sc.build());
        assert_eq!(s.can_cast_with("Test Ember Salve"), n == 5);
        if n == 5 {
            s.cast_with("Test Ember Salve").pay();
            assert_eq!(s.kind(), ChoiceKind::Delve);
            assert_eq!(s.decision().prim, Primitive::PickN { min: 2, max: 2 });
            s.respond(Response::Pick(vec![0, 1]));
            s.pay();
            assert_eq!(s.options().len(), 3);
            exiles(&mut s, 3);
            s.pass_all();
            assert_eq!(s.st.zones.exile.len(), 5);
            assert_eq!(s.st.player(A).life, 23);
            assert!(s.find(A, Exile, "Test Ember Salve").is_none());
        }
    }
}

#[test]
fn wrong_costs_filters_and_riders_remain_blocked() {
    for bad in [
        GRANT.replace("Card.Other", "Card.Red"),
        GRANT.replace("CardManaCost", "X"),
        GRANT.replace("3/Card", "X/Card"),
        GRANT.replace("Graveyard", "Hand"),
        RIDER.replace("escaped", "escaped+YouCtrl"),
        GIANT.replace("Card.Self+escaped", "Card.Self+attackedThisTurn"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

#[test]
fn cr_601_2g_sacrificing_for_mana_can_supply_a_card_for_escape() {
    use engine_core::mana::ManaType::Red;
    let vial = "Name:Test Ember Vial\nManaCost:1\nTypes:Artifact\n\
        A:AB$ Mana | Cost$ T Sac<1/CARDNAME> | Produced$ R | SpellDescription$ Text.\nOracle:Text.";
    for n in [1, 2] {
        let mut sc = setup(&[SPARK, GRANT, vial], 1, n);
        sc.cards(A, Battlefield, &["Test Last Door", "Test Ember Vial"]);
        sc.card(A, Graveyard, "Test Ember Salve");
        let mut s = Script::new(sc.build());
        assert_eq!(s.can_cast_with("Test Ember Salve"), n == 2);
        if n == 2 {
            s.cast_with("Test Ember Salve").tap("Mountain", Red);
            assert_eq!(s.kind(), ChoiceKind::PayMana);
            s.tap("Test Ember Vial", Red);
            exiles(&mut s, 3);
            s.pass_all();
            assert_eq!(s.st.player(A).mana_pool.total(), 1);
            assert!(s.find(A, Exile, "Test Ember Vial").is_some());
        }
    }
}

#[test]
fn cr_118_10_granted_escape_and_a_filtered_additional_cost() {
    let spark = SPARK.replace(
        "LifeAmount$ 3",
        "Cost$ R ExileFromGrave<1/Creature> | LifeAmount$ 3",
    );
    for n in [2, 3] {
        let mut sc = setup(&[GRANT, &spark, RIDER], 1, n);
        sc.card(A, Battlefield, "Test Last Door");
        sc.card(A, Graveyard, "Test Ember Salve");
        let card = sc.card(A, Graveyard, "Test Hot Rider");
        let mut s = Script::new(sc.build());
        assert_eq!(s.can_cast_with("Test Ember Salve"), n == 3);
        if n == 3 {
            s.cast_with("Test Ember Salve").pay();
            assert_eq!(s.options(), &[OptionDesc::Card { card }]);
            exiles(&mut s, 1);
            assert!(!s.options().contains(&OptionDesc::Card { card }));
            exiles(&mut s, 3);
            s.pass_all();
            assert_eq!(s.st.zones.exile.len(), 4);
        }
    }
}

#[test]
fn cr_709_3_grant_applies_to_each_proposed_split_half_at_its_own_price() {
    let split = SPARK.replace(
        "Oracle:Text.",
        "AlternateMode:Split\nOracle:Text.\n\nALTERNATE\n\nName:Test Potion\nManaCost:U\nTypes:Instant\n\
        A:SP$ GainLife | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.",
    );
    let mut sc = setup(&[GRANT, &split], 1, 3);
    sc.card(A, Battlefield, "Test Last Door");
    sc.card(A, Graveyard, "Test Ember Salve // Test Potion");
    let mut s = Script::new(sc.build());
    assert!(!s.can_cast_with("Test Potion"));
    s.cast_with("Test Ember Salve").pay();
    exiles(&mut s, 3);
    s.pass_all();
    assert_eq!(s.st.player(A).life, 23);
}

#[test]
fn cr_118_6_escape_grant_distinguishes_zero_from_absent_mana_cost() {
    assert!(!forge_test_blockers(&SPARK.replace("ManaCost:R", "ManaCost:no cost")).is_empty());
    let spark = SPARK.replace("ManaCost:R", "ManaCost:0");
    let mut sc = setup(&[GRANT, &spark], 0, 3);
    sc.card(A, Battlefield, "Test Last Door");
    sc.card(A, Graveyard, "Test Ember Salve");
    let mut s = Script::new(sc.build());
    s.cast_with("Test Ember Salve");
    exiles(&mut s, 3);
    s.pass_all();
    assert_eq!(s.st.player(A).life, 23);
}

#[test]
fn cr_707_10_the_permanent_spell_copy_was_never_cast_and_did_not_escape() {
    let twin = "Name:Test Twin Blast\nManaCost:0\nTypes:Instant\n\
        A:SP$ CopySpellAbility | ValidTgts$ Creature.YouCtrl | TargetType$ Spell | SpellDescription$ Text.\nOracle:Copy target creature spell you control.";
    let mut sc = setup(&[RIDER, twin], 1, 2);
    sc.card(A, Graveyard, "Test Hot Rider");
    sc.card(A, Hand, "Test Twin Blast");
    let mut s = Script::new(sc.build());
    s.cast_with("Test Hot Rider").pay();
    exiles(&mut s, 2);
    s.cast("Test Twin Blast")
        .target("Test Hot Rider")
        .pass_all()
        .pass_all()
        .pass_all();
    let riders: Vec<_> =
        s.st.zones
            .battlefield
            .iter()
            .copied()
            .filter(|id| s.name(*id) == "Test Hot Rider")
            .collect();
    assert_eq!(riders.len(), 2);
    for id in riders {
        let obj = s.st.object(id);
        assert_eq!(
            obj.counters_of(CounterKind::PlusOne),
            if obj.is_token { 0 } else { 2 }
        );
    }
}

#[test]
fn cr_118_9a_can_choose_either_escape_cost_and_replay_the_granted_one() {
    let mut sc = setup(&[GRANT, RIDER], 4, 3);
    sc.card(A, Battlefield, "Test Last Door");
    sc.card(A, Graveyard, "Test Hot Rider");
    let mut s = Script::new(sc.build());
    let costs: Vec<_> = s
        .options()
        .iter()
        .filter_map(|o| {
            let OptionDesc::CastWith { ability, .. } = o else {
                return None;
            };
            Some(card_model::describe::ability_text(
                s.st.catalog.get(ability.card),
                s.st.catalog.ability(*ability),
            ))
        })
        .collect();
    assert_eq!(costs.len(), 2);
    assert!(costs[0].contains("Escape—{R}, Exile two other cards"));
    assert!(costs[1].contains("mana cost plus exile three other cards"));
    s.pick(
        "granted",
        |_, o| matches!(o, OptionDesc::CastWith { ability, .. } if ability.granted),
    )
    .pay();
    let mut replay = load_json(&save_json(&s.st)).unwrap();
    let output = engine_core::step(&mut replay, Response::Pick(vec![0, 1, 2])).unwrap();
    exiles(&mut s, 3);
    assert_eq!(output.next, s.next);
    assert_eq!(save_json(&replay), save_json(&s.st));
    s.pass_all();
    let id = s.find(A, Battlefield, "Test Hot Rider").unwrap();
    assert_eq!(s.st.object(id).counters_of(CounterKind::PlusOne), 2);
}

// D-1478. The type test applies only to the recipient of escape.
#[test]
fn enchantment_grant_checks_type_owner_and_zone_but_accepts_other_cards_as_payment() {
    let grant = GRANT.replace("Card.YouOwn+nonLand", "Enchantment.YouOwn");
    const GEM: &str =
        "Name:Test Gem Otter\nManaCost:R\nTypes:Enchantment Creature Otter\nPT:2/2\nOracle:";
    const CAT: &str = "Name:Test Hungry Cat\nManaCost:R\nTypes:Creature Cat\nPT:2/2\nOracle:";
    for live in [false, true] {
        let mut sc = setup(&[&grant, GEM, CAT, SPARK], 1, 1);
        let source = sc.card(A, if live { Battlefield } else { Hand }, "Test Last Door");
        let other = sc.card(B, Graveyard, "Test Gem Otter");
        let otter = sc.card(A, Graveyard, "Test Gem Otter");
        sc.cards(A, Graveyard, &["Test Hungry Cat", "Test Ember Salve"]);
        let mut s = Script::new(sc.build());
        let text = card_model::describe::rules_text(s.st.card_def(source))
            .join(" ")
            .to_lowercase();
        assert!(
            text.contains("enchantment") && text.contains("graveyard") && text.contains("escape"),
            "{text}"
        );
        let eligible: Vec<_> = s
            .options()
            .iter()
            .filter_map(|o| match o {
                OptionDesc::CastWith { card, .. } => Some(*card),
                _ => None,
            })
            .collect();
        if !live {
            assert!(eligible.is_empty());
            continue;
        }
        assert_eq!(eligible, [otter]);
        s.cast_with("Test Gem Otter").pay();
        assert_eq!(s.options().len(), 3);
        for card in [other, otter] {
            assert!(!s.options().contains(&OptionDesc::Card { card }));
        }
        s.st = load_json(&save_json(&s.st)).unwrap();
        exiles(&mut s, 3);
        s.pass_all();
        assert!(s.find(A, Battlefield, "Test Gem Otter").is_some());
        assert_eq!(s.find(B, Graveyard, "Test Gem Otter"), Some(other));
        assert_eq!(s.st.zones.exile.len(), 3);
    }
    for bad in [
        "Enchantment",
        "Enchantment.OppOwn",
        "Enchantment.YouOwn+Blue",
    ] {
        assert!(!forge_test_blockers(&grant.replace("Enchantment.YouOwn", bad)).is_empty());
    }
}
