//! D-525. See docs/rules-notes/d525-loyalty-timing.md.
use engine_core::testing::Scenario;
use engine_core::turn::Step;
use engine_core::zones::Zone::{Battlefield, Hand};
use engine_core::{GameConfig, ObjectId, OptionDesc, PlayerId};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const WALKER: &str = "Name:Test Shadow Walker\nManaCost:2\nTypes:Legendary Planeswalker Ajani\nLoyalty:3\n\
S:Mode$ CastWithFlash | ValidCard$ Card.Self | ValidSA$ Activated.Loyalty | Caster$ You | Description$ Text.\n\
A:AB$ GainLife | Cost$ AddCounter<1/LOYALTY> | Planeswalker$ True | LifeAmount$ 2 | SpellDescription$ Text.\n\
A:AB$ Draw | Cost$ SubCounter<2/LOYALTY> | Planeswalker$ True | NumCards$ 1 | SpellDescription$ Text.\nOracle:Text.";
const OTHER: &str = "Name:Test Day Walker\nManaCost:2\nTypes:Legendary Planeswalker Jace\nLoyalty:2\n\
A:AB$ GainLife | Cost$ AddCounter<1/LOYALTY> | Planeswalker$ True | LifeAmount$ 3 | SpellDescription$ Text.\nOracle:Text.";
const SPELL: &str = "Name:Test Thought\nManaCost:0\nTypes:Instant\nA:SP$ Draw | NumCards$ 1 | SpellDescription$ Text.\nOracle:Text.";
fn offered(s: &Script, id: ObjectId) -> usize {
    s.options()
        .iter()
        .filter(|o| matches!(o,OptionDesc::ActivateAbility{source,..}if *source==id))
        .count()
}

#[test]
fn cr_606_3_respond_to_an_opponent_only_once_with_this_permanent() {
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(&[WALKER, OTHER, SPELL], &[]),
        525,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    sc.turn(B, Step::PrecombatMain);
    let walker = sc.card(A, Battlefield, "Test Shadow Walker");
    let other = sc.card(A, Battlefield, "Test Day Walker");
    sc.counters(walker, card_model::CounterKind::LOYALTY, 3);
    sc.counters(other, card_model::CounterKind::LOYALTY, 2);
    sc.card(B, Hand, "Test Thought");
    let mut s = Script::new(sc.build());
    s.cast("Test Thought").pay().pass();
    assert_eq!(offered(&s, walker), 2);
    assert_eq!(offered(&s, other), 0);
    s.activate("Test Shadow Walker");
    assert_eq!(s.st.stack.len(), 2);
    let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut replay] {
        g.pass_all();
        assert_eq!(g.st.player(A).life, 22);
        g.pass();
        assert_eq!(offered(g, walker), 0);
        assert_eq!(offered(g, other), 0);
    }
    assert_eq!(save_json(&s.st), save_json(&replay.st));
}

#[test]
fn reject_other_activation_scopes() {
    for text in [
        WALKER.replace("Card.Self", "Card"),
        WALKER.replace("Caster$ You", "Caster$ Opponent"),
        WALKER.replace("Activated.Loyalty", "Activated.Other"),
    ] {
        assert!(!forge_test_blockers(&text).is_empty(), "{text}");
    }
}
