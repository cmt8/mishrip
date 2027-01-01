//! D-1299. One ability watches from two different zones.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Briar Chief";
const CHIEF:&str="Name:Test Briar Chief
ManaCost:0
Types:Legendary Creature Elf
PT:2/3
T:Mode$ SpellCast | ValidCard$ Card.Elf+Other | ValidActivatingPlayer$ You | TriggerZones$ Command | PresentZone$ Command | IsPresent$ Card.StrictlySelf | Execute$ Spawn | TriggerDescription$ Text.
T:Mode$ SpellCast | ValidCard$ Card.Elf+Other | ValidActivatingPlayer$ You | TriggerZones$ Battlefield | PresentZone$ Battlefield | IsPresent$ Card.StrictlySelf | Execute$ Spawn | Secondary$ True | TriggerDescription$ Text.
SVar:Spawn:DB$ Token | TokenScript$ g_1_1_test_leaf | TokenOwner$ You
Oracle:Eminence — Whenever you cast another Elf spell, if Test Briar Chief is in the command zone or on the battlefield, create a token.";
const LEAF: (&str, &str) = (
    "g_1_1_test_leaf",
    "Name:Test Leaf\nManaCost:no cost\nColors:green\nTypes:Creature Elf\nPT:1/1\nOracle:",
);
const ELF: &str = "Name:Test Scout\nManaCost:0\nTypes:Creature Elf\nPT:1/1\nK:Flash\nOracle:Flash";
const SHAPE: &str = "Name:Test Facet\nManaCost:0\nTypes:Creature Shapeshifter\nPT:2/2\nK:Changeling\nOracle:Changeling";
const KIN: &str = "Name:Test Roots\nManaCost:0\nTypes:Kindred Instant Elf\nA:SP$ GainLife | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";
const FOX: &str = "Name:Test Swift\nManaCost:0\nTypes:Creature Fox\nPT:1/1\nOracle:";
const BOLT: &str = "Name:Test Remove\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const MIRROR: &str = "Name:Test Repeat\nManaCost:0\nTypes:Instant\nA:SP$ CopySpellAbility | ValidTgts$ Instant,Sorcery | TargetType$ Spell | SpellDescription$ Text.\nOracle:Text.";
fn scene(text: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[text, ELF, SHAPE, KIN, FOX, BOLT, MIRROR], &[LEAF]),
        1299,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 7);
    }
    sc.cards(
        A,
        Hand,
        &[
            "Test Scout",
            "Test Roots",
            "Test Remove",
            "Test Facet",
            "Test Swift",
            "Test Repeat",
        ],
    );
    sc.card(B, Hand, "Test Scout");
    sc
}
fn leaves(s: &Script) -> usize {
    s.st.zones
        .battlefield
        .iter()
        .filter(|&&id| s.st.object(id).is_token)
        .count()
}
#[test]
fn each_valid_cast_triggers_only_once_in_either_zone() {
    for zone in [Command, Battlefield] {
        let mut sc = scene(CHIEF);
        let leader = sc.commander(A, zone, NAME);
        let mut s = Script::new(sc.build());
        let text = rules_text(s.st.card_def(leader)).join(" ");
        assert_eq!(text.matches("Eminence").count(), 1, "{text}");
        assert!(
            text.contains("another Elf spell")
                && text.contains("in the command zone or on the battlefield"),
            "{text}"
        );
        s.cast("Test Swift").pay().pass_all();
        assert_eq!(leaves(&s), 0);
        s.pass().cast("Test Scout").pay().pass_all();
        assert_eq!(leaves(&s), 0);
        for (i, name) in ["Test Scout", "Test Facet", "Test Roots"]
            .into_iter()
            .enumerate()
        {
            s.cast(name).pay();
            assert_eq!(s.st.stack.len(), 2, "{name}");
            assert!(
                matches!(s.st.stack[1].kind,engine_core::stack::StackKind::Ability{source,triggered:true,..} if source==leader)
            );
            s.pass_all();
            assert_eq!(leaves(&s), i + 1);
            s.pass_all();
        }
        s.st.check_invariants().unwrap();
    }
}
#[test]
fn casting_the_source_itself_or_having_it_elsewhere_does_not_trigger() {
    for zone in [Command, Hand, Graveyard, Exile] {
        let mut sc = scene(CHIEF);
        sc.commander(A, zone, NAME);
        let mut s = Script::new(sc.build());
        if zone == Command {
            s.cast(NAME).pay();
            assert_eq!(s.st.stack.len(), 1);
            s.pass_all();
        } else {
            s.cast("Test Scout").pay().pass_all();
        }
        assert_eq!(leaves(&s), 0);
    }
}
#[test]
fn commander_return_is_a_new_object_and_cannot_satisfy_the_old_condition() {
    let mut sc = scene(CHIEF);
    let leader = sc.commander(A, Battlefield, NAME);
    let mut s = Script::new(sc.build());
    s.cast("Test Scout")
        .pay()
        .cast("Test Remove")
        .target_object(leader)
        .pay()
        .pass_all();
    assert_eq!(s.kind(), ChoiceKind::CommanderToCommandZone);
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.pick("return", |_, o| *o == OptionDesc::Accept);
        assert_ne!(g.find(A, Command, NAME).unwrap(), leader);
        g.pass_all().pass_all();
        assert_eq!(leaves(g), 0);
        g.cast("Test Facet").pay().pass_all().pass_all();
        assert_eq!(leaves(g), 1);
        g.st.check_invariants().unwrap();
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
#[test]
fn ordinary_cast_triggers_stay_inactive_in_command_and_copies_are_not_cast() {
    let text=CHIEF.replace("Oracle:", "T:Mode$ SpellCast | ValidCard$ Creature | ValidActivatingPlayer$ You | TriggerZones$ Battlefield | Execute$ Reward | TriggerDescription$ Text.\nSVar:Reward:DB$ GainLife | LifeAmount$ 4\nOracle:");
    let mut sc = scene(&text);
    sc.commander(A, Command, NAME);
    let mut s = Script::new(sc.build());
    s.cast("Test Swift").pay().pass_all();
    assert_eq!(s.st.player(A).life, 40);
    s.cast("Test Roots").pay().pass_all();
    assert_eq!(leaves(&s), 1);
    s.cast("Test Repeat").target("Test Roots").pay().pass_all();
    assert_eq!(s.st.stack.len(), 2);
    s.pass_all().pass_all();
    assert_eq!(s.st.player(A).life, 42);
    assert_eq!(leaves(&s), 1);
}
#[test]
fn require_both_rows_to_agree_on_the_subtype_zone_and_token() {
    for bad in [
        CHIEF.replacen("Card.Elf+Other", "Card.Human+Other", 1),
        CHIEF.replace("PresentZone$ Battlefield", "PresentZone$ Command"),
        CHIEF.replace("Card.StrictlySelf", "Card"),
        CHIEF.replace("Secondary$ True", "Secondary$ False"),
        CHIEF.replace("TokenOwner$ You", "TokenOwner$ Opponent"),
        CHIEF.replace("TokenOwner$ You", "TokenOwner$ You | TokenTapped$ True"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
