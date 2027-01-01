//! D-506. See docs/rules-notes/d506-spell-cost-increases.md.
use engine_core::mana::ManaType::Green;
use engine_core::testing::Scenario;
use engine_core::turn::Step;
use engine_core::zones::Zone::{Battlefield, Command, Hand};
use engine_core::{Event, GameConfig, OptionDesc, PlayerId, player_view};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const TAX: &str = "Name:Test Gate Toll\nManaCost:2\nTypes:Enchantment\n\
S:Mode$ RaiseCost | Activator$ Opponent | Type$ Spell | Amount$ 1 | Description$ Text.\nOracle:Text.";
const COUPON: &str = "Name:Test Gift Check\nManaCost:0\nTypes:Instant\n\
A:SP$ Draw | NumCards$ 1 | SubAbility$ Use | SpellDescription$ Text.\n\
SVar:Use:DB$ Play | Valid$ Card.nonLand+YouOwn | ValidSA$ Spell.cmcLE2 | ValidZone$ Hand | WithoutManaCost$ True | Amount$ 1 | Controller$ You | Optional$ True\nOracle:Text.";
const CHARM: &str = "Name:Test Jewel Seal\nManaCost:0\nTypes:Artifact Enchantment\nOracle:";
const WARDEN: &str =
    "Name:Test Toll Warden\nManaCost:0\nTypes:Legendary Creature Human\nPT:1/1\nOracle:";
const REBATE: &str = "Name:Test Jewel Discount\nManaCost:1\nTypes:Artifact\n\
S:Mode$ ReduceCost | ValidCard$ Artifact | Type$ Spell | Activator$ You | Amount$ 1 | Description$ Text.\nOracle:Text.";
fn scene(tax: &str, owner: PlayerId) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[tax, CHARM, COUPON, WARDEN, REBATE], &[]),
        506,
    );
    for p in [A, B, C] {
        sc.library(p, "Forest", 10);
    }
    sc.card(owner, Battlefield, "Test Gate Toll");
    sc.turn(A, Step::PrecombatMain);
    sc
}
#[test]
fn cr_601_2f_each_ability_once_before_reductions() {
    let toll = TAX.replace(
        "Type$ Spell",
        "ValidCard$ Artifact,Enchantment | Type$ Spell",
    );
    let mut sc = scene(&toll, B);
    sc.card(C, Battlefield, "Test Gate Toll");
    sc.card(A, Battlefield, "Test Jewel Discount");
    sc.card(A, Battlefield, "Forest");
    sc.cards(A, Hand, &["Test Jewel Seal", "Test Gift Check"]);
    let mut s = Script::new(sc.build());
    assert!(s.can_cast("Test Gift Check"));
    s.cast("Test Jewel Seal");
    assert!(player_view(&s.st, C).decision.is_none());
    let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut replay] {
        g.tap("Forest", Green);
        assert_eq!(g.st.object(g.st.stack[0].id).spent_to_cast.total(), 1);
        assert_eq!(
            g.count(|e| matches!(
                e,
                Event::SpellCast {
                    player: A,
                    tax: 0,
                    ..
                }
            )),
            1
        );
    }
    assert_eq!(save_json(&s.st), save_json(&replay.st));
}
#[test]
fn cr_601_2a_caster_and_active_player_are_distinct_in_multiplayer() {
    let any = TAX.replace("Activator$ Opponent", "Activator$ Player.!Active");
    let yours = TAX.replace("Type$ Spell", "ValidSpell$ Spell | Condition$ PlayerTurn");
    for (rule, owner, allowed) in [
        (&any, B, [true, false, false]),
        (&yours, B, [true, true, true]),
        (&yours, A, [true, false, false]),
    ] {
        let mut sc = scene(rule, owner);
        for p in [A, B, C] {
            sc.card(p, Hand, "Test Gift Check");
        }
        let mut s = Script::new(sc.build());
        for legal in allowed {
            assert_eq!(s.can_cast("Test Gift Check"), legal);
            s.pass();
        }
    }
}

#[test]
fn cr_118_9d_casting_without_paying_a_mana_cost_still_requires_the_increase() {
    let toll = TAX.replace("Type$ Spell", "ValidCard$ Artifact | Type$ Spell");
    for forest in [false, true] {
        let mut sc = scene(&toll, B);
        sc.cards(A, Hand, &["Test Gift Check", "Test Jewel Seal"]);
        if forest {
            sc.card(A, Battlefield, "Forest");
        }
        let mut s = Script::new(sc.build());
        s.cast("Test Gift Check").pass_all();
        assert_eq!(s.has(|_, o| matches!(o, OptionDesc::Card { .. })), forest);
        if forest {
            s.pick("cast", |_, o| matches!(o, OptionDesc::Card { .. }))
                .pay();
            assert_eq!(
                s.count(|e| matches!(
                    e,
                    Event::ManaPaid {
                        player: A,
                        amount: 1,
                        ..
                    }
                )),
                1
            );
            s.pass_all();
            assert!(s.find(A, Battlefield, "Test Jewel Seal").is_some());
        }
    }
}
#[test]
fn cr_903_8_record_commander_tax_separately_and_lock_before_mana_abilities() {
    let toll=TAX.replace("Activator$ Opponent | ","").replace("Oracle:Text.","A:AB$ Mana | Cost$ T Sac<1/CARDNAME/this permanent> | Produced$ G | SpellDescription$ Text.\nOracle:Text.");
    let mut sc = scene(&toll, A);
    sc.commander(A, Command, "Test Toll Warden");
    let mut s = Script::new(sc.build());
    s.cast("Test Toll Warden").tap("Test Gate Toll", Green);
    assert_eq!(
        s.count(|e| matches!(
            e,
            Event::SpellCast {
                player: A,
                tax: 0,
                ..
            }
        )),
        1
    );
    assert_eq!(s.st.object(s.st.stack[0].id).spent_to_cast.total(), 1);
    assert_eq!(
        engine_core::layers::chars(&s.st, s.st.stack[0].id).mana_value(),
        0
    );
}
#[test]
fn cr_601_2a_noncreature_spells_only() {
    let toll = TAX.replace("Activator$ Opponent", "ValidCard$ Card.nonCreature");
    let mut sc = scene(&toll, A);
    sc.cards(
        A,
        Hand,
        &["Test Toll Warden", "Test Jewel Seal", "Test Gift Check"],
    );
    let s = Script::new(sc.build());
    assert!(s.can_cast("Test Toll Warden"));
    assert!(!s.can_cast("Test Jewel Seal") && !s.can_cast("Test Gift Check"));
}
#[test]
fn reject_unsupported_conditions_or_prices() {
    // D-884 supports a tax for targeting the source. The gameplay
    // checks in forge_target_taxes cover when the price applies.
    let source = TAX.replace("Type$ Spell", "Type$ Spell | ValidTarget$ Card.Self");
    assert!(forge_test_blockers(&source).is_empty());
    for bad in [
        TAX.replace(
            "Activator$ Opponent",
            "Activator$ Player.!Active | Condition$ PlayerTurn",
        ),
        TAX.replace("Amount$ 1", "Amount$ X | Relative$ True"),
        TAX.replace("Type$ Spell", "Type$ Activated"),
        TAX.replace("Type$ Spell", "Type$ Spell | ValidTarget$ Card.Other"),
        TAX.replace("Type$ Spell", "Type$ Spell | ValidCard$ Card.NamedCard"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

#[test]
fn cr_205_2b_a_spell_with_the_excluded_type_is_exempt_from_every_matching_tax() {
    let toll = TAX.replace("Activator$ Opponent", "ValidCard$ Card.nonArtifact");
    for n in [0, 1, 2] {
        let mut sc = scene(&toll, A);
        let source = sc.card(C, Battlefield, "Test Gate Toll");
        for _ in 0..n {
            sc.card(A, Battlefield, "Forest");
        }
        sc.cards(
            A,
            Hand,
            &["Test Gift Check", "Test Jewel Seal", "Test Toll Warden"],
        );
        let mut s = Script::new(sc.build());
        let text = card_model::describe::rules_text(s.st.card_def(source)).join(" ");
        assert!(text.contains("Nonartifact spells cost {1} more"), "{text}");
        assert!(s.can_cast("Test Jewel Seal")); // Artifact enchantment.
        assert_eq!(s.can_cast("Test Gift Check"), n == 2);
        assert_eq!(s.can_cast("Test Toll Warden"), n == 2);
        if n == 2 {
            s.cast("Test Toll Warden").pay();
            let spell = s.st.stack[0].id;
            assert_eq!(s.st.object(spell).spent_to_cast.total(), 2);
            assert_eq!(engine_core::layers::chars(&s.st, spell).mana_value(), 0);
        }
    }
}
#[test]
fn a_type_exemption_keeps_the_caster_scope_and_rejects_unsupported_filters() {
    let toll = TAX.replace("Type$ Spell", "Type$ Spell | ValidCard$ Card.nonInstant");
    for owner in [A, B] {
        let mut sc = scene(&toll, owner);
        sc.cards(A, Hand, &["Test Gift Check", "Test Toll Warden"]);
        let s = Script::new(sc.build());
        assert!(s.can_cast("Test Gift Check"));
        assert_eq!(s.can_cast("Test Toll Warden"), owner == A);
    }
    for filter in [
        "nonLand",
        "nonArtifact+nonInstant",
        "nonDragon",
        "nonArtifact,Creature",
    ] {
        assert!(
            !forge_test_blockers(&toll.replace("nonInstant", filter)).is_empty(),
            "{filter}"
        );
    }
}
