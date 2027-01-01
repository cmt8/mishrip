//! D-860. See docs/rules-notes/d860-alternative-draw.md.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId,
    testing::Scenario,
    turn::Step,
    zones::Zone::{Battlefield, Exile, Graveyard, Hand},
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const LETTER: &str = "Name:Test Hidden Letter\nManaCost:1 G\nTypes:Instant\n\
 S:Mode$ AlternativeCost | EffectZone$ All | ValidSA$ Spell.Self | Cost$ G | Description$ Text.\n\
 A:SP$ Pump | ValidTgts$ Artifact,Enchantment | SubAbility$ Which | SpellDescription$ Text.\n\
 SVar:Which:DB$ Branch | BranchConditionSVar$ Paid | BranchConditionSVarCompare$ GE1 | TrueSubAbility$ Give | FalseSubAbility$ Remove\n\
 SVar:Give:DB$ ChoosePlayer | Defined$ You | Choices$ Player.Opponent | SubAbility$ Read\n\
 SVar:Read:DB$ Draw | Defined$ ChosenPlayer | SubAbility$ Remove\n\
 SVar:Remove:DB$ ChangeZone | Defined$ Targeted | Origin$ Battlefield | Destination$ Exile\n\
 SVar:Paid:Count$AltCost.1.0\nOracle:Text.";
const PAGE: &str = "Name:Test Page\nManaCost:0\nTypes:Artifact\nOracle:";
const DOUBLE: &str = "Name:Test Twin Lens\nManaCost:2\nTypes:Artifact\n\
 R:Event$ Draw | ActiveZones$ Battlefield | ValidPlayer$ You | ReplaceWith$ More | Description$ Text.\n\
 SVar:More:DB$ Draw | Defined$ You | NumCards$ 2\nOracle:Text.";
const COPY: &str = "Name:Test Mirror Message\nManaCost:0\nTypes:Instant\n\
 A:SP$ CopySpellAbility | ValidTgts$ Instant,Sorcery | TargetType$ Spell | SpellDescription$ Text.\nOracle:Text.";
const REMOVE: &str = "Name:Test Tear\nManaCost:0\nTypes:Instant\n\
 A:SP$ Destroy | ValidTgts$ Artifact | SpellDescription$ Text.\nOracle:Text.";

fn scene(spell: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::free_for_all(3),
        forge_test_catalog(&[spell, PAGE, DOUBLE, COPY, REMOVE], &[]),
        860,
    );
    for p in [A, B, C] {
        sc.library(p, "Island", 7);
    }
    sc.turn(A, Step::PrecombatMain);
    sc.card(A, Hand, "Test Hidden Letter");
    sc.cards(A, Battlefield, &["Forest", "Forest"]);
    sc.card(B, Battlefield, "Test Page");
    sc.card(C, Battlefield, "Test Twin Lens");
    sc
}

// CR 118.9, 608.2d, 614.6 (2026-11-06).
#[test]
fn choose_an_opponent_before_the_common_move_only_for_the_announced_price() {
    // Either choice costs the same. Only one includes the draw.
    let spell = LETTER.replace("Cost$ G", "Cost$ 1 G");
    for alternative in [true, false] {
        let mut s = Script::new(scene(&spell).build());
        let id = s.find(A, Hand, "Test Hidden Letter").unwrap();
        let text = rules_text(s.st.card_def(id)).join(" ");
        assert!(
            text.contains("alternative cost was paid, an opponent draws a card")
                && text.contains("exile target artifact or enchantment"),
            "{text}"
        );
        if alternative {
            s.cast_with("Test Hidden Letter");
        } else {
            s.cast("Test Hidden Letter");
        }
        s.target("Test Page").pay().pass_all();
        if alternative {
            assert_eq!((s.kind(), s.who()), (ChoiceKind::ChoosePlayer, A));
            assert_eq!(
                s.options(),
                &[
                    OptionDesc::Player { player: B },
                    OptionDesc::Player { player: C }
                ]
            );
            assert!(s.find(B, Battlefield, "Test Page").is_some());
            s.st = load_json(&save_json(&s.st)).unwrap();
            s.pick("C", |_, o| matches!(o, OptionDesc::Player { player: C }));
        }
        assert_eq!(s.kind(), ChoiceKind::Priority);
        assert!(s.find(B, Exile, "Test Page").is_some());
        assert_eq!(
            s.st.zones.list(Hand, C).len(),
            if alternative { 2 } else { 0 }
        );
        assert!(s.st.zones.list(Hand, B).is_empty());
    }
}

// CR 707.10, 608.2b (2026-11-06).
#[test]
fn a_copy_keeps_the_choice_and_the_original_loses_its_only_target() {
    let mut sc = scene(LETTER);
    sc.card(A, Hand, "Test Mirror Message");
    let mut s = Script::new(sc.build());
    s.cast_with("Test Hidden Letter")
        .target("Test Page")
        .pay()
        .cast("Test Mirror Message")
        .target("Test Hidden Letter")
        .pass_all()
        .pass_all();
    assert_eq!(s.kind(), ChoiceKind::ChoosePlayer);
    s.pick("B", |_, o| matches!(o, OptionDesc::Player { player: B }));
    assert!(s.find(B, Exile, "Test Page").is_some());
    s.pass_all();
    assert_eq!(s.kind(), ChoiceKind::Priority);
    assert_eq!(s.st.zones.list(Hand, B).len(), 1);
    assert!(s.find(A, Graveyard, "Test Hidden Letter").is_some());
}

// CR 608.2b (2026-11-06).
#[test]
fn a_lost_target_prevents_the_draw() {
    let mut sc = scene(LETTER);
    sc.card(B, Hand, "Test Tear");
    let mut s = Script::new(sc.build());
    s.cast_with("Test Hidden Letter")
        .target("Test Page")
        .pay()
        .pass()
        .cast("Test Tear")
        .target("Test Page")
        .pass_all()
        .pass_all();
    assert_eq!(s.kind(), ChoiceKind::Priority);
    assert!(s.find(B, Graveyard, "Test Page").is_some());
    assert!(s.st.zones.list(Hand, B).is_empty());
    assert!(s.st.zones.list(Hand, C).is_empty());
}

#[test]
fn reject_different_branches_and_extra_instructions() {
    for bad in [
        LETTER.replace("AltCost.1.0", "AltCost.0.1"),
        LETTER.replace("ValidTgts$ Artifact,Enchantment", "ValidTgts$ Player"),
        LETTER.replace("Pump |", "Pump | KW$ Flying |"),
        LETTER.replace("Choices$ Player.Opponent", "Choices$ Player"),
        LETTER.replace("DB$ Draw", "DB$ Draw | Optional$ True"),
        LETTER.replace("Defined$ ChosenPlayer", "Defined$ You"),
        LETTER.replace("FalseSubAbility$ Remove", "FalseSubAbility$ Give"),
        LETTER.replace("Destination$ Exile", "Destination$ Hand"),
        LETTER.replace(
            "Destination$ Exile",
            "Destination$ Exile | RememberChanged$ True",
        ),
        LETTER.replace("Count$AltCost.1.0", "Number$1"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
