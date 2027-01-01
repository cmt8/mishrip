//! D-2574. A current attachment selects a branch without restricting the target.
use card_model::{Keyword, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, Response, layers::chars,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const WATCH:&str="Name:Test Outfitter
ManaCost:1 W
Types:Creature Human
PT:1/2
T:Mode$ Phase | Phase$ BeginCombat | ValidPlayer$ You | TriggerZones$ Battlefield | Execute$ Pick | TriggerDescription$ Text.
SVar:Pick:DB$ Pump | ValidTgts$ Creature | SubAbility$ Check
SVar:Check:DB$ Branch | BranchConditionSVar$ Test | BranchConditionSVarCompare$ EQ1 | TrueSubAbility$ Both | FalseSubAbility$ One
SVar:Test:Targeted$Valid Card.equipped
SVar:Both:DB$ Pump | Defined$ Targeted | KW$ First Strike & Vigilance
SVar:One:DB$ Pump | KWChoice$ First Strike,Vigilance | Defined$ Targeted
Oracle:Text.";
const GEAR: &str = "Name:Test Cloak\nManaCost:0\nTypes:Artifact Equipment\nA:AB$ Attach | Cost$ 0 | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const UNIT: &str = "Name:Test Seer\nManaCost:0\nTypes:Creature Wizard\nPT:1/2\nOracle:Text.";
const REMOVE: &str = "Name:Test Retreat\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Battlefield | Destination$ Hand | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const AURA: &str = "Name:Test Glow\nManaCost:0\nTypes:Enchantment Aura\nK:Enchant:Creature\nS:Mode$ Continuous | AffectedDefined$ Enchanted | Affected$ Creature | AddPower$ 1 | Description$ Text.\nOracle:Text.";

fn start(attached: bool) -> (Script, ObjectId, ObjectId) {
    let mut s = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[WATCH, GEAR, UNIT, REMOVE, AURA], &[]),
        2574,
    );
    for p in [A, B] {
        s.library(p, "Test Seer", 8);
    }
    s.turn(A, Step::PrecombatMain);
    let source = s.card(A, Battlefield, "Test Outfitter");
    let gear = s.card(A, Battlefield, "Test Cloak");
    let opponent = s.card(B, Battlefield, "Test Seer");
    let glow = s.card(B, Battlefield, "Test Glow");
    s.attach(glow, opponent);
    if attached {
        s.attach(gear, opponent);
    }
    s.card(A, Hand, "Test Retreat");
    let mut game = Script::new(s.build());
    let text = rules_text(game.st.card_def(source)).join(" ");
    assert!(
        text.contains("target creature")
            && text.contains("equipped")
            && text.contains("first strike")
            && text.contains("vigilance"),
        "{text}"
    );
    game.pass_all().target_object(opponent);
    assert_eq!(game.st.stack.len(), 1);
    (game, opponent, source)
}
fn has(game: &Script, id: ObjectId, first: bool, vigilance: bool) {
    let c = chars(&game.st, id);
    assert_eq!(c.has(Keyword::FirstStrike), first);
    assert_eq!(c.has(Keyword::Vigilance), vigilance);
}

#[test]
fn adding_equipment_before_resolution_grants_both_without_a_prompt() {
    let (mut game, id, source) = start(false);
    game.activate("Test Cloak")
        .target_object(id)
        .pass_all()
        .pass_all();
    assert_eq!(game.kind(), ChoiceKind::Priority);
    has(&game, id, true, true);
    game.activate("Test Cloak").target_object(source).pass_all();
    has(&game, id, true, true);
    has(&game, source, false, false);
    for _ in 0..60 {
        if game.st.turn.active == B {
            break;
        }
        match game.kind() {
            ChoiceKind::DeclareAttackers | ChoiceKind::DeclareBlockers => {
                game.respond(Response::Pick(vec![]))
            }
            ChoiceKind::Priority => game.pass_all(),
            other => panic!("{other:?}"),
        };
    }
    assert_eq!(game.st.turn.active, B);
    has(&game, id, false, false);
}

#[test]
fn moving_equipment_away_leaves_a_choice_for_the_ability_controller_even_if_enchanted() {
    let (mut game, id, source) = start(true);
    game.activate("Test Cloak")
        .target_object(source)
        .pass_all()
        .pass_all();
    assert!(matches!(game.kind(), ChoiceKind::ChooseOne { .. }));
    assert_eq!(game.who(), A);
    let saved = save_json(&game.st);
    for (word, first) in [("vigilance", false), ("first strike", true)] {
        let mut g = Script::new(load_json(&saved).unwrap());
        g.pick(word,|_,o|matches!(o,OptionDesc::Instruction{text,..} if text.to_lowercase().contains(word)));
        has(&g, id, first, !first);
        has(&g, source, false, false);
    }
}
#[test]
fn a_departed_target_skips_both_branches() {
    let (mut game, id, _) = start(false);
    game.cast("Test Retreat")
        .target_object(id)
        .pass_all()
        .pass_all();
    assert!(game.find(B, Hand, "Test Seer").is_some());
    assert_eq!(game.kind(), ChoiceKind::Priority);
    assert!(game.st.stack.is_empty());
}
#[test]
fn block_unsupported_thresholds_and_ambiguous_recipients() {
    for (from, to) in [
        ("Card.equipped", "Card.equipped+attacking"),
        ("EQ1", "EQ2"),
        ("ValidTgts$ Creature", "ValidTgts$ Creature | TargetMax$ 2"),
        (
            "Vigilance | Defined$ Targeted",
            "Vigilance | Defined$ TargetedCard",
        ),
        ("Test:Targeted", "Test:ParentTarget"),
        ("First Strike,Vigilance", "First Strike,Unknown"),
    ] {
        assert!(
            !forge_test_blockers(&WATCH.replace(from, to)).is_empty(),
            "{to}"
        );
    }
}
