//! D-1329. A separate first cast in each category and a single trigger per spell.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, testing::Scenario, turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const SAGE: &str = "Name:Test Creek Sage\nManaCost:0\nTypes:Creature Otter Wizard\nPT:1/2\n\
 T:Mode$ SpellCast | ValidCard$ Instant,Sorcery,Otter.!CastSaSource | ActivatorThisTurnCastEach$ EQ1 | ValidActivatingPlayer$ You | OptionalDecider$ You | Execute$ Gift | TriggerZones$ Battlefield | TriggerDescription$ Text.\n\
 SVar:Gift:DB$ Draw | ValidTgts$ Opponent | SubAbility$ Echo\n\
 SVar:Echo:DB$ CopySpellAbility | Defined$ TriggeredSpellAbility | MayChooseTarget$ True\nOracle:You may copy the spell. You may choose new targets for the copy.";
const CUB: &str = "Name:Test Creek Cub\nManaCost:0\nTypes:Creature Otter\nPT:2/2\nOracle:";
const RAPID: &str = "Name:Test Creek Rapid\nManaCost:0\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 2 | SpellDescription$ Text.\nOracle:Text.";
const SPRING: &str = "Name:Test Creek Spring\nManaCost:0\nTypes:Sorcery\nA:SP$ GainLife | LifeAmount$ 3 | SpellDescription$ Text.\nOracle:Text.";
const MIST: &str = "Name:Test Creek Mist\nManaCost:0\nTypes:Kindred Instant Otter\nA:SP$ GainLife | LifeAmount$ 4 | SpellDescription$ Text.\nOracle:Text.";
const COUNTER: &str = "Name:Test Creek Drain\nManaCost:0\nTypes:Instant\nA:SP$ Counter | TargetType$ Spell | ValidTgts$ Card | SpellDescription$ Text.\nOracle:Text.";
const LIMIT: &str = "Name:Test Creek Lock\nManaCost:2\nTypes:Enchantment\nS:Mode$ CantDraw | ValidPlayer$ Opponent | DrawLimit$ 1 | Description$ Text.\nOracle:Text.";
fn scene(hand: &[&str]) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[SAGE, CUB, RAPID, SPRING, MIST, COUNTER, LIMIT], &[]),
        1329,
    );
    sc.turn(A, Step::PrecombatMain);
    sc.cards(A, Hand, hand);
    for p in [A, B] {
        sc.library(p, "Island", 8);
    }
    sc
}
fn offer(s: &mut Script, yes: bool) {
    s.target_player(B).pass_all();
    s.st = load_json(&save_json(&s.st)).unwrap();
    s.pick("offer a card", |_, o| {
        matches!(o, OptionDesc::Accept) == yes
    });
}
fn copies(s: &Script) -> usize {
    s.count(|e| matches!(e, Event::CopiedOnStack { .. }))
}
#[test]
fn a_cast_that_became_the_source_is_excluded_from_the_subtype_test() {
    let sc = scene(&[
        "Test Creek Sage",
        "Test Creek Cub",
        "Test Creek Cub",
        "Test Creek Rapid",
        "Test Creek Spring",
        "Test Creek Rapid",
        "Test Creek Spring",
    ]);
    let sage = sc.st.zones.list(Hand, A)[0];
    let text = rules_text(sc.st.card_def(sage)).join(" ");
    assert!(
        text.contains("first instant") && text.contains("first Otter") && text.contains("copy"),
        "{text}"
    );
    let mut s = Script::new(sc.build());
    s.cast("Test Creek Sage").pass_all();
    s.st = load_json(&save_json(&s.st)).unwrap();
    for name in ["Test Creek Cub", "Test Creek Rapid", "Test Creek Spring"] {
        s.cast(name);
        offer(&mut s, true);
        assert_eq!(s.st.stack.len(), 2);
        s.pass_all().pass_all();
        s.cast(name);
        assert_eq!(s.kind(), ChoiceKind::Priority);
        s.pass_all();
    }
    assert_eq!(copies(&s), 3);
    assert_eq!(s.st.zones.list(Hand, B).len(), 3);
    assert_eq!(s.st.zones.battlefield.len(), 4);
    assert_eq!(s.st.player(A).life, 55);
}
#[test]
fn a_shared_first_instant_and_subtype_triggers_once_even_when_declined() {
    let mut sc = scene(&["Test Creek Mist", "Test Creek Rapid", "Test Creek Cub"]);
    sc.card(A, Battlefield, "Test Creek Sage");
    let mut s = Script::new(sc.build());
    s.cast("Test Creek Mist");
    offer(&mut s, false);
    s.pass_all();
    for name in ["Test Creek Rapid", "Test Creek Cub"] {
        s.cast(name);
        assert_eq!(s.kind(), ChoiceKind::Priority);
        s.pass_all();
    }
    assert_eq!(copies(&s), 0);
    assert!(s.st.zones.list(Hand, B).is_empty());
}
#[test]
fn earlier_casts_count_and_another_same_named_spell_is_still_an_otter() {
    let sc = scene(&[
        "Test Creek Rapid",
        "Test Creek Sage",
        "Test Creek Rapid",
        "Test Creek Sage",
    ]);
    let mut s = Script::new(sc.build());
    s.cast("Test Creek Rapid")
        .pass_all()
        .cast("Test Creek Sage")
        .pass_all();
    s.cast("Test Creek Rapid");
    assert_eq!(s.kind(), ChoiceKind::Priority);
    s.pass_all().cast("Test Creek Sage");
    offer(&mut s, false);
    s.pass_all();
    assert_eq!(s.st.zones.battlefield.len(), 2);
}
#[test]
fn countered_original_is_still_copied_but_the_opponents_cast_does_not_trigger() {
    let mut sc = scene(&["Test Creek Rapid"]);
    sc.card(A, Battlefield, "Test Creek Sage");
    sc.card(B, Hand, "Test Creek Drain");
    let mut s = Script::new(sc.build());
    s.cast("Test Creek Rapid").target_player(B);
    let id = s.st.stack[0].id;
    s.pass()
        .cast("Test Creek Drain")
        .target_object(id)
        .pass_all();
    assert!(s.st.stack_object(id).is_none());
    s.pass_all()
        .pick("let them draw", |_, o| *o == OptionDesc::Accept)
        .pass_all();
    assert_eq!(copies(&s), 1);
    assert_eq!(s.st.player(A).life, 42);
}
#[test]
fn a_prohibited_optional_draw_cannot_pay_for_a_copy() {
    let mut sc = scene(&["Test Creek Rapid", "Test Creek Spring"]);
    sc.card(A, Battlefield, "Test Creek Sage");
    sc.card(A, Battlefield, "Test Creek Lock");
    let mut s = Script::new(sc.build());
    s.cast("Test Creek Rapid");
    offer(&mut s, true);
    s.pass_all()
        .pass_all()
        .cast("Test Creek Spring")
        .target_player(B)
        .pass_all();
    assert_eq!(s.kind(), ChoiceKind::Priority);
    assert_eq!(s.st.stack.len(), 1);
    assert_eq!(copies(&s), 1);
}
#[test]
fn reject_unsupported_activation_windows_categories_and_ordinals() {
    for (x, y) in [
        ("EQ1", "EQ2"),
        ("Otter.!CastSaSource", "Otter"),
        (
            "ValidActivatingPlayer$ You",
            "ValidActivatingPlayer$ Opponent",
        ),
        ("Otter.!", "Land.!"),
        ("SpellCast", "SpellCastOrCopy"),
    ] {
        assert!(!forge_test_blockers(&SAGE.replace(x, y)).is_empty(), "{x}");
    }
}
