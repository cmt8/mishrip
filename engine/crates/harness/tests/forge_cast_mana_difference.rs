//! D-1143. Cast payments and mana value. Invented cards only.
use card_model::describe::rules_text;
use engine_core::{GameConfig, OptionDesc, PlayerId, testing::Scenario, zones::Zone::*};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const WATCH: &str = "Name:Test Bargain Clerk\nManaCost:2\nTypes:Artifact\n\
 S:Mode$ ReduceCost | ValidCard$ Fox,Wolf,Rabbit | Type$ Spell | Activator$ You | Amount$ 1\n\
 T:Mode$ SpellCast | ValidCard$ Card | ValidActivatingPlayer$ You | Execute$ Tax | TriggerZones$ Battlefield | ValidSAonCard$ Spell.ManaSpent LTX | TriggerDescription$ Text.\n\
 SVar:Tax:DB$ LoseLife | ValidTgts$ Opponent | LifeAmount$ SVar$Value/Minus.Paid\n\
 SVar:X:Count$CardManaCost\nSVar:Value:TriggeredCard$CardManaCost\nSVar:Paid:TriggeredCard$CastTotalManaSpent\nOracle:Text.";
const FOX: &str = "Name:Test Young Runner\nManaCost:3\nTypes:Creature Fox\nPT:1/2\nOracle:";
const OFFER: &str = "Name:Test Local Offer\nManaCost:4\nTypes:Instant\n\
 S:Mode$ AlternativeCost | ValidSA$ Spell.Self | EffectZone$ All | Cost$ 0 | Description$ Text.\n\
 A:SP$ GainLife | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";
const STOP: &str = "Name:Test End Sale\nManaCost:0\nTypes:Instant\n\
 A:SP$ Counter | TargetType$ Spell | ValidTgts$ Card | SpellDescription$ Text.\nOracle:Text.";

fn game(watch: &str, fox: &str, offer: &str, owner: PlayerId) -> Script {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[watch, fox, offer, STOP], &[]),
        1143,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 12);
        sc.cards(p, Battlefield, &["Forest"; 6]);
        sc.card(p, Hand, "Test Local Offer");
    }
    sc.card(owner, Battlefield, "Test Bargain Clerk");
    sc.card(A, Hand, "Test Young Runner");
    sc.card(B, Hand, "Test End Sale");
    Script::new(sc.build())
}

#[test]
fn the_printed_discount_is_counted_only_on_matching_spells() {
    for (kind, discount) in [("Fox", 1), ("Wolf", 1), ("Rabbit", 1), ("Bear", 0)] {
        let mut s = game(WATCH, &FOX.replace("Fox", kind), OFFER, A);
        let id = s.find(A, Battlefield, "Test Bargain Clerk").unwrap();
        let text = rules_text(s.st.card_def(id)).join(" ");
        assert!(
            text.contains("was less than its mana value")
                && text.contains("the difference between"),
            "{text}"
        );
        s.cast("Test Young Runner").pay();
        if discount > 0 {
            s.target_player(B).pass_all();
        }
        assert_eq!(s.st.stack.len(), 1);
        assert_eq!(s.st.player(B).life, 40 - discount);
    }
}

#[test]
fn announced_x_and_payment_stay_with_the_cast_after_a_counter_and_reload() {
    let mut s = game(
        &WATCH.replace("Amount$ 1", "Amount$ 2"),
        &FOX.replace("ManaCost:3", "ManaCost:X G"),
        OFFER,
        A,
    );
    s.cast("Test Young Runner").x(4).pay().target_player(B);
    let facts = s.st.stack.last().unwrap().facts;
    assert_eq!(
        (facts.spell_mana_value, facts.spell_payment.total()),
        (5, 3)
    );
    s.pass()
        .cast("Test End Sale")
        .target("Test Young Runner")
        .pay()
        .pass_all();
    let mut restored = Script::new(load_json(&save_json(&s.st)).unwrap());
    s.pass_all();
    restored.pass_all();
    assert_eq!(s.st.state_hash(), restored.st.state_hash());
    assert_eq!(s.st.player(B).life, 38);
    assert!(s.st.stack.is_empty());
}

#[test]
fn paying_an_alternative_cost_still_includes_any_mana_paid_for_kicker() {
    for (kick, loss) in [(0, 4), (2, 2), (4, 0), (5, 0)] {
        let offer = if kick == 0 {
            OFFER.into()
        } else {
            OFFER.replace("Types:Instant", &format!("Types:Instant\nK:Kicker:{kick}"))
        };
        let mut s = game(WATCH, FOX, &offer, A);
        s.cast_with("Test Local Offer");
        if kick > 0 {
            s.pick("kick", |_, o| matches!(o, OptionDesc::PayCost { .. }));
        }
        s.pay();
        if loss > 0 {
            s.target_player(B).pass_all();
        }
        assert_eq!(s.st.player(B).life, 40 - loss);
        assert_eq!(s.st.stack.len(), 1);
    }
}

#[test]
fn caster_scope_and_fixed_thresholds() {
    let mut s = game(WATCH, FOX, OFFER, B);
    s.cast_with("Test Local Offer").pay().pass_all();
    assert_eq!(s.st.player(A).life, 41);
    let watcher = WATCH.replace(" | ValidActivatingPlayer$ You", "").replace(
        "LoseLife | ValidTgts$ Opponent | LifeAmount$ SVar$Value/Minus.Paid",
        "GainLife | LifeAmount$ 1",
    );
    let mut s = game(&watcher, FOX, OFFER, B);
    s.cast_with("Test Local Offer").pay().pass_all();
    assert_eq!(s.st.player(B).life, 41);
    let threshold = watcher.replace("LTX", "GE4");
    for (alt, life) in [(true, 40), (false, 41)] {
        let mut s = game(&threshold, FOX, OFFER, B);
        if alt {
            s.cast_with("Test Local Offer");
        } else {
            s.cast("Test Local Offer");
        }
        s.pay().pass_all();
        assert_eq!(s.st.player(B).life, life);
    }
}

#[test]
fn ambiguous_payments_and_different_operands_stay_blocked() {
    for bad in [
        WATCH.replace("ValidSAonCard", "ValidSA"),
        WATCH.replace("SpellCast", "SpellCastOrCopy"),
        WATCH.replace("Count$CardManaCost", "Count$CardPower"),
        WATCH.replace("TriggeredCard$CardManaCost", "Count$CardManaCost"),
        WATCH.replace("TriggeredCard$CastTotalManaSpent", "TriggeredCard$Converge"),
        WATCH.replace("LTX", "LTX | ValidSA$ Spell.ManaSpent EQ0"),
        WATCH.replace("LTX", "LTX | Metalcraft$ True"),
        WATCH.replace("LTX", "LTY"),
        WATCH.replace("SVar$Value/Minus.Paid", "SVar$Paid/Minus.Value"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
