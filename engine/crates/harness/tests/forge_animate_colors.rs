//! D-1179. Type and color changes feed independent continuous grants.
use card_model::{CardType, Color, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, PlayerId, layers::chars, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const HOST: &str = "Name:Test Prism Forge\nManaCost:1 U\nTypes:Artifact Creature Golem\nPT:2/3\n\
S:Mode$ Continuous | Affected$ Creature.Other+Blue+YouCtrl | AddTrigger$ Mend | Description$ Text.\n\
SVar:Mend:Mode$ Taps | ValidCard$ Card.Self | Execute$ Heal | TriggerDescription$ Text.\n\
SVar:Heal:DB$ GainLife | LifeAmount$ 4\n\
S:Mode$ Continuous | Affected$ Creature.Artifact+Other+YouCtrl | AddPower$ 2 | AddToughness$ 2 | Description$ Text.\n\
A:AB$ Animate | Cost$ UP | ValidTgts$ Creature.YouCtrl | Colors$ Blue | Types$ Artifact | SorcerySpeed$ True | SpellDescription$ Text.\n\
Oracle:{U/P}: Until end of turn, target creature you control becomes a blue artifact in addition to its other colors and types. Activate only as a sorcery.";
const CUB: &str = "Name:Test Prism Otter\nManaCost:R\nTypes:Creature Otter\nPT:1/1\nA:AB$ GainLife | Cost$ T | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";
const CHANGE: &str = "Name:Test Prism Paint\nManaCost:0\nTypes:Instant\nA:SP$ Animate | ValidTgts$ Creature | Colors$ Green | SpellDescription$ Text.\nOracle:Target creature becomes green in addition to its other colors until end of turn.";
const RESET: &str = "Name:Test Prism Reset\nManaCost:0\nTypes:Instant\nA:SP$ Animate | ValidTgts$ Creature | Colors$ Black | OverwriteColors$ True | SpellDescription$ Text.\nOracle:Target creature becomes black until end of turn.";
fn scene(paint: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[HOST, CUB, paint, RESET], &[]),
        1179,
    );
    sc.turn(A, Step::PostcombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 6);
    }
    sc
}
#[test]
fn a_new_type_and_a_new_color_both_apply_before_abilities_and_power() {
    let mut sc = scene(CHANGE);
    let forge = sc.card(A, Battlefield, "Test Prism Forge");
    let otter = sc.card(A, Battlefield, "Test Prism Otter");
    let other = sc.card(B, Battlefield, "Test Prism Otter");
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(forge)).join(" ");
    assert!(
        text.contains("blue in addition to its other colors"),
        "{text}"
    );
    s.activate("Test Prism Forge").target_object(otter).pay();
    assert_eq!(s.st.player(A).life, 38);
    let mut restored = Script::new(load_json(&save_json(&s.st)).unwrap());
    for t in [&mut s, &mut restored] {
        t.pass_all();
        let c = chars(&t.st, otter);
        assert!(c.is(CardType::Artifact) && c.is(CardType::Creature));
        assert_eq!(c.colors, [Color::Blue, Color::Red]);
        assert_eq!(c.power, Some(3));
        assert_eq!(chars(&t.st, other).colors, [Color::Red]);
        t.activate("Test Prism Otter");
        assert_eq!(t.st.stack.len(), 2);
        t.pass_all().pass_all();
        assert_eq!(t.st.player(A).life, 43);
        for _ in 0..12 {
            if t.st.turn.active == B {
                break;
            }
            assert_eq!(t.kind(), ChoiceKind::Priority);
            t.pass();
        }
        assert_eq!(t.st.turn.active, B);
        let c = chars(&t.st, otter);
        assert_eq!(c.colors, [Color::Red]);
        assert_eq!(c.power, Some(1));
        assert!(!c.is(CardType::Artifact));
    }
    assert_eq!(s.st.state_hash(), restored.st.state_hash());
}
#[test]
fn timestamp_order_distinguishes_an_addition_from_a_replacement() {
    let mut sc = scene(CHANGE);
    let otter = sc.card(A, Battlefield, "Test Prism Otter");
    sc.cards(
        A,
        Hand,
        &["Test Prism Paint", "Test Prism Reset", "Test Prism Paint"],
    );
    let mut s = Script::new(sc.build());
    for (name, colors) in [
        ("Test Prism Paint", vec![Color::Red, Color::Green]),
        ("Test Prism Reset", vec![Color::Black]),
        ("Test Prism Paint", vec![Color::Black, Color::Green]),
    ] {
        s.cast(name).target_object(otter).pass_all();
        assert_eq!(chars(&s.st, otter).colors, colors);
    }
}
#[test]
fn all_colors_means_each_of_the_five_once() {
    let paint = CHANGE
        .replace("Colors$ Green", "Colors$ All")
        .replace("green in addition to its other colors", "all colors");
    let mut sc = scene(&paint);
    let otter = sc.card(A, Battlefield, "Test Prism Otter");
    sc.card(A, Hand, "Test Prism Paint");
    let mut s = Script::new(sc.build());
    s.cast("Test Prism Paint").target_object(otter).pass_all();
    assert_eq!(chars(&s.st, otter).colors, Color::ALL);
}
#[test]
fn reject_inconsistent_additions_or_unknown_colors() {
    for bad in [
        CHANGE.replace("in addition to its other colors", ""),
        CHANGE.replace(
            "in addition to its other colors",
            "in addition to its other types",
        ),
        CHANGE.replace("Colors$ Green", "Colors$ ChosenColor"),
        CHANGE.replace("Colors$ Green", "Colors$ Red,Colorless"),
        CHANGE.replace("Colors$ Green", "Colors$ Blue | OverwriteColors$ False"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
