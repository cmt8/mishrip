//! D-1670. CR 608.2h, 701.23b and 707.10.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, Response, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Coral Tower";
const TOWER:&str="Name:Test Coral Tower\nManaCost:1\nTypes:Artifact
A:AB$ ChangeZone | Cost$ T Sac<1/Creature> | Origin$ Library | Destination$ Battlefield | ChangeType$ Creature.cmcEQX+sharesCreatureTypeWith Sacrificed | ChangeNum$ 1 | SorcerySpeed$ True | SpellDescription$ Text.
SVar:X:Sacrificed$CardManaCost/Plus.2\nOracle:Text.";
const SPELL:&str="Name:Test Coral Door\nManaCost:0\nTypes:Sorcery
A:SP$ ChangeZone | Cost$ 0 Sac<1/Creature> | Origin$ Library | Destination$ Battlefield | ChangeType$ Creature.sharesCreatureTypeWith Sacrificed | SpellDescription$ Text.
Oracle:As an additional cost to cast this spell, sacrifice a creature.\\nSearch your library for a creature card that shares a creature type with it. Put that card onto the battlefield, then shuffle.";
const CRAB: &str =
    "Name:Test Shy Crab\nManaCost:1\nTypes:Artifact Creature Food Crab\nPT:1/2\nOracle:";
const CRAB3: &str = "Name:Test Iron Crab\nManaCost:3\nTypes:Creature Crab Warrior\nPT:2/2\nOracle:";
const BIRD: &str =
    "Name:Test Swift Kite\nManaCost:3\nTypes:Artifact Creature Food Bird\nPT:1/3\nOracle:";
const FROG: &str = "Name:Test Dull Hopper\nManaCost:3\nTypes:Creature Frog\nPT:3/3\nOracle:";
const CHANGER: &str = "Name:Test Shifting Silt\nManaCost:3\nTypes:Creature Shapeshifter\nPT:2/2\nK:Changeling\nOracle:Changeling";
const NONE: &str =
    "Name:Test Cream Cake\nManaCost:1\nTypes:Artifact Creature Food\nPT:1/1\nOracle:";
const SHIFT: &str = "Name:Test Froggy Tide\nManaCost:0\nTypes:Instant\n\
    A:SP$ Animate | ValidTgts$ Creature | RemoveCreatureTypes$ True | Types$ Frog | SpellDescription$ Text.\nOracle:Text.";
const CHIMES:&str="Name:Test Coral Chimes\nManaCost:1\nTypes:Artifact
T:Mode$ AbilityCast | ValidActivatingPlayer$ You | ValidSA$ SpellAbility.!ManaAbility | TriggerZones$ Battlefield | Execute$ Twice | OptionalDecider$ You | TriggerDescription$ Text.
SVar:Twice:AB$ CopySpellAbility | Cost$ 2 | Defined$ TriggeredSpellAbility | MayChooseTarget$ True
Oracle:Whenever you activate an ability, if it isn't a mana ability, you may pay {2}. If you do, copy that ability. You may choose new targets for the copy.";

fn setup(model: &str) -> (Scenario, ObjectId, Vec<ObjectId>) {
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(
            &[
                TOWER, SPELL, CRAB, CRAB3, BIRD, FROG, CHANGER, NONE, SHIFT, CHIMES,
            ],
            &[],
        ),
        1670,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 9);
    }
    sc.turn(A, Step::PrecombatMain);
    sc.card(A, Battlefield, NAME);
    let paid = sc.card(A, Battlefield, model);
    let pool = sc.cards(
        A,
        Library,
        &[
            "Test Iron Crab",
            "Test Shifting Silt",
            "Test Dull Hopper",
            "Test Swift Kite",
            "Test Shy Crab",
            "Test Cream Cake",
        ],
    );
    (sc, paid, pool)
}
fn pick(s: &mut Script, id: ObjectId) {
    s.pick("card", |_, o| *o == OptionDesc::Card { card: id });
}
fn offered(s: &Script, expected: &[ObjectId]) {
    assert_eq!(s.kind(), ChoiceKind::SearchLibrary);
    let mut offered = s
        .options()
        .iter()
        .filter_map(|o| {
            if let OptionDesc::Card { card } = o {
                Some(*card)
            } else {
                None
            }
        })
        .collect::<Vec<_>>();
    offered.sort();
    assert_eq!(offered, expected);
}
#[test]
fn only_matching_types_and_mana_value_and_may_fail_to_find() {
    let (sc, paid, pool) = setup("Test Shy Crab");
    let mut s = Script::new(sc.build());
    let id = s.find(A, Battlefield, NAME).unwrap();
    let text = rules_text(s.st.card_def(id)).join(" ");
    for phrase in ["shares a creature type", "mana value", "plus 2"] {
        assert!(text.contains(phrase), "{text}");
    }
    s.activate(NAME).pay();
    pick(&mut s, paid);
    s.pass_all();
    // The other Food's artifact subtype does not count. A changeling qualifies.
    offered(&s, &pool[..2]);
    let mut restored = Script::new(load_json(&save_json(&s.st)).unwrap());
    s.respond(Response::Pick(vec![]));
    assert!(s.find(A, Battlefield, "Test Iron Crab").is_none());
    pick(&mut restored, pool[0]);
    assert!(restored.find(A, Battlefield, "Test Iron Crab").is_some());
}
#[test]
fn even_a_changeling_cannot_match_a_creature_with_no_creature_types() {
    let (sc, paid, _) = setup("Test Cream Cake");
    let mut s = Script::new(sc.build());
    s.activate(NAME).pay();
    pick(&mut s, paid);
    s.pass_all();
    offered(&s, &[]);
    s.respond(Response::Pick(vec![]));
}
#[test]
fn a_creature_type_gained_on_the_battlefield_survives_in_both_ability_copies() {
    let (mut sc, paid, pool) = setup("Test Shy Crab");
    sc.cards(A, Battlefield, &["Forest", "Forest", "Test Coral Chimes"]);
    sc.card(A, Hand, "Test Froggy Tide");
    let mut s = Script::new(sc.build());
    s.cast("Test Froggy Tide")
        .target_object(paid)
        .pay()
        .pass_all();
    s.activate(NAME).pay();
    pick(&mut s, paid);
    s.pass_all();
    assert_eq!(s.kind(), ChoiceKind::PayUnlessCost);
    s.pick("copy", |_, o| *o == OptionDesc::Accept)
        .pay()
        .pass_all();
    offered(&s, &pool[1..3]);
    pick(&mut s, pool[2]);
    s.pass_all();
    offered(&s, &pool[1..2]);
    pick(&mut s, pool[1]);
    for name in ["Test Shifting Silt", "Test Dull Hopper"] {
        assert!(s.find(A, Battlefield, name).is_some());
    }
}
#[test]
fn a_spell_can_query_the_paid_creature_without_a_mana_value_limit() {
    let (mut sc, paid, pool) = setup("Test Shifting Silt");
    sc.card(A, Hand, "Test Coral Door");
    let mut s = Script::new(sc.build());
    s.cast("Test Coral Door").pay();
    pick(&mut s, paid);
    s.pass_all();
    offered(&s, &pool[..5]);
    pick(&mut s, pool[4]);
    assert!(s.find(A, Battlefield, "Test Shy Crab").is_some());
}
#[test]
fn one_bound_payment_and_no_ignored_alternatives() {
    for (from, to) in [
        ("Sac<1/", "Sac<2/"),
        ("Sac<1/Creature>", ""),
        ("Sac<1/Creature>", "Sac<1/Artifact>"),
        ("With Sacrificed", "With Self"),
        ("With Sacrificed", "With Sacrificed,Artifact"),
        ("Library", "Graveyard"),
        ("ChangeNum$ 1", "ChangeNum$ 2"),
        ("ChangeNum$ 1", "DifferentNames$ True"),
    ] {
        assert!(
            !forge_test_blockers(&TOWER.replace(from, to)).is_empty(),
            "{from} to {to}"
        );
    }
}
