//! D-2167. See docs/rules-notes/d2167-entry-mana-value-counters.md.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    GameConfig, OptionDesc, PlayerId, layers::chars, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const SOURCE: &str = "Name:Test Drive Cart\nManaCost:0\nTypes:Artifact Vehicle\nPT:3/3\nK:Crew:2\n\
K:ETBReplacement:Other:Move:Mandatory:Battlefield:Creature.YouCtrl+Other,Vehicle.YouCtrl+Other\n\
SVar:Move:DB$ PutCounter | Defined$ ReplacedCard | ETB$ True | CounterType$ P1P1 | CounterNum$ Number | SpellDescription$ Text.\n\
SVar:Number:Count$Compare ReplacedCard$CardManaCost LE2.1.2\nOracle:Text.\\nCrew 2";
const FOX: &str = "Name:Test Drive Fox\nManaCost:2\nTypes:Creature Fox\nPT:1/3\nOracle:";
const GIANT: &str = "Name:Test Drive Giant\nManaCost:3\nTypes:Creature Giant\nPT:3/3\nOracle:";
const CART: &str =
    "Name:Test Drive Wagon\nManaCost:1\nTypes:Artifact Vehicle\nPT:2/1\nK:Crew:1\nOracle:Crew 1";
const BOTH: &str =
    "Name:Test Drive Bot\nManaCost:3\nTypes:Artifact Creature Vehicle Construct\nPT:2/2\nOracle:";
const OTHER: &str = "Name:Test Drive Rock\nManaCost:0\nTypes:Artifact\nOracle:";
const CLONE: &str = "Name:Test Drive Reflection\nManaCost:0\nTypes:Creature Illusion\nPT:1/1\n\
K:ETBReplacement:Copy:Find:Optional\n\
SVar:Find:DB$ Clone | Choices$ Creature.Other | SpellDescription$ Text.\nOracle:Text.";
const DOUBLE: &str = "Name:Test Drive Grove\nManaCost:0\nTypes:Enchantment\n\
R:Event$ AddCounter | ActiveZones$ Battlefield | ValidCard$ Permanent.YouCtrl+inZoneBattlefield | EffectOnly$ True | ReplaceWith$ Grow | Description$ Text.\n\
SVar:Grow:DB$ ReplaceCounter | ChooseCounter$ True | Amount$ Count\n\
SVar:Count:ReplaceCount$CounterNum/Twice\nOracle:Text.";
const COPY: &str = "Name:Test Drive Parade\nManaCost:0\nTypes:Instant\n\
A:SP$ CopyPermanent | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const RESTORE: &str = "Name:Test Drive Revival\nManaCost:0\nTypes:Sorcery\n\
A:SP$ ChangeZoneAll | Origin$ Graveyard | Destination$ Battlefield | ChangeType$ Artifact.YouOwn | SpellDescription$ Text.\nOracle:Text.";
fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(
            &[
                SOURCE, FOX, GIANT, CART, BOTH, OTHER, CLONE, DOUBLE, COPY, RESTORE,
            ],
            &[],
        ),
        2167,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 12);
    }
    sc.cards(A, Battlefield, &["Forest"; 3]);
    sc
}
#[test]
fn one_placement_for_a_matching_creature_or_vehicle_or_both() {
    for (name, n) in [
        ("Test Drive Fox", 1),
        ("Test Drive Giant", 2),
        ("Test Drive Wagon", 1),
        ("Test Drive Bot", 2),
        ("Test Drive Rock", 0),
    ] {
        let mut sc = scene();
        let source = sc.card(A, Hand, "Test Drive Cart");
        sc.card(A, Hand, name);
        let mut s = Script::new(sc.build());
        let words = rules_text(s.st.card_def(source)).join(" ");
        assert!(
            words.contains("other creature")
                && words.contains("Vehicle")
                && words.contains("mana value is 2 or less")
                && words.contains("two additional +1/+1 counters"),
            "{words}"
        );
        s.cast("Test Drive Cart").pass_all();
        let id = s.find(A, Battlefield, "Test Drive Cart").unwrap();
        assert_eq!(s.st.object(id).counters_of(CounterKind::PlusOne), 0);
        s.cast(name).pay().pass_all();
        let id = s.find(A, Battlefield, name).unwrap();
        assert_eq!(
            s.st.object(id).counters_of(CounterKind::PlusOne),
            n,
            "{name}"
        );
    }
}
#[test]
fn copies_use_the_incoming_mana_value_then_the_counter_replacement_applies() {
    let mut sc = scene();
    sc.cards(A, Battlefield, &["Test Drive Cart", "Test Drive Grove"]);
    let giant = sc.card(B, Battlefield, "Test Drive Giant");
    sc.cards(A, Hand, &["Test Drive Reflection", "Test Drive Parade"]);
    let mut s = Script::new(sc.build());
    s.cast("Test Drive Reflection").pass_all();
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.pick("copy", |_, o| *o == OptionDesc::Card { card: giant });
        let id = g.find(A, Battlefield, "Test Drive Reflection").unwrap();
        assert_eq!(chars(&g.st, id).mana_value(), 3);
        assert_eq!(g.st.object(id).counters_of(CounterKind::PlusOne), 4);
        g.cast("Test Drive Parade").target_object(giant).pass_all();
        let token = *g.st.zones.battlefield.last().unwrap();
        assert!(g.st.object(token).is_token);
        assert_eq!(g.st.object(token).counters_of(CounterKind::PlusOne), 4);
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
#[test]
fn exclude_simultaneous_arrivals_and_opposing_creatures() {
    let mut sc = scene();
    sc.turn(A, Step::PostcombatMain);
    sc.cards(A, Graveyard, &["Test Drive Cart", "Test Drive Bot"]);
    sc.card(A, Hand, "Test Drive Revival");
    sc.card(B, Hand, "Test Drive Reflection");
    let mut s = Script::new(sc.build());
    s.cast("Test Drive Revival").pass_all();
    let id = s.find(A, Battlefield, "Test Drive Bot").unwrap();
    assert_eq!(s.st.object(id).counters_of(CounterKind::PlusOne), 0);
    s.pass_all();
    for _ in 0..32 {
        if s.st.turn.active == B && s.st.turn.step == Step::PrecombatMain {
            break;
        }
        s.pass_all();
    }
    s.cast("Test Drive Reflection")
        .pass_all()
        .pick("copy", |_, o| *o == OptionDesc::Card { card: id });
    let enemy = s.find(B, Battlefield, "Test Drive Reflection").unwrap();
    assert_eq!(s.st.object(enemy).counters_of(CounterKind::PlusOne), 0);
}
#[test]
fn reject_unproven_subjects_and_malformed_branches() {
    for bad in [
        SOURCE.replace("ReplacedCard$CardManaCost", "TriggeredCard$CardManaCost"),
        SOURCE.replace("LE2.1.2", "LE2.1.2.3"),
        SOURCE.replace("LE2.1.2", "GT2.0.3"),
        SOURCE.replace("LE2.1.2", "GT2.2.X"),
        SOURCE.replace("ETB$ True", "ETB$ False"),
        SOURCE.replace("Defined$ ReplacedCard", "Defined$ Self"),
        SOURCE.replace(
            "CounterNum$ Number",
            "CounterNum$ Number | SubAbility$ Other",
        ),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
