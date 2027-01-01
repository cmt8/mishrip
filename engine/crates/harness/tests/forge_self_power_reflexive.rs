//! D-2312. CR 603.2e, 603.12. See docs/rules-notes/d2312-self-power-reflexive.md.
use card_model::{ContinuousEffect::SwitchPT, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, PlayerId,
    actions::{GameAction, execute},
    layers::chars,
    testing::Scenario,
    turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Signal Goat";
const GOAT: &str = "Name:Test Signal Goat
ManaCost:R
Types:Creature Goat
PT:4/5
A:AB$ Pump | Defined$ Self | Cost$ R | NumAtt$ +1 | SubAbility$ Check | SpellDescription$ Text.
SVar:Check:DB$ ImmediateTrigger | ConditionCheckSVar$ Value | ConditionSVarCompare$ EQ5 | Execute$ Hit
SVar:Hit:DB$ DealDamage | ValidTgts$ Any | NumDmg$ 3
SVar:Value:Count$CardPower
Oracle:Test. When its power becomes 5 this way, test.";
const KILL: &str = "Name:Test Static Noise\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
fn scene(goat: &str) -> (Script, ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[goat, KILL], &[]),
        2312,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Mountain", 5);
    }
    for _ in 0..3 {
        sc.card(A, Battlefield, "Mountain");
    }
    let id = sc.card(A, Battlefield, NAME);
    sc.card(A, Hand, "Test Static Noise");
    (Script::new(sc.build()), id)
}
#[test]
fn hit_exact_power_chooses_target_after_resolution() {
    let (mut s, id) = scene(GOAT);
    let text = rules_text(s.st.card_def(id)).join(" ");
    assert!(text.contains("When its power becomes 5 this way"), "{text}");
    s.activate(NAME).pay();
    assert_eq!(s.kind(), ChoiceKind::Priority);
    assert_eq!(chars(&s.st, id).power, Some(4));
    s.pass_all();
    assert_eq!(chars(&s.st, id).power, Some(5));
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.target_player(B).activate(NAME).pay().pass_all();
        assert_eq!(chars(&g.st, id).power, Some(6));
        assert_eq!(g.st.stack.len(), 1);
        g.pass_all();
        assert_eq!(g.st.player(B).life, 37);
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
#[test]
fn last_known_power_does_not_trigger_a_second_activation() {
    let (mut s, id) = scene(GOAT);
    s.activate(NAME).pay().activate(NAME).pay().pass_all();
    s.target_player(B)
        .cast("Test Static Noise")
        .target_object(id)
        .pass_all();
    assert!(s.find(A, Graveyard, NAME).is_some());
    s.pass_all();
    assert_eq!(s.st.player(B).life, 37);
    s.pass_all();
    assert!(s.st.stack.is_empty());
    assert_eq!(s.kind(), ChoiceKind::Priority);
}
#[test]
fn switching_power_and_toughness_can_leave_power_unchanged() {
    let (mut s, id) = scene(GOAT);
    let card = s.st.object(id).card;
    execute(
        &mut s.st,
        GameAction::AddContinuous {
            source: id,
            card,
            controller: A,
            affected: vec![id],
            effects: vec![SwitchPT],
            until_end_of_turn: true,
        },
    );
    assert_eq!(chars(&s.st, id).power, Some(5));
    s.activate(NAME).pay().pass_all();
    let c = chars(&s.st, id);
    assert_eq!((c.power, c.toughness), (Some(5), Some(5)));
    assert_eq!(s.kind(), ChoiceKind::Priority);
    assert!(s.st.stack.is_empty());
}
#[test]
fn jumping_over_the_threshold_does_nothing_else() {
    let (mut s, id) = scene(&GOAT.replace("NumAtt$ +1", "NumAtt$ +2"));
    s.activate(NAME).pay().pass_all();
    assert_eq!(chars(&s.st, id).power, Some(6));
    assert!(s.st.stack.is_empty());
    assert_eq!(s.kind(), ChoiceKind::Priority);
}
#[test]
fn unsupported_power_comparisons_stay_blocked() {
    for bad in [
        GOAT.replace("EQ5", "GE5"),
        GOAT.replace("EQ5", "EQ6"),
        GOAT.replace("CardPower", "CardToughness"),
        GOAT.replace("its power becomes", "its power is"),
        GOAT.replace("NumAtt$", "NumDef$"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
