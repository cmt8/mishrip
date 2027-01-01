//! D-1586. See docs/rules-notes/d1586-flash-beyond-battlefield.md.
use card_model::{Keyword, describe::rules_text};
use engine_core::{
    GameConfig, ObjectId, OptionDesc, PlayerId, layers::chars, player_view, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const MAGE: &str = "Name:Test Haste Scholar\nManaCost:0\nTypes:Creature Wizard\nPT:1/1\n\
S:Mode$ Continuous | Affected$ Creature.YouOwn+!token | AffectedZone$ Library,Hand,Stack,Graveyard,Exile,Command | AddKeyword$ Flash | Description$ Text.\n\
S:Mode$ CantBeCast | ValidCard$ Card | OnlySorcerySpeed$ True | Caster$ Opponent | Description$ Text.\nOracle:Text.";
const BIRD: &str = "Name:Test Night Finch\nManaCost:0\nTypes:Creature Bird\nPT:2/2\nOracle:";
const STONE: &str = "Name:Test Black Stone\nManaCost:0\nTypes:Artifact\nOracle:";
const BOTH: &str = "Name:Test Soft Melody\nManaCost:0\nTypes:Sorcery\nA:SP$ Draw | NumCards$ 1 | SpellDescription$ Text.\nAlternateMode:Modal\nOracle:Text.\n\nALTERNATE\n\nName:Test Dark Singer\nManaCost:0\nTypes:Creature Human\nPT:1/1\nOracle:";
const WATCH: &str = "Name:Test Glass Bell\nManaCost:0\nTypes:Enchantment\nT:Mode$ SpellCast | ValidCard$ Card.hasKeywordFlash+Other | ValidActivatingPlayer$ You | TriggerZones$ Battlefield | Execute$ Bonus | TriggerDescription$ Text.\nSVar:Bonus:DB$ GainLife | LifeAmount$ 2\nOracle:Text.";
const DESTROY: &str = "Name:Test Quiet Night\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const ECHO: &str = "Name:Test Dusk Echo\nManaCost:0\nTypes:Instant\nA:SP$ CopySpellAbility | ValidTgts$ Creature.YouCtrl | TargetType$ Spell | SpellDescription$ Text.\nOracle:Copy target creature spell you control.";
fn scene() -> (Scenario, ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[MAGE, BIRD, STONE, BOTH, WATCH, DESTROY, ECHO], &[]),
        1586,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 6);
    }
    sc.turn(B, Step::Upkeep);
    let source = sc.card(A, Battlefield, "Test Haste Scholar");
    (sc, source)
}
#[test]
fn the_keyword_grant_neither_unlocks_zones_nor_reveals_cards_and_ends_with_the_source() {
    let (mut sc, source) = scene();
    let hand = sc.card(A, Hand, "Test Night Finch");
    let other = sc.card(B, Hand, "Test Night Finch");
    let public = sc.card(A, Battlefield, "Test Night Finch");
    let hidden = sc.card(A, Library, "Test Night Finch");
    let grave = sc.card(A, Graveyard, "Test Night Finch");
    let exiled = sc.card(A, Exile, "Test Night Finch");
    let leader = sc.commander(A, Command, "Test Night Finch");
    sc.cards(A, Hand, &["Test Quiet Night", "Test Black Stone"]);
    sc.card(B, Hand, "Test Quiet Night");
    let mut s = Script::new(sc.build());
    let words = rules_text(s.st.card_def(source)).join(" ");
    assert!(
        words.contains("Creature cards you own that aren't on the battlefield have flash"),
        "{words}"
    );
    for id in [other, public, source] {
        assert!(!chars(&s.st, id).has(Keyword::Flash));
    }
    for id in [hand, grave, hidden, exiled, leader] {
        assert!(chars(&s.st, id).has(Keyword::Flash));
    }
    assert!(!s.can_cast("Test Quiet Night"));
    assert!(player_view(&s.st, B).players[A.index()].hand.is_none());
    s.pass();
    for id in [hand, leader] {
        assert!(s.has(|_, o| *o == OptionDesc::CastSpell { card: id }));
    }
    assert!(!s.can_cast("Test Black Stone"));
    for id in [grave, exiled, hidden] {
        assert!(!s.has(|_, o| *o == OptionDesc::CastSpell { card: id }));
    }
    s.cast("Test Quiet Night").target_object(source).pass_all();
    assert!(s.can_cast("Test Quiet Night"));
    s.pass();
    assert!(!s.can_cast("Test Night Finch"));
    assert!(!chars(&s.st, hand).has(Keyword::Flash));
}
#[test]
fn a_proposed_back_face_uses_its_own_types_and_the_spell_has_flash_on_the_stack() {
    let (mut sc, _) = scene();
    let front = sc.card(A, Hand, "Test Soft Melody");
    sc.card(A, Battlefield, "Test Glass Bell");
    let mut s = Script::new(sc.build());
    s.pass();
    assert!(!s.can_cast("Test Soft Melody"));
    assert!(!chars(&s.st, front).has(Keyword::Flash));
    let mut restored = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut restored] {
        g.cast_face("Test Dark Singer");
        assert_eq!(g.st.stack.len(), 2);
        let spell = g.st.stack[0].id;
        assert!(chars(&g.st, spell).has(Keyword::Flash));
        g.pass_all().pass_all();
        assert_eq!(g.st.player(A).life, 42);
        let permanent =
            g.st.zones
                .battlefield
                .iter()
                .find(|&&id| chars(&g.st, id).name == "Test Dark Singer")
                .unwrap();
        assert!(!chars(&g.st, *permanent).has(Keyword::Flash));
    }
    assert_eq!(s.st.state_hash(), restored.st.state_hash());
}
#[test]
fn spells_still_check_card_ownership_and_a_copy_is_not_a_card() {
    let (mut sc, _) = scene();
    sc.cards(A, Hand, &["Test Night Finch", "Test Dusk Echo"]);
    let mut s = Script::new(sc.build());
    s.pass().cast("Test Night Finch");
    let spell = s.st.stack[0].id;
    assert!(chars(&s.st, spell).has(Keyword::Flash));
    let mut borrowed = s.st.clone();
    borrowed.objects.get_mut(&spell).unwrap().owner = B;
    borrowed.generation += 1;
    assert!(!chars(&borrowed, spell).has(Keyword::Flash));
    s.cast("Test Dusk Echo").target_object(spell).pass_all();
    assert_eq!(s.st.stack.len(), 2);
    assert!(!chars(&s.st, s.st.stack[1].id).has(Keyword::Flash));
}
#[test]
fn reject_missing_cast_origins_or_other_stack_only_grants() {
    for bad in [
        MAGE.replace("Library,Hand,Stack,Graveyard,Exile,Command", "Stack"),
        MAGE.replace("Library,Hand", "Hand"),
        MAGE.replace("AddKeyword$ Flash", "AddKeyword$ Flying"),
        MAGE.replace("AddKeyword$ Flash", "AddKeyword$ Convoke"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
