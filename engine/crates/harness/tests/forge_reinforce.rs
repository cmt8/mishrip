//! D-2022. Announce and target before discarding the source.
use card_model::{CounterKind::PlusOne, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, Response, testing::Scenario, turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Mist Beacon";
const BEACON: &str = "Name:Test Mist Beacon\nManaCost:5 G\nTypes:Creature Bird\nPT:3/3\nK:Reinforce:2:1 G\nOracle:Text.";
const VARIABLE: &str = "Name:Test Mist Wave\nManaCost:0\nTypes:Instant\nA:SP$ GainLife | Defined$ You | LifeAmount$ 1 | SpellDescription$ Text.\nK:Reinforce:X:X G\nOracle:Text.";
const MOTH: &str = "Name:Test Glass Moth\nManaCost:2\nTypes:Creature Insect\nPT:1/1\nOracle:";
const HIDE: &str = "Name:Test Mist Cover\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Battlefield | Destination$ Hand | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const EXILE: &str = "Name:Test Mist Drain\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Graveyard | Destination$ Exile | ValidTgts$ Card | SpellDescription$ Text.\nOracle:Text.";
const CYCLING: &str = "Name:Test Cycling Wheel\nManaCost:1\nTypes:Artifact\nS:Mode$ ReduceCost | ValidCard$ Card | ValidSpell$ Activated.Cycling | Activator$ You | Amount$ 1 | Description$ Text.\nOracle:Text.";

fn setup(green: usize) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[BEACON, VARIABLE, MOTH, HIDE, EXILE, CYCLING], &[]),
        2022,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    sc.turn(A, Step::Upkeep);
    for _ in 0..green {
        sc.card(A, Battlefield, "Forest");
    }
    sc.card(A, Hand, NAME);
    sc
}

#[test]
fn requires_target_and_full_price_in_hand() {
    for (mana, target) in [(1, true), (2, false), (2, true)] {
        let mut sc = setup(mana);
        sc.card(A, Battlefield, "Test Cycling Wheel");
        if target {
            sc.card(B, Battlefield, "Test Glass Moth");
        }
        let mut s = Script::new(sc.build());
        let card = s.find(A, Hand, NAME).unwrap();
        let text = rules_text(s.st.card_def(card)).join(" ");
        assert!(
            text.contains("{1}{G}")
                && text.to_lowercase().contains("discard this card")
                && text.contains("target creature"),
            "{text}"
        );
        let can = mana == 2 && target;
        assert_eq!(
            s.has(|_, o| matches!(o,OptionDesc::ActivateAbility{source,..} if *source==card)),
            can
        );
        if can {
            s.activate(NAME).target("Test Glass Moth").pay();
            assert_eq!(s.kind(), ChoiceKind::Priority);
            assert!(s.find(A, Graveyard, NAME).is_some());
            s.pass_all();
            let moth = s.find(B, Battlefield, "Test Glass Moth").unwrap();
            assert_eq!(s.st.object(moth).counters_of(PlusOne), 2);
        }
    }
}
#[test]
fn x_belongs_to_the_ability_even_when_the_card_leaves_the_graveyard() {
    let mut sc = setup(4);
    sc.cards(A, Hand, &["Test Mist Wave", "Test Mist Drain"]);
    let moth = sc.card(A, Battlefield, "Test Glass Moth");
    let mut s = Script::new(sc.build());
    s.activate("Test Mist Wave");
    assert!(engine_core::step(&mut s.st, Response::Number(4)).is_err());
    s.x(3).target_object(moth).pay();
    s.cast("Test Mist Drain")
        .target("Test Mist Wave")
        .pass_all();
    assert!(s.find(A, Exile, "Test Mist Wave").is_some());
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.pass_all();
        assert_eq!(g.st.object(moth).counters_of(PlusOne), 3);
        assert_eq!(g.st.player(A).life, 40);
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
#[test]
fn losing_the_target_does_not_refund_the_discard() {
    let mut sc = setup(2);
    let moth = sc.card(A, Battlefield, "Test Glass Moth");
    sc.card(A, Hand, "Test Mist Cover");
    let mut s = Script::new(sc.build());
    s.activate(NAME)
        .target_object(moth)
        .pay()
        .cast("Test Mist Cover")
        .target_object(moth)
        .pass_all()
        .pass_all();
    assert!(s.find(A, Graveyard, NAME).is_some());
    assert!(s.find(A, Hand, "Test Glass Moth").is_some());
    assert!(s.st.stack.is_empty());
}
#[test]
fn reject_missing_prices_unbound_x_and_extra_fields() {
    for text in ["1", "0:1 G", "X:1 G", "1:X G", "1:1 G:Other", "2:T"] {
        let bad = BEACON.replace("2:1 G", text);
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
