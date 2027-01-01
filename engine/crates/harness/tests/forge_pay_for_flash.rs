//! Additional costs that allow a spell to be cast at instant speed.

use card_model::{OptionalCostKind::PayForFlash, describe::rules_text};
use engine_core::{
    ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, Response, layers::chars,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Quick Study";
const SPELL: &str = "Name:Test Quick Study\nManaCost:U\nTypes:Sorcery\nK:MayFlashCost:2\nA:SP$ GainLife | LifeAmount$ 3 | SpellDescription$ Text.\nOracle:You may pay more to cast this at instant timing.";
const TAX: &str = "Name:Test Cost Seal\nManaCost:1\nTypes:Artifact\nS:Mode$ RaiseCost | Type$ Spell | Activator$ Opponent | Amount$ 1\nOracle:Text.";
const REDUCE: &str = "Name:Test Open Book\nManaCost:2\nTypes:Enchantment\nS:Mode$ ReduceCost | Type$ Spell | ValidCard$ Sorcery | Activator$ You | Amount$ 2\nOracle:Text.";
const STOP: &str = "Name:Test Quiet Study\nManaCost:2\nTypes:Enchantment\nS:Mode$ CantBeCast | ValidCard$ Card | Caster$ Opponent | OnlySorcerySpeed$ True | Description$ Text.\nOracle:Text.";
const GRANT: &str = "Name:Test Loose Pages\nManaCost:2\nTypes:Enchantment\nS:Mode$ CastWithFlash | ValidCard$ Card | ValidSA$ Spell | Caster$ You | Description$ Text.\nOracle:Text.";
const FLYER: &str = "Name:Test Roost\nManaCost:2\nTypes:Artifact Creature Bird\nPT:1/1\nK:Flying\nA:AB$ Mana | Cost$ T | Produced$ U | SpellDescription$ Text.\nOracle:Text.";

fn setup(step: Step, spell: &str, lands: usize) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[spell, TAX, REDUCE, STOP, GRANT, FLYER], &[]),
        2012,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    sc.turn(A, step);
    sc.card(A, Hand, NAME);
    sc.cards(A, Battlefield, &vec!["Island"; lands]);
    sc
}

#[test]
fn instant_timing_commits_the_price_but_does_not_give_flash() {
    let sc = setup(Step::Upkeep, SPELL, 2);
    assert!(!Script::new(sc.build()).can_cast(NAME));
    let sc = setup(Step::Upkeep, SPELL, 3);
    let mut s = Script::new(sc.build());
    let id = s.find(A, Hand, NAME).unwrap();
    let text = rules_text(s.st.card_def(id)).join(" ");
    assert!(
        text.contains("as though it had flash") && text.contains("pay {2}"),
        "{text}"
    );
    s.cast(NAME);
    assert_eq!(s.kind(), ChoiceKind::PayMana);
    s.st = load_json(&save_json(&s.st)).unwrap();
    s.pay();
    assert_eq!(s.st.stack[0].optional, Some(PayForFlash));
    assert_eq!(
        s.count(|e| matches!(e, Event::AdditionalCostChosen { .. })),
        1
    );
    let c = chars(&s.st, s.st.stack[0].id);
    assert_eq!(c.mana_value(), 1);
    assert!(!c.has(card_model::Keyword::Flash));
    assert_eq!(
        s.st.zones
            .battlefield
            .iter()
            .filter(|&&id| s.st.object(id).tapped)
            .count(),
        3
    );
    s.pass_all();
    assert_eq!(s.st.player(A).life, 43);
}

#[test]
fn other_timing_permissions_leave_the_extra_payment_optional() {
    for (step, pay) in [(Step::Upkeep, false), (Step::PrecombatMain, true)] {
        let mut sc = setup(step, SPELL, 3);
        if step == Step::Upkeep {
            sc.card(A, Battlefield, "Test Loose Pages");
        }
        let mut s = Script::new(sc.build());
        s.cast(NAME);
        assert_eq!(s.kind(), ChoiceKind::PayOptionalCost(PayForFlash));
        s.pick("price", |_, o| {
            matches!(o, OptionDesc::PayCost { .. }) == pay
        })
        .pay();
        assert_eq!(s.st.stack[0].optional, pay.then_some(PayForFlash));
        assert_eq!(
            s.st.zones
                .battlefield
                .iter()
                .filter(|&&id| s.st.object(id).tapped)
                .count(),
            if pay { 3 } else { 1 }
        );
    }
    let mut sc = setup(Step::Upkeep, SPELL, 3);
    sc.card(B, Battlefield, "Test Quiet Study");
    assert!(!Script::new(sc.build()).can_cast(NAME));
}

#[test]
fn the_total_includes_taxes_then_reductions_and_x() {
    let variable = SPELL
        .replace("ManaCost:U", "ManaCost:X U")
        .replace("LifeAmount$ 3", "LifeAmount$ X")
        .replace("Oracle:", "SVar:X:Count$xPaid\nOracle:");
    for lands in [1, 3] {
        let mut sc = setup(Step::Upkeep, &variable, lands);
        sc.card(A, Battlefield, "Test Open Book");
        sc.card(B, Battlefield, "Test Cost Seal");
        let mut s = Script::new(sc.build());
        if lands == 1 {
            assert!(!s.can_cast(NAME));
            continue;
        }
        s.cast(NAME).x(1).pay().pass_all();
        assert_eq!(s.st.player(A).life, 41);
    }
}

#[test]
fn payment_reserves_the_required_untapped_creatures() {
    let spell = SPELL.replace(
        "MayFlashCost:2",
        "MayFlashCost:tapXType<2/Creature.withFlying>",
    );
    for count in [1, 2, 3] {
        let mut sc = setup(Step::Upkeep, &spell, 0);
        let birds = sc.cards(A, Battlefield, &vec!["Test Roost"; count]);
        sc.card(B, Battlefield, "Test Roost");
        let mut s = Script::new(sc.build());
        if count < 3 {
            assert!(!s.can_cast(NAME));
            continue;
        }
        s.cast(NAME).pay();
        assert_eq!(s.kind(), ChoiceKind::TapForCost);
        assert_eq!(s.options().len(), 2);
        s.respond(Response::Pick(vec![0, 1]));
        assert!(birds.iter().all(|&id| s.st.object(id).tapped));
        assert_eq!(s.st.stack[0].optional, Some(PayForFlash));
    }
}

#[test]
fn reject_ambiguous_or_unimplemented_flash_payments() {
    for bad in [
        SPELL.replace("MayFlashCost:2", "MayFlashCost:X"),
        SPELL.replace("MayFlashCost:2", "MayFlashCost:0"),
        SPELL.replace("MayFlashCost:2", "MayFlashCost:Sac<1/Creature>"),
        SPELL.replace("MayFlashCost:2", "MayFlashCost:2\nK:Kicker:2"),
        SPELL.replace("MayFlashCost:2", "MayFlashCost:2\nK:MayFlashCost:1"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
