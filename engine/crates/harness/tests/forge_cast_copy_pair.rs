//! D-2156. See docs/rules-notes/d2156-cast-copy-pair.md.
use card_model::describe::rules_text;
use engine_core::{
    GameConfig, ObjectId, PlayerId, layers::chars, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Bright Fox";
const FOX: &str = "Name:Test Bright Fox\nManaCost:0\nTypes:Creature Fox\nPT:1/2\n\
 T:Mode$ SpellCast | ValidCard$ Instant,Sorcery | ValidActivatingPlayer$ You | TriggerZones$ Battlefield | Execute$ Glow | TriggerDescription$ Text.\n\
 T:Mode$ SpellCopy | ValidCard$ Instant,Sorcery | ValidActivatingPlayer$ You | TriggerZones$ Battlefield | Execute$ Glow | Secondary$ True | TriggerDescription$ Text.\n\
 SVar:Glow:DB$ PumpAll | ValidCards$ Creature.YouCtrl | NumAtt$ +2 | NumDef$ +1\nOracle:Text.";
const SHADE: &str = "Name:Test Ink Shade\nManaCost:0\nTypes:Creature Shade\nPT:1/2\n\
 T:Mode$ SpellCast | ValidCard$ Instant,Sorcery | ValidActivatingPlayer$ Opponent | TriggerZones$ Battlefield | Execute$ Drain | TriggerDescription$ Text.\n\
 T:Mode$ SpellCopy | ValidCard$ Instant,Sorcery | ValidActivatingPlayer$ Opponent | TriggerZones$ Battlefield | Execute$ Drain | Secondary$ True | TriggerDescription$ Text.\n\
 SVar:Drain:DB$ LoseLife | Defined$ TriggeredActivator | LifeAmount$ 2\nOracle:Text.";
const DRAW: &str = "Name:Test Copy Ink\nManaCost:0\nTypes:Sorcery\nA:SP$ Draw | NumCards$ 1 | SpellDescription$ Text.\nOracle:Text.";
const COPY: &str = "Name:Test Twice Ink\nManaCost:0\nTypes:Instant\nA:SP$ CopySpellAbility | ValidTgts$ Instant,Sorcery | TargetType$ Spell | SpellDescription$ Text.\nOracle:Text.";
const BELL: &str = "Name:Test Ink Bell\nManaCost:0\nTypes:Artifact\nA:AB$ GainLife | Cost$ T | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";
const ECHO: &str = "Name:Test Bell Echo\nManaCost:0\nTypes:Instant\nA:SP$ CopySpellAbility | TargetType$ Activated | ValidTgts$ Card,Emblem | SpellDescription$ Text.\nOracle:Text.";
fn scene() -> (Script, ObjectId, ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[FOX, SHADE, DRAW, COPY, BELL, ECHO], &[]),
        2156,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    let fox = sc.card(A, Battlefield, NAME);
    let shade = sc.card(B, Battlefield, "Test Ink Shade");
    sc.cards(
        A,
        Hand,
        &[
            "Test Copy Ink",
            "Test Twice Ink",
            "Test Ink Bell",
            "Test Bell Echo",
        ],
    );
    sc.card(B, Hand, "Test Twice Ink");
    let text = rules_text(sc.st.card_def(fox));
    assert_eq!(text.len(), 1);
    assert!(
        text[0].contains("cast or copy an instant or sorcery spell"),
        "{text:?}"
    );
    (Script::new(sc.build()), fox, shade)
}
#[test]
fn cr_603_2c_one_bonus_for_each_original_and_one_for_each_copy() {
    let (mut s, fox, shade) = scene();
    s.cast("Test Copy Ink");
    assert_eq!(s.st.stack.len(), 3);
    let original = s.st.stack[0].id;
    s.cast("Test Twice Ink").target_object(original);
    assert_eq!(s.st.stack.len(), 6);
    s.pass_all().pass_all().pass_all();
    assert_eq!(s.st.stack.len(), 6);
    let mut t = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut t] {
        for _ in 0..6 {
            g.pass_all();
        }
        assert!(g.st.stack.is_empty());
        assert_eq!(g.st.player(A).drawn_this_turn, 2);
        assert_eq!(g.st.player(A).life, 34);
        assert_eq!(chars(&g.st, fox).power, Some(7));
        assert_eq!(chars(&g.st, shade).power, Some(1));
    }
    assert_eq!(s.st.state_hash(), t.st.state_hash());
}
#[test]
fn another_players_copy_uses_the_copier_and_does_not_reward_the_original_caster() {
    let (mut s, fox, _) = scene();
    s.cast("Test Copy Ink");
    let original = s.st.stack[0].id;
    s.pass().cast("Test Twice Ink").target_object(original);
    assert_eq!(s.st.stack.len(), 4);
    for _ in 0..5 {
        s.pass_all();
    }
    assert_eq!(chars(&s.st, fox).power, Some(3));
    assert_eq!(s.st.player(A).life, 38);
    assert_eq!(s.st.player(B).life, 40);
    assert_eq!(s.st.player(B).drawn_this_turn, 1);
}
#[test]
fn cr_707_10_copying_an_activation_and_casting_an_artifact_do_not_trigger() {
    let (mut s, fox, _) = scene();
    s.cast("Test Ink Bell");
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all().activate("Test Ink Bell");
    let activation = s.st.stack[0].id;
    s.cast("Test Bell Echo").target_object(activation);
    assert_eq!(s.st.stack.len(), 4);
    for _ in 0..5 {
        s.pass_all();
    }
    assert_eq!(chars(&s.st, fox).power, Some(3));
    assert_eq!(s.st.player(A).life, 40);
}
#[test]
fn require_the_same_player_action_types_and_trigger_zone() {
    for bad in [
        FOX.replacen("Instant,Sorcery", "Instant", 1),
        FOX.replacen("You |", "Opponent |", 1),
        FOX.replacen("Battlefield |", "Hand |", 1),
        FOX.replacen("Execute$ Glow", "Execute$ Other", 1),
        FOX.replace("Secondary$ True | ", ""),
        FOX.replace("Secondary$ True", "Secondary$ True | TriggerLimit$ 1"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
