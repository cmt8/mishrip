//! D-2123. A life price determined by the spell on resolution.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const ORCHARD: &str = "Name:Test Spark Orchard\nManaCost:2\nTypes:Enchantment\n\
T:Mode$ SpellCast | ValidCard$ Card.nonCreature | ValidActivatingPlayer$ You | TriggerZones$ Battlefield | Execute$ Make | ResolvedLimit$ 1 | TriggerDescription$ Text.\n\
SVar:Make:AB$ Token | Cost$ PayLife<X> | TokenScript$ test_spark | TokenOwner$ You | RememberTokens$ True | SubAbility$ Grow\n\
SVar:Grow:DB$ PutCounter | Defined$ Remembered | CounterType$ P1P1 | CounterNum$ X | SubAbility$ End\n\
SVar:End:DB$ Cleanup | ClearRemembered$ True\nSVar:X:TriggeredCard$CardManaCost\nOracle:You may pay life. Do this only once each turn.";
const SPARK: &str =
    "Name:Test Spark\nManaCost:no cost\nTypes:Creature Elemental\nPT:1/1\nColors:red\nOracle:";
const SUN: &str = "Name:Test Spark Light\nManaCost:X G\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ X | SpellDescription$ Text.\nSVar:X:Count$xPaid\nOracle:Text.";
const DUST: &str = "Name:Test Dust\nManaCost:0\nTypes:Artifact\nOracle:";
const STOP: &str = "Name:Test Shade\nManaCost:0\nTypes:Instant\nA:SP$ Counter | TargetType$ Spell | ValidTgts$ Card | SpellDescription$ Text.\nOracle:Text.";
const DOUBLE: &str = "Name:Test Echoing Meadow\nManaCost:2\nTypes:Enchantment\nR:Event$ CreateToken | ActiveZones$ Battlefield | ValidToken$ Card.YouCtrl | ReplaceWith$ Split | Description$ Text.\nSVar:Split:DB$ ReplaceToken | Type$ Amount\nOracle:Text.";
const FREEZE: &str = "Name:Test Still Meadow\nManaCost:3\nTypes:Enchantment\nS:Mode$ CantChangeLife | ValidPlayer$ You | Description$ Text.\nOracle:Text.";
fn setup() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::free_for_all(2),
        forge_test_catalog(
            &[ORCHARD, SUN, DUST, STOP, DOUBLE, FREEZE],
            &[("test_spark", SPARK)],
        ),
        2123,
    );
    sc.turn(A, Step::PrecombatMain);
    sc.card(A, Battlefield, "Test Spark Orchard");
    sc.cards(A, Battlefield, &["Forest"; 7]);
    sc.cards(
        A,
        Hand,
        &["Test Spark Light", "Test Spark Light", "Test Dust"],
    );
    sc.card(B, Hand, "Test Shade");
    for p in [A, B] {
        sc.library(p, "Forest", 10);
    }
    sc
}
fn marks(s: &Script) -> Vec<u32> {
    s.st.zones
        .battlefield
        .iter()
        .copied()
        .filter(|&id| s.name(id) == "Test Spark")
        .map(|id| s.st.object(id).counters_of(CounterKind::PlusOne))
        .collect()
}
fn accept(s: &mut Script, n: u32) {
    assert_eq!(s.kind(), ChoiceKind::PayUnlessCost);
    s.pick("pay for the token", |_, o| {
        if n == 0 {
            *o == OptionDesc::Accept
        } else {
            matches!(o,OptionDesc::PayCost{cost} if cost.life==n)
        }
    });
    assert_eq!(s.st.actions_taken_this_turn.len(), 1);
}
#[test]
fn cr_608_2h_countered_x_spell_keeps_its_stack_mana_value_and_both_tokens_get_counters() {
    let mut sc = setup();
    sc.card(A, Battlefield, "Test Echoing Meadow");
    let mut s = Script::new(sc.build());
    let orchard = s.find(A, Battlefield, "Test Spark Orchard").unwrap();
    let text = rules_text(s.st.card_def(orchard)).join(" ");
    assert!(
        text.contains("pay X life")
            && text.contains("that spell's mana value")
            && text.contains("put X +1/+1 counters")
            && text.contains("once each turn"),
        "{text}"
    );
    s.cast("Test Spark Light")
        .x(3)
        .pay()
        .pass()
        .cast("Test Shade")
        .target("Test Spark Light")
        .pay()
        .pass_all();
    assert!(s.find(A, Graveyard, "Test Spark Light").is_some());
    s.pass_all();
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        accept(g, 4);
        assert_eq!(g.st.player(A).life, 16);
        assert_eq!(marks(g), [4, 4]);
    }
    assert_eq!(save_json(&s.st), save_json(&saved.st));
}
#[test]
fn cr_603_2h_only_the_chosen_payment_spends_the_action_even_with_pending_triggers() {
    for pay_first in [false, true] {
        let mut s = Script::new(setup().build());
        s.cast("Test Spark Light")
            .x(2)
            .pay()
            .cast("Test Spark Light")
            .x(1)
            .pay();
        assert_eq!(s.st.stack.len(), 4);
        s.pass_all();
        if pay_first {
            accept(&mut s, 2);
        } else {
            s.pick("decline", |_, o| *o == OptionDesc::Decline);
            assert!(s.st.actions_taken_this_turn.is_empty());
        }
        s.pass_all().pass_all();
        if !pay_first {
            accept(&mut s, 3);
        }
        assert_eq!(marks(&s), [if pay_first { 2 } else { 3 }]);
        s.pass_all().cast("Test Dust").pay();
        assert_eq!(s.st.stack.len(), 1);
    }
}
#[test]
fn cr_118_5_zero_is_payable_after_a_prohibited_or_unaffordable_positive_price() {
    for fixed in [false, true] {
        let mut sc = setup();
        if fixed {
            sc.card(A, Battlefield, "Test Still Meadow");
        } else {
            sc.life(A, 2);
        }
        let mut s = Script::new(sc.build());
        s.cast("Test Spark Light").x(2).pay().pass_all();
        assert_eq!(s.kind(), ChoiceKind::Priority);
        assert!(s.st.actions_taken_this_turn.is_empty());
        s.pass_all().cast("Test Dust").pay().pass_all();
        let before = s.st.player(A).life;
        accept(&mut s, 0);
        assert_eq!(s.st.player(A).life, before);
        assert_eq!(marks(&s), [0]);
    }
}
#[test]
fn excludes_wrong_amount_recipient_and_additional_optional_choice() {
    for bad in [
        ORCHARD.replace("CardManaCost", "CardPower"),
        ORCHARD.replace("CounterNum$ X", "CounterNum$ 1"),
        ORCHARD.replace("Defined$ Remembered", "Defined$ Self"),
        ORCHARD.replace(
            "ResolvedLimit$ 1",
            "ResolvedLimit$ 1 | OptionalDecider$ You",
        ),
        ORCHARD.replace("TokenOwner$ You", "TokenOwner$ Opponent"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
