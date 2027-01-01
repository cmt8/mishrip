//! D-682. See docs/rules-notes/d682-shared-pump-choice.md.
use engine_core::{
    ChoiceKind, GameConfig, PlayerId, Response, layers::chars, testing::Scenario, turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const PULSE: &str = "Name:Test Marsh Pulse\nManaCost:1\nTypes:Artifact\n\
 A:AB$ Pump | Cost$ T | ValidTgts$ Creature | SubAbility$ Offer | SpellDescription$ Text.\n\
 SVar:X:Count$Valid Swamp.YouCtrl\n\
 SVar:Offer:DB$ GenericChoice | Defined$ You | Choices$ Up,Down\n\
 SVar:Up:DB$ Pump | Defined$ Targeted | NumAtt$ +X | NumDef$ +X | SpellDescription$ Text.\n\
 SVar:Down:DB$ Pump | Defined$ Targeted | NumAtt$ -X | NumDef$ -X | SpellDescription$ Text.\n\
 Oracle:{T}: Target creature gets +X/+X or -X/-X until end of turn, where X is the number of Swamps you control.";
const MIRE: &str = "Name:Test Marsh Course\nManaCost:no cost\nTypes:Land Swamp\nOracle:";
const BIRD: &str = "Name:Test Marsh Kite\nManaCost:4\nTypes:Creature Bird\nPT:3/4\nOracle:";
const FALL: &str = "Name:Test Marsh Fall\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Permanent | SpellDescription$ Text.\nOracle:Destroy target permanent.";
fn scene() -> Script {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[PULSE, BIRD, FALL, MIRE], &[]),
        682,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 6);
    }
    sc.cards(A, Hand, &["Test Marsh Fall"; 2]);
    sc.cards(A, Battlefield, &["Test Marsh Pulse", "Swamp", "Swamp"]);
    sc.cards(B, Battlefield, &["Swamp", "Test Marsh Kite"]);
    let mut s = Script::new(sc.build());
    s.activate("Test Marsh Pulse")
        .target("Test Marsh Kite")
        .pay();
    s
}
#[test]
fn count_at_resolution_and_freeze_the_chosen_change() {
    for (index, power) in [(0, 4), (1, 2)] {
        let mut s = scene();
        let id = s.find(A, Battlefield, "Swamp").unwrap();
        s.cast("Test Marsh Fall")
            .target_object(id)
            .pay()
            .pass_all()
            .pass_all();
        assert!(matches!(s.kind(), ChoiceKind::ChooseOne { .. }));
        assert_eq!(s.who(), A);
        let mut copy = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut copy] {
            g.respond(Response::Pick(vec![index]));
            let bird = g.find(B, Battlefield, "Test Marsh Kite").unwrap();
            let id = g.find(A, Battlefield, "Swamp").unwrap();
            g.cast("Test Marsh Fall").target_object(id).pay().pass_all();
            let c = chars(&g.st, bird);
            assert_eq!((c.power, c.toughness), (Some(power), Some(power + 1)));
        }
        assert_eq!(s.st.state_hash(), copy.st.state_hash());
    }
}
#[test]
fn no_sign_choice_for_a_departed_target() {
    let mut s = scene();
    s.cast("Test Marsh Fall")
        .target("Test Marsh Kite")
        .pay()
        .pass_all()
        .pass_all();
    assert_eq!(s.kind(), ChoiceKind::Priority);
    assert!(s.st.stack.is_empty());
}
#[test]
fn a_branch_cannot_add_a_target_or_a_new_count() {
    let simple = PULSE.replace("Swamp.YouCtrl", "Land.YouCtrl");
    assert!(forge_test_blockers(&simple).is_empty());
    for change in [
        simple.replacen("Defined$ Targeted", "ValidTgts$ Creature", 1),
        simple
            .replace("-X", "-Y")
            .replace("Oracle:", "\nSVar:Y:Count$Valid Creature.YouCtrl\nOracle:"),
        simple.replace("NumDef$ +X", "NumDef$ +X | SubAbility$ Down"),
    ] {
        assert!(!forge_test_blockers(&change).is_empty(), "{change}");
    }
}

#[test]
fn library_search_allows_only_an_unambiguous_single_card() {
    let script = "Name:Test Marsh Guide\nManaCost:1\nTypes:Artifact\nA:AB$ ChangeZone | Cost$ T | Origin$ Library | Destination$ Hand | NumCards$ 1 | ChangeType$ Land | SpellDescription$ Text.\nOracle:{T}: Search your library for a land card, reveal it, put it into your hand, then shuffle.";
    assert!(forge_test_blockers(script).is_empty());
    for bad in ["NumCards$ 2", "NumCards$ 1 | ChangeNum$ 2"] {
        assert!(!forge_test_blockers(&script.replace("NumCards$ 1", bad)).is_empty());
    }
}

#[test]
fn emblem_grants_an_actual_tap_ability_inside_the_quotation() {
    use engine_core::{OptionDesc, mana::ManaType};
    let charter = "Name:Test Marsh Charter\nManaCost:0\nTypes:Sorcery\n\
        A:SP$ Effect | Name$ Emblem — Test Marsh | StaticAbilities$ Lands | Duration$ Permanent | SpellDescription$ Text.\n\
        SVar:Lands:Mode$ Continuous | Affected$ Land.YouCtrl | AffectedZone$ Battlefield | AddAbility$ Tap | Description$ Text.\n\
        SVar:Tap:AB$ Mana | Cost$ T | Produced$ B | Amount$ 4 | SpellDescription$ Text.\n\
        Oracle:You get an emblem with \"Lands you control have '{T}: Add {B}{B}{B}{B}.'\"";
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[charter], &[]),
        682,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 6);
    }
    sc.cards(A, Battlefield, &["Swamp", "Forest"]);
    sc.card(A, Hand, "Test Marsh Charter");
    let mut s = Script::new(sc.build());
    let spell = s.find(A, Hand, "Test Marsh Charter").unwrap();
    let text = card_model::describe::rules_text(s.st.card_def(spell)).join(" ");
    assert!(text.contains("'{T}: Add"), "{text}");
    assert!(text.ends_with(".'\""), "{text}");
    s.cast("Test Marsh Charter").pay().pass_all();
    let forest = s.find(A, Battlefield, "Forest").unwrap();
    s.pick("four black mana",|_,o|matches!(o,OptionDesc::TapForMana{source,ability:Some(_),mana:ManaType::Black} if *source==forest));
    assert_eq!(s.st.player(A).mana_pool.total(), 4);
    assert!(s.st.object(forest).tapped);
    assert!(!forge_test_blockers(&charter.replace("Cost$ T", "Cost$ 1")).is_empty());
}
