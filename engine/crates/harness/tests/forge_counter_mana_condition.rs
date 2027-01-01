//! D-1431. See docs/rules-notes/d1431-counter-mana-condition.md.
use card_model::{CounterKind::PlusOne, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, testing::Scenario, turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const WIND: &str = "Name:Test Iris Wind\nManaCost:X U\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ X | SpellDescription$ Text.\nSVar:X:Count$xPaid\nOracle:Text.";
const FOX: &str = "Name:Test Iris Fox\nManaCost:1\nTypes:Creature Fox\nPT:1/1\nOracle:";
const STOP: &str = "Name:Test Iris Mist\nManaCost:0\nTypes:Instant\nA:SP$ Counter | TargetType$ Spell | ValidTgts$ Card | SubAbility$ Raise | SpellDescription$ Text.\n\
 SVar:Raise:DB$ Proliferate | ConditionCheckSVar$ Value | ConditionSVarCompare$ LE2\n\
 SVar:Value:SpellTargeted$CardManaCostLKI\nOracle:Text.";
const OTHER: &str = "Name:Test Iris Haze\nManaCost:0\nTypes:Instant\nA:SP$ Counter | TargetType$ Spell | ValidTgts$ Card | SpellDescription$ Text.\nOracle:Text.";
fn cast(x: u32, cant: bool) -> (Script, ObjectId) {
    let wind = if cant {
        WIND.replace("Oracle:","R:Event$ Counter | ValidCard$ Card.Self | ValidSA$ Spell | Layer$ CantHappen | Description$ Text.\nOracle:")
    } else {
        WIND.into()
    };
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(&[&wind, FOX, STOP, OTHER], &[]),
        1431,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    sc.cards(A, Battlefield, &["Island"; 4]);
    sc.cards(A, Hand, &["Test Iris Wind", "Test Iris Haze"]);
    let stop = sc.card(B, Hand, "Test Iris Mist");
    let fox = sc.card(B, Battlefield, "Test Iris Fox");
    sc.counters(fox, PlusOne, 2);
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(stop)).join(" ");
    assert!(
        text.contains("that spell's mana value was 2 or less") && text.contains("proliferate"),
        "{text}"
    );
    s.cast("Test Iris Wind")
        .x(x)
        .pay()
        .pass()
        .cast("Test Iris Mist")
        .target("Test Iris Wind")
        .pay();
    (s, fox)
}

#[test]
fn compare_the_announced_x_on_the_stack_even_for_uncounterable_spells() {
    for x in [1, 2] {
        for cant in [false, true] {
            let (mut s, fox) = cast(x, cant);
            s.pass_all();
            if x == 1 {
                assert_eq!((s.who(), s.kind()), (B, ChoiceKind::Proliferate));
                let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
                for g in [&mut s, &mut saved] {
                    g.pick("fox", |_, o| *o == OptionDesc::Card { card: fox });
                }
                assert_eq!(s.st.state_hash(), saved.st.state_hash());
            }
            assert_eq!(s.kind(), ChoiceKind::Priority);
            assert_eq!(
                s.st.object(fox).counters_of(PlusOne),
                if x == 1 { 3 } else { 2 }
            );
            assert_eq!(s.st.stack.len(), usize::from(cant));
            if cant {
                s.pass_all();
                assert_eq!(s.st.player(A).life, 20 + x as i32);
            }
        }
    }
}
#[test]
fn an_illegal_only_target_cancels_the_comparison() {
    let (mut s, fox) = cast(1, false);
    s.pass()
        .cast("Test Iris Haze")
        .target("Test Iris Wind")
        .pay()
        .pass_all()
        .pass_all();
    assert_eq!(s.kind(), ChoiceKind::Priority);
    assert!(s.st.stack.is_empty());
    assert_eq!(s.st.object(fox).counters_of(PlusOne), 2);
}
#[test]
fn reject_unbound_optional_and_ability_targets() {
    for bad in [
        STOP.replace("TargetType$ Spell", "TargetType$ Activated"),
        STOP.replace("TargetType$ Spell", "TargetType$ Spell | TargetMin$ 0"),
        STOP.replace("LE2", "LEX"),
        STOP.replace(
            "SpellTargeted$CardManaCostLKI",
            "SpellTargeted$CardPowerLKI",
        ),
        STOP.replace("Proliferate", "Draw | ValidTgts$ Player"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
