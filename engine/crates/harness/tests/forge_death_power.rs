//! D-2498. CR 107.1b, 400.7e, 603.3d, 603.10a, 608.2b,h, 707.10 and 731.3c.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, Response, stack::Target,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const FOX: &str = "Test Snow Fox";
const CAT: &str = "Test Snow Cat";
const DOG: &str = "Test Snow Dog";
const OX: &str = "Test Snow Ox";
const KILL: &str = "Test Snow Fall";
const PULL: &str = "Test Snow Pull";
const COPY: &str = "Test Snow Copy";
const WATCH: &str = "Name:Test Snow Fox\nManaCost:2 B\nTypes:Creature Fox\nPT:1/4\n\
T:Mode$ ChangesZone | Origin$ Battlefield | Destination$ Graveyard | ValidCard$ Creature.YouCtrl+!token+Other | TriggerZones$ Battlefield | Execute$ Study | TriggerDescription$ Text.\n\
SVar:Study:DB$ Connive\n\
T:Mode$ ChangesZone | Origin$ Battlefield | Destination$ Graveyard | ValidCard$ Card.Self | Execute$ Lift | TriggerDescription$ Text.\n\
SVar:Lift:DB$ ChangeZone | ValidTgts$ Creature.powerLELast+YouOwn+nonRogue+Other | Origin$ Graveyard | Destination$ Battlefield\nSVar:Last:TriggeredCard$CardPower\nOracle:Text.";
const SMALL: &str = "Name:Test Snow Cat\nManaCost:0\nTypes:Creature Cat\nPT:-1/1\nOracle:";
const PUP: &str =
    "Name:Test Snow Dog\nManaCost:1\nTypes:Creature Dog\nPT:0/2\nK:Mutate:1\nOracle:Text.";
const LARGE: &str = "Name:Test Snow Ox\nManaCost:1\nTypes:Creature Ox\nPT:2/5\nOracle:";
const HIGH: &str = "Name:Test Snow Bear\nManaCost:1\nTypes:Creature Bear\nPT:3/1\nOracle:";
const ROGUE: &str = "Name:Test Snow Rogue\nManaCost:1\nTypes:Creature Rogue\nPT:1/1\nOracle:";
const ALL: &str = "Name:Test Snow Mist\nManaCost:1\nTypes:Creature Shapeshifter\nPT:1/1\nK:Changeling\nOracle:Text.";
const FALL: &str = "Name:Test Snow Fall\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const TAKE: &str = "Name:Test Snow Pull\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Graveyard | Destination$ Exile | ValidTgts$ Card | SpellDescription$ Text.\nOracle:Text.";
const MIRROR: &str = "Name:Test Snow Copy\nManaCost:0\nTypes:Artifact\nA:AB$ CopySpellAbility | Cost$ T | TargetType$ Triggered | ValidTgts$ Card,Emblem | MayChooseTarget$ True | SpellDescription$ Text.\nOracle:Copy target triggered ability. You may choose new targets for the copy.";
fn scene() -> (Scenario, ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::free_for_all(2),
        forge_test_catalog(
            &[
                WATCH, SMALL, PUP, LARGE, HIGH, ROGUE, ALL, FALL, TAKE, MIRROR, TREE, BIRD,
            ],
            &[],
        ),
        2498,
    );
    sc.turn(A, Step::PostcombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    let id = sc.card(A, Battlefield, FOX);
    sc.cards(A, Hand, &[KILL, PULL]);
    (sc, id)
}
fn target(id: ObjectId) -> OptionDesc {
    OptionDesc::Target {
        target: Target::Object(id),
    }
}
#[test]
fn equality_at_death_includes_counters_and_other_copies_but_never_rogues() {
    let (mut sc, id) = scene();
    sc.counters(id, CounterKind::PlusOne, 1);
    let equal = sc.card(A, Graveyard, OX);
    let other = sc.card(A, Graveyard, FOX);
    sc.cards(
        A,
        Graveyard,
        &[
            "Test Snow Mist",
            "Test Snow Rogue",
            "Test Snow Bear",
            "Forest",
        ],
    );
    sc.card(B, Graveyard, CAT);
    sc.card(A, Battlefield, COPY);
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(id)).join(" ");
    assert!(
        text.contains("another target non-Rogue creature card with equal or lesser power"),
        "{text}"
    );
    s.cast(KILL).target_object(id).pass_all();
    assert_eq!(s.options().len(), 2);
    assert!(s.options().contains(&target(other)));
    s.target_object(equal);
    let trigger = s.st.stack[0].id;
    s.activate(COPY).target_object(trigger).pass_all();
    assert!(s.options().contains(&target(other)));
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.target_object(other).pass_all().pass_all();
        assert!(g.find(A, Battlefield, FOX).is_some());
        assert!(g.find(A, Battlefield, OX).is_some());
        assert!(g.find(A, Graveyard, FOX).is_some());
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
#[test]
fn a_signed_negative_bound_excludes_even_power_zero() {
    let (mut sc, id) = scene();
    sc.counters(id, CounterKind::MinusOne, 2);
    let small = sc.card(A, Graveyard, CAT);
    sc.card(A, Graveyard, DOG);
    let mut s = Script::new(sc.build());
    s.cast(KILL).target_object(id).pass_all();
    assert_eq!(s.options(), [target(small)]);
    s.target_object(small).pass_all();
    assert!(s.find(A, Battlefield, CAT).is_some());
}
#[test]
fn moving_the_source_or_the_target_has_different_consequences() {
    for remove_target in [false, true] {
        let (mut sc, id) = scene();
        let small = sc.card(A, Graveyard, CAT);
        let mut s = Script::new(sc.build());
        s.cast(KILL)
            .target_object(id)
            .pass_all()
            .target_object(small);
        let grave = s.find(A, Graveyard, FOX).unwrap();
        s.cast(PULL)
            .target_object(if remove_target { small } else { grave })
            .pass_all()
            .pass_all();
        assert_eq!(s.find(A, Battlefield, CAT).is_some(), !remove_target);
    }
}
#[test]
fn all_cards_of_the_dying_merged_creature_are_excluded() {
    let (mut sc, id) = scene();
    sc.card(A, Battlefield, "Forest");
    sc.card(A, Hand, DOG);
    let other = sc.card(A, Graveyard, DOG);
    let mut s = Script::new(sc.build());
    s.cast_with(DOG)
        .target_object(id)
        .pay()
        .pass_all()
        .pick("below", |_, o| *o == OptionDesc::Mutate { above: false })
        .cast(KILL)
        .target_object(id)
        .pass_all();
    assert!(matches!(
        s.kind(),
        ChoiceKind::OrderMeld {
            zone: Graveyard,
            ..
        }
    ));
    s.respond(Response::Order(vec![0, 1]));
    assert_eq!(s.options(), [target(other)]);
    s.target_object(other).pass_all();
    assert!(s.find(A, Battlefield, DOG).is_some());
}
#[test]
fn an_unrelated_trigger_or_unbound_limit_stays_blocked() {
    assert!(forge_test_blockers(WATCH).is_empty());
    for bad in [
        WATCH.replace("ValidCard$ Card.Self", "ValidCard$ Creature.YouCtrl"),
        WATCH.replace("TriggeredCard$CardPower", "TriggeredCard$CardToughness"),
        WATCH.replace("nonRogue+Other", "nonRogue"),
        WATCH.replace("YouOwn", "OppOwn"),
        WATCH.replace("Destination$ Battlefield", "Destination$ Hand"),
        WATCH.replace("powerLELast", "powerLTLast"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
const TREE: &str = "Name:Test Snow Tree\nManaCost:2\nTypes:Creature Treefolk\nPT:*/*\nS:Mode$ Continuous | CharacteristicDefining$ True | SetPower$ X | SetToughness$ X | Description$ Text.\nSVar:X:Count$Valid Creature.YouCtrl\nOracle:Text.";
const BIRD: &str =
    "Name:Test Snow Bird\nManaCost:0\nTypes:Creature Bird\nPT:1/2\nK:Flash\nOracle:Flash";
#[test]
fn the_target_can_grow_in_the_graveyard_before_resolution() {
    for grow in [false, true] {
        let (mut sc, id) = scene();
        let tree = sc.card(A, Graveyard, "Test Snow Tree");
        sc.card(A, Battlefield, OX);
        sc.card(A, Hand, "Test Snow Bird");
        let mut s = Script::new(sc.build());
        s.cast(KILL)
            .target_object(id)
            .pass_all()
            .target_object(tree);
        if grow {
            s.cast("Test Snow Bird").pass_all();
        }
        s.pass_all();
        assert_eq!(s.st.still_there(tree), grow);
        assert_eq!(s.find(A, Battlefield, "Test Snow Tree").is_some(), !grow);
    }
}
