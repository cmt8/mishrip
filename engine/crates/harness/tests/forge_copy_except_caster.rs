//! D-2577. Copy the triggering spell for each noncaster, in turn order.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, Event, GameConfig, PlayerId, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const D: PlayerId = PlayerId(3);
const MIRROR:&str="Name:Test Hall of Glass
ManaCost:3
Types:Enchantment
T:Mode$ SpellCast | ValidCard$ Instant,Sorcery | ValidActivatingPlayer$ Player | Execute$ Echo | TriggerZones$ Battlefield | TriggerDescription$ Text.
SVar:Echo:DB$ CopySpellAbility | Defined$ TriggeredSpellAbility | Controller$ NonTriggeredCardController | MayChooseTarget$ True
Oracle:Text.";
const LOSS: &str = "Name:Test Glass Rain\nManaCost:X\nTypes:Instant\nA:SP$ LoseLife | LifeAmount$ X | ValidTgts$ Player | SpellDescription$ Text.\nSVar:X:Count$xPaid\nOracle:Text.";
const GAIN: &str = "Name:Test Feather Balm\nManaCost:0\nTypes:Sorcery\nA:SP$ GainLife | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";
const DENY: &str = "Name:Test Hall Drum\nManaCost:1\nTypes:Artifact\nA:AB$ Counter | Cost$ T | TargetType$ Spell | ValidTgts$ Card | SpellDescription$ Text.\nOracle:Text.";
const LENS:&str="Name:Test Silver Lens
ManaCost:1
Types:Artifact
R:Event$ CopySpell | ValidPlayer$ You | ActiveZones$ Battlefield | ValidSpell$ Spell | ReplaceWith$ Extra | Description$ Text.
SVar:Extra:DB$ ReplaceEffect | VarName$ Amount | VarValue$ Plus
SVar:Plus:ReplaceCount$Amount/Plus.1
Oracle:If you would copy a spell one or more times, instead copy it that many times plus an additional time. You may choose new targets for the additional copy.";
fn scene() -> Scenario {
    let mut s = Scenario::new(
        GameConfig::commander(4),
        forge_test_catalog(&[MIRROR, LOSS, GAIN, DENY, LENS], &[]),
        2577,
    );
    s.turn(A, Step::PrecombatMain);
    for p in [A, B, C, D] {
        s.library(p, "Forest", 8);
    }
    s.card(C, Battlefield, "Test Hall of Glass");
    s.card(B, Hand, "Test Glass Rain");
    s.cards(B, Battlefield, &["Forest"; 2]);
    s.card(C, Battlefield, "Test Hall Drum");
    s.card(A, Hand, "Test Feather Balm");
    s
}
fn aim(g: &mut Script, who: PlayerId, to: PlayerId) {
    assert_eq!(g.who(), who);
    assert!(matches!(g.kind(), ChoiceKind::NewTarget { .. }));
    g.target_player(to);
}
fn order(g: &Script) -> Vec<PlayerId> {
    g.st.stack.iter().map(|s| s.controller).collect()
}
fn cast(g: &mut Script) {
    g.pass().cast("Test Glass Rain").x(2).target_player(A).pay();
    assert_eq!(order(g), [B, C]);
}

#[test]
fn each_non_caster_retargets_one_copy_and_the_last_player_resolves_first() {
    let mut g = Script::new(scene().build());
    let id = g.find(C, Battlefield, "Test Hall of Glass").unwrap();
    let text = rules_text(g.st.card_def(id)).join(" ");
    assert!(
        text.contains("each player other than") && text.contains("may choose new targets"),
        "{text}"
    );
    cast(&mut g);
    g.pass_all();
    aim(&mut g, A, B);
    let mut resumed = Script::new(load_json(&save_json(&g.st)).unwrap());
    for s in [&mut g, &mut resumed] {
        aim(s, C, D);
        aim(s, D, C);
        assert_eq!(order(s), [B, A, C, D]);
        for entry in &s.st.stack[1..] {
            let copy = s.st.object(entry.id);
            assert!(copy.spell_copy);
            assert_eq!(copy.owner, entry.controller);
        }
        for p in [C, D, B, A] {
            assert_eq!(s.st.player(p).life, 40);
            s.pass_all();
            assert_eq!(s.st.player(p).life, 38);
        }
        assert!(s.st.stack.is_empty());
    }
    assert_eq!(g.st.state_hash(), resumed.st.state_hash());
}
#[test]
fn a_copy_replacement_belongs_to_its_copier_and_untargeted_spells_are_mandatory() {
    let mut s = scene();
    s.card(C, Battlefield, "Test Silver Lens");
    let mut g = Script::new(s.build());
    g.cast("Test Feather Balm").pass_all();
    assert_eq!(order(&g), [A, B, C, C, D]);
    assert_eq!(g.count(|e| matches!(e, Event::CopiedOnStack { .. })), 4);
    for _ in 0..5 {
        g.pass_all();
    }
    assert!(g.st.stack.is_empty());
    for (p, n) in [(A, 41), (B, 41), (C, 42), (D, 41)] {
        assert_eq!(g.st.player(p).life, n);
    }
}
#[test]
fn a_departed_original_still_supplies_its_choices_and_x() {
    let mut g = Script::new(scene().build());
    cast(&mut g);
    let original = g.st.stack[0].id;
    g.pass()
        .activate("Test Hall Drum")
        .target_object(original)
        .pass_all();
    assert!(g.find(B, Graveyard, "Test Glass Rain").is_some());
    g.pass_all();
    for p in [A, C, D] {
        aim(&mut g, p, A);
    }
    assert_eq!(order(&g), [A, C, D]);
    g.pass_all().pass_all().pass_all();
    assert_eq!(g.st.player(A).life, 34);
}
#[test]
fn the_collective_recipient_needs_a_direct_mandatory_cast_trigger() {
    for (old, new) in [
        ("MayChooseTarget$ True", "MayChooseTarget$ True | Amount$ 2"),
        (
            "MayChooseTarget$ True",
            "MayChooseTarget$ True | Optional$ True",
        ),
        (" | MayChooseTarget$ True", ""),
        ("SpellCast |", "SpellCopy |"),
        ("TriggeredSpellAbility", "Targeted"),
        ("NonTriggeredCardController", "Unknown"),
    ] {
        assert!(
            !forge_test_blockers(&MIRROR.replace(old, new)).is_empty(),
            "{new}"
        );
    }
}
