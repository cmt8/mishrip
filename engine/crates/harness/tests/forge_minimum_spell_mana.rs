//! D-1433. See docs/rules-notes/d1433-minimum-spell-mana.md.
use card_model::{ManaType::Red, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, Primitive, player_view, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const WELL: &str = r#"Name:Test Chalk Well
ManaCost:1
Types:Artifact
A:AB$ SetState | Cost$ 0 | Defined$ Self | Mode$ Transform | SpellDescription$ Text.
AlternateMode:DoubleFaced
Oracle:Text.

ALTERNATE

Name:Test Deep Well
ManaCost:no cost
Types:Artifact
T:Mode$ Transformed | ValidCard$ Card.Self | Execute$ Supply | TriggerDescription$ Text.
T:Mode$ Phase | Phase$ Main1 | Secondary$ True | ValidPlayer$ You | TriggerZones$ Battlefield | Execute$ Supply | TriggerDescription$ Text.
SVar:Supply:DB$ Mana | Produced$ Any | Amount$ 4 | RestrictValid$ Spell.cmcGE3
Oracle:Text."#;
const SUN: &str = "Name:Test Red Sun\nManaCost:X R\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ X | SpellDescription$ Text.\nSVar:X:Count$xPaid\nOracle:Text.";
const PRICE: &str = "Name:Test Cloudy Sun\nManaCost:2\nTypes:Artifact\nA:AB$ GainLife | Cost$ 1 | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";
const THREE: &str = "Name:Test Bright Sun\nManaCost:1 R R\nTypes:Artifact\nOracle:";
const BREAK: &str = "Name:Test Black Cloud\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Artifact | SpellDescription$ Text.\nOracle:Text.";
fn scene(x: &str) -> Script {
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(&[WELL, &SUN.replace("X R", x), PRICE, THREE, BREAK], &[]),
        1433,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 10);
    }
    sc.cards(A, Battlefield, &["Test Chalk Well", "Test Cloudy Sun"]);
    sc.cards(
        A,
        Hand,
        &[
            "Test Red Sun",
            "Test Cloudy Sun",
            "Test Bright Sun",
            "Test Black Cloud",
        ],
    );
    let mut s = Script::new(sc.build());
    s.activate("Test Chalk Well").pass_all();
    assert_eq!(s.st.stack.len(), 1);
    let id = s.find(A, Battlefield, "Test Deep Well").unwrap();
    let text = rules_text(s.st.card_def(id)).join(" ");
    assert!(
        text.contains("mana value 3 or greater") && !text.contains("don't lose"),
        "{text}"
    );
    s
}
fn red(s: &mut Script) {
    s.pass_all();
    assert_eq!(s.kind(), ChoiceKind::ChooseColor);
    assert_eq!(s.options().len(), 5);
    s.pick("red", |_, o| *o == OptionDesc::Mana { mana: Red });
    assert_eq!(s.st.player(A).mana_pool.total(), 0);
    let v = player_view(&s.st, B);
    assert_eq!(v.players[0].restricted_mana[Red.index()], 4);
    assert!(!v.players[0].carried_mana[0].persistent);
}
#[test]
fn only_eligible_spells_remain_payable_after_the_source_leaves() {
    let mut s = scene("X R");
    s.cast("Test Black Cloud")
        .target("Test Deep Well")
        .pass_all();
    red(&mut s);
    assert!(!s.can_cast("Test Cloudy Sun"));
    assert!(!s.has(|s,o|matches!(o,OptionDesc::ActivateAbility{source,..} if s.name(*source)=="Test Cloudy Sun")));
    s.cast("Test Bright Sun").pay().pass_all();
    assert_eq!(s.st.player(A).restricted_mana[0].amount, 1);
    s.pass_all();
    assert_ne!(s.st.turn.step, Step::PrecombatMain);
    assert!(s.st.player(A).restricted_mana.is_empty());
}
#[test]
fn a_higher_value_pays_both_the_colored_symbol_and_the_variable_part() {
    let mut s = scene("X R");
    red(&mut s);
    s.cast("Test Red Sun");
    assert_eq!(s.decision().prim, Primitive::PickNumber { min: 2, max: 3 });
    let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut replay] {
        g.x(2).pay().pass_all();
        assert_eq!(g.st.player(A).life, 22);
        assert_eq!(g.st.player(A).restricted_mana[0].amount, 1);
    }
    assert_eq!(s.st.state_hash(), replay.st.state_hash());
}
#[test]
fn count_each_x_and_preserve_zero_without_offering_the_gap() {
    let mut s = scene("X X");
    red(&mut s);
    s.cast("Test Red Sun");
    assert_eq!(
        s.options(),
        [0, 2].map(|value| OptionDesc::AnnounceX { value })
    );
    s.x(2).pay().pass_all();
    assert_eq!(s.st.player(A).life, 22);
    assert!(s.st.player(A).restricted_mana.is_empty());
}
#[test]
fn other_spending_scopes_and_mixed_durations_are_rejected() {
    for scope in [
        "Spell.cmcGE0",
        "Spell.cmcGEY",
        "Spell.cmcGE3,Activated",
        "Spell.cmcGE3 | PersistentMana$ True",
        "Spell.cmcGE3 | CombatMana$ True",
    ] {
        let bad = WELL.replace("Spell.cmcGE3", scope);
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
