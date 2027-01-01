//! D-1761. See docs/rules-notes/d1761-set-creature-type-zones.md.
use card_model::{CounterKind, Keyword, describe::rules_text};
use engine_core::{
    GameConfig, GameState, ObjectId, OptionDesc, PlayerId, layers::chars, player_view,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Fog Academy";
const SET: &str = "Name:Test Fog Academy\nManaCost:0\nTypes:Enchantment\n\
K:ETBReplacement:Other:Branch\nSVar:Branch:DB$ ChooseType | Defined$ You | Type$ Creature | SpellDescription$ Text.\n\
S:Mode$ Continuous | Affected$ Creature.YouCtrl | AffectedZone$ All | AddType$ ChosenType | RemoveCreatureTypes$ True | Description$ Text.\nOracle:As this enchantment enters, choose a creature type. Creatures you control have the chosen type.";
const BOAT: &str =
    "Name:Test Fog Ferry\nManaCost:0\nTypes:Artifact Creature Vehicle Fox Rogue\nPT:2/3\nOracle:";
const SHIFT: &str = "Name:Test Fog Mirror\nManaCost:0\nTypes:Creature Shapeshifter\nPT:1/1\nK:Changeling\nOracle:Changeling";
const DEN: &str = "Name:Test Fog Den\nManaCost:0\nTypes:Kindred Enchantment Fox\nOracle:";
const STOP: &str = "Name:Test Fog End\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Enchantment | SpellDescription$ Text.\nOracle:Text.";
const WATCH: &str = "Name:Test Fog Master\nManaCost:1\nTypes:Artifact\n\
R:Event$ Moved | Destination$ Battlefield | ValidCard$ Elf.YouCtrl | ActiveZones$ Battlefield | ReplacementResult$ Updated | ReplaceWith$ Bonus | Description$ Text.\n\
SVar:Bonus:DB$ PutCounter | ETB$ True | Defined$ ReplacedCard | CounterNum$ 1 | CounterType$ P1P1\n\
T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Elf.YouCtrl | TriggerZones$ Battlefield | Execute$ Life | TriggerDescription$ Text.\n\
SVar:Life:DB$ GainLife | LifeAmount$ 1\nOracle:Text.";
const TAKE: &str = "Name:Test Fog Theft\nManaCost:0\nTypes:Instant\nA:SP$ GainControl | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[SET, BOAT, SHIFT, DEN, STOP, WATCH, TAKE], &[]),
        1761,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    sc.turn(A, Step::PrecombatMain);
    sc.cards(A, Hand, &[NAME, "Test Fog End"]);
    sc
}
fn choose(s: &mut Script) {
    s.cast(NAME).pass_all();
    s.pick(
        "Elf",
        |_, o| matches!(o,OptionDesc::CreatureType{name} if name.name()=="Elf"),
    );
}
fn ferry(st: &GameState, id: ObjectId, changed: bool) {
    let c = chars(st, id);
    assert!(c.has_subtype("Vehicle"));
    assert_eq!(c.has_subtype("Elf"), changed);
    assert_ne!(c.has_subtype("Fox"), changed);
    assert_ne!(c.has_subtype("Rogue"), changed);
}
#[test]
fn only_creature_types_change_across_zones_and_return_when_the_source_leaves() {
    let mut sc = scene();
    let cards =
        [Battlefield, Graveyard, Hand, Library, Exile].map(|z| sc.card(A, z, "Test Fog Ferry"));
    let other = sc.card(B, Graveyard, "Test Fog Ferry");
    let den = sc.card(A, Graveyard, "Test Fog Den");
    let shape = sc.card(A, Hand, "Test Fog Mirror");
    let mut s = Script::new(sc.build());
    choose(&mut s);
    let text = rules_text(s.st.card_def(s.find(A, Battlefield, NAME).unwrap())).join(" ");
    assert!(
        text.contains("are the chosen type") && !text.contains("in addition"),
        "{text}"
    );
    for id in cards {
        ferry(&s.st, id, true);
    }
    ferry(&s.st, other, false);
    assert!(!chars(&s.st, den).has_subtype("Elf") && chars(&s.st, den).has_subtype("Fox"));
    let c = chars(&s.st, shape);
    assert!(c.has(Keyword::Changeling) && c.has_subtype("Elf") && !c.all_creature_types);
    assert!(!c.has_subtype("Shapeshifter"));
    assert!(player_view(&s.st, B).hand.is_empty());
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.cast("Test Fog End").target(NAME).pass_all();
        for id in cards {
            ferry(&g.st, id, false);
        }
        assert!(chars(&g.st, shape).all_creature_types);
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
#[test]
fn the_spell_and_entry_replacement_see_the_new_type() {
    let mut sc = scene();
    sc.card(A, Battlefield, "Test Fog Master");
    sc.card(A, Hand, "Test Fog Ferry");
    let mut s = Script::new(sc.build());
    choose(&mut s);
    s.cast("Test Fog Ferry");
    ferry(&s.st, s.st.stack.last().unwrap().id, true);
    s.pass_all();
    let id = s.find(A, Battlefield, "Test Fog Ferry").unwrap();
    ferry(&s.st, id, true);
    assert_eq!(s.st.object(id).counters_of(CounterKind::PlusOne), 1);
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all();
    assert_eq!(s.st.player(A).life, 41);
}
#[test]
fn control_determines_the_battlefield_filter() {
    let mut sc = scene();
    let id = sc.card(B, Battlefield, "Test Fog Ferry");
    sc.card(A, Hand, "Test Fog Theft");
    sc.card(B, Hand, "Test Fog Theft");
    let mut s = Script::new(sc.build());
    choose(&mut s);
    ferry(&s.st, id, false);
    s.cast("Test Fog Theft").target_object(id).pass_all();
    ferry(&s.st, id, true);
    s.pass().cast("Test Fog Theft").target_object(id).pass_all();
    ferry(&s.st, id, false);
}
#[test]
fn incomplete_replacements_and_unrelated_removals_remain_blocked() {
    for bad in [
        SET.replace("AddType$ ChosenType | ", ""),
        SET.replace("Creature.YouCtrl", "Card.YouCtrl"),
        SET.replace("RemoveCreatureTypes$ True", "RemoveAllAbilities$ True"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
