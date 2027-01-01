//! D-686. See docs/rules-notes/d686-outside-the-battlefield.md.
use card_model::{CardType, CounterKind};
use engine_core::{
    GameConfig, PlayerId, layers::chars, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Grove Walker";
const WALKER: &str = "Name:Test Grove Walker\nManaCost:0\nTypes:Legendary Planeswalker Ajani\nLoyalty:3\n\
 S:Mode$ Continuous | Affected$ Card.Self | ExcludeZone$ Battlefield | SetPower$ 1 | SetToughness$ 2 | AddType$ Creature & Bird | CharacteristicDefining$ True | Description$ Text.\n\
 A:AB$ GainLife | Cost$ AddCounter<1/LOYALTY> | Planeswalker$ True | LifeAmount$ 2 | SpellDescription$ Text.\nOracle:Text.";
const COUNTER: &str = "Name:Test Grove Reply\nManaCost:0\nTypes:Instant\nA:SP$ Counter | TargetType$ Spell | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Counter target creature spell.";
const RETURN: &str = "Name:Test Grove Song\nManaCost:0\nTypes:Sorcery\nA:SP$ ChangeZone | Origin$ Graveyard | Destination$ Battlefield | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Return target creature card from a graveyard to the battlefield.";
const WATCH: &str = "Name:Test Grove Watch\nManaCost:1\nTypes:Artifact\n\
 R:Event$ Moved | ValidCard$ Creature | Destination$ Battlefield | ReplaceWith$ Tap | ReplacementResult$ Updated | ActiveZones$ Battlefield | Description$ Text.\n\
 SVar:Tap:DB$ Tap | ETB$ True | Defined$ ReplacedCard\n\
 T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Creature | TriggerZones$ Battlefield | Execute$ Gain | TriggerDescription$ Text.\n\
 SVar:Gain:DB$ GainLife | LifeAmount$ 3\nOracle:Text.";
fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[WALKER, COUNTER, RETURN, WATCH], &[]),
        686,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 6);
    }
    sc.card(B, Battlefield, "Test Grove Watch");
    sc
}
#[test]
fn qualifies_as_a_creature_for_deck_construction_and_offboard_zones() {
    let mut sc = scene();
    for zone in [Hand, Graveyard, Library, Exile] {
        sc.card(A, zone, NAME);
    }
    sc.commander(A, Command, NAME);
    let s = Script::new(sc.build());
    for zone in [Hand, Graveyard, Library, Exile, Command] {
        let id = s.find(A, zone, NAME).unwrap();
        let c = chars(&s.st, id);
        assert!(
            c.is(CardType::Creature) && c.is(CardType::Planeswalker),
            "{zone:?}"
        );
        assert!(c.has_subtype("Bird") && c.has_subtype("Ajani"));
        assert_eq!((c.power, c.toughness), (Some(1), Some(2)));
        assert!(s.st.card_def(id).can_command());
        assert!(!s.st.card_def(id).has_type(CardType::Creature));
    }
}
#[test]
fn counter_a_creature_spell_then_return_a_creature_card_as_a_planeswalker() {
    let mut sc = scene();
    sc.cards(A, Hand, &[NAME, "Test Grove Song"]);
    sc.card(B, Hand, "Test Grove Reply");
    let mut s = Script::new(sc.build());
    s.cast(NAME).pay();
    let spell = s.st.stack[0].id;
    assert!(chars(&s.st, spell).is(CardType::Creature));
    s.pass()
        .cast("Test Grove Reply")
        .target_object(spell)
        .pay()
        .pass_all();
    let id = s.find(A, Graveyard, NAME).unwrap();
    s.cast("Test Grove Song").target_object(id).pay();
    let mut copy = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut copy] {
        g.pass_all();
        let id = g.find(A, Battlefield, NAME).unwrap();
        let c = chars(&g.st, id);
        assert!(!g.st.object(id).tapped);
        assert!(!c.is(CardType::Creature) && !c.has_subtype("Bird"));
        assert!(c.is(CardType::Planeswalker));
        assert_eq!((c.power, c.toughness), (None, None));
        assert_eq!(g.st.object(id).counters_of(CounterKind::LOYALTY), 3);
        assert!(g.st.stack.is_empty());
        g.activate(NAME).pay().pass_all();
        assert_eq!(g.st.player(A).life, 42);
    }
    assert_eq!(s.st.state_hash(), copy.st.state_hash());
}
#[test]
fn creature_entry_replacements_and_triggers_do_not_see_a_creature() {
    let mut sc = scene();
    sc.card(A, Hand, NAME);
    let mut s = Script::new(sc.build());
    s.cast(NAME).pay().pass_all();
    let id = s.find(A, Battlefield, NAME).unwrap();
    assert!(!s.st.object(id).tapped);
    assert!(!chars(&s.st, id).is(CardType::Creature));
    assert!(s.st.stack.is_empty());
}
#[test]
fn restrict_outside_characteristics_to_a_complete_self_definition() {
    assert!(forge_test_blockers(WALKER).is_empty());
    for bad in [
        WALKER.replace("Card.Self", "Card.YouOwn"),
        WALKER.replace("SetPower$ 1", "SetPower$ X"),
        WALKER.replace("Creature & Bird", "Creature & Forest"),
        WALKER.replace("ExcludeZone$ Battlefield", "ExcludeZone$ Hand"),
        WALKER.replace(
            "True | Description",
            "True | AffectedZone$ Library | Description",
        ),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
