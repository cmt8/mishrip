//! D-2715. A layer 7c maximum can read a creature card's defined
//! power without allowing circular definitions in layer 7a.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    GameConfig, PlayerId, layers::chars, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const ALL: &str = "Name:Test All Graves\nManaCost:0\nTypes:Creature Elf\nPT:0/4\n\
S:Mode$ Continuous | AffectedDefined$ Self | AddPower$ X | Description$ Text.\n\
SVar:X:Count$ValidGraveyard Creature$GreatestCardPower\nOracle:Text.";
const MINE: &str = "Name:Test Old Worm\nManaCost:0\nTypes:Creature Wurm\nPT:0/5\n\
S:Mode$ Continuous | AffectedDefined$ Self | AddPower$ X | Description$ Text.\n\
SVar:X:Count$ValidGraveyard Creature.YouOwn$GreatestCardPower\n\
T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ Fill | TriggerDescription$ Text.\n\
SVar:Fill:DB$ Mill | Defined$ You | NumCards$ 4\nOracle:Text.";
const TREE: &str = "Name:Test Clay Tree\nManaCost:1\nTypes:Creature Treefolk\nPT:*/*\nS:Mode$ Continuous | CharacteristicDefining$ True | SetPower$ X | SetToughness$ X | Description$ Text.\nSVar:X:Count$Valid Creature.YouCtrl\nOracle:Text.";
const BIRD: &str = "Name:Test Clay Bird\nManaCost:0\nTypes:Creature Bird\nPT:1/1\nOracle:";
const OX: &str = "Name:Test Clay Ox\nManaCost:0\nTypes:Creature Ox\nPT:5/5\nOracle:";
const SNAIL: &str = "Name:Test Clay Snail\nManaCost:1\nTypes:Creature Snail\nPT:-2/2\nOracle:";
const BOAT: &str = "Name:Test Clay Boat\nManaCost:1\nTypes:Artifact Vehicle\nPT:8/8\nOracle:";
const REMOVE: &str = "Name:Test Clay Ashes\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Graveyard | Destination$ Exile | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const GAIN: &str = "Name:Test Clay Brew\nManaCost:0\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ X | SpellDescription$ Text.\nSVar:X:Count$ValidGraveyard Creature$GreatestCardPower\nOracle:Text.";
const BOUNCE: &str = "Name:Test Clay Home\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Battlefield | Destination$ Hand | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(
            &[ALL, MINE, TREE, BIRD, OX, SNAIL, BOAT, REMOVE, GAIN, BOUNCE],
            &[],
        ),
        2715,
    );
    sc.turn(A, Step::PostcombatMain);
    for p in [A, B] {
        sc.library(p, "Island", 8);
    }
    sc
}
#[test]
fn filters_the_owner_and_tracks_arrivals_and_departures() {
    let mut sc = scene();
    let global = sc.card(A, Battlefield, "Test All Graves");
    let other = sc.card(B, Graveyard, "Test Clay Ox");
    sc.card(B, Graveyard, "Test Clay Boat");
    sc.cards(A, Hand, &["Test Old Worm", "Test Clay Ashes"]);
    sc.card(A, Library, "Test Clay Bird");
    let mut s = Script::new(sc.build());
    assert_eq!(chars(&s.st, global).power, Some(5));
    let text = rules_text(s.st.card_def(global)).join(" ");
    assert!(
        text.contains("greatest power among creature cards in all graveyards"),
        "{text}"
    );
    s.cast("Test Old Worm").pass_all();
    let own = s.find(A, Battlefield, "Test Old Worm").unwrap();
    assert_eq!(chars(&s.st, own).power, Some(0));
    s.pass_all().keep_graveyard_order();
    assert_eq!(chars(&s.st, own).power, Some(1));
    assert_eq!(chars(&s.st, global).power, Some(5));
    s.cast("Test Clay Ashes").target_object(other).pass_all();
    assert_eq!(chars(&s.st, global).power, Some(1));
}
#[test]
fn current_cda_uses_the_graveyard_cards_owner_and_counts_its_counters() {
    let mut sc = scene();
    let global = sc.card(A, Battlefield, "Test All Graves");
    let tree = sc.card(B, Graveyard, "Test Clay Tree");
    sc.counters(tree, CounterKind::PlusOne, 1);
    sc.card(B, Battlefield, "Test Clay Bird");
    let other = sc.card(B, Battlefield, "Test Clay Ox");
    sc.cards(A, Hand, &["Test Clay Home", "Test Clay Brew"]);
    let mut s = Script::new(sc.build());
    assert_eq!(chars(&s.st, tree).power, Some(3));
    assert_eq!(chars(&s.st, global).power, Some(3));
    s.cast("Test Clay Home").target_object(other).pass_all();
    assert_eq!(chars(&s.st, tree).power, Some(2));
    assert_eq!(chars(&s.st, global).power, Some(2));
    s.cast("Test Clay Brew").pass_all();
    assert_eq!(s.st.player(A).life, 42);
}
#[test]
fn no_bonus_for_empty_or_negative_power_and_no_modification_off_the_battlefield() {
    for negative in [false, true] {
        let mut sc = scene();
        let global = sc.card(A, Battlefield, "Test All Graves");
        if negative {
            sc.card(B, Graveyard, "Test Clay Snail");
        }
        assert_eq!(chars(&sc.build(), global).power, Some(0));
    }
    let mut sc = scene();
    let card = sc.card(B, Graveyard, "Test All Graves");
    sc.card(A, Graveyard, "Test Clay Ox");
    assert_eq!(chars(&sc.build(), card).power, Some(0));
}
#[test]
fn cyclic_definitions_and_unsupported_scopes_remain_blocked() {
    for bad in [
        TREE.replace(
            "Count$Valid Creature.YouCtrl",
            "Count$ValidGraveyard Creature$GreatestCardPower",
        ),
        ALL.replace(
            "Creature$GreatestCardPower",
            "Creature.IsRemembered$GreatestCardPower",
        ),
        ALL.replace("GreatestCardPower", "GreatestCardToughness"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
