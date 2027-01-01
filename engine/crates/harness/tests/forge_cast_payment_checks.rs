//! D-340. Invented games in docs/rules-notes/d340-cast-payment-checks.md.
use engine_core::{GameConfig, PlayerId, testing::Scenario, zones::Zone::*};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);

const WATCH: &str = "Name:Test Toll Station\nManaCost:2\nTypes:Artifact\n\
 T:Mode$ SpellCast | ValidCard$ Sorcery | ValidActivatingPlayer$ You | TriggerZones$ Battlefield | ValidSA$ Spell.ManaSpent GE3 | Execute$ Payoff | TriggerDescription$ Text.\n\
 SVar:Payoff:DB$ GainLife | LifeAmount$ 5\nOracle:Text.";
const SPELL: &str = "Name:Test Passage\nManaCost:3\nTypes:Sorcery\nA:SP$ GainLife | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";
const DISCOUNT: &str = "Name:Test Permit\nManaCost:0\nTypes:Artifact\nS:Mode$ ReduceCost | Type$ Spell | ValidCard$ Sorcery | Activator$ You | Amount$ 1\nOracle:Text.";
const STOP: &str = "Name:Test Roadblock\nManaCost:0\nTypes:Instant\nA:SP$ Counter | TargetType$ Spell | ValidTgts$ Card | SpellDescription$ Text.\nOracle:Text.";
const ECHO: &str = "Name:Test Second Passage\nManaCost:0\nTypes:Instant\nA:SP$ CopySpellAbility | ValidTgts$ Instant,Sorcery | TargetType$ Spell | SpellDescription$ Text.\nOracle:Text.";

fn setup(watch: &str, watcher: PlayerId, discount: usize) -> Script {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[watch, SPELL, DISCOUNT, STOP, ECHO], &[]),
        340,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 12);
    }
    sc.card(watcher, Battlefield, "Test Toll Station");
    for _ in 0..discount {
        sc.card(A, Battlefield, "Test Permit");
    }
    sc.cards(A, Battlefield, &["Forest", "Forest", "Mountain"]);
    sc.cards(A, Hand, &["Test Passage", "Test Second Passage"]);
    sc.card(B, Hand, "Test Roadblock");
    Script::new(sc.build())
}

#[test]
fn discount_changes_the_payment_but_not_mana_value() {
    for (discount, triggers) in [(0, true), (1, false)] {
        let mut s = setup(WATCH, A, discount);
        s.cast("Test Passage").pay();
        assert_eq!(s.st.stack.len(), 1 + usize::from(triggers));
        if triggers {
            let facts = s.st.stack.last().unwrap().facts;
            assert_eq!(facts.spell_payment.total(), 3);
            assert_eq!(facts.spell_mana_value, 3);
            s.pass_all();
        }
        s.pass_all();
        assert_eq!(s.st.player(A).life, if triggers { 46 } else { 41 });
    }
}

#[test]
fn a_nonzero_cost_can_be_reduced_to_zero_and_trigger_a_counter() {
    let text = WATCH
        .replace("GE3", "EQ0")
        .replace(
            "GainLife | LifeAmount$ 5",
            "Counter | Defined$ TriggeredSpellAbility",
        )
        .replace("Player$ You", "Player$ Opponent");
    for (who, discount, triggers) in [(B, 3, true), (A, 3, false), (B, 2, false)] {
        let mut s = setup(&text, who, discount);
        s.cast("Test Passage").pay();
        assert_eq!(s.st.stack.len(), 1 + usize::from(triggers));
        if triggers {
            let facts = s.st.stack.last().unwrap().facts;
            assert_eq!(facts.spell_payment.total(), 0);
            assert_eq!(facts.spell_mana_value, 3);
        }
        s.pass_all();
        assert!(s.st.stack.is_empty());
        assert_eq!(s.st.player(A).life, if triggers { 40 } else { 41 });
    }
}

#[test]
fn the_cast_payment_survives_a_counter_and_a_reload() {
    let mut s = setup(WATCH, A, 0);
    s.cast("Test Passage")
        .pay()
        .pass()
        .cast("Test Roadblock")
        .target("Test Passage")
        .pay()
        .pass_all();
    assert_eq!(s.st.stack.len(), 1);
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    let i = s.events.len();
    s.pass_all();
    saved.pass_all();
    assert_eq!(s.events[i..], saved.events);
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
    assert_eq!(s.st.player(A).life, 45);
}

#[test]
fn a_direct_copy_is_not_a_free_cast() {
    let mut s = setup(&WATCH.replace("GE3", "EQ0"), A, 0);
    s.cast("Test Passage")
        .pay()
        .cast("Test Second Passage")
        .target("Test Passage")
        .pay()
        .pass_all();
    assert_eq!(s.st.stack.len(), 2);
    s.pass_all().pass_all();
    assert_eq!(s.st.player(A).life, 42);
}

#[test]
fn payment_of_other_abilities_and_unsupported_filters_stay_blocked() {
    for bad in [
        WATCH.replace("SpellCast |", "SpellCastOrCopy |"),
        WATCH.replace("Spell.ManaSpent", "Spell.ManaSpentBy"),
        WATCH.replace("Spell.ManaSpent", "Activated.ManaSpent"),
        WATCH.replace("GE3", "GTX"),
        WATCH.replace("GE3", "GE3+Kicked"),
        WATCH.replace("GE3", "GE3 | ActivatorThisTurnCast$ EQ2"),
        WATCH.replace("GE3", "GE3 | Metalcraft$ True"),
        WATCH.replace("GE3", "GE3 | Secondary$ True"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
